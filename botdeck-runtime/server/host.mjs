import { spawn } from 'node:child_process'
import { createReadStream, existsSync, readFileSync, statSync } from 'node:fs'
import { createServer, request as httpRequest } from 'node:http'
import { connect } from 'node:net'
import { dirname, extname, join, normalize, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { timingSafeEqual } from 'node:crypto'

const HERE = dirname(fileURLToPath(import.meta.url))
const ROOT = resolve(HERE, '..')
const DIST = join(ROOT, 'dist')

function loadEnvFile() {
  const file = join(ROOT, '.env')
  if (!existsSync(file)) return
  for (const raw of readFileSync(file, 'utf8').split(/\r?\n/)) {
    const line = raw.trim()
    if (!line || line.startsWith('#')) continue
    const index = line.indexOf('=')
    if (index < 1) continue
    const key = line.slice(0, index).trim()
    const value = line.slice(index + 1).trim().replace(/^["']|["']$/g, '')
    if (process.env[key] === undefined) process.env[key] = value
  }
}
loadEnvFile()

const HOST = process.env.BOTDECK_HOST || '0.0.0.0'
const PORT = Number(process.env.BOTDECK_PORT || process.env.PORT || 8090)
const STUDIO_PORT = Number(process.env.STUDIO_API_PORT || 8788)
const RUNTIME_PORT = Number(process.env.RUNTIME_PORT || 8787)
const EXTERNAL = process.env.BOTDECK_EXTERNAL_SERVICES === '1'
const BASIC_USER = process.env.BOTDECK_BASIC_USER || ''
const BASIC_PASS = process.env.BOTDECK_BASIC_PASS || ''
const STARTED = Date.now()

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.map': 'application/json; charset=utf-8',
}

const services = []

function log(text) {
  console.log(`[host] ${new Date().toLocaleTimeString('zh-CN', { hour12: false })} ${text}`)
}

function isOpen(port) {
  return new Promise((done) => {
    const socket = connect({ host: '127.0.0.1', port })
    const finish = (value) => {
      socket.destroy()
      done(value)
    }
    socket.setTimeout(600, () => finish(false))
    socket.once('connect', () => finish(true))
    socket.once('error', () => finish(false))
  })
}

async function waitHttp(url, timeoutMs = 8000) {
  const until = Date.now() + timeoutMs
  while (Date.now() < until) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(1200) })
      if (res.ok) return true
    } catch {
      // 等内部服务起来
    }
    await new Promise((done) => setTimeout(done, 250))
  }
  return false
}

function launch(name, script, port, env, healthPath) {
  if (EXTERNAL) {
    log(`${name}: 外部服务模式，跳过启动`)
    return Promise.resolve(null)
  }
  if (existsSync(script) === false) {
    log(`${name}: 缺少 ${script}`)
    return Promise.resolve(null)
  }
  const child = spawn(process.execPath, [script], {
    cwd: ROOT,
    env: { ...process.env, ...env },
    stdio: ['ignore', 'inherit', 'inherit'],
  })
  services.push({ name, child })
  child.on('exit', (code, signal) => {
    log(`${name}: 退出 code=${code ?? '—'} signal=${signal ?? '—'}`)
  })
  return waitHttp(`http://127.0.0.1:${port}${healthPath}`, 9000).then((ok) => {
    log(`${name}: ${ok ? '已就绪' : '启动超时'}`)
    return child
  })
}

async function ensureServices() {
  const studioOpen = await isOpen(STUDIO_PORT)
  const runtimeOpen = await isOpen(RUNTIME_PORT)
  const tasks = []
  if (!studioOpen) {
    tasks.push(
      launch('studio-api', join(ROOT, 'server/studio-api.mjs'), STUDIO_PORT, { STUDIO_API_PORT: String(STUDIO_PORT) }, '/studio-api/health'),
    )
  } else {
    log(`studio-api: 复用 127.0.0.1:${STUDIO_PORT} 上已运行的服务`)
  }
  if (!runtimeOpen) {
    tasks.push(
      launch('runtime', join(ROOT, 'runtime/supervisor.mjs'), RUNTIME_PORT, { PORT: String(RUNTIME_PORT) }, '/api/health'),
    )
  } else {
    log(`runtime: 复用 127.0.0.1:${RUNTIME_PORT} 上已运行的服务`)
  }
  await Promise.all(tasks)
}

