/**
 * 飞书长连接 pbbp2 帧编解码（零依赖 protobuf 子集）。
 *
 * 只实现飞书 WS 长连接需要的 Frame/Header 字段：
 *   Frame: SeqID(1) LogID(2) service(3) method(4) headers(5) payloadEncoding(6)
 *          payloadType(7) payload(8) LogIDNew(9)
 *   Header: key(1) value(2)
 *
 * 协议依据：飞书官方 Node SDK 的 pbbp2 定义。这里保留最小实现，避免把 30MB SDK
 * 整包塞进项目；真实连接前仍用官方文档/真实凭据校验。
 */

const FRAME_CONTROL = 0
const FRAME_DATA = 1

export const FRAME_TYPES = { control: FRAME_CONTROL, data: FRAME_DATA }

function writeVarint(value, out) {
  let n = Number(value) || 0
  if (n < 0) n = 0
  while (n > 0x7f) {
    out.push((n & 0x7f) | 0x80)
    n = Math.floor(n / 128)
  }
  out.push(n & 0x7f)
}

function readVarint(buf, state) {
  let result = 0
  let shift = 0
  for (;;) {
    if (state.offset >= buf.length) throw new Error('pbbp2 帧 varint 截断')
    const byte = buf[state.offset++]
    result += (byte & 0x7f) * 2 ** shift
    if ((byte & 0x80) === 0) return result
    shift += 7
    if (shift > 49) throw new Error('pbbp2 帧 varint 过长')
  }
}

function fieldVarint(field, value, out) {
  writeVarint((field << 3) | 0, out)
  writeVarint(value, out)
}

function fieldBytes(field, value, out) {
  const bytes = Buffer.isBuffer(value) ? value : Buffer.from(String(value ?? ''), 'utf8')
  writeVarint((field << 3) | 2, out)
  writeVarint(bytes.length, out)
  out.push(...bytes)
}

function encodeHeader(header) {
  const out = []
  fieldBytes(1, header.key || '', out)
  fieldBytes(2, header.value ?? '', out)
  return Buffer.from(out)
}

function decodeHeader(buf) {
  const state = { offset: 0 }
  const header = { key: '', value: '' }
  while (state.offset < buf.length) {
    const tag = readVarint(buf, state)
    const field = tag >>> 3
    const wire = tag & 7
    if (wire === 2) {
      const length = readVarint(buf, state)
      const value = buf.subarray(state.offset, state.offset + length).toString('utf8')
      state.offset += length
      if (field === 1) header.key = value
      else if (field === 2) header.value = value
    } else {
      skipField(wire, buf, state)
    }
  }
  return header
}

function skipField(wire, buf, state) {
  if (wire === 0) {
    readVarint(buf, state)
    return
  }
  if (wire === 1) {
    state.offset += 8
    return
  }
  if (wire === 2) {
    const length = readVarint(buf, state)
    state.offset += length
    return
  }
  if (wire === 5) {
    state.offset += 4
    return
  }
  throw new Error(`不支持的 pbbp2 wire type ${wire}`)
}

/**
 * 编码一帧 pbbp2。
 * @param {{SeqID?:number,LogID?:number,service:number,method:number,headers?:Array<{key:string,value:string}>,payloadEncoding?:string,payloadType?:string,payload?:Buffer|Uint8Array|string,LogIDNew?:string}} frame
 * @returns {Buffer}
 */
export function encodePbbp2Frame(frame = {}) {
  const out = []
  fieldVarint(1, frame.SeqID || 0, out)
  fieldVarint(2, frame.LogID || 0, out)
  fieldVarint(3, Number(frame.service) || 0, out)
  fieldVarint(4, Number(frame.method) || 0, out)
  for (const header of frame.headers || []) {
    fieldBytes(5, encodeHeader(header), out)
  }
  if (frame.payloadEncoding != null) fieldBytes(6, frame.payloadEncoding, out)
  if (frame.payloadType != null) fieldBytes(7, frame.payloadType, out)
  if (frame.payload != null) {
    const payload = Buffer.isBuffer(frame.payload)
      ? frame.payload
      : typeof frame.payload === 'string'
        ? Buffer.from(frame.payload, 'utf8')
        : Buffer.from(frame.payload)
    fieldBytes(8, payload, out)
  }
  if (frame.LogIDNew != null) fieldBytes(9, frame.LogIDNew, out)
  return Buffer.from(out)
}

/**
 * 解码一帧 pbbp2。容错未知字段，但缺 required 字段时抛错。
 * @param {Buffer|Uint8Array} buffer
 */
export function decodePbbp2Frame(buffer) {
  const buf = Buffer.isBuffer(buffer) ? buffer : Buffer.from(buffer)
  const state = { offset: 0 }
  const frame = {
    SeqID: 0,
    LogID: 0,
    service: 0,
    method: 0,
    headers: [],
    payloadEncoding: '',
    payloadType: '',
    payload: Buffer.alloc(0),
    LogIDNew: '',
  }
  const seen = new Set()
  while (state.offset < buf.length) {
    const tag = readVarint(buf, state)
    const field = tag >>> 3
    const wire = tag & 7
    seen.add(field)
    if (wire === 0) {
      const value = readVarint(buf, state)
      if (field === 1) frame.SeqID = value
      else if (field === 2) frame.LogID = value
      else if (field === 3) frame.service = value
      else if (field === 4) frame.method = value
      continue
    }
    if (wire === 2) {
      const length = readVarint(buf, state)
      const bytes = buf.subarray(state.offset, state.offset + length)
      state.offset += length
      if (field === 5) frame.headers.push(decodeHeader(bytes))
      else if (field === 6) frame.payloadEncoding = bytes.toString('utf8')
      else if (field === 7) frame.payloadType = bytes.toString('utf8')
      else if (field === 8) frame.payload = Buffer.from(bytes)
      else if (field === 9) frame.LogIDNew = bytes.toString('utf8')
      continue
    }
    skipField(wire, buf, state)
  }
  for (const required of [1, 2, 3, 4]) {
    if (!seen.has(required)) throw new Error(`pbbp2 帧缺少 required 字段 ${required}`)
  }
  return frame
}

export function headerValue(frame, key) {
  return (frame?.headers || []).find((h) => h.key === key)?.value || ''
}

export function frameType(frame) {
  return headerValue(frame, 'type')
}
