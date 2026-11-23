/**
 * Minecraft Java 适配器（minecraft-client 模式）：Mineflayer 客户端入站 + 自研 Source RCON 出站。
 *
 * 协议依据：
 *   - Mineflayer：https://github.com/PrismarineJS/mineflayer （createBot / chat / whisper / 事件）
 *   - Source RCON 协议：https://developer.valvesoftware.com/wiki/Source_RCON_Protocol
 *
 * 约束（见 CONTRACT.md 12.1 / 12.2）：
 *   - 没有用户名 / 必要凭据不发起任何外呼；
 *   - RCON 未配置时 `command` 动作必须返回明确错误，不偷偷回退到游戏内聊天；
 *   - 状态真实：未 spawn / 连不上服务器不得标记 connected；
 *   - 微软登录设备码流程需要人工完成，适配器不假装已登录。
 *
 * 测试支持：`ctx.mineflayer = { createBot }` 可注入假 mineflayer，全程离线。
 */
import net from 'node:net'
import { AdapterError, BaseAdapter, classifyError } from './base-adapter.mjs'
import { secretEnvNames } from '../platform-capabilities.mjs'

export const ADAPTER_META = {
  id: 'minecraft',
  platform: 'minecraft',
  kind: 'game',
  modes: ['minecraft-client'],
  implementedModes: ['minecraft-client'],
  label: 'Minecraft Java（Mineflayer）',
  // offline 登录需要用户名；microsoft 登录还需要密码或缓存 token。
  requiredEnv: [['MINECRAFT_USERNAME'], ['MINECRAFT_PASSWORD']],
  eventMap: {
    'minecraft.event.chat': { native: 'chat' },
    'minecraft.event.whisper': { native: 'whisper' },
    'minecraft.event.player_join': { native: 'playerJoined' },
    'minecraft.event.player_quit': { native: 'playerLeft' },
    'minecraft.event.death': { native: 'death' },
    'minecraft.event.kicked': { native: 'kicked' },
  },
}

const DEFAULT_PORT = 25565
const DEFAULT_RCON_TIMEOUT_MS = 1500
const RCON_AUTH = 3
const RCON_EXEC = 2
const RCON_RESPONSE = 0

const ACTIONS = [
  { id: 'chat', label: '游戏内聊天', risk: 'write', argsHint: 'message', fields: [
    { key: 'message', label: '聊天内容', type: 'textarea', required: true, placeholder: '发到服务器公屏' },
  ] },
  { id: 'whisper', label: '私聊玩家', risk: 'write', argsHint: 'username, message', fields: [
    { key: 'player', label: '玩家名', type: 'text', required: true, placeholder: '目标玩家' },
    { key: 'message', label: '私聊内容', type: 'textarea', required: true, placeholder: '私信内容' },
  ] },
  { id: 'command', label: 'RCON 原生命令', risk: 'write', argsHint: 'command', fields: [
    { key: 'command', label: 'RCON 命令', type: 'text', required: true, placeholder: '例如 /time set day' },
  ] },
]

// ---------- Source RCON 协议编解码 ----------

function buildRconPacket(requestId, type, body) {
  const payload = Buffer.alloc(4 + 4 + Buffer.byteLength(body) + 2)
  payload.writeInt32LE(requestId, 0)
  payload.writeInt32LE(type, 4)
  Buffer.from(body, 'utf8').copy(payload, 8)
  const buf = Buffer.alloc(4 + payload.length)
  buf.writeInt32LE(payload.length, 0)
  payload.copy(buf, 4)
  return buf
}

/**
 * 极简 Source RCON 客户端（Node net 自实现，不引入第三方 rcon 包）。
 * 支持：鉴权（type 3）、命令（type 2）、鉴权失败（requestId=-1）、超时、关闭与重连。
 */
export class RconClient {
  constructor({ host, port, password, timeoutMs = DEFAULT_RCON_TIMEOUT_MS, log = () => {} } = {}) {
    this.host = host
    this.port = Number(port)
    this.password = password
    this.timeoutMs = Number(timeoutMs) || DEFAULT_RCON_TIMEOUT_MS
    this._log = log
    this.socket = null
    this.connected = false
    this.connectPromise = null
    this.nextRequestId = 1
    this.buffer = Buffer.alloc(0)
    this.pending = null // { resolve, reject, requestId, chunks, timer }
  }

  connect() {
    if (this.connected) return Promise.resolve()
    if (this.connectPromise) return this.connectPromise
    this.connectPromise = this._openConnection().finally(() => {
      this.connectPromise = null
    })
    return this.connectPromise
  }

