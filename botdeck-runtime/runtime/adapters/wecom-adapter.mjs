/**
 * 企业微信回调适配器（Webhook）。
 *
 * 协议要点（与企业微信「接收消息与事件回调」加解密方案对齐）：
 * - 入站：HTTP 服务监听可配置端口（默认 7201），路径 /wecom/events，默认只监听 127.0.0.1。
 * - GET URL 验证：query msg_signature/timestamp/nonce/echostr；
 *   签名 = sha1(sort([token, timestamp, nonce, echostr]).join(''))；
 *   AES-256-CBC 解密 echostr，明文结构 random(16B) + msg_len(4B, 网络序) + msg + corpId，
 *   原样返回解密后的明文 msg（text/plain）。
 * - POST 事件：XML body 含 <Encrypt>；用 Encrypt 参与 sha1 验签；解密后解析 XML
 *   （MsgType/FromUserName/Content/MsgId/AgentID/Event/CreateTime），归一化为统一入站事件。
 * - 回包：按同一套规则加密成 <Encrypt> XML；本适配器不实现业务回复内容，回包明文为空串，
 *   但加密函数与签名函数可被测试回环验证。
 *
 * 长连接（wecom-long-connection）：企业微信官方应用回调仅提供回调 URL（GET 验证 + POST 加密事件），
 * 无官方长连接协议；当前未实现该模式，启动时返回明确 not_configured 原因，不监听端口、不外呼。
 */
import http from 'node:http'
import crypto from 'node:crypto'
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'

export const ADAPTER_META = {
  id: 'wecom',
  platform: 'wechat',
  modes: ['wecom-webhook', 'wecom-long-connection'],
  implementedModes: ['wecom-webhook'],
  label: '企业微信回调（Webhook）',
  requiredEnv: [['WECOM_CORP_ID'], ['WECOM_TOKEN'], ['WECOM_ENCODING_AES_KEY']],
  eventMap: {
    'wecom.event.message': { native: 'message' },
    'wecom.event.event': { native: 'event' },
    'wecom.event.change_contact': { native: 'change_contact' },
    'wecom.event.change_external_contact': { native: 'change_external_contact' },
  },
}

const DEFAULT_PORT = 7201
const DEFAULT_PATH = '/wecom/events'
const MAX_BODY_BYTES = 1024 * 1024
const MESSAGE_TYPES = new Set(['text', 'image', 'voice', 'video', 'file', 'link', 'location'])

/** AESKey = Base64_Decode(EncodingAESKey + '=')，32 字节 */
export function buildWecomAesKey(encodingAesKey) {
  const key = Buffer.from(String(encodingAesKey || '') + '=', 'base64')
  if (key.length !== 32) throw new AdapterError('config', 'EncodingAESKey 解码后不是 32 字节（应为 43 位）')
  return key
}

/** 企微消息体签名：sha1(sort([token, timestamp, nonce, encrypt]).join('')) */
export function wecomSignature(token, timestamp, nonce, encrypt) {
  return crypto
    .createHash('sha1')
    .update([token, String(timestamp), String(nonce), encrypt].sort().join(''), 'utf8')
    .digest('hex')
}

function safeEqualHex(expected, actual) {
  if (!expected || !actual) return false
  const a = Buffer.from(expected, 'utf8')
  const b = Buffer.from(actual, 'utf8')
  return a.length === b.length && crypto.timingSafeEqual(a, b)
}

/**
 * 解密企微密文。
 * 明文结构：random(16B) + msg_len(4B, BE) + msg + receiveId(corpId)。
 * @returns {{ msg: string, receiveId: string }}
 */
export function wecomDecrypt(aesKey, encryptB64, expectedCorpId) {
  const iv = aesKey.subarray(0, 16)
  let plain
  try {
    const decipher = crypto.createDecipheriv('aes-256-cbc', aesKey, iv)
    decipher.setAutoPadding(false)
    plain = Buffer.concat([decipher.update(Buffer.from(String(encryptB64 || ''), 'base64')), decipher.final()])
  } catch {
    throw new AdapterError('auth', '企微 AES 解密失败（密文被篡改或 EncodingAESKey 不匹配）')
  }
  const pad = plain.length ? plain[plain.length - 1] : 0
  if (pad < 1 || pad > 32 || pad > plain.length) {
    throw new AdapterError('auth', '企微 PKCS7 填充非法，解密失败')
  }
  plain = plain.subarray(0, plain.length - pad)
  if (plain.length < 20) throw new AdapterError('auth', '企微微文明文长度不足')
  const msgLen = plain.readUInt32BE(16)
  if (20 + msgLen > plain.length) throw new AdapterError('auth', '企微微文长度字段非法')
  const msg = plain.subarray(20, 20 + msgLen).toString('utf8')
  const receiveId = plain.subarray(20 + msgLen).toString('utf8')
  if (expectedCorpId && receiveId !== expectedCorpId) {
    throw new AdapterError('auth', `企微 CorpID 不匹配：收到 ${receiveId}`)
  }
  return { msg, receiveId }
}

