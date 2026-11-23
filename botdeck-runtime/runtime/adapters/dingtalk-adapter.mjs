/**
 * 钉钉 Stream Mode 适配器（dingtalk-stream 模式）。
 *
 * 协议要点（与钉钉开放平台 / 官方 Python SDK 对齐）：
 * 1. POST https://api.dingtalk.com/v1.0/gateway/connections/open，JSON body：
 *    { clientId, clientSecret, localIp, subscriptions: [{type:'EVENT',topic:'*'},
 *      {type:'CALLBACK',topic:'/v1.0/im/bot/messages/get'}], ua }
 *    返回 `{ endpoint, ticket }`（部分版本嵌套在 `data` 里，两种结构都兼容）。
 *    ticket 有效期 90 秒、只能建一条连接，重连必须重新 open 换新 endpoint+ticket。
 * 2. WSS：`endpoint + '?ticket=' + encodeURIComponent(ticket)`。
 * 3. 帧结构：`{ specVersion:'1.0', type:'SYSTEM'|'EVENT'|'CALLBACK',
 *    headers:{ topic, messageId, contentType, time, ... }, data: <JSON 字符串> }`。
 *    - SYSTEM topic=ping：回 pong ack，data 原样带回 opaque；topic=disconnect：不回 ack，等待服务端断开后重连。
 *    - EVENT / CALLBACK：必须回 ack
 *      `{ code:200, headers:{ messageId, contentType:'application/json' }, message:'OK', data: JSON.stringify({}) }`。
 * 4. 机器人消息 topic：`/v1.0/im/bot/messages/get`；单聊/群聊由 conversationType 区分（1=单聊，2=群聊）。
 *    官方 Stream 协议中没有独立的群消息 topic，群消息与单聊共用该 topic。
 *
 * 协议依据：
 *   - Stream 协议描述（开发者百科）：https://open-dingtalk.github.io/developerpedia/docs/learn/stream/protocol/
 *   - 官方文档：https://open.dingtalk.com/document/orgapp/stream
 *   - 官方 Python SDK（frames.py / stream.py）：https://github.com/open-dingtalk/dingtalk-stream-sdk-python
 *
 * 约束（见 CONTRACT.md）：没有凭据不发起任何外呼；鉴权失败为 fatal；投递失败只计数不阻断主循环。
 * 适配器只做入站，出站发送走 platform-gateway（sessionWebhook 仅记录在 meta 中）。
 */
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'

export const ADAPTER_META = {
  id: 'dingtalk',
  platform: 'dingtalk',
  modes: ['dingtalk-stream'],
  implementedModes: ['dingtalk-stream'],
  label: '钉钉 Stream Mode',
  kind: 'social',
  requiredEnv: [['DINGTALK_CLIENT_ID', 'DINGTALK_CLIENT_SECRET']],
  eventMap: {
    'dingtalk.event.bot_message': { native: '/v1.0/im/bot/messages/get' },
    'dingtalk.event.chat_message': { native: '/v1.0/im/bot/messages/get' },
  },
}

const DEFAULT_OPEN_URL = 'https://api.dingtalk.com/v1.0/gateway/connections/open'
export const BOT_MESSAGE_TOPIC = '/v1.0/im/bot/messages/get'
export const CARD_CALLBACK_TOPIC = '/v1.0/card/instances/callback'

/** 解码帧 data：官方为 JSON 字符串；兼容个别实现里 base64 包裹的 JSON 字符串。 */
function decodeFrameData(data) {
  if (data == null) return {}
  if (typeof data === 'object') return data
  const text = String(data)
  if (!text) return {}
  try {
    return JSON.parse(text)
  } catch {
    try {
      const decoded = Buffer.from(text, 'base64').toString('utf8')
      return JSON.parse(decoded)
    } catch {
      return null
    }
  }
}