  _openConnection() {
    return new Promise((resolve, reject) => {
      try { this.socket?.destroy() } catch { /* noop */ }
      const socket = net.connect({ host: this.host, port: this.port })
      this.socket = socket
      let settled = false
      const done = (err) => {
        if (settled) return
        settled = true
        clearTimeout(timer)
        socket.removeListener('connect', onConnect)
        socket.removeListener('error', onError)
        if (err) {
          this.connected = false
          socket.destroy()
          return reject(err)
        }
        this.connected = true
        resolve()
      }
      const timer = setTimeout(
        () => done(new AdapterError('network', `RCON 连接超时（${this.timeoutMs}ms） ${this.host}:${this.port}`)),
        this.timeoutMs,
      )
      const onConnect = () => {
        this._attachStream()
        this._authenticate().then(() => done(), done)
      }
      const onError = (err) => done(new AdapterError('network', `RCON 连接错误：${err.message || err}`))
      socket.once('connect', onConnect)
      socket.once('error', onError)
      socket.once('close', () => {
        this.connected = false
        if (this.pending) {
          this.pending.reject(new AdapterError('network', 'RCON 连接已关闭'))
          this.pending = null
        }
      })
    })
  }

  _attachStream() {
    this.socket.on('data', (chunk) => this._onData(chunk))
  }

  _onData(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk])
    while (this.buffer.length >= 4) {
      const len = this.buffer.readInt32LE(0)
      if (this.buffer.length < 4 + len) break
      const body = this.buffer.slice(4, 4 + len)
      this.buffer = this.buffer.slice(4 + len)
      if (body.length < 8) continue
      const requestId = body.readInt32LE(0)
      const type = body.readInt32LE(4)
      const payload = body.slice(8, len - 2).toString('utf8')
      this._handlePacket(requestId, type, payload)
    }
  }

  _handlePacket(requestId, type, payload) {
    const pending = this.pending
    if (!pending) return
    if (requestId === -1 || requestId === pending.requestId) {
      pending.chunks.push({ type, payload })
      const settle = () => {
        clearTimeout(pending.timer)
        clearTimeout(pending.quietTimer)
        this.pending = null
        pending.resolve({ requestId, packets: pending.chunks })
      }
      // 鉴权响应 / 命令 type 2 正文：立即收口；type 0（RESPONSE_VALUE）可能分多包，
      // 静默 100ms 无新包再收口（原版服命令正文只回 type 0）。
      if (type === RCON_EXEC || pending.expectAuth) {
        settle()
      } else {
        clearTimeout(pending.quietTimer)
        pending.quietTimer = setTimeout(settle, 100)
        pending.quietTimer.unref?.()
      }
    }
  }

  _request(type, body, { expectAuth = false } = {}) {
    return new Promise((resolve, reject) => {
      const requestId = this.nextRequestId++
      const timer = setTimeout(() => {
        if (this.pending === pending) this.pending = null
        reject(new AdapterError('network', `RCON 响应超时（${this.timeoutMs}ms）`))
      }, this.timeoutMs)
      timer.unref?.()
      const pending = { resolve, reject, requestId, expectAuth, chunks: [], timer, quietTimer: null }
      this.pending = pending
      try {
        this.socket.write(buildRconPacket(requestId, type, body))
      } catch (err) {
        clearTimeout(timer)
        clearTimeout(pending.quietTimer)
        this.pending = null
        reject(new AdapterError('network', `RCON 写入失败：${err.message || err}`))
      }
    })
  }

  async _authenticate() {
    const { requestId, packets } = await this._request(RCON_AUTH, this.password, { expectAuth: true })
    if (requestId === -1) {
      throw new AdapterError('auth', 'RCON 鉴权失败：密码无效')
    }
    this._log('info', 'RCON 鉴权成功')
    return packets
  }

  async command(command) {
    const { packets } = await this._request(RCON_EXEC, String(command))
    const output = packets.map((p) => p.payload).join('').trim()
    return { output, packets: packets.length }
  }

  end() {
    try {
      this.connected = false
      this.connectPromise = null
      if (this.pending) clearTimeout(this.pending.quietTimer)
      if (this.pending) {
        this.pending.reject(new AdapterError('network', 'RCON 客户端已关闭'))
        this.pending = null
      }
      this.socket?.destroy()
    } catch {
      /* noop */
    }
    this.socket = null
    this.buffer = Buffer.alloc(0)
  }
}

// ---------- 适配器 ----------

