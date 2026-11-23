/**
 * 通用 Bot worker HTTP 外壳。
 *
 * 进程管理仍由 supervisor 负责；这里只把 /health、/profile、/message 与
 * 优雅关闭收敛到公开运行时。具体 Bot 行为由调用方传入 handler。
 */
import { createServer } from 'node:http'
import { invokeHandler } from './index.mjs'

const MAX_EVENT_BYTES = 1_000_000

const json = (res, code, body) => {
  res.writeHead(code, { 'content-type': 'application/json; charset=utf-8' })
  res.end(JSON.stringify(body))
}

const readJson = (req) =>
  new Promise((resolve, reject) => {
    let raw = ''
    req.on('data', (chunk) => {
      raw += chunk
      if (raw.length > MAX_EVENT_BYTES) {
        reject(new Error('payload too large'))
        req.destroy()
      }
    })
    req.on('end', () => {
      if (!raw) return resolve({})
      try {
        resolve(JSON.parse(raw))
      } catch (err) {
        reject(err)
      }
    })
    req.on('error', reject)
  })

export async function startWorkerServer({
  id,
  port,
  platform = 'qq',
  groups = 0,
  startedAt = Date.now(),
  handler,
  health,
  profile,
  log = () => {},
  host = '127.0.0.1',
} = {}) {
  if (typeof handler !== 'function') throw new Error('handler 必须是函数')
  const snapshot = () => (typeof health === 'function' ? health() : {})
  const fullProfile = () => (typeof profile === 'function' ? profile() : profile)

  const server = createServer(async (req, res) => {
    const path = (req.url || '/').split('?')[0]

    if (path === '/health') {
      return json(res, 200, {
        ok: true,
        id,
        pid: process.pid,
        port,
        platform,
        groups,
        startedAt,
        ...snapshot(),
      })
    }

    if (path === '/profile') {
      return json(res, 200, { ok: true, id, profile: fullProfile() })
    }

    if ((path === '/message' || path === '/event') && req.method === 'POST') {
      try {
        const body = await readJson(req)
        const event = { ...body, event_id: body.event_id || body.trace_id || `worker-${Date.now()}-${Math.random().toString(36).slice(2, 8)}` }
        const result = await invokeHandler(handler, event)
        return json(res, result.ok === false ? result.code || 400 : 200, result)
      } catch (err) {
        return json(res, 400, { ok: false, error: err.message })
      }
    }

    if (path === '/sink') {
      return json(res, 200, { ok: true, id, memory: 'busy loop for demo cpu' })
    }

    json(res, 404, { ok: false, error: 'not found' })
  })

  server.on('error', (err) => {
    log('error', `bind failed on ${port}: ${err.code || err.message}`)
    process.exit(1)
  })

  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, host, () => resolve())
  })
  const address = server.address()
  const actualPort = typeof address === 'object' && address ? address.port : port
  log('info', `runtime ready · ${platform} adapter bind ${host}:${actualPort} · pid ${process.pid}`)

  return {
    server,
    port: actualPort,
    url: `http://${host}:${actualPort}`,
    close: () => new Promise((resolve, reject) => server.close((err) => (err ? reject(err) : resolve()))),
  }
}
