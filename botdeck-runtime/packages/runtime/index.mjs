/**
 * BotDeck 开源运行时。
 *
 * 只依赖 @botdeck/spec 与 Node 内置模块；不读取 src/、server/ 或闭源工坊数据。
 * 支持 Node / Python 两种入口，并把一次调用的结果收敛为契约 v1。
 */
import { createServer } from 'node:http'
import { existsSync, readFileSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { validateProjectManifest } from '../spec/index.mjs'

const HERE = dirname(fileURLToPath(import.meta.url))
const PYTHON_HARNESS = join(HERE, 'python_runner.py')
const MAX_EVENT_BYTES = 1_000_000

const isObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value)
const clone = (value) => JSON.parse(JSON.stringify(value))

function normalizeResult(result, event) {
  if (!isObject(result)) throw new Error('入口必须返回对象')
  return {
    ...result,
    type: result.type || 'message',
    done: result.done !== false,
    trace_id: String(result.trace_id || event?.event_id || event?.trace_id || `trace-${randomUUID()}`),
    usage: result.usage || { steps: 0, cost_usd: 0 },
  }
}

export function inspectProject(dir) {
  const projectDir = String(dir || '').trim()
  if (!projectDir) return { ok: false, errors: ['项目目录不能为空'], manifest: null, cases: [] }
  const manifestPath = join(projectDir, 'manifest.json')
  if (!existsSync(manifestPath)) {
    return { ok: false, errors: ['缺少 manifest.json'], manifest: null, cases: [], dir: projectDir }
  }
  let raw
  try {
    raw = JSON.parse(readFileSync(manifestPath, 'utf8'))
  } catch (err) {
    return { ok: false, errors: [`manifest.json 解析失败：${err.message}`], manifest: null, cases: [], dir: projectDir }
  }
  const validation = validateProjectManifest(raw)
  const errors = [...validation.errors]
  let entry = ''
  if (validation.manifest?.runtime?.entry) {
    entry = join(projectDir, validation.manifest.runtime.entry)
    if (!existsSync(entry) || !statSync(entry).isFile()) errors.push(`入口不存在：${validation.manifest.runtime.entry}`)
  }

  let cases = []
  const casesPath = join(projectDir, 'tests', 'cases.json')
  if (existsSync(casesPath)) {
    try {
      const parsed = JSON.parse(readFileSync(casesPath, 'utf8'))
      if (Array.isArray(parsed)) cases = parsed
      else errors.push('tests/cases.json 必须是数组')
    } catch (err) {
      errors.push(`tests/cases.json 解析失败：${err.message}`)
    }
  }

  return {
    ok: errors.length === 0,
    errors,
    manifest: validation.manifest,
    dir: projectDir,
    entry,
    cases,
  }
}

export function loadProject(dir) {
  const project = inspectProject(dir)
  if (!project.ok) throw new Error(project.errors.join('；'))
  return { ...project, cacheKey: 0 }
}

export async function invokeHandler(handler, event = {}, context = {}) {
  if (typeof handler !== 'function') throw new Error('入口必须是函数')
  if (!isObject(event)) throw new Error('事件必须是对象')
  const ctx = isObject(context) ? context : {}
  return normalizeResult(await handler(event, ctx), event)
}

async function invokeNode(project, event) {
  project.cacheKey = (project.cacheKey || 0) + 1
  const url = `${pathToFileURL(project.entry).href}?v=${project.cacheKey}-${Date.now()}`
  const mod = await import(url)
  const handler = mod.handle || mod.run || mod.default?.handle || mod.default?.run
  if (typeof handler !== 'function') throw new Error('Node 入口必须导出 handle(event, ctx) 或 run(event, ctx)')
  return invokeHandler(handler, event, createContext(project, event))
}

function invokePython(project, event) {
  const result = spawnSync('python3', [PYTHON_HARNESS, project.dir, project.manifest.runtime.entry], {
    input: JSON.stringify(event),
    encoding: 'utf8',
    timeout: Number(process.env.BOTDECK_INVOKE_TIMEOUT_MS || 30_000),
  })
  if (result.error) throw result.error
  const line = String(result.stdout || '').trim().split('\n').filter(Boolean).at(-1) || ''
  let payload
  try {
    payload = JSON.parse(line)
  } catch {
    throw new Error(`Python 入口没有返回 JSON：${line || result.stderr || 'empty output'}`)
  }
  if (!payload.ok) throw new Error(payload.error || 'Python 入口执行失败')
  return normalizeResult(payload.result, event)
}

export function createContext(project, event) {
  const knowledge = []
  const knowledgePath = join(project.dir, 'knowledge.json')
  if (existsSync(knowledgePath)) {
    try {
      const parsed = JSON.parse(readFileSync(knowledgePath, 'utf8'))
      if (Array.isArray(parsed)) knowledge.push(...parsed)
      else if (Array.isArray(parsed.items)) knowledge.push(...parsed.items)
    } catch {
      // 知识文件损坏不阻断入口；检查阶段会把它作为项目证据。
    }
  }
  return {
    traceId: String(event?.event_id || event?.trace_id || ''),
    trace_id: String(event?.event_id || event?.trace_id || ''),
    knowledge: {
      search: (text) => knowledge.filter((item) => String(text || '').split(/\s+/).some((part) => part && `${item.chunk || ''}${item.text || ''}`.includes(part))).slice(0, 3),
    },
  }
}

