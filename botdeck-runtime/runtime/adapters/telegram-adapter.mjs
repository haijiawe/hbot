/**
 * Telegram Bot API 适配器：getMe 鉴权 + getUpdates 长轮询 / Webhook 回调。
 *
 * Webhook 需要一个公网可达的 HTTPS 地址（本适配器只负责本地 HTTP 监听，
 * 由反代/隧道把公网 HTTPS 转到本地端口），并用 secret_token 校验回调来源。
 */
import http from 'node:http'
import crypto from 'node:crypto'
import { AdapterError, BaseAdapter } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'

export const ADAPTER_META = {
  id: 'telegram',
  platform: 'telegram',
  modes: ['telegram-polling', 'telegram-webhook'],
  implementedModes: ['telegram-polling', 'telegram-webhook'],
  label: 'Telegram Bot API（轮询 / Webhook）',
  requiredEnv: [['TELEGRAM_BOT_TOKEN']],
  eventMap: {
    'telegram.event.message': { native: 'message' },
    'telegram.event.callback_query': { native: 'callback_query' },
    'telegram.event.inline_query': { native: 'inline_query' },
  },
}

const DEFAULT_BASE = 'https://api.telegram.org'
const ALLOWED_UPDATES = ['message', 'edited_message', 'callback_query', 'inline_query', 'my_chat_member']
const DEFAULT_WEBHOOK_PORT = 7105
const DEFAULT_WEBHOOK_PATH = '/telegram/webhook'
const MAX_BODY_BYTES = 1024 * 1024

