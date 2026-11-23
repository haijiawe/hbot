/**
 * NapCat（OneBot 11）适配器（mode: napcat-ws）。
 *
 * 支持两种连接方向：
 *   - 正向 WS：适配器主动连 profile.connection.endpoint（默认 ws://127.0.0.1:3001/onebot/v11/ws），
 *     鉴权走 `Authorization: Bearer <token>` 头，同时附带 `?access_token=` 查询参数兜底。
 *   - 反向 WS：配置 connection.reversePort 或环境变量 NAPCAT_REVERSE_PORT 后，
 *     用 ws-server.mjs 在本机监听 /onebot/v11/ws，NapCat/OneBot 客户端主动连上来；
 *     连接时校验 access_token（header 或 query），校验失败返回 401 并断开。
 *
 * 入站：OneBot 11 post_type 事件归一化。
 * 出站：通过当前 WS 发送 OneBot 11 action，按 echo 匹配响应（超时 / failed / retcode 均显式报错）。
 *
 * 不伪造连接：NapCat 未启动时正向 WS 握手失败，基座按网络错误退避重连，达到上限进入 error；
 * 不会标记 connected。
 */
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'
import { createWsServer } from './ws-server.mjs'

const DEFAULT_ENDPOINT = 'ws://127.0.0.1:3001/onebot/v11/ws'
const WS_PATH = '/onebot/v11/ws'
const DEFAULT_ACTION_TIMEOUT_MS = 10_000

export const ACTIONS = [
  { id: 'send_group_msg', label: '发送群消息', risk: 'write', argsHint: 'group_id, message', fields: [
    { key: 'group_id', label: '群号', type: 'text', required: true, placeholder: '例如 123456789' },
    { key: 'message', label: '消息内容', type: 'textarea', required: true, placeholder: '要发送到群里的文本' },
  ] },
  { id: 'send_private_msg', label: '发送私聊消息', risk: 'write', argsHint: 'user_id, message', fields: [
    { key: 'user_id', label: 'QQ 号', type: 'text', required: true, placeholder: '例如 10001' },
    { key: 'message', label: '消息内容', type: 'textarea', required: true, placeholder: '要发送给该用户的文本' },
  ] },
  { id: 'get_group_list', label: '获取群列表', risk: 'read', argsHint: '', fields: [] },
  { id: 'get_group_member_list', label: '获取群成员', risk: 'read', argsHint: 'group_id', fields: [
    { key: 'group_id', label: '群号', type: 'text', required: true, placeholder: '例如 123456789' },
  ] },
  { id: 'set_group_ban', label: '群禁言', risk: 'write', argsHint: 'group_id, user_id, duration', fields: [
    { key: 'group_id', label: '群号', type: 'text', required: true, placeholder: '例如 123456789' },
    { key: 'user_id', label: 'QQ 号', type: 'text', required: true, placeholder: '例如 10001' },
    { key: 'duration', label: '时长（秒，0 解除）', type: 'number', required: true, placeholder: '例如 600' },
  ] },
  { id: 'get_login_info', label: '获取登录账号', risk: 'read', argsHint: '', fields: [] },
]

// 正向 WS 被对端以鉴权类关闭码断开时，按 auth 错误处理（不可无限重连）。
const AUTH_CLOSE_CODES = new Set([4001, 4003, 4401, 4403])

export const ADAPTER_META = {
  id: 'napcat',
  platform: 'qq',
  modes: ['napcat-ws'],
  implementedModes: ['napcat-ws'],
  label: 'NapCat OneBot 11',
  requiredEnv: [['NAPCAT_TOKEN', 'QQ_TOKEN']],
  eventMap: {
    // OneBot 事件映射到平台目录里语义对应的 qq 事件能力（订阅展示用）。
    // native 取 OneBot post_type，与 bots.json eventTypes（message/notice/request）对齐；
    // 细分类型（group/private、notice_type 等）见归一化事件的 meta。
    'qq.event.c2c_message_create': { native: 'message' },
    'qq.event.group_at_message_create': { native: 'message' },
    'qq.event.group_message_create': { native: 'message' },
    'qq.event.group_member_add': { native: 'notice' },
    'qq.event.group_member_remove': { native: 'notice' },
    'qq.event.friend_add': { native: 'notice' },
    'qq.event.group_join_request': { native: 'request' },
  },
}

