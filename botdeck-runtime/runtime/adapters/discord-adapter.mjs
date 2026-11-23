/**
 * Discord Bot API v10 Gateway 适配器（discord-gateway 模式）。
 *
 * 真实走 Gateway 握手状态机：
 *   GET /gateway/bot 取 WSS 地址 -> op 10 Hello -> op 2 Identify / op 6 Resume
 *   -> op 0 READY（存 session_id / resume_gateway_url）-> 周期性 op 1 心跳 + op 11 ACK
 *   -> op 7 Reconnect / op 9 Invalid Session / 断线 Resume 回落 Identify。
 *
 * 协议依据：
 *   - Gateway 概述与 op 码：https://discord.com/developers/docs/events/gateway
 *   - Gateway Intents 位值：https://discord.com/developers/docs/events/gateway#gateway-intents
 *   - 关闭码：https://discord.com/developers/docs/events/gateway#disconnections
 *   - 鉴权：https://discord.com/developers/docs/reference#authentication
 *
 * 约束（见 CONTRACT.md）：没有凭据不发起任何外呼；鉴权失败为 fatal，不无限重连；
 * 不存储 interaction token 明文；投递失败只计数不阻断主循环。
 */
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'

export const ADAPTER_META = {
  id: 'discord',
  platform: 'discord',
  modes: ['discord-gateway'],
  implementedModes: ['discord-gateway'],
  label: 'Discord Gateway',
  requiredEnv: [['DISCORD_BOT_TOKEN']],
  eventMap: {
    'discord.event.MESSAGE_CREATE': { native: 'MESSAGE_CREATE' },
    'discord.event.INTERACTION_CREATE': { native: 'INTERACTION_CREATE' },
    'discord.event.GUILD_MEMBER_ADD': { native: 'GUILD_MEMBER_ADD' },
    // MESSAGE_CONTENT 是特权 intent（非独立事件）：位值 1<<15，决定能否读到消息 content；
    // 未在开发者后台开启时，MESSAGE_CREATE.content 会为空。
    'discord.event.MESSAGE_CONTENT': { native: 'MESSAGE_CONTENT', kind: 'intent', intent: 1 << 15 },
  },
}

const REST_BASE = 'https://discord.com/api/v10'

/**
 * Gateway Intents 位值（v10）。
 * 文档：https://discord.com/developers/docs/events/gateway#gateway-intents
 */
export const INTENT_BITS = {
  GUILDS: 1 << 0, // 1
  GUILD_MEMBERS: 1 << 1, // 2  特权 intent
  GUILD_MESSAGES: 1 << 9, // 512
  DIRECT_MESSAGES: 1 << 12, // 4096
  MESSAGE_CONTENT: 1 << 15, // 32768  特权 intent
}

/** 鉴权 / 会话不可恢复的关闭码：fatal，不再重连。 */
const AUTH_CLOSE_CODES = new Set([4004, 4010, 4011, 4012, 4013, 4014])

/** 计算 Identify 携带的 intents 位掩码。 */
export function computeIntents() {
  return (
    INTENT_BITS.GUILDS |
    INTENT_BITS.GUILD_MEMBERS |
    INTENT_BITS.GUILD_MESSAGES |
    INTENT_BITS.DIRECT_MESSAGES |
    INTENT_BITS.MESSAGE_CONTENT
  )
}

function withGatewayQuery(rawUrl) {
  const url = new URL(rawUrl)
  url.searchParams.set('v', '10')
  url.searchParams.set('encoding', 'json')
  return url.toString()
}

