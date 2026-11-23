/**
 * 适配器基座：连接生命周期、状态机、去重、退避重连、错误分类、事件归一化。
 *
 * 平台适配器只实现三件事：checkCredentialRequirement / _connect / _disconnect，
 * 以及把原生事件映射成统一入站事件（normalize）。其余全部由基座负责。
 *
 * 设计约束（见 CONTRACT.md）：
 * - 没有凭据不得发起任何外呼；
 * - 断线走指数退避，超过上限进入 error，不空转；
 * - 事件必须去重后投递，投递失败只计数不阻断；
 * - status() 输出里不允许出现明文凭据。
 */
import { createHash } from 'node:crypto'

export const ADAPTER_STATES = [
  'not_configured',
  'credentials_missing',
  'ready',
  'connecting',
  'connected',
  'reconnecting',
  'error',
  'stopped',
]

export const LIVE_STATES = new Set(['connecting', 'connected', 'reconnecting'])

const ERROR_KINDS = ['auth', 'network', 'protocol', 'rate_limit', 'config', 'delivery', 'unknown']

export class AdapterError extends Error {
  constructor(kind, message, detail = {}) {
    super(message)
    this.name = 'AdapterError'
    this.kind = ERROR_KINDS.includes(kind) ? kind : 'unknown'
    this.detail = detail
  }
}

export function classifyError(err) {
  if (err instanceof AdapterError) return err.kind
  const message = String(err?.message || err || '')
  if (/401|403|unauthorized|invalid token|access token|签名|signature|鉴权|verify/i.test(message)) return 'auth'
  if (/429|rate limit|too many requests|频率|限流/i.test(message)) return 'rate_limit'
  if (/ECONNREFUSED|ENOTFOUND|EAI_AGAIN|ETIMEDOUT|timeout|aborted|socket|fetch failed|network|ECONNRESET|EPIPE|EADDRINUSE/i.test(message)) return 'network'
  if (/parse|invalid payload|protocol|opcode|malformed|payload/i.test(message)) return 'protocol'
  if (/缺少|missing|未配置|not configured|配置/i.test(message)) return 'config'
  return 'unknown'
}

export function backoffDelay(attempt, { baseMs = 1500, maxMs = 30_000, jitter = 0.2 } = {}) {
  const raw = Math.min(maxMs, baseMs * 2 ** Math.max(0, attempt - 1))
  const jittered = raw * (1 + (Math.random() - 0.5) * jitter)
  return Math.max(20, Math.round(jittered))
}

