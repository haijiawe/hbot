/**
 * 插件 manifest 校验。
 *
 * 这一层只做静态校验，不执行插件代码。目标是让错误在安装时暴露，
 * 而不是等到运行时才出现“插件没加载”“工具找不到”。
 */
import { createHash } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import { isAbsolute, relative, resolve } from 'node:path'
import { normalizeSecretKeys, validateConfig } from './config-schema.mjs'

export const PLUGIN_SCHEMA_VERSION = 'botdeck.plugin/v1'
export const RUNTIME_VERSION = '0.1.0'
export const INTEGRITY_ALGORITHM = 'sha256'

const PLUGIN_ID_RE = /^[a-z][a-z0-9-]{1,39}$/
const TOOL_ID_RE = /^[a-z][a-zA-Z0-9._-]{0,79}$/
const VERSION_RE = /^(\d+)\.(\d+)\.(\d+)$/
const ALLOWED_PERMISSIONS = new Set([
  'message:read',
  'message:modify',
  'log:write',
  'network:outbound',
  'plugin:file',
  'knowledge:search',
])
const ALLOWED_PROVIDES = new Set(['tool', 'hook'])
const ALLOWED_RISKS = new Set(['read', 'write', 'high'])
const ALLOWED_KINDS = new Set(['tool', 'hook', 'bundle'])

export function readPluginManifest(pluginDir, filename = 'plugin.json') {
  const path = resolve(pluginDir, filename)
  if (!existsSync(path)) return { ok: false, error: `缺少 ${filename}` }
  try {
    const raw = JSON.parse(readFileSync(path, 'utf8'))
    return { ok: true, raw, path }
  } catch (err) {
    return { ok: false, error: `plugin.json 解析失败：${err.message}` }
  }
}