export class DingTalkAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.clientId = ''
    this.clientSecret = ''

    this.ws = null
    this.socketSerial = 0
    this.endpoint = ''
    this.ticket = ''

    this.watchdogTimer = null
    this.lastFrameAt = 0
    this.pendingCloseReason = ''
  }

  // ---------- 凭据 / 配置 ----------

  checkCredentialRequirement() {
    const secretRef = this.profile?.connection?.secretRef
    const secretNames = secretRef ? secretEnvNames(secretRef) : []
    const idNames = [...new Set(['DINGTALK_CLIENT_ID', ...secretNames])]
    const secretEnvNames_ = [...new Set(['DINGTALK_CLIENT_SECRET', ...secretNames])]

    this.clientId =
      this.env.DINGTALK_CLIENT_ID || this.profile?.connection?.appId || secretNames.map((n) => this.env[n]).find(Boolean) || ''
    this.clientSecret = this.env.DINGTALK_CLIENT_SECRET || secretNames.map((n) => this.env[n]).find(Boolean) || ''

    const missing = []
    if (!this.clientId) missing.push(...idNames)
    if (!this.clientSecret) missing.push(...secretEnvNames_)
    if (missing.length) {
      return {
        ok: false,
        state: 'credentials_missing',
        missing: [...new Set(missing)],
        reason: `缺少钉钉凭据（${[...new Set([...idNames, ...secretEnvNames_])].join(' / ')}）`,
      }
    }
    if (this.mode && this.mode !== 'dingtalk-stream') {
      return { ok: false, state: 'not_configured', reason: `模式 ${this.mode} 未实现，当前仅支持 dingtalk-stream` }
    }
    return { ok: true }
  }

  // ---------- 连接生命周期 ----------

  async _connect() {
    this.stopping = false
    this.abortController = new AbortController()

    const { endpoint, ticket } = await this.openConnection()
    this.endpoint = endpoint
    this.ticket = ticket

    const url = `${endpoint}?ticket=${encodeURIComponent(ticket)}`
    await this.openSocket(url)
    // 钉钉 Stream 握手成功即视为已连接（协议无 hello 帧）；后续以服务端 ping / 业务帧保活。
    this.markConnected('Stream 长连接已建立')
    this.resetWatchdog()
  }

  /** POST connections/open，换取 endpoint 与一次性 ticket。 */
  async openConnection() {
    const openUrl = this.profile?.connection?.endpoint || DEFAULT_OPEN_URL
    const body = {
      clientId: this.clientId,
      clientSecret: this.clientSecret,
      localIp: '127.0.0.1',
      subscriptions: [
        { type: 'EVENT', topic: '*' },
        { type: 'CALLBACK', topic: BOT_MESSAGE_TOPIC },
      ],
      ua: 'botdeck/1.0',
    }
    const res = await this.fetch(openUrl, {
      method: 'POST',
      headers: { 'content-type': 'application/json', accept: 'application/json' },
      body: JSON.stringify(body),
      signal: this.abortController?.signal,
    })

    if (res.status === 401 || res.status === 403) {
      throw new AdapterError('auth', `connections/open 鉴权失败（HTTP ${res.status}）：ClientID / ClientSecret 无效`, { fatal: true })
    }

    let data
    try {
      data = await res.json()
    } catch {
      throw new AdapterError('protocol', 'connections/open 返回非 JSON')
    }

    const wrapped = data?.data && typeof data.data === 'object' ? data.data : {}
    const endpoint = data.endpoint || wrapped.endpoint || ''
    const ticket = data.ticket || wrapped.ticket || ''
    if (!res.ok || !endpoint || !ticket) {
      const code = data?.code || data?.error?.code || `http_${res.status}`
      if (res.status === 400 && /invalid|app|secret|credential/i.test(String(data?.message || data?.error || ''))) {
        throw new AdapterError('auth', `钉钉凭据不被接受：${code}`, { fatal: true, detail: { code } })
      }
      throw new AdapterError(
        res.status >= 500 ? 'network' : 'protocol',
        `connections/open 失败：${code}`,
        { detail: { code, message: String(data?.message || data?.error || '').slice(0, 200) } },
      )
    }
    return { endpoint, ticket }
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
        reject(new AdapterError('network', `Stream WebSocket 错误：${msg}`))
      }
      const onClose = (ev) => {
        detach()
        this.handleSocketClose(ev, serial)
        if (!settled) {
          settled = true
          reject(new AdapterError('network', `Stream 在握手前关闭 code=${ev?.code ?? '?'}`))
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
    this.clearWatchdog()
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
    this.resetWatchdog()
    let frame
    try {
      frame = JSON.parse(raw)
    } catch {
      this.fail('protocol', 'Stream 消息非 JSON，已忽略')
      return
    }

    const headers = frame.headers || frame.header || {}
    const topic = headers.topic || ''
    const messageId = headers.messageId || ''
    const dataObj = decodeFrameData(frame.data)
    if (dataObj === null) {
      this.fail('protocol', `帧 data 解析失败 topic=${topic} messageId=${messageId}`)
      // 仍按协议 ack，避免服务端反复重推无法解析的帧。
      this.sendAck(messageId, {})
      return
    }

    switch (frame.type) {
      case 'SYSTEM':
        this.onSystem(topic, headers, dataObj)
        break
      case 'EVENT':
      case 'CALLBACK':
        this.onBusinessFrame(frame.type, topic, headers, dataObj)
        break
      default:
        this.log('warn', `未处理的 Stream 帧 type=${String(frame.type)} topic=${topic}`)
    }
  }

  onSystem(topic, headers, dataObj) {
    const messageId = headers.messageId || ''
    if (topic === 'ping') {
      // pong：data 原样带回 opaque。
      this.sendAck(messageId, { opaque: dataObj?.opaque ?? '' })
      return
    }
    if (topic === 'disconnect') {
      this.pendingCloseReason = dataObj?.reason || 'server disconnect'
      this.log('warn', `收到 SYSTEM disconnect，data=${JSON.stringify(dataObj)}，等待重连`)
      this.closeSocket(1000, 'stream disconnect')
      return
    }
    this.log('info', `未识别的 SYSTEM topic=${topic}，回空 ack`)
    this.sendAck(messageId, {})
  }

  onBusinessFrame(frameType, topic, headers, dataObj) {
    // 先 ack（3 秒内），再做归一化与投递。
    this.sendAck(headers.messageId || '', {})

    const at = Number(headers.time || 0) || undefined
    const wrapped = { data: dataObj, headers: { ...headers, topic, frameType } }

    if (topic === BOT_MESSAGE_TOPIC) {
      this.emit('bot_message', wrapped, { dedupKey: headers.messageId || '', at }).catch((err) => {
        this.fail('delivery', `事件投递异常：${err?.message || err}`)
      })
      return
    }
    if (topic === CARD_CALLBACK_TOPIC) {
      this.emit('card_callback', wrapped, { dedupKey: headers.messageId || '', at }).catch((err) => {
        this.fail('delivery', `卡片回调投递异常：${err?.message || err}`)
      })
      return
    }
    // 其它 topic（含 EVENT 事件订阅、未知回调）归一化为 notice；不丢帧。
    this.log('info', `未专门建模的 topic=${topic}（type=${frameType}），按 notice 投递`)
    this.emit('unknown_topic', wrapped, { dedupKey: headers.messageId || '', at }).catch((err) => {
      this.fail('delivery', `事件投递异常：${err?.message || err}`)
    })
  }

  handleSocketClose(ev, serial) {
    if (serial !== this.socketSerial) return
    this.clearWatchdog()
    this.ws = null
    const reason = this.pendingCloseReason || ev?.reason || ''
    this.pendingCloseReason = ''
    if (this.stopping) return
    const code = ev?.code ?? 1000
    this.handleFailure(
      new AdapterError('network', reason ? `钉钉 disconnect(${reason})，重新换取 endpoint+ticket` : `Stream 连接关闭 code=${code}`),
    )
  }

  // ---------- 保活看门狗 ----------

  resetWatchdog() {
    this.lastFrameAt = Date.now()
    this.clearWatchdog()
    const period = Number(this.timing.heartbeatMs) || 30_000
    this.watchdogTimer = setTimeout(() => {
      if (this.stopping) return
      this.log('warn', `心跳超时（${period}ms 未收到帧），判定僵尸连接，主动重连`)
      this.closeSocket(1000, 'heartbeat timeout')
      this.ws = null
      this.handleFailure(new AdapterError('network', 'Stream 心跳超时，重新建立连接'))
    }, period)
    this.watchdogTimer.unref?.()
  }

  clearWatchdog() {
    if (this.watchdogTimer) {
      clearTimeout(this.watchdogTimer)
      this.watchdogTimer = null
    }
  }

  // ---------- 出站帧 ----------

  send(payload) {
    if (!this.ws || this.ws.readyState !== 1) return false
    try {
      this.ws.send(JSON.stringify(payload))
      return true
    } catch (err) {
      this.log('warn', `发送 Stream 帧失败：${err?.message || err}`)
      return false
    }
  }

  /**
   * 业务 ack：`{ code, headers:{messageId, contentType}, message, data: JSON 字符串 }`。
   * 官方 SDK 的 data 为 JSON.stringify 后的字符串（不是 base64），此处与官方实现保持一致。
   */
  sendAck(messageId, data) {
    this.send({
      code: 200,
      headers: { messageId: messageId || '', contentType: 'application/json' },
      message: 'OK',
      data: JSON.stringify(data ?? {}),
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

  normalize(nativeType, wrapped) {
    const data = wrapped?.data || {}
    const headers = wrapped?.headers || {}
    if (nativeType === 'bot_message') return this.normalizeBotMessage(data, headers)
    if (nativeType === 'card_callback') {
      return {
        kind: 'interaction',
        type: 'callback',
        text: '',
        chatId: data.conversationId || '',
        messageId: data.msgId || headers.messageId || '',
        meta: { topic: headers.topic || '', cardData: data },
      }
    }
    // 未知 topic / EVENT：归一化为 notice。
    return {
      kind: 'notice',
      type: headers.eventType || 'callback',
      text: '',
      chatId: data.conversationId || '',
      messageId: headers.messageId || '',
      meta: { topic: headers.topic || '', eventType: headers.eventType || '', data },
    }
  }

  normalizeBotMessage(data, headers) {
    const conversationType = String(data.conversationType || '')
    const isGroup = conversationType === '2'
    const text = data.text?.content || data.content || ''
    return {
      kind: 'message',
      type: isGroup ? 'group_message' : 'c2c_message',
      text,
      userId: data.senderStaffId || data.senderId || '',
      userName: data.senderNick || '',
      chatId: data.conversationId || '',
      groupId: isGroup ? data.conversationId || '' : '',
      messageId: data.msgId || '',
      meta: {
        topic: headers.topic || BOT_MESSAGE_TOPIC,
        conversationType,
        conversationTitle: data.conversationTitle || '',
        msgtype: data.msgtype || '',
        robotCode: data.robotCode || '',
        isInAtList: Boolean(data.isInAtList),
        sessionWebhook: data.sessionWebhook || '',
        sessionWebhookExpiredTime: data.sessionWebhookExpiredTime || 0,
      },
    }
  }
}

export function createAdapter(ctx) {
  return new DingTalkAdapter(ctx)
}