export class MinecraftAdapter extends BaseAdapter {
  constructor(ctx) {
    super({ ...ctx, adapterId: ADAPTER_META.id, label: ADAPTER_META.label })
    // 测试可注入假 mineflayer：{ createBot }；生产环境懒加载真实包。
    this.mineflayer = ctx.mineflayer || null

    this.bot = null
    this.spawned = false
    this.username = ''
    this.host = ''
    this.port = DEFAULT_PORT
    this.auth = 'offline'
    this.version = ''
    this.password = ''

    this.rconConfig = null // { host, port, password, configured }
    this.rcon = null
    this.rconAvailable = false
  }

  // ---------- 配置 / 凭据 ----------

  _resolveConnection() {
    const conn = this.profile?.connection || {}
    const endpoint = String(conn.endpoint || '').trim()

    let host = ''
    let port = DEFAULT_PORT
    if (endpoint) {
      const m = endpoint.match(/^(?:[a-z]+:\/{2})?([^:/\s]+)(?::(\d+))?/i)
      if (m) {
        host = m[1] || ''
        if (m[2]) port = Number(m[2])
      }
    }
    host = host || this.env.MINECRAFT_HOST || ''
    port = Number(conn.port || this.env.MINECRAFT_PORT || port) || DEFAULT_PORT

    const username = String(conn.appId || this.env.MINECRAFT_USERNAME || '').trim()
    const auth = String(conn.auth || this.env.MINECRAFT_AUTH || 'offline').toLowerCase()
    const version = String(conn.version || this.env.MINECRAFT_VERSION || '').trim()

    // 微软登录密码：secretRef 引用优先，回退 MINECRAFT_PASSWORD。
    const pwNames = conn.secretRef ? secretEnvNames(conn.secretRef) : []
    const password = [...new Set([...pwNames, 'MINECRAFT_PASSWORD'])]
      .map((name) => this.env[name])
      .find(Boolean) || ''

    // RCON：tokenRef 引用密码，回退 RCON_PASSWORD。
    const rconPwNames = conn.tokenRef ? secretEnvNames(conn.tokenRef) : []
    const rconPassword = [...new Set([...rconPwNames, 'RCON_PASSWORD'])]
      .map((name) => this.env[name])
      .find(Boolean) || ''
    const rconHost = String(conn.rconHost || this.env.RCON_HOST || host || '').trim()
    const rconPort = Number(conn.rconPort || this.env.RCON_PORT || 0) || 0
    const rconConfigured = Boolean(rconHost && rconPort && rconPassword)

    return { host, port, username, auth, version, password, rcon: { host: rconHost, port: rconPort, password: rconPassword, configured: rconConfigured } }
  }

  checkCredentialRequirement() {
    const cfg = this._resolveConnection()
    this.host = cfg.host
    this.port = cfg.port
    this.username = cfg.username
    this.auth = cfg.auth
    this.version = cfg.version
    this.password = cfg.password
    this.rconConfig = cfg.rcon

    if (this.mode && this.mode !== 'minecraft-client') {
      return { ok: false, state: 'not_configured', reason: `模式 ${this.mode} 未实现，当前仅支持 minecraft-client` }
    }
    if (!this.host) {
      return { ok: false, state: 'not_configured', missing: ['MINECRAFT_HOST'], reason: '缺少服务器地址（connection.endpoint 或 MINECRAFT_HOST）' }
    }
    if (!this.username) {
      return { ok: false, state: 'credentials_missing', missing: ['MINECRAFT_USERNAME'], reason: '缺少 Minecraft 用户名（connection.appId 或 MINECRAFT_USERNAME）' }
    }
    // microsoft 无密码时不拦截：mineflayer/prismarine-auth 走 device-code 流程，
    // 设备码打印在终端，需人工在浏览器完成授权；适配器不假装已登录，等真实 spawn 再 connected。
    if (!['offline', 'microsoft'].includes(this.auth)) {
      return { ok: false, state: 'not_configured', reason: `不支持的登录方式 ${this.auth}（仅 offline / microsoft）` }
    }
    return { ok: true }
  }

  // ---------- 连接生命周期 ----------

