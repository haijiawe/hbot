/**
 * 巡检设置：全局阈值 + 告警通知通道。
 *
 * - 阈值可调，但范围有限，避免把“关掉告警”误当成配置；
 * - 通知 URL / token 是敏感值，对外只返回掩码和 hasToken；
 * - 文件权限按 0600 写入，配置与通知投递状态分开存放。
 */
import { createHmac } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { DEFAULT_THRESHOLDS } from './inspection.mjs'

export const DEFAULT_NOTIFY = {
  enabled: false,
  type: 'generic',
  url: '',
  token: '',
  minSeverity: 'critical',
  ackReminderMinutes: 30,
  escalationMinutes: 60,
}

const LIMITS = {
  windowMinutes: [1, 60],
  latencyWarnMs: [50, 2000],
  successRateWarnPct: [50, 100],
  errorBurstCount: [1, 100],
  restartLoopCount: [1, 10],
  crashLoopCount: [1, 10],
}

const BOT_OVERRIDE_LIMITS = {
  latencyWarnMs: [50, 2000],
  successRateWarnPct: [50, 100],
  errorBurstCount: [1, 100],
  restartLoopCount: [1, 10],
  crashLoopCount: [1, 10],
}

const MAX_BOT_OVERRIDES = 20
const BOT_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{0,63}$/

const clone = (value) => JSON.parse(JSON.stringify(value))

export const defaultInspectionSettings = () => ({
  version: 1,
  updatedAt: null,
  thresholds: { ...DEFAULT_THRESHOLDS, botOverrides: {} },
  notify: { ...DEFAULT_NOTIFY },
})

const intInRange = (value, [min, max]) => {
  const number = Number(value)
  if (!Number.isInteger(number) || number < min || number > max) return null
  return number
}

/** Webhook 地址只允许公网 HTTPS，或本机回环 HTTP 用于联调。 */
export function validateWebhookUrl(value, { allowEmpty = true } = {}) {
  const raw = String(value || '').trim()
  if (!raw) return allowEmpty ? { ok: true, url: '' } : { ok: false, error: '缺少 Webhook URL' }
  let parsed
  try {
    parsed = new URL(raw)
  } catch {
    return { ok: false, error: 'Webhook URL 格式不合法' }
  }
  if (parsed.username || parsed.password) return { ok: false, error: 'Webhook URL 不应包含用户名或密码' }
  const host = parsed.hostname.toLowerCase()
  const loopback = host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]'
  if (parsed.protocol !== 'https:' && !(parsed.protocol === 'http:' && loopback)) {
    return { ok: false, error: 'Webhook 只允许 HTTPS；本机回环地址可用 HTTP 联调' }
  }
  if (raw.length > 2000) return { ok: false, error: 'Webhook URL 过长' }
  return { ok: true, url: raw }
}

const normalizeNotify = (raw, base) => {
  const next = { ...base }
  if (raw && typeof raw === 'object') {
    if (raw.enabled !== undefined) next.enabled = raw.enabled === true
    if (raw.type !== undefined) {
      if (!['generic', 'feishu'].includes(String(raw.type))) return { error: '通知类型只能是 generic 或 feishu' }
      next.type = String(raw.type)
    }
    if (raw.minSeverity !== undefined) {
      if (!['critical', 'warning'].includes(String(raw.minSeverity))) return { error: '通知级别只能是 critical 或 warning' }
      next.minSeverity = String(raw.minSeverity)
    }
    if (raw.url !== undefined) {
      const checked = validateWebhookUrl(raw.url)
      if (!checked.ok) return { error: checked.error }
      next.url = checked.url
    }
    if (raw.token !== undefined) {
      const token = String(raw.token || '')
      if (token.length > 1000) return { error: '通知 token 过长' }
      next.token = token
    }
    for (const key of ['ackReminderMinutes', 'escalationMinutes']) {
      if (raw[key] === undefined) continue
      const value = intInRange(raw[key], [0, 1440])
      if (value === null) return { error: `${key} 需在 0–1440 分钟内` }
      next[key] = value
    }
    if (raw.clearToken === true) next.token = ''
  }
  if (next.enabled && !next.url) return { error: '启用通知前必须先配置 Webhook URL' }
  return { notify: next }
}

