/**
 * QQ 官方 Bot WSS 适配器（mode: qq-official-ws）。
 *
 * 真实协议路径（见 CONTRACT.md 第 1 节：适配器只做入站，鉴权接口除外）：
 *   1. POST {tokenUrl}            取 AppAccessToken（body {appId, clientSecret}）
 *   2. GET  {apiBase}/gateway     取 WSS 接入点（Authorization: QQBot <access_token>）
 *   3. WSS 长连接：op 10 Hello -> op 2 Identify（或断线后 op 6 Resume）-> op 1 心跳
 *      -> op 0 Dispatch / op 11 ACK / op 7 Reconnect / op 9 Invalid Session
 *
 * 官方文档依据（2026-11 核对，bot.q.qq.com）：
 *   - 取凭证：https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/access-token.html
 *     HTTP URL https://api.bot.qq.com/app/getAppAccessToken（兼容旧入口 https://bots.qq.com/...），
 *     body 为 {appId, clientSecret}，返回 {access_token, expires_in}；业务错误用 body.code 表达。
 *   - 事件/OpCode/Intents：
 *     https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/interface-framework/event-emit.html
 *   - WebSocket 关闭码：
 *     https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/error-trace/websocket.html
 *
 * 注意：QQ 旧版 Bot Token 鉴权已废弃，本适配器只走 AppAccessToken（QQBot <token>），不支持旧方式。
 */
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'

// ---------------------------------------------------------------------------
// Intents 位值（来源：官方「事件订阅 Intents」表，见文件头文档链接）
//   GUILDS                 1 << 0   = 1            GUILD_CREATE/UPDATE/DELETE、CHANNEL_CREATE/UPDATE/DELETE
//   GUILD_MEMBERS          1 << 1   = 2            频道成员变更（本目录未订阅，位值保留备查）
//   GROUP_MEMBER_EVENT     1 << 24  = 16_777_216   GROUP_JOIN_REQUEST、GROUP_MEMBER_ADD/REMOVE
//   GROUP_AND_C2C_EVENT    1 << 25  = 33_554_432   C2C_MESSAGE_CREATE、FRIEND_*、GROUP_*机器人/消息开关、
//                                                  GROUP_AT_MESSAGE_CREATE、GROUP_MESSAGE_CREATE、SUBSCRIBE_MESSAGE_STATUS
//   INTERACTION            1 << 26  = 67_108_864   INTERACTION_CREATE
//   PUBLIC_GUILD_MESSAGES  1 << 30  = 1_073_741_824 AT_MESSAGE_CREATE（频道内 @机器人消息，公域）
// ---------------------------------------------------------------------------
export const INTENT = {
  GUILDS: 1 << 0,
  GUILD_MEMBERS: 1 << 1,
  GROUP_MEMBER_EVENT: 1 << 24,
  GROUP_AND_C2C_EVENT: 1 << 25,
  INTERACTION: 1 << 26,
  PUBLIC_GUILD_MESSAGES: 1 << 30,
}

// 本适配器覆盖的 22 个事件所需 intents 位或（不含 GUILD_MEMBERS：目录无对应事件）。
export const INTENTS =
  INTENT.GUILDS | INTENT.GROUP_MEMBER_EVENT | INTENT.GROUP_AND_C2C_EVENT | INTENT.INTERACTION | INTENT.PUBLIC_GUILD_MESSAGES

const TOKEN_URL_PRIMARY = 'https://bots.qq.com/app/getAppAccessToken'
const TOKEN_URL_FALLBACK = 'https://api.bot.qq.com/app/getAppAccessToken'
const API_BASE_PROD = 'https://api.sgroup.qq.com'
const API_BASE_SANDBOX = 'https://sandbox.api.sgroup.qq.com'