/**
 * 加密企微回包明文。
 * 明文结构：random(16B) + msg_len(4B, BE) + msg + corpId；PKCS7 填充到 32 字节倍数。
 */
export function wecomEncrypt(aesKey, msg, corpId) {
  const iv = aesKey.subarray(0, 16)
  const random = crypto.randomBytes(16)
  const msgBuf = Buffer.from(String(msg || ''), 'utf8')
  const lenBuf = Buffer.alloc(4)
  lenBuf.writeUInt32BE(msgBuf.length, 0)
  const full = Buffer.concat([random, lenBuf, msgBuf, Buffer.from(corpId, 'utf8')])
  const pad = 32 - (full.length % 32)
  const padded = Buffer.concat([full, Buffer.alloc(pad).fill(pad)])
  const cipher = crypto.createCipheriv('aes-256-cbc', aesKey, iv)
  cipher.setAutoPadding(false)
  return Buffer.concat([cipher.update(padded), cipher.final()]).toString('base64')
}

/** 极简 XML 解析（支持 CDATA），只取回调用到的标量字段 */
export function parseWecomXml(xml) {
  const out = {}
  const inner = String(xml || '')
    .replace(/^\s*<xml[^>]*>/i, '')
    .replace(/<\/xml>\s*$/i, '')
  const re = /<([A-Za-z0-9_]+)>(?:<!\[CDATA\[([\s\S]*?)\]\]>|([\s\S]*?))<\/\1>/g
  let m
  while ((m = re.exec(inner))) {
    out[m[1]] = (m[2] ?? m[3] ?? '').trim()
  }
  return out
}

function escapeXml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

