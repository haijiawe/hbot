/**
 * 插件宿主：每个插件一个 worker，负责生命周期、工具调用、超时和崩溃隔离。
 *
 * 边界说明：worker 能隔离崩溃与阻塞，但不能阻止恶意代码直接 import fs。
 * P0 权限是“能力声明 + 宿主 API 白名单”，不是安全沙箱；生产环境需要再加
 * Node 权限模型或独立进程沙箱。
 */
import { Worker } from 'node:worker_threads'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const HERE = dirname(fileURLToPath(import.meta.url))
const DEFAULT_WORKER = join(HERE, 'worker.mjs')
const DEFAULT_TIMEOUT = 5000

export class PluginHost {
  constructor({ pluginDir, manifest, config = {}, log = () => {}, timeoutMs = DEFAULT_TIMEOUT, workerPath = DEFAULT_WORKER, knowledgeSearch = null } = {}) {
    this.pluginDir = pluginDir
    this.manifest = manifest
    this.config = config
    this.log = log
    this.timeoutMs = timeoutMs
    this.workerPath = workerPath
    this.knowledgeSearch = typeof knowledgeSearch === 'function' ? knowledgeSearch : null
    this.worker = null
    this.status = 'stopped'
    this.tools = []
    this.lastError = ''
    this.pending = new Map()
    this.seq = 0
    this.readyPromise = null
  }