// 不可重试的关闭码（官方表中「RESUME=否 / IDENTIFY=否」，以及鉴权/权限类）。
const FATAL_CLOSE_CODES = new Set([4001, 4002, 4004, 4010, 4011, 4012, 4013, 4014, 4914, 4915])
// Session/seq 失效：不能 Resume，必须完整 Identify。
const IDENTIFY_ONLY_CLOSE_CODES = new Set([4006, 4007])

export const ADAPTER_META = {
  id: 'qq-official',
  platform: 'qq',
  modes: ['qq-official-ws'],
  implementedModes: ['qq-official-ws'],
  label: 'QQ 官方 WSS',
  requiredEnv: [['QQ_APP_ID'], ['QQ_APP_SECRET']],
  eventMap: {
    'qq.event.interaction_create': { native: 'INTERACTION_CREATE' },
    'qq.event.subscribe_message_status': { native: 'SUBSCRIBE_MESSAGE_STATUS' },
    'qq.event.friend_add': { native: 'FRIEND_ADD' },
    'qq.event.friend_del': { native: 'FRIEND_DEL' },
    'qq.event.c2c_message_create': { native: 'C2C_MESSAGE_CREATE' },
    'qq.event.c2c_msg_receive': { native: 'C2C_MSG_RECEIVE' },
    'qq.event.c2c_msg_reject': { native: 'C2C_MSG_REJECT' },
    'qq.event.group_add_robot': { native: 'GROUP_ADD_ROBOT' },
    'qq.event.group_del_robot': { native: 'GROUP_DEL_ROBOT' },
    'qq.event.group_join_request': { native: 'GROUP_JOIN_REQUEST' },
    'qq.event.group_msg_receive': { native: 'GROUP_MSG_RECEIVE' },
    'qq.event.group_msg_reject': { native: 'GROUP_MSG_REJECT' },
    'qq.event.group_at_message_create': { native: 'GROUP_AT_MESSAGE_CREATE' },
    'qq.event.group_message_create': { native: 'GROUP_MESSAGE_CREATE' },
    'qq.event.group_member_add': { native: 'GROUP_MEMBER_ADD' },
    'qq.event.group_member_remove': { native: 'GROUP_MEMBER_REMOVE' },
    'qq.event.guild_create': { native: 'GUILD_CREATE' },
    'qq.event.guild_update': { native: 'GUILD_UPDATE' },
    'qq.event.guild_delete': { native: 'GUILD_DELETE' },
    'qq.event.channel_create': { native: 'CHANNEL_CREATE' },
    'qq.event.channel_update': { native: 'CHANNEL_UPDATE' },
    'qq.event.channel_delete': { native: 'CHANNEL_DELETE' },
  },
}

const OPEN = 1