export async function invokeProject(projectOrDir, event = {}) {
  const project = typeof projectOrDir === 'string' ? loadProject(projectOrDir) : projectOrDir
  if (!isObject(event)) throw new Error('事件必须是对象')
  if (project.manifest.runtime.lang === 'node') return invokeNode(project, event)
  if (project.manifest.runtime.lang === 'python') return invokePython(project, event)
  throw new Error(`不支持的运行时：${project.manifest.runtime.lang}`)
}

function expectedMatches(result, expected) {
  if (!isObject(expected)) return true
  for (const [key, value] of Object.entries(expected)) {
    if (key === 'idempotent') continue
    if (result?.[key] !== value) return false
  }
  return true
}

export async function checkProject(dir) {
  const checks = [
    { key: 'manifest', label: '清单结构', state: 'wait', detail: '' },
    { key: 'health', label: '入口健康', state: 'wait', detail: '' },
    { key: 'invoke', label: '契约调用', state: 'wait', detail: '' },
    { key: 'replay', label: '幂等重放', state: 'wait', detail: '' },
  ]
  const set = (key, state, detail) => {
    const item = checks.find((entry) => entry.key === key)
    if (item) {
      item.state = state
      item.detail = detail
    }
  }

  const project = inspectProject(dir)
  if (!project.ok) {
    set('manifest', 'fail', project.errors.join('；'))
    for (const key of ['health', 'invoke', 'replay']) set(key, 'fail', '清单未通过，跳过')
    return { ok: false, project, checks }
  }

  const manifest = project.manifest
  set('manifest', 'pass', `协议 ${manifest.runtime.protocol} · 入口 ${manifest.runtime.entry} · ${project.cases.length} 条用例`)

  try {
    const health = await invokeProject(project, { event_id: `health-${Date.now()}`, text: '你好，介绍一下你能做什么' })
    if (health?.type && health?.done !== false) {
      set('health', 'pass', `${health.type} · done=${health.done}`)
    } else {
      set('health', 'fail', '入口返回结构缺少 type / done')
    }
  } catch (err) {
    set('health', 'fail', err.message)
  }

  const firstCase = project.cases[0]
  if (!firstCase) {
    set('invoke', 'fail', 'tests/cases.json 没有用例')
    set('replay', 'fail', 'tests/cases.json 没有用例')
  } else {
    try {
      const result = await invokeProject(project, {
        event_id: firstCase.event_id || `case-${Date.now()}`,
        text: firstCase.input || firstCase.text || '',
        channel: firstCase.channel || '',
      })
      const ok = expectedMatches(result, firstCase.expect)
      set('invoke', ok ? 'pass' : 'fail', ok ? `${result.type} · done=${result.done} · handoff=${result.handoff === true}` : '返回结果与 expect 不一致')
    } catch (err) {
      set('invoke', 'fail', err.message)
    }

    try {
      const event = {
        event_id: firstCase.event_id || `replay-${Date.now()}`,
        text: firstCase.input || firstCase.text || '',
        channel: firstCase.channel || '',
      }
      const first = await invokeProject(project, event)
      const second = await invokeProject(project, event)
      const same = JSON.stringify(first) === JSON.stringify(second)
      set('replay', same ? 'pass' : 'fail', same ? '同一 event_id 两次结果一致' : '两次结果不一致')
    } catch (err) {
      set('replay', 'fail', err.message)
    }
  }

  return { ok: checks.every((check) => check.state === 'pass'), project, checks }
}

export async function createRuntimeServer({ projectDir, port = 8789, host = '127.0.0.1', log = () => {} } = {}) {
  const project = loadProject(projectDir)
  let handled = 0
  const server = createServer(async (req, res) => {
    const url = new URL(req.url || '/', `http://${req.headers.host || '127.0.0.1'}`)
    const send = (code, body) => {
      res.writeHead(code, { 'content-type': 'application/json; charset=utf-8' })
      res.end(JSON.stringify(body))
    }
    if (url.pathname === '/health') {
      return send(200, { ok: true, bot: { id: project.manifest.id, name: project.manifest.name, version: project.manifest.version }, handled })
    }
    if (url.pathname === '/manifest') {
      return send(200, { ok: true, manifest: project.manifest })
    }
    if (url.pathname === '/message' && req.method === 'POST') {
      let raw = ''
      for await (const chunk of req) {
        raw += chunk
        if (raw.length > MAX_EVENT_BYTES) {
          req.destroy()
          return send(413, { ok: false, error: 'payload too large' })
        }
      }
      try {
        const event = raw ? JSON.parse(raw) : {}
        const result = await invokeProject(project, event)
        handled += 1
        return send(200, { ok: true, result })
      } catch (err) {
        return send(400, { ok: false, error: err.message })
      }
    }
    send(404, { ok: false, error: 'not found' })
  })

  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, host, () => resolve())
  })
  const address = server.address()
  const actualPort = typeof address === 'object' && address ? address.port : port
  log(`Bot 运行时已启动 · ${project.manifest.id} · http://${host}:${actualPort}`)
  return {
    server,
    project,
    port: actualPort,
    url: `http://${host}:${actualPort}`,
    close: () => new Promise((resolve, reject) => server.close((err) => err ? reject(err) : resolve())),
  }
}
