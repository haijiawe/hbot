/**
 * 零依赖 WebSocket 服务端（RFC6455 子集），用于入站场景：
 * - NapCat / OneBot 11 反向 WS（ws://127.0.0.1:xxxx/onebot/v11/ws）
 * - 测试里的假 Gateway
 *
 * 只实现适配器需要的能力：握手、文本帧、分片、ping/pong、close。
 * 出站连接统一用 Node 22 自带的全局 WebSocket，不重复实现客户端。
 */
import { createServer } from 'node:http'
import { createHash, randomUUID } from 'node:crypto'
import { EventEmitter } from 'node:events'

const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11'

export function acceptKey(key) {
  return createHash('sha1')
    .update(String(key) + GUID)
    .digest('base64')
}

export class WsConnection extends EventEmitter {
  constructor(socket, req) {
    super()
    this.socket = socket
    this.req = req
    this.id = randomUUID()
    this.buffer = Buffer.alloc(0)
    this.fragments = []
    this.fragmentOpcode = 0
    this.closed = false
    this.isAlive = true

    socket.on('data', (chunk) => this.#onData(chunk))
    socket.on('error', (err) => {
      this.isAlive = false
      if (!this.closed) this.emit('error', err)
      this.#finish()
    })
    socket.on('close', () => {
      this.isAlive = false
      this.#finish()
    })
  }

  #finish() {
    if (this.closed) return
    this.closed = true
    this.emit('close')
  }

  #onData(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk])
    for (;;) {
      const parsed = this.#parseFrame()
      if (!parsed) break
      this.#handleFrame(parsed)
    }
  }

  #parseFrame() {
    const buf = this.buffer
    if (buf.length < 2) return null
    const fin = (buf[0] & 0x80) !== 0
    const opcode = buf[0] & 0x0f
    const masked = (buf[1] & 0x80) !== 0
    let length = buf[1] & 0x7f
    let offset = 2
    if (length === 126) {
      if (buf.length < offset + 2) return null
      length = buf.readUInt16BE(offset)
      offset += 2
    } else if (length === 127) {
      if (buf.length < offset + 8) return null
      const high = buf.readUInt32BE(offset)
      const low = buf.readUInt32BE(offset + 4)
      if (high !== 0) throw new Error('payload too large')
      length = low
      offset += 8
    }
    let maskKey = null
    if (masked) {
      if (buf.length < offset + 4) return null
      maskKey = buf.subarray(offset, offset + 4)
      offset += 4
    }
    if (buf.length < offset + length) return null
    let payload = buf.subarray(offset, offset + length)
    if (maskKey) {
      payload = Buffer.from(payload)
      for (let i = 0; i < payload.length; i += 1) payload[i] ^= maskKey[i % 4]
    }
    this.buffer = buf.subarray(offset + length)
    return { fin, opcode, payload, masked }
  }

  #handleFrame({ fin, opcode, payload }) {
    if (opcode === 0x8) {
      const code = payload.length >= 2 ? payload.readUInt16BE(0) : 1000
      this.close(code)
      return
    }
    if (opcode === 0x9) {
      this.#sendFrame(0xa, payload)
      return
    }
    if (opcode === 0xa) {
      this.isAlive = true
      return
    }
    if (opcode === 0x0) {
      this.fragments.push(payload)
    } else if (opcode === 0x1 || opcode === 0x2) {
      this.fragments = [payload]
      this.fragmentOpcode = opcode
    } else {
      return
    }
    if (!fin) return
    const full = Buffer.concat(this.fragments)
    this.fragments = []
    if (this.fragmentOpcode === 0x1) {
      this.emit('message', full.toString('utf8'))
    } else {
      this.emit('binary', full)
    }
  }

  #sendFrame(opcode, payload) {
    if (this.closed || this.socket.destroyed) return false
    const data = Buffer.isBuffer(payload) ? payload : Buffer.from(String(payload ?? ''), 'utf8')
    let header
    if (data.length < 126) {
      header = Buffer.from([0x80 | opcode, data.length])
    } else if (data.length < 65536) {
      header = Buffer.alloc(4)
      header[0] = 0x80 | opcode
      header[1] = 126
      header.writeUInt16BE(data.length, 2)
    } else {
      header = Buffer.alloc(10)
      header[0] = 0x80 | opcode
      header[1] = 127
      header.writeUInt32BE(0, 2)
      header.writeUInt32BE(data.length, 6)
    }
    this.socket.write(Buffer.concat([header, data]))
    return true
  }

  send(payload) {
    if (Buffer.isBuffer(payload)) return this.#sendFrame(0x2, payload)
    const text = typeof payload === 'string' ? payload : JSON.stringify(payload)
    return this.#sendFrame(0x1, text)
  }

  sendBinary(payload) {
    return this.#sendFrame(0x2, Buffer.isBuffer(payload) ? payload : Buffer.from(payload))
  }

  ping() {
    return this.#sendFrame(0x9, '')
  }

  close(code = 1000, reason = '') {
    if (this.closed) return
    try {
      const reasonBytes = Buffer.from(String(reason), 'utf8').subarray(0, 123)
      const payload = Buffer.alloc(2 + reasonBytes.length)
      payload.writeUInt16BE(Number(code) || 1000, 0)
      reasonBytes.copy(payload, 2)
      this.#sendFrame(0x8, payload)
      this.socket.end()
    } catch {
      /* noop */
    }
    this.#finish()
  }
}