export class NapCatAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.endpoint = String(this.profile?.connection?.endpoint || DEFAULT_ENDPOINT)
    this.token = this.resolveToken()
    this.direction = this.resolveDirection()
    this.ws = null
    this.reverseServer = null
    this.reverseConnections = new Set()
    this.reverseHost = ''
    this.reversePort = 0
    this.forwardCloseHandled = false
    this.pendingActions = new Map()
    this.actionSeq = 0
  }

  resolveToken() {
    const names = secretEnvNames(this.profile?.connection?.tokenRef)
    return names.map((name) => this.env[name]).find(Boolean) || this.env.NAPCAT_TOKEN || this.env.QQ_TOKEN || ''
  }

  resolveDirection() {
    const port = this.profile?.connection?.reversePort
    const envPort = this.env.NAPCAT_REVERSE_PORT
    const hasPort = (v) => v !== undefined && v !== null && String(v).trim() !== ''
    return hasPort(port) || hasPort(envPort) ? 'reverse' : 'forward'
  }

  checkCredentialRequirement() {
    // OneBot 本地 WS 常不设 token；token 可选，缺失时不阻断连接尝试（连不上由基座退避到 error）。
    if (this.mode && this.mode !== 'napcat-ws') {
      return { ok: false, state: 'not_configured', reason: `napcat 适配器不支持模式 ${this.mode}` }
    }
    return { ok: true }
  }

  // ---------------- 连接生命周期 ----------------

  async _connect() {
    this.stopping = false
    this.abortController = new AbortController()
    if (this.direction === 'reverse') {
      await this.startReverseServer()
      this.markConnected(`反向 WS 监听 ${this.reverseUrl()}`)
      return
    }
    await this.openForwardSocket()
  }

  openForwardSocket() {
    const url = new URL(this.endpoint)
    if (this.token) url.searchParams.set('access_token', this.token)
    const options = this.token ? { headers: { Authorization: `Bearer ${this.token}` } } : {}
    this.log('info', `连接 NapCat 正向 WS：${redactUrl(url.href)}`)
    const ws = new globalThis.WebSocket(url.href, options)
    this.ws = ws
    this.forwardCloseHandled = false
    let settled = false
    return new Promise((resolve, reject) => {
      ws.addEventListener('open', () => {
        if (settled) return
        settled = true
        this.log('info', 'NapCat 正向 WS 已连接')
        this.markConnected(`正向 WS · ${redactUrl(this.endpoint)}`)
        resolve()
      })
      ws.addEventListener('message', (ev) => this.onOneBotMessage(String(ev.data ?? '')))
      ws.addEventListener('close', (ev) => {
        const code = Number(ev.code || 1000)
        const reason = String(ev.reason || '')
        if (!settled) {
          settled = true
          this.forwardCloseHandled = true
          reject(new AdapterError(AUTH_CLOSE_CODES.has(code) ? 'auth' : 'network', `NapCat 连接关闭（code=${code}${reason ? ` ${reason}` : ''}）`))
          return
        }
        this.onForwardClose(code, reason)
      })
      ws.addEventListener('error', (ev) => {
        const detail = String(ev?.message || ev?.error || '').slice(0, 120)
        this.log('warn', `NapCat 正向 WS 错误：${detail || '未知错误'}`)
        if (!settled) {
          settled = true
          this.forwardCloseHandled = true
          const kind = /401|403|unauthorized|invalid token|access_token/i.test(detail) ? 'auth' : 'network'
          reject(new AdapterError(kind, `NapCat 连接错误：${detail || '未知错误'}`))
          return
        }
        if (!this.forwardCloseHandled && !this.stopping) {
          this.forwardCloseHandled = true
          this.handleFailure(new AdapterError('network', `NapCat 连接错误：${detail || '未知错误'}`))
        }
      })
    })
  }

  async startReverseServer() {
    const port = Number(this.profile?.connection?.reversePort || this.env.NAPCAT_REVERSE_PORT) || 0
    const host = String(this.profile?.connection?.reverseHost || this.env.NAPCAT_REVERSE_HOST || '127.0.0.1')
    this.reverseServer = await createWsServer({
      port,
      host,
      path: WS_PATH,
      verify: (req, url) => this.verifyReverseToken(req, url),
      onConnection: (conn, req) => {
        this.reverseConnections.add(conn)
        conn.on('close', () => {
          this.reverseConnections.delete(conn)
          if (this.reverseConnections.size === 0) this.rejectAllPending('NapCat 反向 WS 客户端已断开')
        })
        conn.on('message', (data) => this.onOneBotMessage(String(data ?? '')))
        this.log('info', `NapCat 反向 WS 客户端接入（${conn.id}）`)
      },
    })
    this.reverseHost = host
    this.reversePort = this.reverseServer.port
    this.log('info', `NapCat 反向 WS 监听 ${this.reverseUrl()}`)
  }

  verifyReverseToken(req, url) {
    if (!this.token) return { ok: true }
    const header = String(req.headers?.authorization || '')
    const bearer = header.startsWith('Bearer ') ? header.slice(7).trim() : ''
    const query = url.searchParams.get('access_token') || ''
    if (bearer === this.token || query === this.token) return { ok: true }
    return { ok: false, status: 401, reason: 'invalid access_token' }
  }

  reverseUrl() {
    if (!this.reverseServer) return ''
    return `ws://${this.reverseHost || '127.0.0.1'}:${this.reversePort}${WS_PATH}`
  }

  onForwardClose(code, reason) {
    if (this.forwardCloseHandled) return
    this.forwardCloseHandled = true
    this.ws = null
    this.rejectAllPending('NapCat 连接已关闭')
    if (this.stopping) {
      this.setState('stopped', '已停止')
      return
    }
    if (AUTH_CLOSE_CODES.has(code)) {
      this.handleFailure(new AdapterError('auth', `NapCat 鉴权失败（关闭码 ${code}${reason ? ` ${reason}` : ''}），token 无效或无权限`))
      return
    }
    this.handleFailure(new AdapterError('network', `NapCat 连接关闭（code=${code}${reason ? ` ${reason}` : ''}）`))
  }

  async _disconnect() {
    this.stopping = true
    this.rejectAllPending('适配器已停止')
    try {
      this.ws?.close(1000, 'adapter stop')
    } catch {
      /* noop */
    }
    this.ws = null
    if (this.reverseServer) {
      await this.reverseServer.close().catch(() => {})
      this.reverseServer = null
      this.reverseConnections.clear()
    }
    try {
      this.abortController?.abort()
    } catch {
      /* noop */
    }
  }

  // ---------------- OneBot 事件入口 ----------------

  onOneBotMessage(raw) {
    if (this.stopping) return
    let payload
    try {
      payload = JSON.parse(raw)
    } catch {
      this.fail('protocol', 'NapCat 下发非 JSON 消息')
      return
    }
    // OneBot action 响应优先：带 echo 的报文不是事件，不能按 post_type 解析。
    if (payload.echo !== undefined && payload.echo !== null) {
      this.settleAction(payload)
      return
    }
    const postType = String(payload.post_type || '')
    if (!postType) {
      this.fail('protocol', 'NapCat 消息缺少 post_type')
      return
    }
    const native = `${postType}:${payload.message_type || payload.notice_type || payload.request_type || payload.meta_event_type || ''}`
    const dedupKey = this.dedupKey(postType, payload)
    void this.emit(native, payload, { dedupKey })
  }

  // ---------------- 出站 OneBot action ----------------

  currentSocket() {
    if (this.direction === 'reverse') {
      for (const conn of this.reverseConnections) {
        if (!conn.closed) return conn
      }
      return null
    }
    const ws = this.ws
    return ws && ws.readyState === 1 ? ws : null
  }

  async callAction(action, params = {}, timeoutMs = DEFAULT_ACTION_TIMEOUT_MS) {
    const socket = this.currentSocket()
    if (!socket) {
      throw new AdapterError(
        'delivery',
        this.direction === 'reverse' ? '没有 NapCat 反向 WS 客户端连接，无法执行 action' : 'NapCat 正向 WS 未连接，无法执行 action',
      )
    }
    const echo = `botdeck-${++this.actionSeq}-${Date.now()}`
    const payload = { action, params, echo }
    const response = new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pendingActions.delete(echo)
        reject(new AdapterError('delivery', `OneBot ${action} 超时（${timeoutMs}ms），未收到 echo=${echo} 的响应`))
      }, timeoutMs)
      this.pendingActions.set(echo, { resolve, reject, timer, action })
    })
    try {
      socket.send(JSON.stringify(payload))
    } catch (err) {
      const pending = this.pendingActions.get(echo)
      if (pending) {
        clearTimeout(pending.timer)
        this.pendingActions.delete(echo)
      }
      throw new AdapterError('delivery', `OneBot ${action} 发送失败：${err?.message || err}`)
    }
    this.log('info', `NapCat 出站 ${action}（echo=${echo}）`)
    return response
  }

  settleAction(payload) {
    const echo = String(payload.echo)
    const pending = this.pendingActions.get(echo)
    if (!pending) {
      this.log('warn', `收到未知 OneBot action 响应 echo=${echo}`)
      return
    }
    clearTimeout(pending.timer)
    this.pendingActions.delete(echo)
    const retcode = payload.retcode === undefined || payload.retcode === null ? 0 : Number(payload.retcode)
    if (payload.status === 'failed' || retcode !== 0) {
      const detail = payload.wording || payload.msg || payload.message || `retcode=${payload.retcode}`
      pending.reject(new AdapterError('delivery', `OneBot ${pending.action} 失败：${String(detail).slice(0, 300)}`))
      return
    }
    pending.resolve(payload.data)
  }

  rejectAllPending(reason) {
    for (const [echo, pending] of this.pendingActions) {
      clearTimeout(pending.timer)
      pending.reject(new AdapterError('delivery', `${pending.action} 未完成：${reason}`))
      this.pendingActions.delete(echo)
    }
  }

  async performAction({ action, args = {} } = {}) {
    const started = Date.now()
    const latencyMs = () => Date.now() - started
    if (!ACTIONS.some((x) => x.id === action)) {
      return { ok: false, action, error: `NapCat 不支持的 action：${action}`, latencyMs: latencyMs() }
    }
    try {
      let result
      switch (action) {
        case 'send_group_msg': {
          const groupId = requireDigits(args.group_id, 'group_id')
          const message = requireMessage(args.message ?? args.text)
          result = await this.callAction(action, { group_id: groupId, message })
          break
        }
        case 'send_private_msg': {
          const userId = requireDigits(args.user_id, 'user_id')
          const message = requireMessage(args.message ?? args.text)
          result = await this.callAction(action, { user_id: userId, message })
          break
        }
        case 'get_group_list':
          result = await this.callAction(action, {})
          break
        case 'get_group_member_list':
          result = await this.callAction(action, { group_id: requireDigits(args.group_id, 'group_id') })
          break
        case 'set_group_ban': {
          const groupId = requireDigits(args.group_id, 'group_id')
          const userId = requireDigits(args.user_id, 'user_id')
          const duration = Number(args.duration)
          if (!Number.isInteger(duration) || duration < 0 || duration > 2_592_000) {
            return { ok: false, action, error: 'duration 必须是 0–2592000 之间的整数秒（0 表示解除禁言）', latencyMs: latencyMs() }
          }
          result = await this.callAction(action, { group_id: groupId, user_id: userId, duration })
          break
        }
        case 'get_login_info':
          result = await this.callAction(action, {})
          break
        default:
          return { ok: false, action, error: `NapCat 未实现 action：${action}`, latencyMs: latencyMs() }
      }
      return { ok: true, action, result, via: this.direction === 'reverse' ? 'reverse-ws' : 'forward-ws', latencyMs: latencyMs() }
    } catch (err) {
      return {
        ok: false,
        action,
        error: err?.message || String(err),
        kind: err instanceof AdapterError ? err.kind : 'unknown',
        latencyMs: latencyMs(),
      }
    }
  }

  dedupKey(postType, d) {
    if (postType === 'message') return d.message_id !== undefined && d.message_id !== null ? String(d.message_id) : undefined
    if (postType === 'meta_event') return `meta:${d.meta_event_type}:${d.self_id}:${d.time}`
    if (postType === 'request') return d.flag || `request:${d.request_type}:${d.user_id}:${d.group_id}:${d.time}`
    if (d.message_id !== undefined) return String(d.message_id)
    return `${d.notice_type || d.request_type || ''}:${d.user_id || ''}:${d.group_id || ''}:${d.time || ''}`
  }

  // ---------------- 归一化 ----------------

  normalize(nativeType, d) {
    const [postType] = nativeType.split(':')
    const at = Number(d.time) > 0 ? Number(d.time) * 1000 : undefined
    switch (postType) {
      case 'message':
        return this.normalizeMessage(d, at)
      case 'notice':
        return this.normalizeNotice(d, at)
      case 'request':
        return this.normalizeRequest(d, at)
      case 'meta_event':
        return {
          kind: 'lifecycle',
          type: d.meta_event_type === 'heartbeat' ? 'heartbeat' : 'lifecycle',
          text: '',
          userId: '',
          groupId: '',
          at,
          meta: { selfId: d.self_id, status: d.status || {}, interval: d.interval, subType: d.sub_type || '' },
        }
      default:
        return { kind: 'unknown', type: nativeType, text: '', at, meta: {} }
    }
  }

  normalizeMessage(d, at) {
    const text = concatSegments(d.message) || d.raw_message || ''
    const sender = d.sender || {}
    const base = {
      text,
      userId: d.user_id ?? sender.user_id ?? '',
      userName: sender.nickname || sender.card || '',
      messageId: d.message_id,
      at,
      meta: {
        messageType: d.message_type,
        subType: d.sub_type || '',
        rawMessage: d.raw_message || '',
        segments: Array.isArray(d.message) ? d.message.length : 0,
        selfId: d.self_id,
      },
    }
    if (d.message_type === 'group') {
      return { ...base, kind: 'message', type: 'group_message', groupId: d.group_id, chatId: d.group_id }
    }
    return { ...base, kind: 'message', type: 'c2c_message', chatId: d.user_id }
  }

  normalizeNotice(d, at) {
    const noticeType = d.notice_type || ''
    const base = {
      at,
      userId: d.user_id ?? '',
      groupId: d.group_id ?? '',
      meta: { noticeType, selfId: d.self_id, subType: d.sub_type || '' },
    }
    switch (noticeType) {
      case 'group_member_increase':
        return { ...base, kind: 'notice', type: 'member_added', userName: d.nickname || '' }
      case 'group_member_decrease':
        return { ...base, kind: 'notice', type: 'member_removed', userName: d.nickname || '', meta: { ...base.meta, operatorId: d.operator_id || '' } }
      case 'friend_add':
        return { ...base, kind: 'notice', type: 'friend_add', userName: d.nickname || '' }
      case 'friend_del':
        return { ...base, kind: 'notice', type: 'friend_del', userName: d.nickname || '' }
      case 'group_admin':
        return { ...base, kind: 'notice', type: 'group_admin', meta: { ...base.meta, subType: d.sub_type || '' } }
      case 'group_recall':
      case 'friend_recall':
        return { ...base, kind: 'notice', type: 'message_recalled', meta: { ...base.meta, messageId: d.message_id || '' } }
      default:
        return { ...base, kind: 'notice', type: noticeType || 'notice' }
    }
  }

  normalizeRequest(d, at) {
    if (d.request_type === 'friend') {
      return {
        kind: 'request',
        type: 'friend_request',
        text: d.comment || '',
        userId: d.user_id ?? '',
        at,
        meta: { flag: d.flag || '', selfId: d.self_id },
      }
    }
    return {
      kind: 'request',
      type: 'group_join_request',
      text: d.comment || '',
      groupId: d.group_id ?? '',
      userId: d.user_id ?? '',
      at,
      meta: { flag: d.flag || '', subType: d.sub_type || '', selfId: d.self_id },
    }
  }

  status() {
    const base = super.status()
    return {
      ...base,
      endpoint: this.direction === 'reverse' ? this.reverseUrl() : this.endpoint,
      actions: ACTIONS.map((x) => ({ ...x, fields: (x.fields || []).map((f) => ({ ...f })) })),
      meta: {
        direction: this.direction,
        listenUrl: this.direction === 'reverse' ? this.reverseUrl() : '',
        connectedClients: this.reverseConnections.size,
        pendingActions: this.pendingActions.size,
      },
    }
  }
}

function requireDigits(value, name) {
  const text = String(value ?? '').trim()
  if (!text) throw new AdapterError('config', `缺少 ${name} 参数`)
  if (!/^\d+$/.test(text)) throw new AdapterError('config', `${name} 必须是纯数字`)
  return text
}

function requireMessage(value) {
  if (Array.isArray(value)) {
    if (value.length === 0) throw new AdapterError('config', 'message 不能为空')
    return value
  }
  const text = String(value ?? '').trim()
  if (!text) throw new AdapterError('config', '缺少 message 参数')
  return [{ type: 'text', data: { text } }]
}

function concatSegments(message) {
  if (!Array.isArray(message)) return ''
  return message
    .filter((seg) => seg?.type === 'text')
    .map((seg) => seg?.data?.text || '')
    .join('')
    .trim()
}

function redactUrl(url) {
  return String(url || '').replace(/([?&])(access_)?token=[^&\s]+/gi, '$1token=••••')
}

export function createAdapter(ctx) {
  return new NapCatAdapter(ctx)
}