  async _connect() {
    this.stopping = false
    this.spawned = false

    let mineflayer
    try {
      mineflayer = this.mineflayer || (await import('mineflayer'))
    } catch (err) {
      throw new AdapterError('config', `mineflayer 模块加载失败：${err?.message || err}`)
    }
    const createBot = mineflayer.createBot || mineflayer.default?.createBot
    if (typeof createBot !== 'function') {
      throw new AdapterError('config', 'mineflayer 模块未提供 createBot')
    }

    const options = {
      host: this.host,
      port: this.port,
      username: this.username,
      auth: this.auth,
      ...(this.version ? { version: this.version } : {}),
      ...(this.password ? { password: this.password } : {}),
    }
    if (this.auth === 'microsoft' && !this.password) {
      // mineflayer 设备码流程会在终端打印设备码，需要人工在浏览器完成授权；
      // 适配器不假装已登录，等待真实 spawn 事件再标记 connected。
      this.log('warn', 'microsoft 登录未提供缓存密码：将走设备码流程，请在终端提示时人工完成授权')
    }

    this.log('info', `正在连接 Minecraft ${this.host}:${this.port}（auth=${this.auth}${this.version ? `, version=${this.version}` : ''}）`)
    let bot
    try {
      bot = createBot(options)
    } catch (err) {
      throw new AdapterError(classifyError(err), `createBot 失败：${err?.message || err}`)
    }
    this.bot = bot
    this.wireBot(bot)

    // RCON 为可选通道：配置了就尽力预连接，失败不阻断客户端连接；命令动作时再按需重连。
    if (this.rconConfig?.configured) {
      this.rcon = new RconClient({
        host: this.rconConfig.host,
        port: this.rconConfig.port,
        password: this.rconConfig.password,
        timeoutMs: Number(this.env.RCON_TIMEOUT_MS) || DEFAULT_RCON_TIMEOUT_MS,
        log: (level, text) => this.log(level, `[rcon] ${text}`),
      })
      this.rcon.connect()
        .then(() => {
          this.rconAvailable = true
        })
        .catch((err) => {
          this.rconAvailable = false
          this.log('warn', `RCON 预连接失败：${err.message}（command 动作将在调用时重试）`)
        })
    } else {
      this.rconAvailable = false
    }
  }

  wireBot(bot) {
    bot.on('chat', (username, message) => {
      this.emit('chat', { username: String(username || ''), message: String(message || '') }).catch((err) => {
        this.fail('delivery', `chat 事件投递异常：${err?.message || err}`)
      })
    })
    bot.on('whisper', (username, message) => {
      this.emit('whisper', { username: String(username || ''), message: String(message || '') }).catch((err) => {
        this.fail('delivery', `whisper 事件投递异常：${err?.message || err}`)
      })
    })
    bot.on('playerJoined', (player) => {
      this.emit('playerJoined', { username: String(player?.username || player?.uuid || '') }).catch((err) => {
        this.fail('delivery', `playerJoined 事件投递异常：${err?.message || err}`)
      })
    })
    bot.on('playerLeft', (player) => {
      this.emit('playerLeft', { username: String(player?.username || player?.uuid || '') }).catch((err) => {
        this.fail('delivery', `playerLeft 事件投递异常：${err?.message || err}`)
      })
    })
    bot.on('death', (message, reason, player) => {
      this.emit('death', {
        message: String(message || ''),
        reason: String(reason || ''),
        username: String(player?.username || ''),
      }).catch((err) => {
        this.fail('delivery', `death 事件投递异常：${err?.message || err}`)
      })
    })
    bot.on('kicked', (reason) => {
      this.emit('kicked', { reason: String(reason ?? '') }).catch((err) => {
        this.fail('delivery', `kicked 事件投递异常：${err?.message || err}`)
      })
      this.handleBotEnd(`被服务器踢出：${reason || '未知原因'}`)
    })
    bot.on('spawn', () => {
      this.spawned = true
      const name = bot.player?.username || this.username
      this.markConnected(`已进入世界 · ${name}`)
    })
    bot.on('end', (reason) => this.handleBotEnd(String(reason || '连接关闭')))
    bot.on('error', (err) => {
      const normalized = err instanceof Error ? err : new Error(String(err?.message || err))
      this.handleFailure(normalized)
    })
  }

  handleBotEnd(reason) {
    if (this.stopping) return
    this.spawned = false
    this.bot = null
    this.handleFailure(new AdapterError('network', `Mineflayer 连接结束：${reason}`))
  }

  async _disconnect() {
    this.stopping = true
    this.spawned = false
    try {
      this.bot?.quit?.()
    } catch (err) {
      this.log('warn', `bot.quit() 失败：${err?.message || err}`)
    }
    this.bot = null
    try {
      this.rcon?.end()
    } catch {
      /* noop */
    }
    this.rcon = null
    this.rconAvailable = false
  }

  // ---------- 事件归一化 ----------

  _timeSlice() {
    return Math.floor(Date.now() / 1000)
  }

