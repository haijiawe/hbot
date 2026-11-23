/**
 * 飞书事件订阅适配器（Webhook 回调）。
 *
 * 协议要点（与飞书开放平台「将回调发送至开发者服务器」文档对齐）：
 * - 入站：HTTP POST 到可配置路径（默认 /feishu/events），默认只监听 127.0.0.1。
 * - URL 验证：body {type:'url_verification', challenge, token}，校验 Verification Token，
 *   原样返回 {challenge}；加密场景下先解密再校验。
 * - 签名：X-Lark-Signature = sha256(timestamp + nonce + encrypt_key + rawBody) hex，
 *   用 timingSafeEqual 比对；timestamp/nonce 取自 X-Lark-Request-Timestamp / X-Lark-Request-Nonce。
 * - 解密：body.encrypt 为 base64；AES-256-CBC，key = sha256(encrypt_key) 的 32 字节，
 *   IV = base64 解码后前 16 字节，PKCS7 去填充，得到事件 JSON。解密失败按 auth 错误处理，
 *   绝不静默通过。
 * - 验签解密通过后立即 200 {} 快速 ACK，事件异步归一化投递。
 *
 * 长连接（feishu-long-connection）：官方为 WSS + pbbp2 protobuf 帧（握手/心跳/ data 帧），
 * 当前未实现该帧协议；启动时返回明确的 not_configured 原因，不监听端口、不发起外呼。
 */
import http from 'node:http'
import crypto from 'node:crypto'
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'
import { decodePbbp2Frame, encodePbbp2Frame, frameType, headerValue } from './feishu-frame.mjs'

export const ADAPTER_META = {
  id: 'feishu',
  platform: 'feishu',
  modes: ['feishu-long-connection', 'feishu-webhook'],
  implementedModes: ['feishu-long-connection', 'feishu-webhook'],
  label: '飞书事件订阅（长连接 / Webhook）',
  requiredEnv: [['FEISHU_VERIFICATION_TOKEN'], ['FEISHU_ENCRYPT_KEY']],
  eventMap: {
    'feishu.event.im.message.receive_v1': { native: 'im.message.receive_v1' },
    'feishu.event.im.message.reaction.created_v1': { native: 'im.message.reaction.created_v1' },
    'feishu.event.im.chat.member.user.added_v1': { native: 'im.chat.member.user.added_v1' },
    'feishu.event.im.chat.disbanded_v1': { native: 'im.chat.disbanded_v1' },
  },
}

const DEFAULT_PORT = 7101
const DEFAULT_PATH = '/feishu/events'
const LONG_ENDPOINT = 'https://open.feishu.cn/callback/ws/endpoint'
const MAX_BODY_BYTES = 1024 * 1024
const AUTH_CLOSE_CODES = new Set([4001, 4003, 4401, 4403])

/** 计算飞书回调签名：sha256(timestamp + nonce + encrypt_key + rawBody) */
export function feishuSignature(timestamp, nonce, encryptKey, rawBody) {
  return crypto
    .createHash('sha256')
    .update(`${timestamp}${nonce}${encryptKey}${rawBody}`, 'utf8')
    .digest('hex')
}

/** 常量时间比对签名 */
function safeEqualHex(expected, actual) {
  if (!expected || !actual) return false
  const a = Buffer.from(expected, 'utf8')
  const b = Buffer.from(actual, 'utf8')
  return a.length === b.length && crypto.timingSafeEqual(a, b)
}

/**
 * 解密飞书加密回调。
 * @param {string} encryptKey 应用 Encrypt Key（明文）
 * @param {string} encryptB64 body.encrypt 的 base64 字符串
 * @returns {object} 解密后的事件 JSON
 */
