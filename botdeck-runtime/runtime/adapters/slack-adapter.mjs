/**
 * Slack Socket Mode 适配器（slack-socket-mode 模式）。
 *
 * 协议要点（与 Slack 官方文档对齐）：
 * 1. POST https://slack.com/api/apps.connections.open，Header
 *    `Authorization: Bearer <xapp- App Token>`、`Content-Type: application/x-www-form-urlencoded`，
 *    空 body；成功返回 `{ ok: true, url: "<wss://...>" }`。
 * 2. 连接返回的 WSS 地址；收到 `{ type: 'hello' }` 视为握手完成。
 * 3. 业务信封：`{ envelope_id, type: 'events_api'|'slash_commands'|'interactive', payload, accepts_response_payload }`，
 *    必须在 3 秒内回 `{ envelope_id }` ack（本适配器只 ack，不携带业务响应体）。
 * 4. `{ type: 'disconnect', reason: 'warning'|'refresh_requested'|'link_disabled' }` →
 *    主动断开并重新调用 apps.connections.open 换取新 URL（不复用旧 URL）；
 *    socket 关闭 / 错误走基座指数退避。
 * 5. HTTP 200 但 `ok:false` 且错误码属于鉴权类（invalid_auth / not_authed / token_expired 等）
 *    按 auth fatal 处理，不无限重连。
 *
 * 协议依据：
 *   - Socket Mode 概述：https://api.slack.com/apis/socket-mode
 *   - apps.connections.open 方法与错误码：https://api.slack.com/methods/apps.connections.open
 *
 * 约束（见 CONTRACT.md）：没有凭据不发起任何外呼；鉴权失败为 fatal；不存储 Bot Token 明文；
 * 投递失败只计数不阻断主循环。适配器只做入站，出站发送走 platform-gateway。
 */
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'

export const ADAPTER_META = {
  id: 'slack',
  platform: 'slack',
  modes: ['slack-socket-mode'],
  implementedModes: ['slack-socket-mode'],
  label: 'Slack Socket Mode',
  kind: 'social',
  requiredEnv: [['SLACK_APP_TOKEN']],
  eventMap: {
    'slack.event.message': { native: 'message' },
    'slack.event.app_mention': { native: 'app_mention' },
    'slack.event.reaction_added': { native: 'reaction_added' },
    'slack.event.member_joined_channel': { native: 'member_joined_channel' },
  },
}

const DEFAULT_OPEN_URL = 'https://slack.com/api/apps.connections.open'

/** 鉴权 / 授权不可恢复的错误码（apps.connections.open 返回 ok:false 时识别）。 */
const AUTH_FATAL_ERRORS = new Set([
  'invalid_auth',
  'not_authed',
  'account_inactive',
  'token_expired',
  'token_revoked',
  'not_allowed_token_type',
  'access_denied',
  'no_permission',
  'missing_scope',
  'forbidden_team',
  'org_login_required',
])