export function validatePluginManifest(raw, { runtimeVersion = RUNTIME_VERSION } = {}) {
  const errors = []
  const warnings = []
  const value = raw && typeof raw === 'object' && !Array.isArray(raw) ? raw : {}

  if (value.schemaVersion !== PLUGIN_SCHEMA_VERSION) {
    errors.push(`schemaVersion 必须是 ${PLUGIN_SCHEMA_VERSION}`)
  }

  const id = String(value.id || '').trim()
  if (!PLUGIN_ID_RE.test(id)) errors.push('id 必须是小写字母开头、2–40 位的字母/数字/连字符')

  const name = String(value.name || '').trim()
  if (!name || name.length > 40) errors.push('name 必填，且不超过 40 字')

  const version = String(value.version || '').trim()
  if (!VERSION_RE.test(version)) errors.push('version 必须是 x.y.z 语义化版本')

  const entry = String(value.entry || '').trim()
  if (!entry) errors.push('entry 必填')
  else if (isAbsolute(entry) || entry.startsWith('/')) errors.push('entry 不允许绝对路径')
  else if (relative('.', entry).startsWith('..')) errors.push('entry 不允许路径穿越')

  const runtimeRange = String(value.runtime || '*').trim()
  const rangeCheck = satisfiesRange(runtimeVersion, runtimeRange)
  if (!rangeCheck.ok) errors.push(`runtime 范围不兼容：${rangeCheck.error}`)

  const permissions = Array.isArray(value.permissions) ? value.permissions.map(String) : []
  for (const permission of permissions) {
    if (!ALLOWED_PERMISSIONS.has(permission)) errors.push(`未知权限：${permission}`)
  }

  const provides = Array.isArray(value.provides) ? value.provides : []
  if (!provides.length) errors.push('provides 至少需要一项')
  for (const [index, item] of provides.entries()) {
    if (!item || typeof item !== 'object') {
      errors.push(`provides[${index}] 必须是对象`)
      continue
    }
    const type = String(item.type || '')
    if (!ALLOWED_PROVIDES.has(type)) {
      errors.push(`provides[${index}].type 只支持 tool / hook（P0）`)
    }
    const toolId = String(item.id || '').trim()
    if (!TOOL_ID_RE.test(toolId)) errors.push(`provides[${index}].id 不合法`)
    const risk = String(item.risk || 'read')
    if (!ALLOWED_RISKS.has(risk)) errors.push(`provides[${index}].risk 不合法`)
    if (type === 'tool' && !item.description) warnings.push(`provides[${index}] 建议填写 description`)
  }

  const kind = String(value.kind || deriveKind(provides))
  if (!ALLOWED_KINDS.has(kind)) errors.push('kind 只支持 tool / hook / bundle')

  if (value.signature !== undefined && typeof value.signature !== 'string') errors.push('signature 必须是字符串')
  if (value.defaultConfig !== undefined && (typeof value.defaultConfig !== 'object' || Array.isArray(value.defaultConfig))) {
    errors.push('defaultConfig 必须是对象')
  }
  if (value.defaultConfig && typeof value.defaultConfig === 'object' && !Array.isArray(value.defaultConfig)) {
    for (const item of validateConfig(value.defaultConfig, value.configSchema, 'defaultConfig')) errors.push(item)
  }

  let configSchema = null
  if (value.configSchema !== undefined) {
    if (typeof value.configSchema !== 'object' || Array.isArray(value.configSchema)) errors.push('configSchema 必须是对象')
    else {
      configSchema = value.configSchema
      const type = configSchema.type || (configSchema.properties ? 'object' : '')
      if (type !== 'object') errors.push('configSchema.type 必须是 object')
    }
  }

  let configSecretKeys = []
  if (value.configSecretKeys !== undefined) {
    if (!Array.isArray(value.configSecretKeys)) errors.push('configSecretKeys 必须是数组')
    else configSecretKeys = normalizeSecretKeys(value.configSecretKeys)
  }

  let integrity = null
  if (value.integrity !== undefined) {
    if (typeof value.integrity !== 'object' || Array.isArray(value.integrity)) {
      errors.push('integrity 必须是对象')
    } else {
      if (String(value.integrity.algorithm || '') !== INTEGRITY_ALGORITHM) {
        errors.push(`integrity.algorithm 只支持 ${INTEGRITY_ALGORITHM}`)
      }
      const files = Array.isArray(value.integrity.files) ? value.integrity.files : []
      if (!files.length) errors.push('integrity.files 至少需要一个文件')
      integrity = { algorithm: INTEGRITY_ALGORITHM, files: [] }
      const seen = new Set()
      for (const [index, item] of files.entries()) {
        if (!item || typeof item !== 'object') {
          errors.push(`integrity.files[${index}] 必须是对象`)
          continue
        }
        const filePath = String(item.path || '').trim()
        const sha256 = String(item.sha256 || '').trim().toLowerCase()
        if (!filePath || isAbsolute(filePath) || filePath.startsWith('/') || relative('.', filePath).startsWith('..')) {
          errors.push(`integrity.files[${index}].path 必须是插件目录内的相对路径`)
        } else if (seen.has(filePath)) {
          errors.push(`integrity.files 重复声明：${filePath}`)
        } else {
          seen.add(filePath)
        }
        if (!/^[a-f0-9]{64}$/.test(sha256)) errors.push(`integrity.files[${index}].sha256 必须是 64 位小写十六进制`)
        integrity.files.push({ path: filePath, sha256 })
      }
      if (seen.size && !seen.has(entry.replace(/^[.]\//, ''))) errors.push('integrity.files 必须包含 entry 文件')
    }
  }

  if (!value.signature) warnings.push('未签名插件：仅允许本地开发环境加载')

  const manifest = {
    schemaVersion: PLUGIN_SCHEMA_VERSION,
    id,
    name,
    version,
    description: String(value.description || '').trim().slice(0, 200),
    kind,
    entry,
    runtime: runtimeRange,
    permissions,
    provides: provides.map((item, index) => ({
      type: String(item.type || ''),
      id: String(item.id || '').trim(),
      label: String(item.label || item.id || `提供 ${index + 1}`).trim().slice(0, 60),
      description: String(item.description || '').trim().slice(0, 200),
      risk: String(item.risk || 'read'),
    })),
    signature: String(value.signature || ''),
    defaultConfig: value.defaultConfig && typeof value.defaultConfig === 'object' ? value.defaultConfig : {},
    configSchema,
    configSecretKeys,
    integrity,
  }

  return { ok: errors.length === 0, manifest, errors, warnings }
}

export function verifyPluginIntegrity(pluginDir, manifest) {
  const files = Array.isArray(manifest?.integrity?.files) ? manifest.integrity.files : []
  if (!files.length) return { ok: true, status: 'unverified', errors: [], checked: 0 }
  const errors = []
  for (const item of files) {
    const target = resolve(pluginDir, item.path)
    const rel = relative(pluginDir, target)
    if (rel.startsWith('..') || isAbsolute(rel)) {
      errors.push(`${item.path} 越出插件目录`)
      continue
    }
    if (!existsSync(target)) {
      errors.push(`${item.path} 不存在`)
      continue
    }
    const digest = createHash('sha256').update(readFileSync(target)).digest('hex')
    if (digest !== item.sha256) errors.push(`${item.path} 哈希不匹配`)
  }
  return { ok: errors.length === 0, status: errors.length ? 'invalid' : 'verified', errors, checked: files.length }
}

function deriveKind(provides) {
  const types = new Set(provides.map((item) => item?.type))
  if (types.size === 1 && types.has('tool')) return 'tool'
  if (types.size === 1 && types.has('hook')) return 'hook'
  return 'bundle'
}

export function satisfiesRange(version, range) {
  if (!range || range === '*' || range === 'latest') return { ok: true }
  const current = parseVersion(version)
  if (!current) return { ok: false, error: `当前版本 ${version} 不合法` }
  const comparators = String(range).trim().split(/\s+/).filter(Boolean)
  for (const comparator of comparators) {
    const match = comparator.match(/^(>=|<=|>|<|=)?v?(\d+\.\d+\.\d+)$/)
    if (!match) return { ok: false, error: `无法解析 ${comparator}` }
    const operator = match[1] || '='
    const target = parseVersion(match[2])
    const cmp = compareVersion(current, target)
    const pass =
      operator === '>=' ? cmp >= 0 :
      operator === '<=' ? cmp <= 0 :
      operator === '>' ? cmp > 0 :
      operator === '<' ? cmp < 0 :
      cmp === 0
    if (!pass) return { ok: false, error: `${version} 不满足 ${range}` }
  }
  return { ok: true }
}

function parseVersion(value) {
  const match = VERSION_RE.exec(String(value || ''))
  if (!match) return null
  return [Number(match[1]), Number(match[2]), Number(match[3])]
}

function compareVersion(a, b) {
  for (let i = 0; i < 3; i += 1) {
    if (a[i] !== b[i]) return a[i] - b[i]
  }
  return 0
}
