/**
 * 适配器宿主（adapter host）：把注册表生命周期、事件投递与 HTTP 路由从
 * supervisor 里拆出来，做成可单测模块。
 *
 * 契约：runtime/adapters/CONTRACT.md 第 6 节（注册表 API）与第 7 节（HTTP 契约）。
 *
 * 可注入项：
 * - registry    适配器注册表（createRegistry 产物；测试可用假对象）
 * - resolveBot  (botId) => { port, child, status } | null，用来找 worker 端口
 * - fetchImpl   可注入 fetch（测试用本地假服务），默认全局 fetch
 * - log         (level, botId, text, meta?) => void，进入 supervisor 日志
 *
 * 诚实性约束：
 * - 不伪造连接状态；状态一律来自 registry / 适配器实例自身。
 * - 响应里的 endpoint / reason / lastError 必须脱敏；不返回任何 env 值。
 * - 投递失败只抛错交给 BaseAdapter 计数，宿主自身不重试，避免重试风暴。
 */

const DELIVERY_TIMEOUT_MS = 2000
const CONTROL_ACTIONS = new Set(['start', 'stop', 'restart'])

const SECRET_PATTERNS = [
  /secret:\/\/[^\s"']+/g,
  /Bearer\s+[A-Za-z0-9._-]{6,}/g,
  /QQBot\s+[A-Za-z0-9._-]{6,}/g,
  /(?:access_token|bot_token|client_secret|app_secret|app_id|token)=[^&\s]+/gi,
  /\/\/[^/\s:@]+:[^/\s@]+@/g, // user:pass@host
]

function redact(value) {
  let out = String(value ?? '')
  for (const re of SECRET_PATTERNS) {
    out = out.replace(re, (match) => (match.startsWith('secret://') ? 'secret://••••' : '••••'))
  }
  return out.slice(0, 4000)
}

/** 清洗状态快照：脱敏 endpoint / reason / lastError，并剥掉 env、profile 等内部字段。 */
function sanitizeStatus(status) {
  if (!status || typeof status !== 'object') return status
  const copy = { ...status }
  if (copy.endpoint !== undefined) copy.endpoint = redact(copy.endpoint)
  if (copy.reason !== undefined) copy.reason = redact(copy.reason)
  if (copy.lastError && typeof copy.lastError === 'object') {
    copy.lastError = { ...copy.lastError, message: redact(copy.lastError.message) }
  }
  delete copy.env
  delete copy.profile
  return copy
}

export function createAdapterHost({ registry, resolveBot, fetchImpl, log } = {}) {
  const logFn = typeof log === 'function' ? log : () => {}
  const fetchFn = typeof fetchImpl === 'function' ? fetchImpl : globalThis.fetch

  /** 启动适配器；不抛异常，结果写日志。 */
  async function startFor(botId) {
    try {
      const result = await registry.start(botId)
      if (result?.ok) {
        logFn('info', botId, `适配器启动 · ${result.state || ''}`, { adapterId: result?.adapterId })
      } else {
        const level = result?.state === 'error' ? 'error' : 'warn'
        logFn(level, botId, `适配器未就绪 · ${result?.state || ''} · ${result?.reason || ''}`)
      }
      return result
    } catch (err) {
      logFn('error', botId, `适配器启动异常 · ${err.message}`)
      return { ok: false, state: 'error', reason: err.message, implemented: true }
    }
  }

  /** 停止适配器；幂等。 */
  async function stopFor(botId) {
    try {
      const result = await registry.stop(botId)
      logFn('info', botId, `适配器停止 · ${result?.state || 'stopped'}`)
      return result
    } catch (err) {
      logFn('error', botId, `适配器停止异常 · ${err.message}`)
      return { ok: false, state: 'error', reason: err.message }
    }
  }

  /**
   * 把归一化入站事件投递给对应 bot 的 worker：POST /event。
   * 超时 2s；失败抛错（由 BaseAdapter 计入 failed / delivery 错误），不重试。
   */
  async function deliver(event) {
    const botId = event?.botId
    if (!botId) throw new Error('deliver: 事件缺少 botId')
    const bot = typeof resolveBot === 'function' ? resolveBot(botId) : null
    const port = bot?.port
    if (!port) throw new Error(`实例 ${botId} 未运行，无法投递事件`)

    const body = {
      eventId: event.id || event.eventId || '',
      adapterId: event.adapterId || '',
      botId,
      platform: event.platform || '',
      mode: event.mode || '',
      kind: event.kind || 'unknown',
      type: event.type || '',
      text: event.text ?? '',
      userId: event.userId ?? '',
      userName: event.userName || '',
      groupId: event.groupId ?? '',
      chatId: event.chatId ?? '',
      messageId: event.messageId ?? '',
      at: event.at || new Date().toISOString(),
    }

    const res = await fetchFn(`http://127.0.0.1:${port}/event`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(DELIVERY_TIMEOUT_MS),
    })
    if (!res.ok) throw new Error(`worker /event 返回 HTTP ${res.status}`)
    return res.json().catch(() => ({ ok: true }))
  }

  /** 全量适配器状态（契约第 7 节 GET /api/adapters）。 */
  function list() {
    const items = typeof registry.list === 'function' ? registry.list() : []
    return items.map(sanitizeStatus)
  }

  /** 单 bot 详情 + 最近事件 / 错误；不存在返回 null。 */
  function detail(botId) {
    const d = typeof registry.detail === 'function' ? registry.detail(botId) : null
    if (!d) return null
    return {
      ...d,
      adapter: sanitizeStatus(d.adapter),
      recentEvents: d.recentEvents || [],
      recentErrors: d.recentErrors || [],
    }
  }

  function botExists(botId) {
    if (typeof registry.statusOf === 'function') return registry.statusOf(botId) !== null
    if (Array.isArray(registry.bots)) return registry.bots.some((b) => b.id === botId)
    return true
  }

  /**
   * 适配器出站动作（契约 12.2）：body { action, args }。
   * 注册表不支持 / 适配器未实现 → 501；动作失败 → 400；成功 → 200。
   */
  async function performAction(botId, action, args) {
    if (!botExists(botId)) return { code: 404, body: { ok: false, error: `没有实例 ${botId}` } }
    if (!action || typeof action !== 'string') {
      return { code: 400, body: { ok: false, error: '缺少 action' } }
    }
    let result
    try {
      result =
        typeof registry.performAction === 'function'
          ? await registry.performAction(botId, action, args)
          : { ok: false, status: 501, error: '注册表不支持动作调用' }
    } catch (err) {
      return { code: 400, body: { ok: false, action, error: err.message } }
    }
    const code = result.status === 501 ? 501 : result.status === 404 ? 404 : result.ok ? 200 : 400
    const body = result.ok
      ? { ok: true, action: result.action || action, result: result.result, latencyMs: result.latencyMs }
      : { ok: false, action: result.action || action, error: result.error || '动作执行失败' }
    return { code, body }
  }

  /**
   * 适配器控制：start / stop / restart。
   * 返回 { code, body }；未知 action 400，未实现 501，状态冲突 409。
   */
  async function control(botId, action) {
    if (!CONTROL_ACTIONS.has(action)) {
      return { code: 400, body: { ok: false, error: `未知动作 ${action}，仅支持 start/stop/restart` } }
    }
    if (!botExists(botId)) {
      return { code: 404, body: { ok: false, error: `没有实例 ${botId}` } }
    }

    let result
    if (action === 'start') result = await registry.start(botId)
    else if (action === 'stop') result = await registry.stop(botId)
    else result = await registry.restart(botId)

    const status = typeof registry.statusOf === 'function' ? registry.statusOf(botId) : null
    const notImplemented =
      result?.implemented === false || result?.state === 'not_implemented' || status?.implemented === false
    if (notImplemented) {
      return {
        code: 501,
        body: { ok: false, state: result?.state || 'not_implemented', reason: result?.reason || '适配器尚未实现' },
      }
    }

    // 状态冲突：worker 进程未运行时不允许单独拉起适配器。
    const bot = typeof resolveBot === 'function' ? resolveBot(botId) : null
    if (action === 'start' && bot && !bot.child) {
      return { code: 409, body: { ok: false, state: result?.state, reason: '实例进程未运行，先启动进程' } }
    }

    return { code: 200, body: { ok: result?.ok !== false, state: result?.state, reason: result?.reason || '' } }
  }

  /**
   * 适配器 HTTP 路由（契约第 7 节）。返回 boolean：是否已处理。
   * 路由必须放在 supervisor 通用 /api/bots 正则之前/之后均可，
   * 但路径前缀为 /api/adapters，不会被 /api/bots/:id 正则误吞。
   */
  async function handleApi({ url, req, res, send, readJson }) {
    const path = url.pathname

    if (path === '/api/adapters' && req.method === 'GET') {
      send(200, { ok: true, adapters: list() })
      return true
    }

    // 注意：coverage 必须先于 /api/adapters/:botId 匹配，否则会被当成 botId。
    if (path === '/api/adapters/coverage' && req.method === 'GET') {
      const coverage =
        typeof registry.coverage === 'function'
          ? await registry.coverage()
          : { total: 0, covered: 0, missing: [], perPlatform: {} }
      send(200, { ok: true, coverage })
      return true
    }

    const detailMatch = path.match(/^\/api\/adapters\/([^/]+)$/)
    if (detailMatch && req.method === 'GET') {
      const botId = decodeURIComponent(detailMatch[1])
      const d = detail(botId)
      if (!d) {
        send(404, { ok: false, error: `没有实例 ${botId}` })
        return true
      }
      send(200, { ok: true, ...d })
      return true
    }

    const eventsMatch = path.match(/^\/api\/adapters\/([^/]+)\/events$/)
    if (eventsMatch && req.method === 'GET') {
      const botId = decodeURIComponent(eventsMatch[1])
      const d = detail(botId)
      if (!d) {
        send(404, { ok: false, error: `没有实例 ${botId}` })
        return true
      }
      const limit = Math.min(Number(url.searchParams.get('limit') || 20) || 20, 100)
      send(200, { ok: true, botId, events: (d.recentEvents || []).slice(0, limit) })
      return true
    }

    const actionMatch = path.match(/^\/api\/adapters\/([^/]+)\/action$/)
    if (actionMatch && req.method === 'POST') {
      const botId = decodeURIComponent(actionMatch[1])
      const body = typeof readJson === 'function' ? await readJson(req) : {}
      const { code, body: resBody } = await performAction(botId, body?.action, body?.args)
      send(code, resBody)
      return true
    }

    const controlMatch = path.match(/^\/api\/adapters\/([^/]+)\/(start|stop|restart)$/)
    if (controlMatch && req.method === 'POST') {
      const botId = decodeURIComponent(controlMatch[1])
      const action = controlMatch[2]
      const { code, body } = await control(botId, action)
      send(code, body)
      return true
    }

    const anyMatch = path.match(/^\/api\/adapters\/([^/]+)\/([^/]+)$/)
    if (anyMatch) {
      send(400, { ok: false, error: `未知动作 ${anyMatch[2]}，仅支持 start/stop/restart` })
      return true
    }

    return false
  }

  return { startFor, stopFor, deliver, list, detail, control, performAction, handleApi }
}