export class SlackAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.appToken = ''
    this.botTokenPresent = false

    this.ws = null
    this.socketSerial = 0
    this.gatewayUrl = ''
    this.helloReceived = false
    this.pendingCloseReason = ''
  }

  // ---------- 凭据 / 配置 ----------

  checkCredentialRequirement() {
    const ref = this.profile?.connection?.tokenRef
    const refNames = ref ? secretEnvNames(ref) : []
    const envNames = [...new Set([...refNames, 'SLACK_APP_TOKEN'])]
    this.appToken = envNames.map((name) => this.env[name]).find(Boolean) || ''
    // Bot Token 仅用于出站 OpenAPI；入站适配器只记录是否存在，不落盘明文。
    this.botTokenPresent = Boolean(this.env.SLACK_BOT_TOKEN)

    if (!this.appToken) {
      return {
        ok: false,
        state: 'credentials_missing',
        missing: envNames,
        reason: `缺少 Slack App Token（${envNames.join(' / ')}，xapp- 开头）`,
      }
    }
    if (this.mode && this.mode !== 'slack-socket-mode') {
      return { ok: false, state: 'not_configured', reason: `模式 ${this.mode} 未实现，当前仅支持 slack-socket-mode` }
    }
    return { ok: true }
  }

  // ---------- 连接生命周期 ----------

  async _connect() {
    this.stopping = false
    this.abortController = new AbortController()
    this.helloReceived = false

    const wssUrl = await this.openConnection()
    this.gatewayUrl = wssUrl
    await this.openSocket(wssUrl)
  }

  /** POST apps.connections.open，换取一次性 WSS 地址。 */
  async openConnection() {
    const openUrl = this.profile?.connection?.endpoint || DEFAULT_OPEN_URL
    const res = await this.fetch(openUrl, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${this.appToken}`,
        'content-type': 'application/x-www-form-urlencoded',
      },
      body: '',
      signal: this.abortController?.signal,
    })

    if (res.status === 401 || res.status === 403) {
      throw new AdapterError('auth', `apps.connections.open 鉴权失败（HTTP ${res.status}）：App Token 无效或缺少 connections:write`, {
        fatal: true,
      })
    }

    let data
    try {
      data = await res.json()
    } catch {
      throw new AdapterError('protocol', 'apps.connections.open 返回非 JSON')
    }

    if (!data?.ok) {
      const code = data?.error || `http_${res.status}`
      this.log('error', `apps.connections.open 返回 ok:false，error=${code}`)
      if (AUTH_FATAL_ERRORS.has(code)) {
        throw new AdapterError('auth', `Slack 鉴权失败：${code}`, { fatal: true, detail: { code } })
      }
      if (code === 'ratelimited') {
        throw new AdapterError('rate_limit', `Slack 限流：${code}`)
      }
      throw new AdapterError(
        res.status >= 500 ? 'network' : 'protocol',
        `apps.connections.open 失败：${code}`,
        { detail: { code } },
      )
    }

    if (!data.url) throw new AdapterError('protocol', 'apps.connections.open 未返回 WebSocket url')
    return data.url
  }

  openSocket(url) {
    const serial = ++this.socketSerial
    return new Promise((resolve, reject) => {
      let settled = false
      const ws = new WebSocket(url)
      this.ws = ws

      const detach = () => {
        ws.removeEventListener('open', onOpen)
        ws.removeEventListener('error', onError)
        ws.removeEventListener('close', onClose)
        ws.removeEventListener('message', onMessage)
      }
      const onOpen = () => {
        settled = true
        resolve()
      }
      const onError = (ev) => {
        if (settled) return
        settled = true
        const msg = ev?.message || ev?.error?.message || 'WebSocket 错误'
        reject(new AdapterError('network', `Socket Mode WebSocket 错误：${msg}`))
      }
      const onClose = (ev) => {
        detach()
        this.handleSocketClose(ev, serial)
        if (!settled) {
          settled = true
          reject(new AdapterError('network', `Socket Mode 在握手前关闭 code=${ev?.code ?? '?'}`))
        }
      }
      const onMessage = (ev) => this.handleMessage(typeof ev?.data === 'string' ? ev.data : String(ev?.data ?? ''))

      ws.addEventListener('open', onOpen)
      ws.addEventListener('error', onError)
      ws.addEventListener('close', onClose)
      ws.addEventListener('message', onMessage)
    })
  }

  async _disconnect() {
    this.stopping = true
    try {
      this.abortController?.abort()
    } catch {
      /* noop */
    }
    this.closeSocket(1000, 'adapter stop')
    this.ws = null
  }

  // ---------- 帧处理 ----------

  handleMessage(raw) {
    let frame
    try {
      frame = JSON.parse(raw)
    } catch {
      this.fail('protocol', 'Socket Mode 消息非 JSON，已忽略')
      return
    }

    switch (frame?.type) {
      case 'hello':
        this.onHello(frame)
        break
      case 'disconnect':
        this.onDisconnect(frame)
        break
      default:
        if (frame?.envelope_id) this.onEnvelope(frame)
        else this.log('warn', `未处理的 Socket Mode 帧 type=${String(frame?.type)}`)
    }
  }

  onHello(frame) {
    this.helloReceived = true
    this.markConnected(`Socket Mode · num_connections=${frame?.num_connections || 1}`)
  }

  /**
   * 服务端要求刷新连接（warning / refresh_requested / link_disabled）：
   * 关闭当前 socket，由 close 事件统一走基座退避重连；重连时 _connect 会重新调用
   * apps.connections.open，不保留、不复用旧 WSS URL。
   */
  onDisconnect(frame) {
    const reason = frame?.reason || 'unknown'
    this.pendingCloseReason = reason
    this.log('warn', `收到 disconnect reason=${reason}，将重新换取连接地址`)
    this.closeSocket(1000, `disconnect:${reason}`)
  }

  onEnvelope(frame) {
    // 先 ack（3 秒超时要求），再做归一化与投递；本适配器不回业务响应体。
    this.sendAck(frame.envelope_id)

    if (frame.type !== 'events_api') {
      this.log('info', `非事件信封 type=${frame.type}（envelope_id=${frame.envelope_id}），仅 ack 不投递`)
      return
    }
    const payload = frame.payload || {}
    const event = payload.event
    if (!event?.type) {
      this.log('info', 'events_api 信封缺少 event，已忽略')
      return
    }

    const dedupKey =
      event.client_msg_id || payload.event_id || (event.channel && event.ts ? `${event.channel}:${event.ts}` : '')
    const at = Number(payload.event_time || event.event_ts || 0) * 1000 || undefined
    this.emit(event.type, event, { dedupKey, at }).catch((err) => {
      this.fail('delivery', `事件投递异常：${err?.message || err}`)
    })
  }

  handleSocketClose(ev, serial) {
    if (serial !== this.socketSerial) return
    this.ws = null
    const reason = this.pendingCloseReason || ev?.reason || ''
    this.pendingCloseReason = ''
    if (this.stopping) return
    const code = ev?.code ?? 1000
    this.handleFailure(
      new AdapterError('network', reason ? `Slack disconnect(${reason})，重新建立连接` : `Socket Mode 连接关闭 code=${code}`),
    )
  }

  // ---------- 出站帧 ----------

  send(payload) {
    if (!this.ws || this.ws.readyState !== 1) return false
    try {
      this.ws.send(JSON.stringify(payload))
      return true
    } catch (err) {
      this.log('warn', `发送 Socket Mode 帧失败：${err?.message || err}`)
      return false
    }
  }

  sendAck(envelopeId) {
    this.send({ envelope_id: envelopeId })
  }

  closeSocket(code, reason) {
    const ws = this.ws
    if (!ws) return
    try {
      ws.close(code, reason)
    } catch {
      /* noop */
    }
  }

  // ---------- 事件归一化 ----------

  normalize(nativeType, event) {
    if (!event) return null
    switch (nativeType) {
      case 'message':
        return this.normalizeMessage(event)
      case 'app_mention':
        return this.normalizeMention(event)
      case 'reaction_added':
        return this.normalizeReaction(event)
      case 'member_joined_channel':
        return this.normalizeMemberJoined(event)
      default:
        this.log('info', `未订阅的 Slack 事件 ${nativeType}，忽略`)
        return null
    }
  }

  normalizeMessage(msg) {
    // 跳过自家 bot 消息与系统消息（频道变更、附件回写等 subtype）。
    if (msg.bot_id || msg.subtype) {
      this.log('info', `跳过自家/系统消息 subtype=${msg.subtype || 'bot'} ts=${msg.ts || ''}`)
      return null
    }
    const channel = msg.channel || ''
    const isIm = msg.channel_type === 'im'
    const isGroup = !isIm && /^[CG]/.test(channel)
    return {
      kind: 'message',
      type: isIm ? 'c2c_message' : isGroup ? 'group_message' : 'c2c_message',
      text: msg.text || '',
      userId: msg.user || '',
      chatId: channel,
      groupId: isGroup ? channel : '',
      messageId: msg.client_msg_id || msg.ts || '',
      meta: {
        channelType: msg.channel_type || '',
        threadTs: msg.thread_ts || '',
        eventTs: msg.event_ts || '',
        botMessage: false,
      },
    }
  }

  normalizeMention(msg) {
    const text = String(msg.text || '').replace(/^\s*<@[^>]+>\s*/, '')
    const mentioned = String(msg.text || '').match(/<@([^>]+)>/)?.[1] || ''
    const channel = msg.channel || ''
    return {
      kind: 'message',
      type: 'mention',
      text,
      userId: msg.user || '',
      chatId: channel,
      messageId: msg.ts || msg.event_ts || '',
      meta: { mentionedUser: mentioned, channelType: msg.channel_type || '', eventTs: msg.event_ts || '' },
    }
  }

  normalizeReaction(msg) {
    const item = msg.item || {}
    return {
      kind: 'notice',
      type: 'reaction',
      text: msg.reaction ? `:${msg.reaction}:` : '',
      userId: msg.user || '',
      chatId: item.channel || '',
      messageId: item.ts || '',
      meta: { reaction: msg.reaction || '', item: { channel: item.channel || '', ts: item.ts || '' } },
    }
  }

  normalizeMemberJoined(msg) {
    const channel = msg.channel || ''
    return {
      kind: 'notice',
      type: 'member_joined',
      userId: msg.user || '',
      chatId: channel,
      messageId: `${channel}:${msg.user || ''}`,
      meta: { channelType: msg.channel_type || '', inviter: msg.inviter || '', team: msg.team || '' },
    }
  }
}

export function createAdapter(ctx) {
  return new SlackAdapter(ctx)
}
