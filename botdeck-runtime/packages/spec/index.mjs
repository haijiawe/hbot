/**
 * BotDeck 公开规格。
 *
 * 这里只定义契约定，不依赖运行时、UI 或闭源开发端。
 * - Bot 项目 manifest
 * - Bot 插件 manifest 的结构校验
 * - .botpkg 包元数据
 */

import { readFileSync } from 'node:fs'

const ID_RE = /^[a-z][a-z0-9-]{1,39}$/
const PROVIDER_RE = /^(builtin|platform|mcp|plugin:[a-z][a-z0-9-]{1,39})$/
const PACKAGE_FORMAT = 'botdeck.botpkg/v1'
const PLUGIN_LOCK_FORMAT = 'botdeck.plugins.lock/v1'

const isObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value)
const isArray = Array.isArray

export function assertSafeRelativePath(value, label = 'path') {
  const path = String(value || '').trim()
  if (!path) throw new Error(`${label} 不能为空`)
  if (path.startsWith('/') || path.startsWith('\\')) throw new Error(`${label} 不能是绝对路径`)
  if (path.split(/[\\/]/).some((part) => part === '..')) throw new Error(`${label} 不能包含 ..`)
  return path
}

export function validateProjectManifest(input) {
  const errors = []
  if (!isObject(input)) {
    return { ok: false, errors: ['manifest 必须是对象'], manifest: null }
  }
  const manifest = { ...input }

  for (const key of ['id', 'version', 'name', 'type']) {
    if (typeof manifest[key] !== 'string' || !manifest[key].trim()) errors.push(`${key} 不能为空`)
  }
  if (!ID_RE.test(String(manifest.id || ''))) errors.push('id 必须是小写字母、数字或连字符')
  if (!isObject(manifest.runtime)) {
    errors.push('runtime 必须是对象')
  } else {
    if (String(manifest.runtime.protocol || '') !== 'v1') errors.push('runtime.protocol 必须是 v1')
    if (!['node', 'python'].includes(String(manifest.runtime.lang || ''))) errors.push('runtime.lang 必须是 node 或 python')
    try {
      assertSafeRelativePath(manifest.runtime.entry, 'runtime.entry')
    } catch (err) {
      errors.push(err.message)
    }
  }
  if (!isArray(manifest.channels)) errors.push('channels 必须是数组')

  if (manifest.capabilities !== undefined && !isArray(manifest.capabilities)) errors.push('capabilities 必须是数组')
  for (const [index, capability] of (manifest.capabilities || []).entries()) {
    if (!isObject(capability)) {
      errors.push(`capabilities[${index}] 必须是对象`)
      continue
    }
    if (!String(capability.id || '').trim()) errors.push(`capabilities[${index}].id 不能为空`)
    if (!PROVIDER_RE.test(String(capability.provider || ''))) {
      errors.push(`capabilities[${index}].provider 不合法`)
    }
    if (capability.config !== undefined && !isObject(capability.config)) {
      errors.push(`capabilities[${index}].config 必须是对象`)
    }
  }

  if (manifest.plugins !== undefined && !isArray(manifest.plugins)) errors.push('plugins 必须是数组')
  for (const [index, plugin] of (manifest.plugins || []).entries()) {
    if (!isObject(plugin)) {
      errors.push(`plugins[${index}] 必须是对象`)
      continue
    }
    if (!ID_RE.test(String(plugin.id || ''))) errors.push(`plugins[${index}].id 不合法`)
    if (plugin.enabled !== undefined && typeof plugin.enabled !== 'boolean') {
      errors.push(`plugins[${index}].enabled 必须是布尔值`)
    }
  }

  return { ok: errors.length === 0, errors, manifest }
}

