/**
 * 插件 worker：在独立线程里加载插件，向宿主暴露有限 API。
 *
 * 注意：worker 隔离用于崩溃/阻塞隔离，不是完整安全沙箱。
 * 插件代码仍然可以 import Node 内置模块；生产环境需要再加权限模型。
 */
import { parentPort, workerData } from 'node:worker_threads'
import { readFileSync, existsSync, mkdirSync, renameSync, writeFileSync } from 'node:fs'
import { dirname, isAbsolute, join, relative, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const tools = new Map()
const hooks = new Map()
const knowledgePending = new Map()
let knowledgeSeq = 0
const pluginDir = workerData.pluginDir
const manifest = workerData.manifest
const config = workerData.config && typeof workerData.config === 'object' ? workerData.config : {}
const permissions = new Set(manifest.permissions || [])

function post(message) {
  parentPort?.postMessage(message)
}

function log(level, message, meta = {}) {
  post({ type: 'log', level, message: String(message ?? ''), meta })
}

function getConfig() {
  return JSON.parse(JSON.stringify(config))
}

function readPluginFile(relativePath) {
  if (!permissions.has('plugin:file')) throw new Error('缺少 plugin:file 权限')
  const target = resolve(pluginDir, String(relativePath || ''))
  if (isAbsolute(String(relativePath || '')) || relative(pluginDir, target).startsWith('..')) {
    throw new Error('只能读取插件目录内的文件')
  }
  if (!existsSync(target)) throw new Error(`文件不存在：${relativePath}`)
  return readFileSync(target, 'utf8').slice(0, 64 * 1024)
}

function writePluginFile(relativePath, content) {
  if (!permissions.has('plugin:file')) throw new Error('缺少 plugin:file 权限')
  const rel = String(relativePath || '').trim()
  if (!rel) throw new Error('写入路径不能为空')
  if (isAbsolute(rel) || relative(pluginDir, resolve(pluginDir, rel)).startsWith('..')) {
    throw new Error('只能写入插件目录内的文件')
  }
  const target = resolve(pluginDir, rel)
  const body = String(content ?? '')
  if (Buffer.byteLength(body, 'utf8') > 256 * 1024) throw new Error('插件文件写入超过 256KB 限制')
  mkdirSync(dirname(target), { recursive: true })
  const tmp = `${target}.tmp-${process.pid}-${Date.now()}`
  writeFileSync(tmp, body, 'utf8')
  renameSync(tmp, target)
  return { ok: true, path: rel, bytes: Buffer.byteLength(body, 'utf8') }
}

function knowledgeSearch(query, options = {}) {
  if (!permissions.has('knowledge:search')) {
    return Promise.resolve({ ok: false, code: 'permission_denied', error: '插件缺少 knowledge:search 权限' })
  }
  const requestId = `k${++knowledgeSeq}`
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      knowledgePending.delete(requestId)
      resolve({ ok: false, code: 'knowledge_timeout', error: '知识检索超时' })
    }, 5000)
    knowledgePending.set(requestId, {
      resolve: (result) => {
        clearTimeout(timer)
        knowledgePending.delete(requestId)
        resolve(result)
      },
    })
    post({
      type: 'knowledge_search',
      requestId,
      query: String(query || ''),
      options: options && typeof options === 'object' && !Array.isArray(options) ? options : {},
    })
  })
}

function registerTool(def, handler) {
  if (!def || typeof def !== 'object') throw new Error('registerTool 需要定义对象')
  const id = String(def.id || '').trim()
  if (!/^[a-z][a-z0-9._-]{0,79}$/.test(id)) throw new Error(`工具 id 不合法：${id}`)
  if (tools.has(id)) throw new Error(`工具重复注册：${id}`)
  if (typeof handler !== 'function') throw new Error(`工具 ${id} 缺少 handler`)
  tools.set(id, {
    id,
    label: String(def.label || id).slice(0, 60),
    description: String(def.description || '').slice(0, 200),
    risk: ['read', 'write', 'high'].includes(def.risk) ? def.risk : 'read',
    schema: def.schema && typeof def.schema === 'object' ? def.schema : { type: 'object', properties: {} },
    handler,
  })
}

function onMessage(stage, handler) {
  if (!['beforeReply', 'afterReply', 'onEvent'].includes(stage)) throw new Error(`不支持的钩子阶段：${stage}`)
  if (typeof handler !== 'function') throw new Error(`钩子 ${stage} 缺少 handler`)
  const list = hooks.get(stage) || []
  list.push(handler)
  hooks.set(stage, list)
}

const ctx = {
  getConfig,
  registerTool,
  onMessage,
  log,
  readPluginFile,
  writePluginFile,
  knowledgeSearch: permissions.has('knowledge:search') ? knowledgeSearch : undefined,
  fetch: permissions.has('network:outbound') ? globalThis.fetch : undefined,
}

async function activatePlugin() {
  const pluginPath = join(pluginDir, manifest.entry)
  const mod = await import(pathToFileURL(pluginPath).href)
  const activate = mod.activate || mod.default
  if (typeof activate !== 'function') throw new Error('插件必须导出 activate(ctx)')
  await activate(ctx)
  post({
    type: 'ready',
    tools: [...tools.values()].map(({ handler, ...def }) => def),
  })
}

async function invokeTool(requestId, toolId, args) {
  const started = Date.now()
  const tool = tools.get(toolId)
  if (!tool) {
    post({ type: 'result', requestId, ok: false, status: 'not_found', error: `工具不存在：${toolId}` })
    return
  }
  try {
    const result = await tool.handler(args && typeof args === 'object' ? args : {}, { config: getConfig(), log })
    let serializable = result
    try {
      JSON.stringify(serializable)
    } catch {
      serializable = String(result)
    }
    post({ type: 'result', requestId, ok: true, status: 'ok', result: serializable, durationMs: Date.now() - started })
  } catch (err) {
    post({ type: 'result', requestId, ok: false, status: 'error', error: err.message, durationMs: Date.now() - started })
  }
}

async function runHook(requestId, stage, rawEvent) {
  const event = rawEvent && typeof rawEvent === 'object' ? { ...rawEvent } : {}
  const handlers = hooks.get(stage) || []
  if (!handlers.length) {
    post({ type: 'result', requestId, ok: true, status: 'ok', result: { blocked: false, event } })
    return
  }
  try {
    for (const handler of handlers) {
      await handler(event, { config: getConfig(), log })
    }
    post({ type: 'result', requestId, ok: true, status: 'ok', result: { blocked: Boolean(event.blocked), reason: event.blockReason || '', event } })
  } catch (err) {
    post({ type: 'result', requestId, ok: false, status: 'error', error: err.message })
  }
}

parentPort?.on('message', async (message) => {
  if (!message || typeof message !== 'object') return
  if (message.type === 'knowledge_result') {
    const item = knowledgePending.get(String(message.requestId || ''))
    item?.resolve(message.result || { ok: false, code: 'invalid_response', error: '知识检索返回为空' })
    return
  }
  if (message.type === 'invoke') {
    await invokeTool(message.requestId, String(message.toolId || ''), message.args)
    return
  }
  if (message.type === 'hook') {
    await runHook(message.requestId, String(message.stage || ''), message.event)
    return
  }
  if (message.type === 'shutdown') {
    parentPort?.close()
    process.exit(0)
  }
})

activatePlugin().catch((err) => {
  post({ type: 'startup_error', error: err instanceof Error ? err.message : String(err) })
})