export function decryptFeishuEvent(encryptKey, encryptB64) {
  if (!encryptKey) throw new AdapterError('auth', '缺少飞书 Encrypt Key，无法解密回调')
  const key = crypto.createHash('sha256').update(encryptKey, 'utf8').digest() // 32 字节
  const data = Buffer.from(String(encryptB64 || ''), 'base64')
  if (data.length < 32) throw new AdapterError('auth', '飞书密文长度不足，解密失败')
  const iv = data.subarray(0, 16)
  const ciphertext = data.subarray(16)
  let plain
  try {
    const decipher = crypto.createDecipheriv('aes-256-cbc', key, iv)
    decipher.setAutoPadding(false)
    plain = Buffer.concat([decipher.update(ciphertext), decipher.final()])
  } catch {
    throw new AdapterError('auth', '飞书 AES 解密失败（密文被篡改或 Encrypt Key 不匹配）')
  }
  const pad = plain.length ? plain[plain.length - 1] : 0
  if (pad < 1 || pad > 16 || pad > plain.length) {
    throw new AdapterError('auth', '飞书 PKCS7 填充非法，解密失败')
  }
  plain = plain.subarray(0, plain.length - pad)
  try {
    return JSON.parse(plain.toString('utf8'))
  } catch {
    throw new AdapterError('protocol', '飞书解密结果不是合法 JSON')
  }
}

/** 从飞书消息体里提取可读文本（text / post） */
function extractFeishuText(message) {
  if (!message?.content) return ''
  let parsed
  try {
    parsed = JSON.parse(message.content)
  } catch {
    return String(message.content)
  }
  if (message.message_type === 'post') {
    const lang = parsed.zh_cn || parsed.en_us || Object.values(parsed)[0] || {}
    const parts = [lang.title || '']
    for (const row of lang.content || []) {
      for (const seg of row || []) parts.push(seg.text || seg.href || '')
    }
    return parts.filter(Boolean).join(' ')
  }
  return parsed.text || ''
}

const NOTICE_TYPES = {
  'im.message.reaction.created_v1': 'reaction_added',
  'im.chat.member.user.added_v1': 'member_added',
  'im.chat.disbanded_v1': 'chat_disbanded',
}