export class DiscordAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.token = ''
    this.appId = ''
    this.intents = computeIntents()

    this.ws = null
    this.socketSerial = 0
    this.gatewayUrl = ''
    this.sessionId = ''
    this.resumeUrl = ''
    this.seq = null
    this.botUserId = ''

    this.heartbeatTimer = null
    this.heartbeatGeneration = 0
    this.heartbeatAckPending = 0
    this.lastAckAt = 0
    this.helloReceived = false
  }

  // ---------- 凭据 / 配置 ----------

  checkCredentialRequirement() {
    const ref = this.profile?.connection?.tokenRef
    const refNames = ref ? secretEnvNames(ref) : []
    const envNames = [...new Set([...refNames, 'DISCORD_BOT_TOKEN'])]
    this.token = envNames.map((name) => this.env[name]).find(Boolean) || ''
    this.appId = this.profile?.connection?.appId || this.env.DISCORD_APPLICATION_ID || ''

    if (!this.token) {
      return {
        ok: false,
        state: 'credentials_missing',
        missing: envNames,
        reason: `缺少 Discord Bot Token（${envNames.join(' / ')}）`,
      }
    }
    if (this.mode && this.mode !== 'discord-gateway') {
      return { ok: false, state: 'not_configured', reason: `模式 ${this.mode} 未实现，当前仅支持 discord-gateway` }
    }
    return { ok: true }
  }

  // ---------- 连接生命周期 ----------

  async _connect() {
    this.stopping = false
    this.abortController = new AbortController()
    this.clearHeartbeat()
    this.heartbeatAckPending = 0
    this.helloReceived = false

    const endpoint = this.profile?.connection?.endpoint || ''
    let gatewayUrl
    if (/^wss?:\/\//i.test(endpoint)) {
      gatewayUrl = endpoint
    } else {
      gatewayUrl = await this.fetchBotGateway()
    }
    // 断线恢复优先连 resume_gateway_url（会话仍在时）。
    if (this.sessionId && this.resumeUrl) gatewayUrl = this.resumeUrl

    this.gatewayUrl = withGatewayQuery(gatewayUrl)
    await this.openSocket(this.gatewayUrl)
  }

  /** GET /gateway/bot：取 WSS 地址、shards、session 限额。 */
  async fetchBotGateway() {
    const res = await this.fetch(`${REST_BASE}/gateway/bot`, {
      headers: { authorization: `Bot ${this.token}` },
      signal: this.abortController?.signal,
    })
    if (res.status === 401 || res.status === 403) {
      throw new AdapterError('auth', `Discord /gateway/bot 鉴权失败（HTTP ${res.status}）：Bot Token 无效`, { fatal: true })
    }
    if (!res.ok) {
      throw new AdapterError(
        res.status >= 500 ? 'network' : 'protocol',
        `GET /gateway/bot 失败 HTTP ${res.status}`,
      )
    }
    let data
    try {
      data = await res.json()
    } catch {
      throw new AdapterError('protocol', '/gateway/bot 返回非 JSON')
    }
    if (!data?.url) throw new AdapterError('protocol', '/gateway/bot 未返回 gateway url')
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
        reject(new AdapterError('network', `Gateway WebSocket 错误：${msg}`))
      }
      const onClose = (ev) => {
        detach()
        this.handleSocketClose(ev, serial)
        if (!settled) {
          settled = true
          reject(new AdapterError('network', `Gateway 在握手前关闭 code=${ev?.code ?? '?'}`))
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
    this.clearHeartbeat()
    try {
      this.abortController?.abort()
    } catch {
      /* noop */
    }
    this.closeSocket(1000, 'adapter stop')
    this.ws = null
  }

  // ---------- Gateway 帧处理 ----------

  handleMessage(raw) {
    let frame
    try {
      frame = JSON.parse(raw)
    } catch {
      this.fail('protocol', 'Gateway 消息非 JSON，已忽略')
      return
    }
    const { op, d, s, t } = frame || {}
    if (s !== null && s !== undefined) this.seq = s

    switch (op) {
      case 10: // Hello
        this.onHello(d)
        break
      case 11: // Heartbeat ACK
        this.onHeartbeatAck()
        break
      case 1: // Heartbeat (server 主动要求)
        this.sendHeartbeat()
        break
      case 0: // Dispatch
        this.onDispatch(t, d)
        break
      case 7: // Reconnect
        this.onOp7Reconnect()
        break
      case 9: // Invalid Session
        this.onInvalidSession(d)
        break
      default:
        this.log('warn', `未处理的 Gateway op=${op}`)
    }
  }

  onHello(d) {
    this.helloReceived = true
    this.heartbeatAckPending = 0
    const interval = Number(d?.heartbeat_interval) || this.timing.heartbeatMs
    this.startHeartbeat(interval)
    this.sendHeartbeat()
    if (this.sessionId) this.sendResume()
    else this.sendIdentify()
  }

  onDispatch(type, d) {
    switch (type) {
      case 'READY':
        this.sessionId = d?.session_id || ''
        this.resumeUrl = d?.resume_gateway_url || ''
        this.botUserId = d?.user?.id || ''
        this.markConnected(`READY · session ${this.sessionId || '-'}`)
        break
      case 'RESUMED':
        this.markConnected('RESUMED · 会话已恢复')
        break
      case 'MESSAGE_CREATE':
      case 'INTERACTION_CREATE':
      case 'GUILD_MEMBER_ADD':
        this.emit(type, d, { dedupKey: d?.id }).catch((err) => {
          this.fail('delivery', `事件投递异常：${err?.message || err}`)
        })
        break
      default:
        this.log('info', `未订阅的 dispatch ${type}，忽略`)
    }
  }

  onOp7Reconnect() {
    this.log('warn', '收到 op 7 Reconnect，准备重连（保留会话尝试 Resume）')
    this.closeSocket(4000, 'op 7 reconnect')
  }

  onInvalidSession(d) {
    if (d === false) {
      this.sessionId = ''
      this.resumeUrl = ''
      this.log('warn', 'op 9 Invalid Session(d=false)：清除会话，重连后重新 Identify')
    } else {
      this.log('warn', 'op 9 Invalid Session(d=true)：保留会话，重连后尝试 Resume')
    }
    this.closeSocket(4000, 'invalid session')
  }

  handleSocketClose(ev, serial) {
    if (serial !== this.socketSerial) return
    this.clearHeartbeat()
    this.ws = null
    if (this.stopping) return

    const code = ev?.code ?? 1000
    if (AUTH_CLOSE_CODES.has(code)) {
      this.handleFailure(
        new AdapterError('auth', `Discord 关闭码 ${code}：鉴权失败或会话/intent 不被允许（不重连）`, { fatal: true }),
      )
      return
    }
    const reason = ev?.reason ? ` reason=${ev.reason}` : ''
    this.handleFailure(new AdapterError('network', `Gateway 连接关闭 code=${code}${reason}`))
  }

  // ---------- 心跳 ----------

  startHeartbeat(interval) {
    this.clearHeartbeat()
    const gen = ++this.heartbeatGeneration
    const period = Math.max(20, interval)
    const loop = () => {
      if (this.stopping || gen !== this.heartbeatGeneration) return
      this.sendHeartbeat()
      this.heartbeatTimer = setTimeout(loop, period)
      this.heartbeatTimer.unref?.()
    }
    this.heartbeatTimer = setTimeout(loop, period)
    this.heartbeatTimer.unref?.()
  }

  clearHeartbeat() {
    this.heartbeatGeneration += 1
    if (this.heartbeatTimer) {
      clearTimeout(this.heartbeatTimer)
      this.heartbeatTimer = null
    }
  }

  sendHeartbeat() {
    if (!this.helloReceived || !this.ws || this.ws.readyState !== 1) return
    this.heartbeatAckPending += 1
    this.send({ op: 1, d: this.seq })
    // 连续两次心跳无 ACK：判定僵尸连接，主动断开走重连。
    if (this.heartbeatAckPending >= 2) {
      this.log('warn', '连续两次心跳未收到 ACK，判定僵尸连接，主动重连')
      this.closeSocket(4000, 'zombie heartbeat')
    }
  }

  onHeartbeatAck() {
    this.heartbeatAckPending = 0
    this.lastAckAt = Date.now()
  }

  // ---------- 出站帧 ----------

  send(payload) {
    if (!this.ws || this.ws.readyState !== 1) return false
    try {
      this.ws.send(JSON.stringify(payload))
      return true
    } catch (err) {
      this.log('warn', `发送 Gateway 帧失败：${err?.message || err}`)
      return false
    }
  }

  sendIdentify() {
    this.send({
      op: 2,
      d: {
        token: this.token,
        intents: this.intents,
        properties: { os: 'linux', browser: 'botdeck', device: 'botdeck' },
      },
    })
  }

  sendResume() {
    this.send({
      op: 6,
      d: { token: this.token, session_id: this.sessionId, seq: this.seq },
    })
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

  normalize(nativeType, payload) {
    if (!payload) return null
    if (nativeType === 'MESSAGE_CREATE') return this.normalizeMessage(payload)
    if (nativeType === 'INTERACTION_CREATE') return this.normalizeInteraction(payload)
    if (nativeType === 'GUILD_MEMBER_ADD') return this.normalizeMemberAdd(payload)
    return null
  }

  normalizeMessage(msg) {
    const author = msg.author || {}
    if (author.bot) {
      this.log('info', `跳过 bot 消息 ${msg.id || ''}`)
      return null
    }
    const isGroup = Boolean(msg.guild_id)
    return {
      kind: 'message',
      type: isGroup ? 'group_message' : 'c2c_message',
      text: msg.content || '',
      userId: author.id,
      userName: author.username || author.global_name || '',
      groupId: isGroup ? msg.guild_id : '',
      chatId: msg.channel_id,
      messageId: msg.id,
      meta: {
        channelId: msg.channel_id || '',
        guildId: msg.guild_id || '',
        authorUsername: author.username || '',
        hasAttachments: Array.isArray(msg.attachments) && msg.attachments.length > 0,
        hasEmbeds: Array.isArray(msg.embeds) && msg.embeds.length > 0,
        messageType: msg.type,
      },
    }
  }

  normalizeInteraction(inv) {
    const invoker = inv.member?.user || inv.user || {}
    // interaction token 不落盘明文：先记录是否存在，再从原生载荷中删除。
    const hasToken = Boolean(inv.token)
    delete inv.token
    return {
      kind: 'interaction',
      type: 'interaction',
      text: inv.data?.name || '',
      userId: invoker.id,
      userName: invoker.username || invoker.global_name || '',
      groupId: inv.guild_id || '',
      chatId: inv.channel_id || '',
      messageId: inv.id,
      meta: {
        interactionId: inv.id,
        interactionType: inv.type,
        commandName: inv.data?.name || '',
        hasToken,
      },
    }
  }

  normalizeMemberAdd(payload) {
    const user = payload.user || {}
    return {
      kind: 'notice',
      type: 'member_added',
      userId: user.id,
      userName: user.username || user.global_name || '',
      groupId: payload.guild_id || '',
      chatId: payload.guild_id || '',
      messageId: user.id,
      meta: {
        nickname: payload.nick || '',
        roles: Array.isArray(payload.roles) ? payload.roles : [],
      },
    }
  }
}

export function createAdapter(ctx) {
  return new DiscordAdapter(ctx)
}
