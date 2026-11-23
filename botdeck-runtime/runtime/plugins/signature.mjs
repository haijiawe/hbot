/**
 * 插件 manifest 的 Ed25519 签名。
 *
 * 签名只覆盖 manifest 内容，不覆盖插件代码；代码完整性由包哈希另行处理。
 * 未签名插件只允许本地开发加载；从 catalog 安装时必须带有效签名。
 */
import { readFileSync } from 'node:fs'
import { createPublicKey, sign, verify } from 'node:crypto'

export const TRUSTED_KEYS_FILE = 'trusted-keys.json'

function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`
  if (value && typeof value === 'object') {
    return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(',')}}`
  }
  return JSON.stringify(value)
}

export function canonicalPluginPayload(raw) {
  const value = raw && typeof raw === 'object' && !Array.isArray(raw) ? { ...raw } : {}
  delete value.signature
  return canonical(value)
}

export function signPluginPayload(raw, privateKeyPem) {
  const signature = sign(null, Buffer.from(canonicalPluginPayload(raw)), privateKeyPem)
  return `ed25519:${signature.toString('base64')}`
}

export function loadTrustedKeys(file) {
  let raw
  try {
    raw = JSON.parse(readFileSync(file, 'utf8'))
  } catch {
    return []
  }
  const keys = []
  for (const key of Array.isArray(raw?.keys) ? raw.keys : []) {
    try {
      const publicKey = createPublicKey(String(key.publicKey || ''))
      keys.push({ id: String(key.id || ''), publicKey })
    } catch {
      /* 跳过畸形信任密钥，不让单个坏 key 阻断其他 key */
    }
  }
  return keys
}

export function verifyPluginSignature(raw, trustedKeys = []) {
  const signature = String(raw?.signature || '')
  if (!signature) return { ok: false, status: 'unsigned', error: '未签名插件：仅允许本地开发加载' }
  const [algorithm, encoded] = signature.split(':')
  if (algorithm !== 'ed25519' || !encoded) return { ok: false, status: 'invalid', error: '签名格式必须是 ed25519:<base64>' }
  if (!trustedKeys.length) return { ok: false, status: 'untrusted', error: '没有可用的插件信任密钥' }
  const payload = Buffer.from(canonicalPluginPayload(raw))
  for (const key of trustedKeys) {
    try {
      if (verify(null, payload, key.publicKey, Buffer.from(encoded, 'base64'))) return { ok: true, status: 'verified', keyId: key.id }
    } catch {
      /* 继续尝试下一个 key */
    }
  }
  return { ok: false, status: 'invalid', error: '插件签名无效' }
}