export class QqOfficialAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.appId = ''
    this.appSecret = ''
    this.apiBase = this.resolveApiBase()
    this.accessToken = ''
    this.tokenExpiresAt = 0
    this.sessionId = ''
    this.seq = null
    this.ws = null
    this.heartbeatTimer = null
    this.heartbeatIntervalMs = 0
    this.lastAckAt = 0
  }

  resolveApiBase() {
    const endpoint = String(this.profile?.connection?.endpoint || '')
    if (/^https?:\/\//.test(endpoint)) return endpoint.replace(/\/$/, '')
    // endpoint 为空时默认生产环境；connection.sandbox=true 或 endpoint 填沙箱地址均可切换沙箱。
    return this.profile?.connection?.sandbox ? API_BASE_SANDBOX : API_BASE_PROD
  }

  checkCredentialRequirement() {
    this.appId = String(this.profile?.connection?.appId || this.env.QQ_APP_ID || '').trim()
    const secretNames = secretEnvNames(this.profile?.connection?.secretRef)
    this.appSecret = secretNames.map((name) => this.env[name]).find(Boolean) || this.env.QQ_APP_SECRET || ''
    const missing = []
    if (!this.appId) missing.push('QQ_APP_ID')
    if (!this.appSecret) missing.push(...(secretNames.length ? secretNames : ['QQ_APP_SECRET']))
    if (missing.length) {
      return { ok: false, state: 'credentials_missing', missing, reason: `缺少 QQ 官方凭据：${missing.join(' / ')}` }
    }
    if (this.mode && this.mode !== 'qq-official-ws') {
      return { ok: false, state: 'not_configured', reason: `qq-official 适配器不支持模式 ${this.mode}` }
    }
    return { ok: true }
  }

  // ---------------- 凭证 ----------------

  async fetchAccessToken({ force = false } = {}) {
    const now = Date.now()
    const bufferMs = Number(this.timing.tokenRefreshBufferMs) || 60_000
    if (!force && this.accessToken && now < this.tokenExpiresAt - bufferMs) return this.accessToken

    const body = JSON.stringify({ appId: this.appId, clientSecret: this.appSecret })
    const signals = [AbortSignal.timeout(10_000)]
    if (this.abortController) signals.push(this.abortController.signal)
    let lastError
    for (const url of [TOKEN_URL_PRIMARY, TOKEN_URL_FALLBACK]) {
      try {
        const res = await this.fetch(url, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body,
          signal: AbortSignal.any(signals),
        })
        const text = await res.text()
        let data
        try {
          data = JSON.parse(text)
        } catch {
          throw new AdapterError('protocol', `AccessToken 接口返回非 JSON（HTTP ${res.status}）`)
        }
        if (data.code) {
          // 业务错误即使 HTTP 200 也要按 code 判断（官方文档明确说明）。
          throw new AdapterError('auth', `获取 AccessToken 失败：code=${data.code} ${String(data.message || '').slice(0, 120)}`)
        }
        if (!data.access_token) throw new AdapterError('protocol', 'AccessToken 接口未返回 access_token')
        this.accessToken = String(data.access_token)
        const ttlSec = Number(data.expires_in) || 7200
        this.tokenExpiresAt = now + ttlSec * 1000
        this.log('info', `AccessToken 已获取（有效期 ${ttlSec}s）`)
        return this.accessToken
      } catch (err) {
        lastError = err
        // 鉴权类错误不切 fallback 主机重试；网络/协议错误则尝试备用入口。
        if (err instanceof AdapterError && err.kind === 'auth') throw err
      }
    }
    throw lastError || new AdapterError('network', 'AccessToken 接口不可达')
  }

  async fetchGatewayUrl() {
    let res = await this.callGateway()
    if (res.status === 401) {
      // 401：强制刷新 token 后重试一次。
      this.log('warn', 'Gateway 返回 401，刷新 AccessToken 后重试')
      await this.fetchAccessToken({ force: true })
      res = await this.callGateway()
    }
    if (res.status === 401) throw new AdapterError('auth', 'Gateway 鉴权失败（401）：AccessToken 无效或无权限')
    if (!res.ok) throw new AdapterError(res.status >= 500 ? 'network' : 'protocol', `获取 Gateway 失败（HTTP ${res.status}）`)
    const data = await res.json().catch(() => ({}))
    if (!data.url) throw new AdapterError('protocol', 'Gateway 响应未包含 url')
    return String(data.url)
  }

  async callGateway() {
    const token = await this.fetchAccessToken()
    const signals = [AbortSignal.timeout(10_000)]
    if (this.abortController) signals.push(this.abortController.signal)
    return this.fetch(`${this.apiBase}/gateway`, {
      headers: { Authorization: `QQBot ${token}` },
      signal: AbortSignal.any(signals),
    })
  }

  // ---------------- 连接生命周期 ----------------

  async _connect() {
    this.stopping = false
    this.abortController = new AbortController()
    const gatewayUrl = await this.fetchGatewayUrl()
    await this.openSocket(gatewayUrl)
  }

  openSocket(url) {
    this.log('info', `连接 QQ 官方 Gateway：${redactGatewayUrl(url)}`)
    const ws = new globalThis.WebSocket(url)
    this.ws = ws
    let settled = false
    return new Promise((resolve, reject) => {
      ws.addEventListener('open', () => {
        if (settled) return
        settled = true
        this.log('info', 'Gateway WebSocket 已打开')
        resolve()
      })
      ws.addEventListener('message', (ev) => this.onWsMessage(String(ev.data ?? '')))
      ws.addEventListener('close', (ev) => {
        const code = Number(ev.code || 1000)
        const reason = String(ev.reason || '')
        if (!settled) {
          settled = true
          reject(new AdapterError('network', `Gateway 关闭（code=${code}${reason ? ` ${reason}` : ''}）`))
          return
        }
        this.onWsClose(code, reason)
      })
      ws.addEventListener('error', (ev) => {
        const detail = String(ev?.message || ev?.error || '').slice(0, 120)
        if (!settled) {
          settled = true
          reject(new AdapterError('network', `Gateway 错误：${detail || '未知错误'}`))
          return
        }
        this.log('warn', `Gateway WebSocket 错误：${detail || '未知错误'}`)
      })
    })
  }

  onWsMessage(raw) {
    if (this.stopping) return
    let payload
    try {
      payload = JSON.parse(raw)
    } catch {
      this.fail('protocol', 'Gateway 下发非 JSON 消息')
      return
    }
    const { op, d, s, t } = payload
    if (s !== null && s !== undefined) this.seq = Number(s)

    switch (op) {
      case 10:
        this.heartbeatIntervalMs = Number(d?.heartbeat_interval) || this.timing.heartbeatMs || 30_000
        this.startHeartbeat()
        if (this.sessionId) this.sendResume()
        else this.sendIdentify()
        break
      case 0:
        this.onDispatch(t, d)
        break
      case 11:
        this.lastAckAt = Date.now()
        break
      case 1:
        // 服务端心跳：按协议回一个 ACK 风格心跳（d 为最近 seq）。
        this.sendHeartbeat()
        break
      case 7:
        this.log('warn', 'Gateway 通知 Reconnect（op 7），准备重连')
        this.scheduleReconnectFromServer()
        break
      case 9:
        // Invalid Session：Session 失效，清空会话后完整 Identify。
        this.log('warn', '收到 Invalid Session（op 9），清空会话并重新 Identify')
        this.sessionId = ''
        this.seq = null
        this.closeSocket(1012, 'invalid session')
        this.scheduleReconnect('protocol')
        break
      default:
        this.log('info', `未处理的 opcode=${op}`)
    }
  }

  onDispatch(type, d) {
    if (type === 'READY') {
      this.sessionId = String(d?.session_id || this.sessionId || '')
      const username = d?.user?.username || ''
      this.markConnected(username ? `READY · ${username}` : 'READY')
      return
    }
    if (type === 'RESUMED') {
      this.markConnected('会话已恢复（RESUMED）')
      return
    }
    if (!type) return
    // 去重键优先用平台消息 ID（官方事件 d.id）；无 ID 时基座回退到 JSON sha1。
    void this.emit(type, d ?? {}, { dedupKey: d?.id ? String(d.id) : undefined })
  }

  startHeartbeat() {
    this.stopHeartbeat()
    const period = this.timing.heartbeatMs
      ? Math.min(Number(this.timing.heartbeatMs), this.heartbeatIntervalMs)
      : this.heartbeatIntervalMs
    this.heartbeatTimer = setInterval(() => this.sendHeartbeat(), Math.max(50, period))
    this.heartbeatTimer.unref?.()
  }

  stopHeartbeat() {
    if (this.heartbeatTimer) clearInterval(this.heartbeatTimer)
    this.heartbeatTimer = null
  }

  sendHeartbeat() {
    if (this.ws?.readyState === OPEN) this.ws.send(JSON.stringify({ op: 1, d: this.seq }))
  }

  sendIdentify() {
    if (this.ws?.readyState !== OPEN) return
    this.ws.send(
      JSON.stringify({
        op: 2,
        d: {
          token: `QQBot ${this.accessToken}`,
          intents: INTENTS,
          shard: [0, 1],
          properties: { $os: 'linux', $browser: 'botdeck', $device: 'botdeck' },
        },
      }),
    )
  }

  sendResume() {
    if (this.ws?.readyState !== OPEN) return
    this.ws.send(
      JSON.stringify({
        op: 6,
        d: { token: `QQBot ${this.accessToken}`, session_id: this.sessionId, seq: this.seq },
      }),
    )
  }

  scheduleReconnectFromServer() {
    this.closeSocket(1012, 'server reconnect')
    this.handleFailure(new AdapterError('network', '服务端下发 Reconnect（op 7）'))
  }

  onWsClose(code, reason) {
    this.stopHeartbeat()
    this.ws = null
    if (this.stopping) {
      this.setState('stopped', '已停止')
      return
    }
    if (FATAL_CLOSE_CODES.has(code)) {
      this.sessionId = ''
      this.fail('auth', `Gateway 关闭码 ${code}：${closeCodeHint(code)}（不可重试）`, { fatal: true })
      this.setState('error', this.lastError.message)
      return
    }
    if (IDENTIFY_ONLY_CLOSE_CODES.has(code)) {
      // session/seq 已失效：下次重连必须完整 Identify。
      this.sessionId = ''
      this.seq = null
    }
    this.handleFailure(new AdapterError('network', `Gateway 关闭（code=${code}${reason ? ` ${reason}` : ''}）`))
  }

  closeSocket(code = 1000, reason = '') {
    try {
      this.ws?.close(code, reason)
    } catch {
      /* noop */
    }
  }

  async _disconnect() {
    this.stopping = true
    this.stopHeartbeat()
    this.closeSocket(1000, 'adapter stop')
    this.ws = null
    try {
      this.abortController?.abort()
    } catch {
      /* noop */
    }
  }

  // ---------------- 事件归一化 ----------------

  normalize(nativeType, d) {
    const data = d || {}
    const at = parseTimestamp(data.timestamp)
    switch (nativeType) {
      case 'C2C_MESSAGE_CREATE':
        return {
          kind: 'message',
          type: 'c2c_message',
          text: stripAtPrefix(data.content),
          userId: data.author?.user_openid || data.author?.id || '',
          userName: data.author?.username || '',
          messageId: data.id,
          at,
          meta: { messageType: data.message_type, attachments: data.attachments || [] },
        }
      case 'GROUP_AT_MESSAGE_CREATE':
      case 'GROUP_MESSAGE_CREATE':
        return {
          kind: 'message',
          type: 'group_message',
          text: stripAtPrefix(data.content),
          userId: data.author?.member_openid || data.author?.user_openid || data.author?.id || '',
          userName: data.author?.member_nickname || data.author?.username || '',
          groupId: data.group_openid,
          messageId: data.id,
          at,
          meta: {
            messageType: data.message_type,
            role: data.author?.member_role || '',
            attachments: data.attachments || [],
            mentions: data.mentions || [],
          },
        }
      case 'AT_MESSAGE_CREATE':
        // 频道内 @机器人消息（公域）。
        return {
          kind: 'message',
          type: 'group_message',
          text: stripAtPrefix(data.content),
          userId: data.author?.id || '',
          userName: data.author?.username || '',
          groupId: data.channel_id,
          chatId: data.channel_id,
          messageId: data.id,
          at,
          meta: { guildId: data.guild_id, channelId: data.channel_id },
        }
      case 'INTERACTION_CREATE':
        return {
          kind: 'interaction',
          type: 'callback',
          text: data.data?.resolved?.name || data.data?.custom_id || '',
          userId: data.user?.id || data.member?.user?.id || '',
          chatId: data.channel_id || '',
          messageId: data.id,
          at,
          meta: { interactionId: data.id, type: data.type, data: data.data || {} },
        }
      case 'FRIEND_ADD':
      case 'FRIEND_DEL':
        return {
          kind: 'notice',
          type: nativeType.toLowerCase(),
          userId: data.openid || data.user_openid || '',
          at,
          meta: {},
        }
      case 'GROUP_ADD_ROBOT':
      case 'GROUP_DEL_ROBOT':
        return {
          kind: 'notice',
          type: nativeType.toLowerCase(),
          groupId: data.group_openid,
          userId: data.op_user?.member_openid || data.member_openid || '',
          at,
          meta: {},
        }
      case 'GROUP_JOIN_REQUEST':
        return {
          kind: 'request',
          type: 'group_join_request',
          groupId: data.group_openid,
          userId: data.member_openid || '',
          userName: data.username || '',
          at,
          meta: { joinRequestId: data.join_request_id, applySource: data.apply_source || '', riskTips: data.risk_tips || '' },
        }
      case 'GROUP_MEMBER_ADD':
        return {
          kind: 'notice',
          type: 'member_added',
          groupId: data.group_openid,
          userId: data.member_openid || '',
          at,
          meta: { event: nativeType },
        }
      case 'GROUP_MEMBER_REMOVE':
        return {
          kind: 'notice',
          type: 'member_removed',
          groupId: data.group_openid,
          userId: data.member_openid || data.user_openid || '',
          at,
          meta: { event: nativeType },
        }
      case 'GUILD_CREATE':
      case 'GUILD_UPDATE':
      case 'GUILD_DELETE':
        return {
          kind: 'notice',
          type: nativeType.toLowerCase(),
          groupId: data.id,
          userName: data.name || '',
          at,
          meta: { event: nativeType },
        }
      case 'CHANNEL_CREATE':
      case 'CHANNEL_UPDATE':
      case 'CHANNEL_DELETE':
        return {
          kind: 'notice',
          type: nativeType.toLowerCase(),
          groupId: data.guild_id,
          chatId: data.id,
          userName: data.name || '',
          at,
          meta: { event: nativeType, guildId: data.guild_id },
        }
      case 'C2C_MSG_RECEIVE':
      case 'C2C_MSG_REJECT':
      case 'GROUP_MSG_RECEIVE':
      case 'GROUP_MSG_REJECT':
      case 'SUBSCRIBE_MESSAGE_STATUS':
        return {
          kind: 'notice',
          type: nativeType.toLowerCase(),
          groupId: data.group_openid || '',
          userId: data.openid || data.user_openid || '',
          at,
          meta: { result: data.result || [] },
        }
      default:
        return { kind: 'unknown', type: nativeType.toLowerCase(), text: '', at, meta: {} }
    }
  }

  status() {
    const base = super.status()
    return { ...base, endpoint: this.apiBase, meta: { session: this.sessionId ? 'resumable' : 'new' } }
  }
}

function stripAtPrefix(text) {
  return String(text ?? '')
    .replace(/^\s*<@!?[0-9A-Za-z_.-]+>\s*/, '')
    .trim()
}

function parseTimestamp(value) {
  if (!value) return undefined
  const num = Number(value)
  if (Number.isFinite(num) && num > 0) return num < 1_000_000_000_000 ? num * 1000 : num
  const iso = Date.parse(String(value))
  return Number.isFinite(iso) ? iso : undefined
}

function closeCodeHint(code) {
  const hints = {
    4001: '无效 opcode',
    4002: '无效 payload',
    4004: '鉴权失败 / 无效身份',
    4010: '无效 shard',
    4011: '分片数不足',
    4012: '无效 version',
    4013: '无效 intent',
    4014: 'intent 无权限',
    4914: '机器人已下架，仅允许沙箱环境',
    4915: '机器人已封禁',
  }
  return hints[code] || '不可恢复错误'
}

function redactGatewayUrl(url) {
  // gateway url 本身不含凭据；这里仅去掉可能带在 query 里的 token 参数。
  return String(url || '').replace(/([?&])(access_)?token=[^&\s]+/gi, '$1token=••••')
}

export function createAdapter(ctx) {
  return new QqOfficialAdapter(ctx)
}