function authorized(req) {
  if (!BASIC_USER && !BASIC_PASS) return true
  const header = req.headers.authorization || ''
  if (!header.startsWith('Basic ')) return false
  try {
    const decoded = Buffer.from(header.slice(6), 'base64').toString('utf8')
    const actual = Buffer.from(decoded)
    const expected = Buffer.from(`${BASIC_USER}:${BASIC_PASS}`)
    return actual.length === expected.length && timingSafeEqual(actual, expected)
  } catch {
    return false
  }
}

function proxy(req, res, port, label) {
  const upstream = httpRequest(
    {
      host: '127.0.0.1',
      port,
      path: req.url,
      method: req.method,
      headers: { ...req.headers, host: `127.0.0.1:${port}` },
    },
    (up) => {
      res.writeHead(up.statusCode || 502, up.headers)
      up.pipe(res)
    },
  )
  upstream.setTimeout(15000, () => {
    upstream.destroy(new Error('upstream timeout'))
  })
  upstream.on('error', (err) => {
    if (res.headersSent) return res.end()
    res.writeHead(502, { 'content-type': 'application/json; charset=utf-8' })
    res.end(JSON.stringify({ ok: false, error: `${label} 不可达：${err.message}` }))
  })
  req.pipe(upstream)
}

function sendJson(res, code, body) {
  res.writeHead(code, { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store' })
  res.end(JSON.stringify(body))
}

function serveStatic(req, res, pathname) {
  const clean = decodeURIComponent(pathname)
  const target = normalize(join(DIST, clean))
  if (!target.startsWith(DIST + sep) && target !== DIST) return sendJson(res, 403, { ok: false, error: 'forbidden' })
  let file = target
  try {
    const stat = statSync(file)
    if (stat.isDirectory()) file = join(file, 'index.html')
  } catch {
    if (extname(clean)) return sendJson(res, 404, { ok: false, error: 'not found' })
    file = join(DIST, 'index.html')
  }
  if (!existsSync(file)) {
    return sendJson(res, 404, { ok: false, error: 'dist 未构建，先运行 npm run build' })
  }
  const ext = extname(file)
  const cache = clean.startsWith('/assets/') ? 'public, max-age=31536000, immutable' : 'no-cache'
  res.writeHead(200, {
    'content-type': MIME[ext] || 'application/octet-stream',
    'cache-control': cache,
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'strict-origin-when-cross-origin',
  })
  if (req.method === 'HEAD') return res.end()
  createReadStream(file).pipe(res)
}

const server = createServer((req, res) => {
  const url = new URL(req.url || '/', `http://${req.headers.host || 'localhost'}`)
  const path = url.pathname

  if (path === '/healthz') {
    return Promise.all([isOpen(STUDIO_PORT), isOpen(RUNTIME_PORT)]).then(([studio, runtime]) =>
      sendJson(res, studio && runtime ? 200 : 503, {
        ok: studio && runtime,
        service: 'botdeck-host',
        uptime: Math.round((Date.now() - STARTED) / 1000),
        dist: existsSync(join(DIST, 'index.html')),
        upstream: { studio, runtime },
        auth: !!(BASIC_USER || BASIC_PASS),
      }),
    )
  }

  if (!authorized(req)) {
    res.writeHead(401, {
      'www-authenticate': 'Basic realm="BotDeck", charset="UTF-8"',
      'content-type': 'text/plain; charset=utf-8',
    })
    return res.end('BotDeck: authentication required')
  }

  if (path.startsWith('/studio-api')) return proxy(req, res, STUDIO_PORT, 'studio-api')
  if (path.startsWith('/api')) return proxy(req, res, RUNTIME_PORT, 'runtime')
  if (req.method !== 'GET' && req.method !== 'HEAD') return sendJson(res, 405, { ok: false, error: 'method not allowed' })
  return serveStatic(req, res, path)
})

async function shutdown(signal) {
  log(`${signal} · 关闭网关与内部服务`)
  server.close()
  for (const { name, child } of services) {
    if (!child || child.exitCode !== null) continue
    log(`停止 ${name}`)
    child.kill('SIGTERM')
    setTimeout(() => {
      if (child.exitCode === null) child.kill('SIGKILL')
    }, 2500).unref()
  }
  setTimeout(() => process.exit(0), 3000).unref()
}

process.on('SIGTERM', () => shutdown('SIGTERM'))
process.on('SIGINT', () => shutdown('SIGINT'))

await ensureServices()

server.listen(PORT, HOST, () => {
  log(`BotDeck 统一入口 http://${HOST}:${PORT}`)
  log(`静态目录 ${DIST}`)
  log(`代理 /studio-api -> 127.0.0.1:${STUDIO_PORT} · /api -> 127.0.0.1:${RUNTIME_PORT}`)
  if (BASIC_USER || BASIC_PASS) log('Basic Auth 已开启')
})