export class TelegramAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    this.offset = 0
    this.loopRunning = false
    this.botUsername = ''
    this.token = ''
    this.baseUrl = (this.profile?.connection?.endpoint || DEFAULT_BASE).replace(/\/$/, '')
    this.webhookUrl = ''
    this.webhookSecret = ''
    this.webhookServer = null
    this.webhookHost = this.env.TELEGRAM_WEBHOOK_HOST || '127.0.0.1'
    this.webhookPort =
      this.profile?.connection?.callbackPort != null
        ? Number(this.profile.connection.callbackPort)
        : Number(this.env.TELEGRAM_WEBHOOK_PORT) || DEFAULT_WEBHOOK_PORT
    this.webhookPath = this.profile?.connection?.callbackPath || this.env.TELEGRAM_WEBHOOK_PATH || DEFAULT_WEBHOOK_PATH
  }

  checkCredentialRequirement() {
    const ref = this.profile?.connection?.tokenRef
    const names = ref ? secretEnvNames(ref) : ['TELEGRAM_BOT_TOKEN']
    const fromEnv = names.map((name) => this.env[name]).find(Boolean)
    this.token = fromEnv || this.env.TELEGRAM_BOT_TOKEN || ''
    const missing = []
    if (!this.token) missing.push(...names)
    if (this.mode === 'telegram-webhook') {
      this.webhookUrl = String(this.profile?.connection?.webhookUrl || this.env.TELEGRAM_WEBHOOK_URL || '')
      const secretRef = this.profile?.connection?.webhookSecretRef
      const secretNames = secretRef ? secretEnvNames(secretRef) : ['TELEGRAM_WEBHOOK_SECRET']
      this.webhookSecret = secretNames.map((name) => this.env[name]).find(Boolean) || this.env.TELEGRAM_WEBHOOK_SECRET || ''
      if (!this.webhookUrl) missing.push('TELEGRAM_WEBHOOK_URL')
      if (!this.webhookSecret) missing.push(...secretNames)
    }
    if (missing.length) {
      return {
        ok: false,
        state: 'credentials_missing',
        missing: [...new Set(missing)],
        reason: `缺少 Telegram ${this.mode === 'telegram-webhook' ? 'Webhook ' : ''}凭据：${[...new Set(missing)].join('、')}`,
      }
    }
    return { ok: true }
  }

  async call(method, body, { ignoreAbort = false } = {}) {
    const url = `${this.baseUrl}/bot${this.token}/${method}`
    const timeoutMs = method === 'getUpdates' ? (Number(this.timing.pollTimeoutSec) + 10) * 1000 : 10_000
    const signals = [AbortSignal.timeout(timeoutMs)]
    if (this.abortController && !ignoreAbort) signals.push(this.abortController.signal)
    const res = await this.fetch(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body || {}),
      signal: AbortSignal.any(signals),
    })
    const text = await res.text()
    let data
    try {
      data = JSON.parse(text)
    } catch {
      throw new AdapterError('protocol', `Telegram ${method} 返回非 JSON（HTTP ${res.status}）`)
    }
    if (res.status === 401 || res.status === 404) {
      throw new AdapterError('auth', `Telegram ${method} 鉴权失败（HTTP ${res.status}）：token 无效`)
    }
    if (res.status === 429) {
      const retry = Number(data?.parameters?.retry_after || 0)
      throw new AdapterError('rate_limit', `Telegram 限流，${retry || 30}s 后重试`)
    }
    if (!res.ok || data.ok === false) {
      throw new AdapterError(res.status >= 500 ? 'network' : 'protocol', `Telegram ${method} 失败：${String(data.description || res.status).slice(0, 200)}`)
    }
    return data.result
  }

  async _connect() {
    this.stopping = false
    this.abortController = new AbortController()
    const me = await this.call('getMe')
    if (!me?.is_bot) throw new AdapterError('auth', 'Telegram getMe 返回的不是 bot')
    this.botUsername = me.username || ''
    if (this.mode === 'telegram-webhook') {
      await this.startWebhook()
      return
    }
    this.markConnected(`@${this.botUsername}`)
    if (!this.loopRunning) this.runPolling()
  }

  async startWebhook() {
    this.webhookServer = http.createServer((req, res) => this.handleWebhook(req, res))
    await new Promise((resolve, reject) => {
      this.webhookServer.once('error', reject)
      this.webhookServer.listen(this.webhookPort, this.webhookHost, () => {
        this.webhookServer.off('error', reject)
        this.webhookPort = this.webhookServer.address().port
        resolve()
      })
    })
    try {
      await this.call('setWebhook', {
        url: this.webhookUrl,
        secret_token: this.webhookSecret,
        allowed_updates: ALLOWED_UPDATES,
        drop_pending_updates: false,
      })
    } catch (err) {
      await new Promise((resolve) => this.webhookServer.close(() => resolve()))
      this.webhookServer = null
      throw err
    }
    this.markConnected(`Webhook ${this.webhookUrl} · 本地 ${this.webhookHost}:${this.webhookPort}${this.webhookPath}`)
  }

  handleWebhook(req, res) {
    if (req.method === 'GET') {
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ ok: true, mode: 'telegram-webhook' }))
      return
    }
    if (req.method !== 'POST' || (req.url || '').split('?')[0] !== this.webhookPath) {
      res.writeHead(404, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ ok: false, error: 'not found' }))
      return
    }
    if (!safeEqual(String(req.headers['x-telegram-bot-api-secret-token'] || ''), this.webhookSecret)) {
      this.fail('auth', 'Telegram Webhook secret_token 不匹配')
      res.writeHead(401, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ ok: false, error: 'unauthorized' }))
      return
    }
    let body = ''
    let tooLarge = false
    req.on('data', (chunk) => {
      body += chunk
      if (Buffer.byteLength(body) > MAX_BODY_BYTES) tooLarge = true
    })
    req.on('end', () => {
      if (tooLarge) {
        res.writeHead(413, { 'content-type': 'application/json' })
        res.end(JSON.stringify({ ok: false, error: 'payload too large' }))
        return
      }
      let update
      try {
        update = JSON.parse(body)
      } catch {
        res.writeHead(400, { 'content-type': 'application/json' })
        res.end(JSON.stringify({ ok: false, error: 'invalid json' }))
        return
      }
      // Telegram 要求尽快 200；先去重投递，再回包，避免回调超时。
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ ok: true }))
      const native = detectNative(update)
      if (native) void this.emit(native, update, { dedupKey: update.update_id })
    })
  }

  async runPolling() {
    this.loopRunning = true
    try {
      while (!this.stopping) {
        try {
          const updates = await this.call('getUpdates', {
            offset: this.offset,
            timeout: Number(this.timing.pollTimeoutSec),
            allowed_updates: ALLOWED_UPDATES,
          })
          for (const update of updates || []) {
            if (this.stopping) return
            const native = detectNative(update)
            if (native) await this.emit(native, update, { dedupKey: update.update_id })
            this.offset = Math.max(this.offset, Number(update.update_id) + 1)
          }
          if (!updates || updates.length === 0) {
            await new Promise((resolve) => {
              const timer = setTimeout(resolve, 250)
              this.abortController?.signal?.addEventListener('abort', () => {
                clearTimeout(timer)
                resolve()
              }, { once: true })
            })
          }
        } catch (err) {
          if (this.stopping || this.abortController?.signal?.aborted) return
          this.handleFailure(err)
          return
        }
      }
    } finally {
      this.loopRunning = false
    }
  }

  async _disconnect() {
    this.stopping = true
    if (this.mode === 'telegram-webhook') {
      if (this.webhookServer) {
        await new Promise((resolve) => this.webhookServer.close(() => resolve()))
        this.webhookServer = null
      }
      if (this.token) {
        try {
          await this.call('deleteWebhook', { drop_pending_updates: false }, { ignoreAbort: true })
        } catch {
          /* 停服时删除回调失败不影响本地停止 */
        }
      }
    }
    try {
      this.abortController?.abort()
    } catch {
      /* noop */
    }
  }

  normalize(nativeType, update) {
    const at = Number(update?.message?.date || update?.edited_message?.date || 0) * 1000 || Date.now()
    if (nativeType === 'message' || nativeType === 'edited_message') {
      const msg = update.message || update.edited_message
      if (!msg) return null
      const groupTypes = new Set(['group', 'supergroup', 'channel'])
      const isGroup = groupTypes.has(msg.chat?.type)
      return {
        kind: 'message',
        type: isGroup ? 'group_message' : 'c2c_message',
        text: msg.text || msg.caption || '',
        userId: msg.from?.id,
        userName: [msg.from?.first_name, msg.from?.last_name].filter(Boolean).join(' ') || msg.from?.username || '',
        groupId: isGroup ? msg.chat?.id : '',
        chatId: msg.chat?.id,
        messageId: msg.message_id,
        meta: {
          chatType: msg.chat?.type || '',
          username: msg.from?.username || '',
          edited: nativeType === 'edited_message',
          hasMedia: Boolean(msg.photo || msg.document || msg.voice),
        },
      }
    }
    if (nativeType === 'callback_query') {
      const cb = update.callback_query
      if (!cb) return null
      return {
        kind: 'interaction',
        type: 'callback',
        text: cb.data || '',
        userId: cb.from?.id,
        userName: cb.from?.username || cb.from?.first_name || '',
        chatId: cb.message?.chat?.id,
        messageId: cb.message?.message_id,
        meta: { callbackId: cb.id, data: cb.data || '' },
      }
    }
    if (nativeType === 'inline_query') {
      const iq = update.inline_query
      if (!iq) return null
      return {
        kind: 'interaction',
        type: 'inline_query',
        text: iq.query || '',
        userId: iq.from?.id,
        userName: iq.from?.username || '',
        meta: { queryId: iq.id },
      }
    }
    if (nativeType === 'my_chat_member') {
      const change = update.my_chat_member
      return {
        kind: 'notice',
        type: 'member_update',
        userId: change?.from?.id,
        chatId: change?.chat?.id,
        meta: { status: change?.new_chat_member?.status || '' },
        at,
      }
    }
    return null
  }

  status() {
    const base = super.status()
    return {
      ...base,
      meta: {
        ...(base.meta || {}),
        transport: this.mode === 'telegram-webhook' ? 'webhook' : 'polling',
        botUsername: this.botUsername || null,
        webhookUrl: this.mode === 'telegram-webhook' ? this.webhookUrl : null,
        webhookListen:
          this.mode === 'telegram-webhook' ? `${this.webhookHost}:${this.webhookPort}${this.webhookPath}` : null,
        pollingOffset: this.mode === 'telegram-polling' ? this.offset : null,
      },
    }
  }
}

function safeEqual(actual, expected) {
  if (!expected) return false
  const a = Buffer.from(actual)
  const b = Buffer.from(expected)
  if (a.length !== b.length) return false
  return crypto.timingSafeEqual(a, b)
}

function detectNative(update) {
  if (update.message) return 'message'
  if (update.edited_message) return 'edited_message'
  if (update.callback_query) return 'callback_query'
  if (update.inline_query) return 'inline_query'
  if (update.my_chat_member) return 'my_chat_member'
  return ''
}

export function createAdapter(ctx) {
  return new TelegramAdapter(ctx)
}