export class FeishuAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.server = null
    this.verificationToken = ''
    this.encryptKey = ''
    this.appId = ''
    this.appSecret = ''
    this.longEndpoint = this.env.FEISHU_LONG_CONNECTION_ENDPOINT || LONG_ENDPOINT
    this.ws = null
    this.pingTimer = null
    this.pingIntervalMs = 120_000
    this.serviceId = 0
    this.fragments = new Map()
    this.longCloseHandled = false
    this.callbackHost = this.env.FEISHU_CALLBACK_HOST || '127.0.0.1'
    const profilePort = this.profile?.connection?.callbackPort
    this.callbackPort =
      profilePort != null ? Number(profilePort) : Number(this.env.FEISHU_CALLBACK_PORT) || DEFAULT_PORT
    this.callbackPath = this.profile?.connection?.callbackPath || this.env.FEISHU_CALLBACK_PATH || DEFAULT_PATH
  }

  resolveCredential(names, directEnv) {
    const ordered = [...new Set([directEnv, ...names].filter(Boolean))]
    for (const name of ordered) {
      const value = this.env[name]
      if (value) return value
    }
    return ''
  }

  checkCredentialRequirement() {
    if (this.mode === 'feishu-long-connection') {
      const secretNames = secretEnvNames(this.profile?.connection?.secretRef)
      this.appId = String(this.env.FEISHU_APP_ID || this.profile?.connection?.appId || '')
      this.appSecret = this.resolveCredential(secretNames, 'FEISHU_APP_SECRET')
      const missing = []
      // profile 里的 cli_73****** 只是展示掩码，不能当真实 AppID 发到飞书。
      if (!this.appId || this.appId.includes('*') || !/^cli_[A-Za-z0-9]+$/.test(this.appId)) missing.push('FEISHU_APP_ID')
      if (!this.appSecret) missing.push('FEISHU_APP_SECRET')
      if (missing.length) {
        return {
          ok: false,
          state: 'credentials_missing',
          missing,
          reason: `缺少飞书长连接凭据：${missing.join('、')}（长连接使用 AppID/AppSecret，不走 Webhook Token）`,
        }
      }
      return { ok: true }
    }

    const tokenNames = secretEnvNames(this.profile?.connection?.tokenRef)
    const secretNames = secretEnvNames(this.profile?.connection?.secretRef)
    this.verificationToken = this.resolveCredential(tokenNames, 'FEISHU_VERIFICATION_TOKEN')
    this.encryptKey = this.resolveCredential([...secretNames, ...tokenNames], 'FEISHU_ENCRYPT_KEY')

    const missing = []
    if (!this.verificationToken) missing.push('FEISHU_VERIFICATION_TOKEN')
    if (!this.encryptKey) missing.push('FEISHU_ENCRYPT_KEY')
    if (missing.length) {
      return {
        ok: false,
        state: 'credentials_missing',
        missing,
        reason: `缺少飞书回调凭据：${missing.join('、')}`,
      }
    }
    return { ok: true }
  }

  async _connect() {
    this.stopping = false
    if (this.mode === 'feishu-long-connection') {
      await this.connectLongConnection()
      return
    }
    this.server = http.createServer((req, res) => this.handleRequest(req, res))
    await new Promise((resolve, reject) => {
      this.server.once('error', reject)
      this.server.listen(this.callbackPort, this.callbackHost, () => {
        this.server.off('error', reject)
        this.markConnected(`回调监听 ${this.callbackHost}:${this.callbackPort}${this.callbackPath}`)
        resolve()
      })
    })
  }

  async fetchLongConfig() {
    let res
    try {
      res = await this.fetch(this.longEndpoint, {
        method: 'POST',
        headers: { 'content-type': 'application/json', locale: 'zh' },
        body: JSON.stringify({ AppID: this.appId, AppSecret: this.appSecret }),
        signal: this.abortController?.signal,
      })
    } catch (err) {
      throw new AdapterError('network', `飞书长连接取址失败：${err.message}`)
    }
    let body
    const text = await res.text()
    try {
      body = JSON.parse(text)
    } catch {
      throw new AdapterError('protocol', `飞书长连接取址返回非 JSON（HTTP ${res.status}）`)
    }
    if (!res.ok || body.code !== 0) {
      const kind = res.status === 401 || res.status === 403 || body.code === 514 ? 'auth' : 'network'
      throw new AdapterError(kind, `飞书长连接取址失败（code=${body.code ?? res.status}）：${body.msg || res.status}`)
    }
    const data = body.data || {}
    if (!data.URL) throw new AdapterError('protocol', '飞书长连接取址响应缺少 data.URL')
    return data
  }

  async connectLongConnection() {
    this.abortController = new AbortController()
    const data = await this.fetchLongConfig()
    this.pingIntervalMs = Number(this.env.FEISHU_WS_PING_MS) || Number(data.ClientConfig?.PingInterval) * 1000 || 120_000
    const url = new URL(data.URL)
    this.serviceId = Number(url.searchParams.get('service_id')) || 0
    this.longCloseHandled = false
    this.fragments.clear()

    const ws = new globalThis.WebSocket(url.href)
    this.ws = ws
    ws.binaryType = 'arraybuffer'
    let settled = false
    await new Promise((resolve, reject) => {
      ws.addEventListener('open', () => {
        if (settled) return
        settled = true
        this.markConnected(`长连接 pbbp2 · service=${this.serviceId || '—'}`)
        this.startLongPing()
        resolve()
      })
      ws.addEventListener('message', (ev) => {
        void this.handleLongMessage(ev.data)
      })
      ws.addEventListener('close', (ev) => {
        const code = Number(ev.code || 1000)
        const reason = String(ev.reason || '')
        this.stopLongPing()
        if (!settled) {
          settled = true
          reject(new AdapterError(AUTH_CLOSE_CODES.has(code) ? 'auth' : 'network', `飞书长连接关闭（code=${code}${reason ? ` ${reason}` : ''}）`))
          return
        }
        this.onLongClose(code, reason)
      })
      ws.addEventListener('error', (ev) => {
        const detail = String(ev?.message || ev?.error || '').slice(0, 160)
        this.log('warn', `飞书长连接 WS 错误：${detail || '未知错误'}`)
        if (!settled) {
          settled = true
          reject(new AdapterError('network', `飞书长连接错误：${detail || '未知错误'}`))
          return
        }
        if (!this.longCloseHandled && !this.stopping) {
          this.longCloseHandled = true
          this.handleFailure(new AdapterError('network', `飞书长连接错误：${detail || '未知错误'}`))
        }
      })
    })
  }

  startLongPing() {
    this.stopLongPing()
    const sendPing = () => {
      if (this.stopping || !this.ws || this.ws.readyState !== 1) return
      this.sendLongFrame({
        SeqID: 0,
        LogID: 0,
        service: this.serviceId,
        method: 0,
        headers: [{ key: 'type', value: 'ping' }],
      })
      this.pingTimer = setTimeout(sendPing, this.pingIntervalMs)
      this.pingTimer.unref?.()
    }
    this.pingTimer = setTimeout(sendPing, this.pingIntervalMs)
    this.pingTimer.unref?.()
  }

  stopLongPing() {
    if (this.pingTimer) {
      clearTimeout(this.pingTimer)
      this.pingTimer = null
    }
  }

  sendLongFrame(frame) {
    if (!this.ws || this.ws.readyState !== 1) return false
    try {
      this.ws.send(encodePbbp2Frame(frame))
      return true
    } catch (err) {
      this.log('warn', `飞书长连接发送帧失败：${err.message}`)
      return false
    }
  }

  async handleLongMessage(data) {
    let buffer
    try {
      buffer = await toBuffer(data)
    } catch {
      this.fail('protocol', '飞书长连接收到无法读取的二进制帧')
      return
    }
    let frame
    try {
      frame = decodePbbp2Frame(buffer)
    } catch (err) {
      this.fail('protocol', `飞书长连接 pbbp2 解码失败：${err.message}`)
      return
    }
    this.touch()
    if (frame.method === 0) {
      this.handleLongControl(frame)
      return
    }
    if (frame.method === 1) {
      this.handleLongEvent(frame)
    }
  }

  handleLongControl(frame) {
    const type = frameType(frame)
    if (type === 'ping') {
      this.sendLongFrame({
        SeqID: frame.SeqID,
        LogID: frame.LogID,
        service: frame.service,
        method: 0,
        headers: [{ key: 'type', value: 'pong' }],
      })
      return
    }
    if (type === 'pong' && frame.payload?.length) {
      try {
        const pong = JSON.parse(frame.payload.toString('utf8'))
        if (Number(pong.PingInterval) > 0) {
          this.pingIntervalMs = Number(pong.PingInterval) * 1000
        }
      } catch {
        /* malformed pong 不致命，下一次 ping 仍继续 */
      }
    }
  }

  handleLongEvent(frame) {
    const type = headerValue(frame, 'type')
    if (type !== 'event') return
    const messageId = headerValue(frame, 'message_id') || `frame-${frame.SeqID}`
    const sum = Math.max(1, Number(headerValue(frame, 'sum') || 1))
    const seq = Math.max(0, Number(headerValue(frame, 'seq') || 0))
    let payload
    if (sum <= 1) {
      payload = frame.payload
    } else {
      let entry = this.fragments.get(messageId)
      if (!entry) {
        entry = { parts: new Map(), sum, createdAt: Date.now() }
        this.fragments.set(messageId, entry)
      }
      entry.parts.set(seq, Buffer.from(frame.payload || []))
      if (entry.parts.size < sum) return
      payload = Buffer.concat([...entry.parts.entries()].sort((a, b) => a[0] - b[0]).map(([, b]) => b))
      this.fragments.delete(messageId)
    }

    let body
    try {
      body = JSON.parse((payload || Buffer.alloc(0)).toString('utf8'))
    } catch {
      this.fail('protocol', `飞书长连接事件不是合法 JSON（message_id=${messageId}）`)
      return
    }
    const eventType = body?.header?.event_type || headerValue(frame, 'event_type') || 'unknown'
    const dedupKey = body?.header?.event_id || messageId
    this.sendLongAck(frame)
    void this.emit(eventType, body, { dedupKey })
  }

  sendLongAck(frame) {
    const tokens = Date.now()
    this.sendLongFrame({
      SeqID: frame.SeqID,
      LogID: frame.LogID,
      service: frame.service,
      method: 1,
      headers: [...frame.headers.filter((h) => h.key !== 'biz_rt'), { key: 'biz_rt', value: String(tokens) }],
      payload: Buffer.from(JSON.stringify({ code: 200 }), 'utf8'),
    })
  }

  onLongClose(code, reason) {
    if (this.longCloseHandled) return
    this.longCloseHandled = true
    this.ws = null
    this.stopLongPing()
    if (this.stopping) {
      this.setState('stopped', '已停止')
      return
    }
    if (AUTH_CLOSE_CODES.has(code)) {
      this.handleFailure(new AdapterError('auth', `飞书长连接鉴权失败（关闭码 ${code}${reason ? ` ${reason}` : ''}）`))
      return
    }
    this.handleFailure(new AdapterError('network', `飞书长连接关闭（code=${code}${reason ? ` ${reason}` : ''}）`))
  }

  async _disconnect() {
    this.stopping = true
    this.stopLongPing()
    try {
      this.ws?.close(1000, 'adapter stop')
    } catch {
      /* noop */
    }
    this.ws = null
    if (this.server) {
      const server = this.server
      this.server = null
      await new Promise((resolve) => server.close(() => resolve()))
    }
  }

  readRawBody(req) {
    return new Promise((resolve, reject) => {
      const chunks = []
      let size = 0
      req.on('data', (chunk) => {
        size += chunk.length
        if (size > MAX_BODY_BYTES) {
          reject(new AdapterError('protocol', '回调请求体超过 1MB 上限'))
          req.destroy()
          return
        }
        chunks.push(chunk)
      })
      req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')))
      req.on('error', reject)
    })
  }

  async handleRequest(req, res) {
    const url = new URL(req.url || '/', `http://${this.callbackHost}`)
    if (url.pathname !== this.callbackPath || req.method !== 'POST') {
      res.writeHead(404, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ error: 'not_found' }))
      return
    }

    let rawBody
    try {
      rawBody = await this.readRawBody(req)
    } catch (err) {
      this.fail('protocol', err.message)
      res.writeHead(400, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ error: 'bad_request' }))
      return
    }

    let body
    try {
      body = rawBody ? JSON.parse(rawBody) : {}
    } catch {
      this.fail('protocol', '飞书回调体不是合法 JSON')
      res.writeHead(400, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ error: 'bad_request' }))
      return
    }

    // 加密回调：先验签，再解密。
    if (body.encrypt) {
      const timestamp = req.headers['x-lark-request-timestamp'] || req.headers['x-lark-timestamp'] || ''
      const nonce = req.headers['x-lark-request-nonce'] || req.headers['x-lark-nonce'] || ''
      const signature = req.headers['x-lark-signature'] || ''
      const expected = feishuSignature(String(timestamp), String(nonce), this.encryptKey, rawBody)
      if (!safeEqualHex(expected, String(signature))) {
        this.fail('auth', '飞书回调签名校验失败，拒绝投递')
        res.writeHead(401, { 'content-type': 'application/json' })
        res.end(JSON.stringify({ error: 'invalid_signature' }))
        return
      }
      let decrypted
      try {
        decrypted = decryptFeishuEvent(this.encryptKey, body.encrypt)
      } catch (err) {
        this.fail(err.kind === 'protocol' ? 'protocol' : 'auth', err.message)
        res.writeHead(401, { 'content-type': 'application/json' })
        res.end(JSON.stringify({ error: 'decrypt_failed' }))
        return
      }
      body = decrypted
    }

    // URL 验证（明文或解密后的结构）。
    if (body.type === 'url_verification') {
      if (body.token && !safeEqualHex(this.verificationToken, String(body.token))) {
        this.fail('auth', '飞书 URL 验证 Token 不匹配')
        res.writeHead(401, { 'content-type': 'application/json' })
        res.end(JSON.stringify({ error: 'invalid_token' }))
        return
      }
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ challenge: body.challenge }))
      return
    }

    // 明文事件兜底：若携带 header.token，做一次 Token 比对。
    const headerToken = body.header?.token
    if (headerToken && !safeEqualHex(this.verificationToken, String(headerToken))) {
      this.fail('auth', '飞书事件 Token 不匹配，拒绝投递')
      res.writeHead(401, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ error: 'invalid_token' }))
      return
    }

    // 快速 ACK，事件异步投递。
    res.writeHead(200, { 'content-type': 'application/json' })
    res.end('{}')

    const eventType = body.header?.event_type || ''
    const dedupKey = body.header?.event_id || ''
    void this.emit(eventType, body, { dedupKey })
  }

  normalize(nativeType, payload) {
    const header = payload?.header || {}
    // Webhook 加密体使用 body.content；长连接 v2 事件通常直接放在 event。
    const content = payload?.body?.content || payload?.event || {}
    const eventType = header.event_type || nativeType

    if (eventType === 'im.message.receive_v1') {
      const message = content.message || {}
      const sender = content.sender || {}
      const chatType = message.chat_type || ''
      return {
        kind: 'message',
        type: chatType === 'group' ? 'group_message' : 'c2c_message',
        text: extractFeishuText(message),
        userId: sender.sender_id?.open_id || sender.sender_id?.union_id || '',
        userName: sender.sender_id?.open_id || '',
        chatId: message.chat_id || '',
        messageId: message.message_id || '',
        meta: {
          messageType: message.message_type || '',
          chatType,
          openMessageId: message.open_message_id || '',
          tenantKey: header.tenant_key || '',
        },
      }
    }

    const noticeType = NOTICE_TYPES[eventType] || eventType
    const operatorId =
      content.operator?.operator_id?.open_id ||
      content.sender?.sender_id?.open_id ||
      content.reaction?.operator?.operator_id?.open_id ||
      ''
    return {
      kind: 'notice',
      type: noticeType,
      text: '',
      userId: operatorId,
      chatId: content.chat_id || content.chat?.chat_id || content.reaction?.message_id || '',
      messageId: content.message_id || content.reaction?.message_id || '',
      meta: {
        eventType,
        reaction: content.reaction || {},
        chat: content.chat || {},
        member: content.member || content.membership || {},
      },
    }
  }

  status() {
    const base = super.status()
    return {
      ...base,
      meta: {
        transport: this.mode === 'feishu-long-connection' ? 'pbbp2-ws' : 'webhook',
        endpoint: this.mode === 'feishu-long-connection' ? 'wss://open.feishu.cn/callback/ws' : `${this.callbackHost}:${this.callbackPort}${this.callbackPath}`,
        serviceId: this.serviceId || null,
        pingIntervalMs: this.mode === 'feishu-long-connection' ? this.pingIntervalMs : null,
      },
    }
  }
}

async function toBuffer(data) {
  if (Buffer.isBuffer(data)) return data
  if (data instanceof ArrayBuffer) return Buffer.from(data)
  if (ArrayBuffer.isView(data)) return Buffer.from(data.buffer, data.byteOffset, data.byteLength)
  if (typeof data === 'string') return Buffer.from(data, 'utf8')
  if (data && typeof data.arrayBuffer === 'function') return Buffer.from(await data.arrayBuffer())
  if (data && typeof data.text === 'function') return Buffer.from(await data.text(), 'utf8')
  throw new Error('无法转换 WebSocket 数据')
}

export function createAdapter(ctx) {
  return new FeishuAdapter(ctx)
}