  async start() {
    if (this.status === 'active' && this.worker) {
      return { ok: true, status: this.status, tools: this.tools }
    }
    this.status = 'starting'
    this.lastError = ''
    const worker = new Worker(this.workerPath, {
      workerData: {
        pluginDir: this.pluginDir,
        manifest: this.manifest,
        config: this.config,
      },
      execArgv: [],
      resourceLimits: {
        maxOldGenerationSizeMb: 64,
        maxYoungGenerationSizeMb: 16,
        stackSizeMb: 4,
      },
    })
    this.worker = worker
    worker.on('message', (message) => this.#onMessage(message))
    worker.on('error', (err) => this.#fail(err))
    worker.on('exit', (code) => {
      if (this.status === 'stopping') {
        this.status = 'stopped'
        return
      }
      if (code !== 0) this.#fail(new Error(`插件 worker 退出，code=${code}`))
    })

    try {
      // 启动期允许比单次工具调用更长的等待；调用超时仍由 timeoutMs 控制。
      const ready = await this.#waitReady(Math.max(2000, this.timeoutMs))
      this.tools = ready.tools || []
      this.status = 'active'
      this.log('info', `插件已加载 · ${this.manifest.id}@${this.manifest.version} · ${this.tools.length} 个工具`, { pluginId: this.manifest.id })
      return { ok: true, status: this.status, tools: this.tools }
    } catch (err) {
      this.status = 'error'
      this.lastError = err.message
      await this.stop()
      return { ok: false, status: this.status, error: err.message }
    }
  }

  async invoke(toolId, args = {}) {
    if (this.status !== 'active' || !this.worker) {
      return { ok: false, status: 'not_active', error: `插件未启用（${this.status}）` }
    }
    const requestId = `p${++this.seq}`
    const promise = new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pending.delete(requestId)
        this.worker?.terminate().catch(() => {})
        this.status = 'error'
        this.lastError = `工具 ${toolId} 超时（${this.timeoutMs}ms）`
        resolve({ ok: false, status: 'timeout', error: this.lastError })
      }, this.timeoutMs)
      this.pending.set(requestId, {
        resolve: (value) => {
          clearTimeout(timer)
          this.pending.delete(requestId)
          resolve(value)
        },
      })
    })

    try {
      this.worker.postMessage({ type: 'invoke', requestId, toolId, args })
    } catch (err) {
      const item = this.pending.get(requestId)
      item?.resolve({ ok: false, status: 'error', error: err.message })
    }
    return promise
  }

  async callHook(stage, event = {}) {
    if (this.status !== 'active' || !this.worker) {
      return { ok: false, status: 'not_active', error: `插件未启用（${this.status}）` }
    }
    const requestId = `h${++this.seq}`
    const promise = new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pending.delete(requestId)
        this.worker?.terminate().catch(() => {})
        this.status = 'error'
        this.lastError = `钩子 ${stage} 超时（${this.timeoutMs}ms）`
        resolve({ ok: false, status: 'timeout', error: this.lastError })
      }, this.timeoutMs)
      this.pending.set(requestId, {
        resolve: (value) => {
          clearTimeout(timer)
          this.pending.delete(requestId)
          resolve(value)
        },
      })
    })
    try {
      this.worker.postMessage({ type: 'hook', requestId, stage, event })
    } catch (err) {
      const item = this.pending.get(requestId)
      item?.resolve({ ok: false, status: 'error', error: err.message })
    }
    return promise
  }

  async stop() {
    const worker = this.worker
    this.worker = null
    this.readyPromise = null
    if (!worker) {
      this.status = this.status === 'error' ? 'error' : 'stopped'
      return { ok: true, status: this.status }
    }
    this.status = 'stopping'
    try {
      worker.postMessage({ type: 'shutdown' })
    } catch {
      // worker 已退出
    }
    await Promise.race([
      new Promise((resolve) => worker.once('exit', resolve)),
      new Promise((resolve) => setTimeout(resolve, 500)),
    ])
    worker.terminate().catch(() => {})
    this.status = 'stopped'
    this.#rejectPending(new Error('插件已停止'))
    return { ok: true, status: this.status }
  }

  health() {
    return {
      ok: this.status === 'active',
      pluginId: this.manifest?.id || '',
      status: this.status,
      tools: this.tools.map((tool) => tool.id),
      lastError: this.lastError,
    }
  }

  #onMessage(message) {
    if (!message || typeof message !== 'object') return
    if (message.type === 'knowledge_search') {
      void this.#handleKnowledgeSearch(message)
      return
    }
    if (message.type === 'ready') {
      const ready = this.readyPromise
      this.readyPromise = null
      ready?.resolve({ ok: true, tools: Array.isArray(message.tools) ? message.tools : [] })
      return
    }
    if (message.type === 'startup_error') {
      const ready = this.readyPromise
      this.readyPromise = null
      ready?.reject(new Error(message.error || '插件启动失败'))
      return
    }
    if (message.type === 'result') {
      const item = this.pending.get(message.requestId)
      item?.resolve(message)
      return
    }
    if (message.type === 'log') {
      const level = ['info', 'warn', 'error'].includes(message.level) ? message.level : 'info'
      this.log(level, String(message.message || ''), { pluginId: this.manifest?.id || '' })
    }
  }

  async #handleKnowledgeSearch(message) {
    const requestId = String(message.requestId || '')
    let result
    try {
      const permissions = new Set(Array.isArray(this.manifest?.permissions) ? this.manifest.permissions : [])
      if (!permissions.has('knowledge:search')) {
        result = { ok: false, code: 'permission_denied', error: '插件缺少 knowledge:search 权限' }
      } else if (!this.knowledgeSearch) {
        result = { ok: false, code: 'not_configured', error: '当前运行时没有配置知识检索服务' }
      } else {
        const query = String(message.query || '').trim().slice(0, 300)
        if (!query) {
          result = { ok: false, code: 'invalid_query', error: '查询问题不能为空' }
        } else {
          const options = message.options && typeof message.options === 'object' && !Array.isArray(message.options) ? message.options : {}
          result = await this.knowledgeSearch(query, options)
          if (!result || typeof result !== 'object') {
            result = { ok: false, code: 'invalid_response', error: '知识检索服务没有返回有效结果' }
          }
        }
      }
    } catch (err) {
      result = { ok: false, code: 'knowledge_search_failed', error: err instanceof Error ? err.message : String(err) }
    }
    this.worker?.postMessage({ type: 'knowledge_result', requestId, result })
  }

  #waitReady(timeoutMs = this.timeoutMs) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.readyPromise = null
        reject(new Error(`插件启动超时（${this.timeoutMs}ms）`))
      }, timeoutMs)
      this.readyPromise = {
        resolve: (value) => {
          clearTimeout(timer)
          resolve(value)
        },
        reject: (err) => {
          clearTimeout(timer)
          reject(err)
        },
      }
    })
  }

  #fail(err) {
    const message = err instanceof Error ? err.message : String(err)
    this.status = 'error'
    this.lastError = message
    this.log('error', `插件运行异常 · ${message}`, { pluginId: this.manifest?.id || '' })
    const ready = this.readyPromise
    this.readyPromise = null
    ready?.reject(new Error(message))
    this.#rejectPending(new Error(message))
  }

  #rejectPending(err) {
    for (const [id, item] of this.pending) {
      item.resolve({ ok: false, status: 'error', error: err.message, requestId: id })
    }
    this.pending.clear()
  }
}