const normalizeBotOverrides = (raw) => {
  if (raw === undefined) return { value: undefined, errors: [] }
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    return { value: null, errors: ['botOverrides 必须是对象'] }
  }
  const entries = Object.entries(raw)
  if (entries.length > MAX_BOT_OVERRIDES) {
    return { value: null, errors: [`botOverrides 最多 ${MAX_BOT_OVERRIDES} 个实例`] }
  }
  const value = {}
  const errors = []
  for (const [botId, item] of entries) {
    if (!BOT_ID_PATTERN.test(botId)) {
      errors.push(`实例 ID 不合法：${botId}`)
      continue
    }
    if (!item || typeof item !== 'object' || Array.isArray(item)) {
      errors.push(`${botId} 的阈值覆盖必须是对象`)
      continue
    }
    const row = {}
    for (const [key, range] of Object.entries(BOT_OVERRIDE_LIMITS)) {
      if (item[key] === undefined) continue
      const number = intInRange(item[key], range)
      if (number === null) {
        errors.push(`${botId}.${key} 需在 ${range[0]}–${range[1]} 范围内`)
        continue
      }
      row[key] = number
    }
    if (Object.keys(row).length) value[botId] = row
  }
  return { value, errors }
}

export function mergeInspectionSettings(current, patch = {}) {
  patch = patch && typeof patch === 'object' && !Array.isArray(patch) ? patch : {}
  const next = {
    ...clone(current),
    thresholds: { ...clone(current.thresholds), botOverrides: { ...(current.thresholds.botOverrides || {}) } },
    notify: { ...current.notify },
  }
  const errors = []
  const rawThresholds = patch.thresholds && typeof patch.thresholds === 'object' ? patch.thresholds : {}
  for (const [key, range] of Object.entries(LIMITS)) {
    if (rawThresholds[key] === undefined) continue
    const value = intInRange(rawThresholds[key], range)
    if (value === null) {
      errors.push(`${key} 需在 ${range[0]}–${range[1]} 范围内`)
      continue
    }
    next.thresholds[key] = value
  }
  const overridesResult = normalizeBotOverrides(rawThresholds.botOverrides)
  if (overridesResult.errors.length) errors.push(...overridesResult.errors)
  else if (overridesResult.value !== undefined) next.thresholds.botOverrides = overridesResult.value
  const notifyResult = normalizeNotify(patch.notify, current.notify)
  if ('error' in notifyResult) errors.push(notifyResult.error)
  else next.notify = notifyResult.notify
  if (errors.length) return { ok: false, errors }
  next.updatedAt = new Date().toISOString()
  return { ok: true, settings: next }
}

export function maskWebhookUrl(url) {
  const raw = String(url || '')
  if (!raw) return ''
  try {
    const parsed = new URL(raw)
    return `${parsed.origin}/…`
  } catch {
    return '格式无效'
  }
}

export function publicInspectionSettings(settings) {
  return {
    version: settings.version,
    updatedAt: settings.updatedAt,
    thresholds: {
      ...settings.thresholds,
      botOverrides: clone(settings.thresholds.botOverrides || {}),
    },
    notify: {
      enabled: settings.notify.enabled,
      type: settings.notify.type,
      minSeverity: settings.notify.minSeverity,
      ackReminderMinutes: settings.notify.ackReminderMinutes,
      escalationMinutes: settings.notify.escalationMinutes,
      configured: Boolean(settings.notify.url),
      urlMasked: maskWebhookUrl(settings.notify.url),
      hasToken: Boolean(settings.notify.token),
    },
  }
}

/** Feishu 自定义机器人签名；generic webhook 只用 Bearer token。 */
export const feishuSignature = (secret, now = Date.now()) => {
  const timestamp = Math.floor(now / 1000).toString()
  const stringToSign = `${timestamp}\n${secret}`
  const sign = createHmac('sha256', stringToSign).update('').digest('base64')
  return { timestamp, sign }
}

export class InspectionSettingsStore {
  constructor(file) {
    this.file = file
    this.loadError = ''
    this.settings = defaultInspectionSettings()
    this.load()
  }

  load() {
    if (!this.file || !existsSync(this.file)) return this.settings
    try {
      const parsed = JSON.parse(readFileSync(this.file, 'utf8'))
      const base = defaultInspectionSettings()
      const merged = mergeInspectionSettings({ ...base, updatedAt: parsed.updatedAt || null }, {
        thresholds: parsed.thresholds,
        notify: parsed.notify,
      })
      if (!merged.ok) throw new Error(merged.errors.join('；'))
      this.settings = merged.settings
      return this.settings
    } catch (err) {
      this.loadError = err.message
      this.settings = defaultInspectionSettings()
      return this.settings
    }
  }

  current() {
    return this.settings
  }

  public() {
    return publicInspectionSettings(this.settings)
  }

  update(patch) {
    const result = mergeInspectionSettings(this.settings, patch)
    if (!result.ok) return result
    this.settings = result.settings
    this.persist()
    return { ok: true, settings: this.public() }
  }

  persist() {
    if (!this.file) return
    mkdirSync(dirname(this.file), { recursive: true })
    const tmp = `${this.file}.${process.pid}.tmp`
    writeFileSync(tmp, `${JSON.stringify(this.settings, null, 2)}\n`, { mode: 0o600 })
    renameSync(tmp, this.file)
  }
}

export function createInspectionSettings(file) {
  return new InspectionSettingsStore(file)
}