  normalize(nativeType, payload) {
    const p = payload || {}
    switch (nativeType) {
      case 'chat':
        return {
          kind: 'message',
          type: 'chat',
          text: p.message || '',
          userId: p.username,
          userName: p.username || '',
          meta: { native: 'chat' },
        }
      case 'whisper':
        return {
          kind: 'message',
          type: 'whisper',
          text: p.message || '',
          userId: p.username,
          userName: p.username || '',
          meta: { native: 'whisper' },
        }
      case 'playerJoined':
        return {
          kind: 'notice',
          type: 'player_join',
          userName: p.username || '',
          userId: p.username || '',
          meta: { native: 'playerJoined' },
        }
      case 'playerLeft':
        return {
          kind: 'notice',
          type: 'player_quit',
          userName: p.username || '',
          userId: p.username || '',
          meta: { native: 'playerLeft' },
        }
      case 'death':
        return {
          kind: 'notice',
          type: 'death',
          text: [p.reason, p.message].filter(Boolean).join(' '),
          userName: p.username || '',
          meta: { native: 'death', reason: p.reason || '' },
        }
      case 'kicked':
        return {
          kind: 'notice',
          type: 'kicked',
          text: p.reason || '',
          meta: { native: 'kicked' },
        }
      default:
        return null
    }
  }

  // 覆盖 emit 的去重键：平台消息无稳定 id，用 type:username:message:秒级时间片。
  async emit(nativeType, payload, options = {}) {
    const p = payload || {}
    const slice = this._timeSlice()
    const dedupKey = options.dedupKey || [nativeType, p.username || '', p.message || p.reason || '', slice].join(':')
    return super.emit(nativeType, payload, { ...options, dedupKey })
  }

  // ---------- 出站动作（契约 12.2） ----------

  async performAction({ action, args = {} } = {}) {
    const started = Date.now()
    const latencyMs = () => Date.now() - started

    if (action === 'chat') {
      const text = String(args.text ?? args.message ?? '').trim()
      if (!this.bot || !this.spawned) {
        return { ok: false, action, error: 'Mineflayer 客户端未进入世界（未 spawn），无法发送聊天', latencyMs: latencyMs() }
      }
      if (!text) return { ok: false, action, error: '缺少 message 参数', latencyMs: latencyMs() }
      this.bot.chat(text)
      return { ok: true, action, result: { channel: 'mineflayer', message: text }, latencyMs: latencyMs() }
    }

    if (action === 'whisper') {
      const player = String(args.player ?? args.username ?? args.to ?? '').trim()
      const text = String(args.text ?? args.message ?? '').trim()
      if (!this.bot || !this.spawned) {
        return { ok: false, action, error: 'Mineflayer 客户端未进入世界（未 spawn），无法私聊', latencyMs: latencyMs() }
      }
      if (!player || !text) return { ok: false, action, error: '缺少 username 或 message 参数', latencyMs: latencyMs() }
      let channel = 'mineflayer'
      if (typeof this.bot.whisper === 'function') {
        this.bot.whisper(player, text)
      } else {
        // 兜底：通过聊天通道发送 /tell；结果里注明真实通道，不冒充 RCON。
        channel = 'mineflayer-chat'
        this.bot.chat(`/tell ${player} ${text}`)
      }
      return { ok: true, action, result: { channel, player, message: text }, latencyMs: latencyMs() }
    }

    if (action === 'command') {
      const command = String(args.command ?? args.text ?? '').trim()
      if (!command) return { ok: false, action, error: '缺少 command 参数', latencyMs: latencyMs() }
      if (!this.rconConfig?.configured) {
        return {
          ok: false,
          action,
          error: 'RCON 未配置（缺少 rconPort/RCON_PORT 或 RCON 密码）；命令未通过游戏内聊天回退执行',
          latencyMs: latencyMs(),
        }
      }
      try {
        if (!this.rcon) {
          this.rcon = new RconClient({
            host: this.rconConfig.host,
            port: this.rconConfig.port,
            password: this.rconConfig.password,
            timeoutMs: Number(this.env.RCON_TIMEOUT_MS) || DEFAULT_RCON_TIMEOUT_MS,
            log: (level, text) => this.log(level, `[rcon] ${text}`),
          })
        }
        await this.rcon.connect()
        this.rconAvailable = true
        const result = await this.rcon.command(command)
        return { ok: true, action, result: { channel: 'rcon', command, ...result }, latencyMs: latencyMs() }
      } catch (err) {
        this.rconAvailable = false
        this.rcon?.end()
        const kind = classifyError(err)
        return { ok: false, action, error: err?.message || String(err), errorKind: kind, latencyMs: latencyMs() }
      }
    }

    return { ok: false, action, error: `不支持的动作：${action}`, latencyMs: latencyMs() }
  }

  status() {
    return { ...super.status(), actions: ACTIONS.map((x) => ({ ...x })) }
  }
}

export function createAdapter(ctx) {
  return new MinecraftAdapter(ctx)
}