export function validatePluginManifest(input) {
  const errors = []
  if (!isObject(input)) {
    return { ok: false, errors: ['plugin manifest 必须是对象'], manifest: null }
  }
  const manifest = { ...input }
  if (String(manifest.schemaVersion || '') !== 'botdeck.plugin/v1') errors.push('schemaVersion 必须是 botdeck.plugin/v1')
  if (!ID_RE.test(String(manifest.id || ''))) errors.push('id 不合法')
  if (!String(manifest.name || '').trim()) errors.push('name 不能为空')
  if (!String(manifest.version || '').trim()) errors.push('version 不能为空')
  try {
    assertSafeRelativePath(manifest.entry, 'entry')
  } catch (err) {
    errors.push(err.message)
  }
  if (!isArray(manifest.provides)) errors.push('provides 必须是数组')
  for (const [index, item] of (manifest.provides || []).entries()) {
    if (!isObject(item)) {
      errors.push(`provides[${index}] 必须是对象`)
      continue
    }
    if (!['tool', 'hook'].includes(String(item.type || ''))) errors.push(`provides[${index}].type 只能是 tool 或 hook`)
    if (!String(item.id || '').trim()) errors.push(`provides[${index}].id 不能为空`)
    if (!['read', 'write', 'high'].includes(String(item.risk || ''))) errors.push(`provides[${index}].risk 不合法`)
  }
  if (manifest.permissions !== undefined && !isArray(manifest.permissions)) errors.push('permissions 必须是数组')
  return { ok: errors.length === 0, errors, manifest }
}


export function validatePluginsLock(input) {
  const errors = []
  if (!isObject(input)) return { ok: false, errors: ['plugins.lock.json 必须是对象'], lock: null }
  const lock = { ...input }
  if (String(lock.schemaVersion || '') !== PLUGIN_LOCK_FORMAT) errors.push(`schemaVersion 必须是 ${PLUGIN_LOCK_FORMAT}`)
  if (!isArray(lock.plugins)) errors.push('plugins 必须是数组')
  const seen = new Set()
  for (const [index, plugin] of (lock.plugins || []).entries()) {
    if (!isObject(plugin)) {
      errors.push(`plugins[${index}] 必须是对象`)
      continue
    }
    const id = String(plugin.id || '')
    if (!ID_RE.test(id)) errors.push(`plugins[${index}].id 不合法`)
    if (seen.has(id)) errors.push(`plugins[${index}].id 重复：${id}`)
    seen.add(id)
    if (!String(plugin.version || '').trim()) errors.push(`plugins[${index}].version 不能为空`)
    if (plugin.enabled !== undefined && typeof plugin.enabled !== 'boolean') errors.push(`plugins[${index}].enabled 必须是布尔值`)
  }
  return { ok: errors.length === 0, errors, lock }
}

export function createPluginsLock(manifest) {
  const plugins = Array.isArray(manifest?.plugins) ? manifest.plugins : []
  if (!plugins.length) return null
  const lock = {
    schemaVersion: PLUGIN_LOCK_FORMAT,
    generatedAt: new Date().toISOString(),
    plugins: plugins.map((plugin) => ({
      id: String(plugin.id || ''),
      version: String(plugin.version || ''),
      enabled: plugin.enabled !== false,
    })),
  }
  const validation = validatePluginsLock(lock)
  if (!validation.ok) throw new Error(validation.errors.join('；'))
  return lock
}

export function validatePackageMeta(input) {
  const errors = []
  if (!isObject(input)) return { ok: false, errors: ['botpkg.json 必须是对象'], meta: null }
  const meta = { ...input }
  if (String(meta.format || '') !== PACKAGE_FORMAT) errors.push(`format 必须是 ${PACKAGE_FORMAT}`)
  if (String(meta.manifest || '') !== 'manifest.json') errors.push('manifest 必须是 manifest.json')
  try {
    assertSafeRelativePath(meta.entry, 'entry')
  } catch (err) {
    errors.push(err.message)
  }
  if (!isArray(meta.files)) errors.push('files 必须是数组')
  return { ok: errors.length === 0, errors, meta }
}

export function createPackageMeta(manifest, files = []) {
  assertSafeRelativePath(manifest?.runtime?.entry, 'runtime.entry')
  return {
    format: PACKAGE_FORMAT,
    createdAt: new Date().toISOString(),
    manifest: 'manifest.json',
    entry: manifest.runtime.entry,
    files: [...new Set(files)].sort(),
  }
}

export function readJson(file) {
  return JSON.parse(readFileSync(file, 'utf8'))
}

export const BOTDECK_PACKAGE_FORMAT = PACKAGE_FORMAT
export const BOTDECK_PLUGIN_LOCK_FORMAT = PLUGIN_LOCK_FORMAT
export const BOTDECK_PROVIDER_RE = PROVIDER_RE
