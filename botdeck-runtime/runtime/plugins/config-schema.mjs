/**
 * 插件配置 schema、敏感字段脱敏与合并。
 *
 * 这里只实现插件配置需要的 JSON Schema 子集，避免把任意 JSON Schema
 * 特性带进运行面；未声明 schema 的旧插件继续按对象配置处理。
 */
export const SECRET_MASK = '••••••'

const isObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value)

function clone(value) {
  if (Array.isArray(value)) return value.map(clone)
  if (isObject(value)) return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, clone(item)]))
  return value
}

function getPath(value, path) {
  let current = value
  for (const part of String(path || '').split('.')) {
    if (!isObject(current) && !Array.isArray(current)) return undefined
    current = current[part]
  }
  return current
}

function setPath(value, path, next) {
  const parts = String(path || '').split('.')
  let current = value
  for (const part of parts.slice(0, -1)) {
    if (!isObject(current[part])) current[part] = {}
    current = current[part]
  }
  current[parts[parts.length - 1]] = next
}

export function normalizeSecretKeys(input) {
  if (!Array.isArray(input)) return []
  const seen = new Set()
  const keys = []
  for (const item of input) {
    const key = String(item || '').trim()
    if (!key || seen.has(key)) continue
    seen.add(key)
    keys.push(key)
  }
  return keys
}

export function redactConfig(config, secretKeys = [], mask = SECRET_MASK) {
  const output = clone(isObject(config) ? config : {})
  for (const path of secretKeys) {
    if (getPath(output, path) !== undefined) setPath(output, path, mask)
  }
  return output
}

/**
 * 前端读到的敏感字段是掩码；保存时掩码或缺失表示“沿用旧值”。
 * 非敏感字段照常覆盖。这样 UI 不需要持有明文。
 */
export function mergeSecretValues(oldConfig, incoming, secretKeys = []) {
  const output = clone(isObject(incoming) ? incoming : {})
  for (const path of secretKeys) {
    const next = getPath(output, path)
    if (next !== SECRET_MASK && next !== undefined) continue
    const old = getPath(oldConfig, path)
    if (old !== undefined) setPath(output, path, clone(old))
  }
  return output
}

export function validateConfig(config, schema, path = 'config') {
  if (!schema || typeof schema !== 'object') {
    return isObject(config) ? [] : [`${path} 必须是对象`]
  }
  return validateNode(config, schema, path)
}

function validateNode(value, schema, path) {
  const errors = []
  if (!schema || typeof schema !== 'object') return errors
  const type = schema.type || (schema.properties ? 'object' : '')

  if (value === undefined || value === null) return errors

  if (type === 'object') {
    if (!isObject(value)) return [`${path} 必须是对象`]
    for (const key of Array.isArray(schema.required) ? schema.required : []) {
      if (value[key] === undefined || value[key] === null) errors.push(`${path}.${key} 必填`)
    }
    for (const [key, child] of Object.entries(value)) {
      const prop = isObject(schema.properties) ? schema.properties[key] : undefined
      if (!prop) {
        if (schema.additionalProperties === false) errors.push(`${path}.${key} 不是允许的字段`)
        continue
      }
      errors.push(...validateNode(child, prop, `${path}.${key}`))
    }
    return errors
  }

  if (type === 'array') {
    if (!Array.isArray(value)) return [`${path} 必须是数组`]
    if (schema.items) value.forEach((item, index) => errors.push(...validateNode(item, schema.items, `${path}[${index}]`)))
    return errors
  }

  if (type === 'string') {
    if (typeof value !== 'string') return [`${path} 必须是字符串`]
    if (typeof schema.minLength === 'number' && value.length < schema.minLength) errors.push(`${path} 至少 ${schema.minLength} 个字符`)
    if (typeof schema.maxLength === 'number' && value.length > schema.maxLength) errors.push(`${path} 最多 ${schema.maxLength} 个字符`)
    if (Array.isArray(schema.enum) && !schema.enum.includes(value)) errors.push(`${path} 必须是 ${schema.enum.join(' / ')}`)
    return errors
  }

  if (type === 'number' || type === 'integer') {
    if (typeof value !== 'number' || !Number.isFinite(value)) return [`${path} 必须是数字`]
    if (type === 'integer' && !Number.isInteger(value)) errors.push(`${path} 必须是整数`)
    if (typeof schema.minimum === 'number' && value < schema.minimum) errors.push(`${path} 不能小于 ${schema.minimum}`)
    if (typeof schema.maximum === 'number' && value > schema.maximum) errors.push(`${path} 不能大于 ${schema.maximum}`)
    return errors
  }

  if (type === 'boolean' && typeof value !== 'boolean') errors.push(`${path} 必须是布尔值`)
  return errors
}