export class WecomAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.server = null
    this.corpId = ''
    this.token = ''
    this.aesKey = null
    this.callbackHost = this.env.WECOM_CALLBACK_HOST || '127.0.0.1'
    const profilePort = this.profile?.connection?.callbackPort
    this.callbackPort =
      profilePort != null ? Number(profilePort) : Number(this.env.WECOM_CALLBACK_PORT) || DEFAULT_PORT
    this.callbackPath = this.profile?.connection?.callbackPath || this.env.WECOM_CALLBACK_PATH || DEFAULT_PATH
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
    if (this.mode === 'wecom-long-connection') {
      return {
        ok: false,
        state: 'not_configured',
        reason:
          'wecom-long-connection 无官方协议支持：企业微信自建应用仅提供回调 URL（GET 验证 + POST 加密事件），' +
          '当前实现仅为 wecom-webhook；需要公网回调地址或反向隧道才能接入',
      }
    }
    const tokenNames = secretEnvNames(this.profile?.connection?.tokenRef)
    const secretNames = secretEnvNames(this.profile?.connection?.secretRef)
    this.corpId = this.resolveCredential(secretNames, 'WECOM_CORP_ID')
    this.token = this.resolveCredential(tokenNames, 'WECOM_TOKEN')
    const encodingAesKey = this.resolveCredential(tokenNames, 'WECOM_ENCODING_AES_KEY')

    const missing = []
    if (!this.corpId) missing.push('WECOM_CORP_ID')
    if (!this.token) missing.push('WECOM_TOKEN')
    if (!encodingAesKey) missing.push('WECOM_ENCODING_AES_KEY')
    if (missing.length) {
      return {
        ok: false,
        state: 'credentials_missing',
        missing,
        reason: `缺少企微回调凭据：${missing.join('、')}`,
      }
    }
    try {
      this.aesKey = buildWecomAesKey(encodingAesKey)
    } catch (err) {
      return { ok: false, state: 'config', missing: ['WECOM_ENCODING_AES_KEY'], reason: err.message }
    }
    return { ok: true }
  }

  async _connect() {
    this.stopping = false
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

  async _disconnect() {
    this.stopping = true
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

  verifySignature(signature, timestamp, nonce, encrypt) {
    const expected = wecomSignature(this.token, timestamp, nonce, encrypt)
    return safeEqualHex(expected, String(signature || ''))
  }

  buildEncryptedReply(plainMsg, timestamp, nonce) {
    const encrypt = wecomEncrypt(this.aesKey, plainMsg, this.corpId)
    const signature = wecomSignature(this.token, timestamp, nonce, encrypt)
    return (
      `<xml><Encrypt><![CDATA[${encrypt}]]></Encrypt>` +
      `<MsgSignature><![CDATA[${signature}]]></MsgSignature>` +
      `<TimeStamp>${escapeXml(timestamp)}</TimeStamp>` +
      `<Nonce><![CDATA[${escapeXml(nonce)}]]></Nonce></xml>`
    )
  }

  async handleRequest(req, res) {
    const url = new URL(req.url || '/', `http://${this.callbackHost}`)
    if (url.pathname !== this.callbackPath) {
      res.writeHead(404, { 'content-type': 'text/plain' })
      res.end('not_found')
      return
    }

    // GET：URL 验证，解密 echostr 后原样返回明文。
    if (req.method === 'GET') {
      const signature = url.searchParams.get('msg_signature') || ''
      const timestamp = url.searchParams.get('timestamp') || ''
      const nonce = url.searchParams.get('nonce') || ''
      const echostr = url.searchParams.get('echostr') || ''
      if (!this.verifySignature(signature, timestamp, nonce, echostr)) {
        this.fail('auth', '企微 GET 验证签名失败，拒绝投递')
        res.writeHead(401, { 'content-type': 'text/plain' })
        res.end('invalid_signature')
        return
      }
      let msg
      try {
        ;({ msg } = wecomDecrypt(this.aesKey, echostr, this.corpId))
      } catch (err) {
        this.fail(err.kind === 'protocol' ? 'protocol' : 'auth', err.message)
        res.writeHead(401, { 'content-type': 'text/plain' })
        res.end('decrypt_failed')
        return
      }
      res.writeHead(200, { 'content-type': 'text/plain; charset=utf-8' })
      res.end(msg)
      return
    }

    if (req.method !== 'POST') {
      res.writeHead(405, { 'content-type': 'text/plain' })
      res.end('method_not_allowed')
      return
    }

    let rawBody
    try {
      rawBody = await this.readRawBody(req)
    } catch (err) {
      this.fail('protocol', err.message)
      res.writeHead(400, { 'content-type': 'text/plain' })
      res.end('bad_request')
      return
    }

    const outer = parseWecomXml(rawBody)
    const encrypt = outer.Encrypt || ''
    const signature = outer.MsgSignature || url.searchParams.get('msg_signature') || ''
    const timestamp = outer.TimeStamp || url.searchParams.get('timestamp') || ''
    const nonce = outer.Nonce || url.searchParams.get('nonce') || ''

    if (!encrypt) {
      this.fail('protocol', '企微 POST 缺少 <Encrypt> 字段')
      res.writeHead(400, { 'content-type': 'text/plain' })
      res.end('missing_encrypt')
      return
    }
    if (!this.verifySignature(signature, timestamp, nonce, encrypt)) {
      this.fail('auth', '企微 POST 签名校验失败，拒绝投递')
      res.writeHead(401, { 'content-type': 'text/plain' })
      res.end('invalid_signature')
      return
    }

    let innerXml
    try {
      ;({ msg: innerXml } = wecomDecrypt(this.aesKey, encrypt, this.corpId))
    } catch (err) {
      this.fail(err.kind === 'protocol' ? 'protocol' : 'auth', err.message)
      res.writeHead(401, { 'content-type': 'text/plain' })
      res.end('decrypt_failed')
      return
    }

    const fields = parseWecomXml(innerXml)
    const { native, kind, type } = classifyWecom(fields)

    // 回包：不实现业务回复内容，返回加密空串；加密/签名函数可回环验证。
    const reply = this.buildEncryptedReply('', timestamp || String(Math.floor(Date.now() / 1000)), nonce || crypto.randomBytes(8).toString('hex'))
    res.writeHead(200, { 'content-type': 'application/xml; charset=utf-8' })
    res.end(reply)

    const dedupKey = fields.MsgId || `${fields.FromUserName || ''}:${fields.CreateTime || ''}:${fields.Event || ''}`
    void this.emit(native, fields, { dedupKey })
  }

  normalize(nativeType, fields) {
    const msgType = fields.MsgType || ''
    const event = fields.Event || ''
    const userId = fields.FromUserName || ''
    const chatId = userId
    const at = Number(fields.CreateTime) * 1000 || Date.now()

    if (MESSAGE_TYPES.has(msgType)) {
      const text = msgType === 'text' ? fields.Content || '' : fields.PicUrl || fields.MediaId || ''
      return {
        kind: 'message',
        type: msgType === 'text' ? 'c2c_message' : 'message',
        text,
        userId,
        chatId,
        messageId: fields.MsgId || '',
        meta: { msgType, agentId: fields.AgentID || '', toUserName: fields.ToUserName || '', at },
      }
    }

    const noticeType =
      nativeType === 'change_contact'
        ? 'contact_change'
        : nativeType === 'change_external_contact'
          ? 'external_contact_change'
          : event || 'callback'
    return {
      kind: 'notice',
      type: noticeType,
      text: fields.Content || '',
      userId,
      chatId,
      messageId: fields.MsgId || '',
      meta: { event, agentId: fields.AgentID || '', changeType: fields.ChangeType || '', at },
    }
  }
}

function classifyWecom(fields) {
  const msgType = fields.MsgType || ''
  const event = fields.Event || ''
  if (MESSAGE_TYPES.has(msgType)) return { native: 'message', kind: 'message', type: msgType }
  if (event === 'change_contact') return { native: 'change_contact', kind: 'notice', type: 'contact_change' }
  if (event === 'change_external_contact') {
    return { native: 'change_external_contact', kind: 'notice', type: 'external_contact_change' }
  }
  return { native: 'event', kind: 'notice', type: event || 'callback' }
}

export function createAdapter(ctx) {
  return new WecomAdapter(ctx)
}