/**
 * 在已有 http server 上挂 WebSocket 升级处理。
 * @param {import('node:http').Server} server
 * @param {{ path?: string, verify?: (req) => boolean|{ok:boolean,status?:number,code?:number,reason?:string}, onConnection: (conn, req) => void }} options
 */
export function attachWsServer(server, { path = '/', verify, onConnection } = {}) {
  if (typeof onConnection !== 'function') throw new Error('attachWsServer 需要 onConnection')
  const handler = (req, socket) => {
    const url = new URL(req.url || '/', 'http://127.0.0.1')
    if (path && url.pathname !== path) return destroyUpgrade(socket, 404)
    const key = req.headers['sec-websocket-key']
    if (!key || String(req.headers.upgrade || '').toLowerCase() !== 'websocket') return destroyUpgrade(socket, 400)
    if (verify) {
      const verdict = verify(req, url)
      const ok = verdict === true || verdict?.ok === true
      if (!ok) {
        const status = verdict?.status || 401
        return destroyUpgrade(socket, status)
      }
    }
    socket.write(
      [
        'HTTP/1.1 101 Switching Protocols',
        'Upgrade: websocket',
        'Connection: Upgrade',
        `Sec-WebSocket-Accept: ${acceptKey(key)}`,
        '',
        '',
      ].join('\r\n'),
    )
    const conn = new WsConnection(socket, req)
    try {
      onConnection(conn, req)
    } catch (err) {
      conn.close(1011, String(err.message || err))
    }
  }
  server.on('upgrade', handler)
  return () => server.off('upgrade', handler)
}

function destroyUpgrade(socket, status = 400) {
  try {
    socket.write(`HTTP/1.1 ${status} ${statusText(status)}\r\nConnection: close\r\n\r\n`)
  } catch {
    /* noop */
  }
  socket.destroy()
}

function statusText(code) {
  const map = { 400: 'Bad Request', 401: 'Unauthorized', 403: 'Forbidden', 404: 'Not Found' }
  return map[code] || 'Error'
}

/**
 * 独立 WS 服务（适配器入站端口用）。
 * @returns {Promise<{port:number, close:()=>Promise<void>, connections: Set<WsConnection>}>}
 */
export function createWsServer({ port = 0, host = '127.0.0.1', path = '/', verify, onConnection } = {}) {
  const connections = new Set()
  const server = createServer((req, res) => {
    res.writeHead(426, { 'content-type': 'text/plain; charset=utf-8' })
    res.end('WebSocket endpoint')
  })
  attachWsServer(server, {
    path,
    verify,
    onConnection: (conn, req) => {
      connections.add(conn)
      conn.on('close', () => connections.delete(conn))
      onConnection?.(conn, req)
    },
  })
  return new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, host, () => {
      const actual = server.address()
      resolve({
        port: typeof actual === 'object' && actual ? actual.port : port,
        server,
        connections,
        close: () =>
          new Promise((done) => {
            for (const conn of connections) conn.close(1001, 'server closing')
            connections.clear()
            server.close(() => done())
          }),
      })
    })
  })
}