export function redactText(value) {
  return String(value ?? '')
    .replace(/secret:\/\/[^\s"']+/g, 'secret://••••')
    .replace(/QQBot\s+[A-Za-z0-9._-]{6,}/g, 'QQBot ••••')
    .replace(/Bearer\s+[A-Za-z0-9._-]{6,}/g, 'Bearer ••••')
    .replace(/Bot\s+[A-Za-z0-9._-]{20,}/g, 'Bot ••••')
    .replace(/(access_token|bot_token|client_secret|app_secret)=[^&\s]+/gi, '$1=••••')
    .slice(0, 4000)
}

const asIso = (at) => new Date(at).toISOString()

export class BaseAdapter {
  constructor(ctx = {}) {
    this.id = ctx.adapterId || this.constructor.adapterId || 'adapter'
    this.botId = ctx.botId || 'bot'
    this.botName = ctx.botName || this.botId
    this.platform = ctx.platform || 'unknown'
    this.mode = ctx.mode || ''
    this.label = ctx.label || this.id
    this.profile = ctx.profile || {}
    this.env = ctx.env || process.env
    this.fetch = ctx.fetch || globalThis.fetch
    this.timing = {
      reconnectBaseMs: 1500,
      reconnectMaxMs: 30_000,
      reconnectMaxAttempts: 8,
      pollTimeoutSec: 25,
      heartbeatMs: 30_000,
      ...(ctx.timing || {}),
    }

    this.state = 'not_configured'
    this.stateSince = Date.now()
    this.reason = '尚未启动'
    this.attempts = 0
    this.reconnects = 0
    this.startedAt = 0
    this.lastEventAt = 0
    this.lastError = null
    this.subscribed = []
    this.counters = { received: 0, normalized: 0, delivered: 0, deduped: 0, dropped: 0, failed: 0 }
    this.recentEvents = []
    this.recentErrors = []
    this.dedup = new Map()
    this.dedupMax = 1000
    this.dedupTtlMs = 5 * 60 * 1000
    this.reconnectTimer = null
    this.abortController = null
    this.stopping = false
    this._log = typeof ctx.log === 'function' ? ctx.log : () => {}
    this._deliver = typeof ctx.deliver === 'function' ? ctx.deliver : async () => {}
  }

  // ---------- 子类实现 ----------

  /** @returns {{ok:boolean, missing?:string[], reason?:string}} */
  checkCredentialRequirement() {
    return { ok: true }
  }

  /** 建立连接；子类内部通常异步起一个循环，返回后由 markConnected 标记 */
  async _connect() {
    throw new AdapterError('config', `${this.label} 尚未实现 _connect()`)
  }

  /** 关闭 socket / 轮询；必须幂等 */
  async _disconnect() {}

  /** 原生事件 -> 统一入站事件，返回 null 表示丢弃 */
  normalize() {
    return null
  }

  // ---------- 生命周期 ----------

  log(level, text, meta = {}) {
    try {
      this._log(level, `[${this.botId}/${this.id}] ${text}`, { adapterId: this.id, botId: this.botId, ...meta })
    } catch {
      /* 日志失败不影响主流程 */
    }
  }

  setState(state, reason = '') {
    if (!ADAPTER_STATES.includes(state)) throw new Error(`未知适配器状态 ${state}`)
    if (this.state === state && this.reason === reason) return
    this.state = state
    this.stateSince = Date.now()
    this.reason = reason
    this.log(state === 'error' ? 'error' : 'info', `状态 -> ${state}${reason ? `（${reason}）` : ''}`)
  }

  fail(kind, message, { fatal = false, detail = {} } = {}) {
    const err = { kind, message: redactText(message), at: asIso(Date.now()), detail }
    this.lastError = err
    this.recentErrors.unshift(err)
    while (this.recentErrors.length > 10) this.recentErrors.pop()
    this.counters.failed += 1
    if (fatal) this.setState('error', err.message)
    this.log('error', `${kind}: ${err.message}`)
  }

  async start() {
    if (this.stopping) this.stopping = false
    if (this.state === 'connected' || this.state === 'connecting' || this.state === 'reconnecting') {
      return { ok: true, state: this.state, reason: '已在运行' }
    }
    const requirement = this.checkCredentialRequirement()
    if (!requirement.ok) {
      const state = requirement.state || (requirement.missing?.length ? 'credentials_missing' : 'not_configured')
      this.setState(state, requirement.reason || `缺少：${(requirement.missing || []).join('、')}`)
      return { ok: false, state, reason: this.reason, missing: requirement.missing || [] }
    }

    this.startedAt = Date.now()
    this.attempts = 0
    this.reconnects = 0
    this.lastError = null
    this.stopping = false
    this.setState('connecting', '正在建立连接')
    const stateMark = this.stateSince
    try {
      await this._connect()
      // 只有握手期间没有再发生状态变化时，才把 connecting 推进到 ready；
      // 否则会覆盖 _connect 内异步失败已经写入的 error/reconnecting。
      if (this.state === 'connecting' && this.stateSince === stateMark) this.setState('ready', '连接流程已启动，等待握手')
      return { ok: true, state: this.state }
    } catch (err) {
      const failed = this.handleFailure(err)
      // 非致命失败已经进入退避重连：对调用方来说“启动已被接受”，只是当前还没连上。
      const accepted = ['reconnecting', 'connecting', 'connected', 'ready'].includes(failed.state)
      return { ...failed, ok: accepted }
    }
  }

  async stop() {
    if (this.state === 'stopped') return { ok: true, state: 'stopped' }
    this.stopping = true
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer)
      this.reconnectTimer = null
    }
    try {
      this.abortController?.abort()
    } catch {
      /* noop */
    }
    try {
      await this._disconnect()
    } catch (err) {
      this.log('warn', `停止时关闭失败：${redactText(err.message || err)}`)
    }
    this.setState('stopped', '已停止')
    return { ok: true, state: 'stopped' }
  }

  markConnected(note = '') {
    this.attempts = 0
    this.setState('connected', note)
  }

  /** 子类在 socket close / 轮询失败时调用 */
  handleFailure(err) {
    const kind = classifyError(err)
    const fatal = Boolean(err?.fatal) || kind === 'auth' || kind === 'config'
    this.fail(kind, err?.message || String(err), { fatal })
    if (this.stopping) {
      this.setState('stopped', '已停止')
      return { ok: false, state: 'stopped', error: redactText(err?.message || err) }
    }
    if (fatal) {
      this.setState('error', this.lastError.message)
      return { ok: false, state: 'error', error: this.lastError.message }
    }
    this.scheduleReconnect(kind)
    return { ok: false, state: this.state, error: this.lastError.message }
  }

  scheduleReconnect(kind = 'network') {
    this.attempts += 1
    if (this.attempts > this.timing.reconnectMaxAttempts) {
      this.setState('error', `重连 ${this.timing.reconnectMaxAttempts} 次仍失败，停止尝试`)
      return
    }
    this.reconnects += 1
    const delay = backoffDelay(this.attempts, { baseMs: this.timing.reconnectBaseMs, maxMs: this.timing.reconnectMaxMs })
    this.setState('reconnecting', `${kind} 断开，${Math.round(delay / 1000)}s 后第 ${this.attempts} 次重连`)
    if (this.reconnectTimer) clearTimeout(this.reconnectTimer)
    this.reconnectTimer = setTimeout(async () => {
      this.reconnectTimer = null
      if (this.stopping) return
      try {
        this.setState('connecting', `第 ${this.attempts} 次重连`)
        const stateMark = this.stateSince
        await this._connect()
        if (this.state === 'connecting' && this.stateSince === stateMark) this.setState('ready', '重连流程已启动')
      } catch (err) {
        const cls = classifyError(err)
        this.fail(cls, err?.message || String(err))
        if (this.stopping) return
        this.scheduleReconnect(cls)
      }
    }, delay)
    this.reconnectTimer.unref?.()
  }

  touch() {
    this.lastEventAt = Date.now()
  }

  // ---------- 事件 ----------

  isDuplicate(key) {
    const now = Date.now()
    for (const [k, at] of this.dedup) {
      if (now - at > this.dedupTtlMs) this.dedup.delete(k)
      else break
    }
    if (this.dedup.has(key)) return true
    this.dedup.set(key, now)
    if (this.dedup.size > this.dedupMax) {
      const oldest = this.dedup.keys().next().value
      if (oldest !== undefined) this.dedup.delete(oldest)
    }
    return false
  }

  /**
   * 接收一条原生事件：计数 -> 去重 -> 归一化 -> 投递
   * @param {string} nativeType 平台原生事件名
   * @param {object} payload 原生事件体
   * @param {{dedupKey?:string, at?:number}} options
   */
  async emit(nativeType, payload, { dedupKey, at } = {}) {
    this.counters.received += 1
    const key = String(dedupKey || payload?.id || payload?.message_id || payload?.update_id || sha1(payload))
    const fullKey = `${this.platform}:${nativeType}:${key}`
    if (this.isDuplicate(fullKey)) {
      this.counters.deduped += 1
      this.log('info', `重复事件已忽略 ${fullKey}`)
      return null
    }

    let event
    try {
      event = this.normalize(nativeType, payload, { dedupKey: fullKey, at })
    } catch (err) {
      this.fail('protocol', `事件归一化失败：${err.message}`)
      return null
    }
    if (!event) {
      this.counters.dropped += 1
      return null
    }

    const envelope = {
      id: `${this.platform}:${event.type || nativeType}:${key}`,
      adapterId: this.id,
      botId: this.botId,
      platform: this.platform,
      mode: this.mode,
      kind: event.kind || 'unknown',
      type: event.type || nativeType,
      text: event.text ?? '',
      userId: event.userId ? String(event.userId) : '',
      userName: event.userName || '',
      groupId: event.groupId ? String(event.groupId) : '',
      chatId: event.chatId ? String(event.chatId) : '',
      messageId: event.messageId ? String(event.messageId) : '',
      at: asIso(at || Date.now()),
      receivedAt: Date.now(),
      nativeType,
      raw: redactText(typeof payload === 'string' ? payload : JSON.stringify(payload)).slice(0, 2000),
      meta: event.meta || {},
    }

    this.counters.normalized += 1
    this.touch()
    this.recentEvents.unshift({
      id: envelope.id,
      at: envelope.at,
      kind: envelope.kind,
      type: envelope.type,
      nativeType,
      text: envelope.text.slice(0, 120),
      userId: envelope.userId,
      groupId: envelope.groupId,
    })
    while (this.recentEvents.length > 30) this.recentEvents.pop()

    try {
      await this._deliver(envelope)
      this.counters.delivered += 1
    } catch (err) {
      this.fail('delivery', `投递失败：${err.message}`)
      return envelope
    }
    return envelope
  }

  // ---------- 查询 ----------

  countersSnapshot() {
    return { ...this.counters }
  }

  status() {
    return {
      botId: this.botId,
      botName: this.botName,
      platform: this.platform,
      mode: this.mode,
      adapterId: this.id,
      label: this.label,
      state: this.state,
      reason: redactText(this.reason),
      since: asIso(this.stateSince),
      startedAt: this.startedAt ? asIso(this.startedAt) : null,
      implemented: true,
      endpoint: redactText(this.profile?.connection?.endpoint || ''),
      subscribedEvents: this.subscribed.map((x) => ({ ...x })),
      counters: this.countersSnapshot(),
      lastEventAt: this.lastEventAt ? asIso(this.lastEventAt) : null,
      lastError: this.lastError,
      uptimeMs: this.startedAt ? Date.now() - this.startedAt : 0,
    }
  }

  health() {
    const state = this.state
    return {
      state,
      healthy: state === 'connected' || state === 'ready',
      live: LIVE_STATES.has(state),
      lastError: this.lastError,
      lastEventAt: this.lastEventAt ? asIso(this.lastEventAt) : null,
    }
  }
}

export function sha1(value) {
  const raw = typeof value === 'string' ? value : JSON.stringify(value)
  return createHash('sha1').update(raw || '').digest('hex').slice(0, 16)
}

/** 只保留允许外发的 profile 字段，避免把整个 profile 塞进日志/状态 */
export function connectionSnapshot(profile) {
  const conn = profile?.connection || {}
  return {
    mode: conn.mode || '',
    endpoint: conn.endpoint || '',
    appId: conn.appId || '',
    eventTypes: Array.isArray(conn.eventTypes) ? conn.eventTypes : [],
  }
}
