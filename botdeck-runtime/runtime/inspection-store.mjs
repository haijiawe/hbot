/**
 * 巡检告警状态：把实时派生的告警落成可追踪的事件。
 *
 * - 首次/最近出现、出现次数、当前是否活跃；
 * - 确认（ack）与静默（silence）是人的动作，不改变告警本身的实时判定；
 * - 告警从当前队列消失时自动标记 resolved，再出现则重开一轮并保留历史次数；
 * - 只读写一个 JSON 文件，供 supervisor 单进程使用。
 */
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'

const VERSION = 1
const MAX_INCIDENTS = 300
const MAX_HISTORY_PER_INCIDENT = 20
const MINUTE = 60_000

const iso = (ms) => new Date(ms).toISOString()
const validTime = (value) => {
  if (!value) return null
  const ms = new Date(value).getTime()
  return Number.isNaN(ms) ? null : ms
}
const clip = (value, max = 160) => String(value || '').slice(0, max)

export const emptyInspectionState = () => ({
  version: VERSION,
  updatedAt: null,
  incidents: {},
})

const normalizeState = (raw) => {
  if (!raw || typeof raw !== 'object') return null
  if (!raw.incidents || typeof raw.incidents !== 'object') return null
  const incidents = {}
  for (const [id, item] of Object.entries(raw.incidents)) {
    if (!item || typeof item !== 'object' || !item.botId || !item.code) continue
    incidents[id] = {
      id,
      botId: String(item.botId),
      botName: String(item.botName || item.botId),
      platform: String(item.platform || ''),
      severity: ['critical', 'warning', 'info'].includes(item.severity) ? item.severity : 'warning',
      code: String(item.code),
      title: String(item.title || item.code),
      detail: String(item.detail || ''),
      action: String(item.action || 'view_logs'),
      active: item.active === true,
      occurrences: Math.max(1, Number(item.occurrences) || 1),
      firstSeenAt: validTime(item.firstSeenAt) ? item.firstSeenAt : null,
      activeSince: validTime(item.activeSince) ? item.activeSince : null,
      lastSeenAt: validTime(item.lastSeenAt) ? item.lastSeenAt : null,
      resolvedAt: validTime(item.resolvedAt) ? item.resolvedAt : null,
      acknowledgedAt: validTime(item.acknowledgedAt) ? item.acknowledgedAt : null,
      acknowledgedBy: String(item.acknowledgedBy || ''),
      silencedUntil: validTime(item.silencedUntil) ? item.silencedUntil : null,
      silenceReason: String(item.silenceReason || ''),
      history: Array.isArray(item.history)
        ? item.history
            .filter((entry) => entry && entry.type)
            .slice(-MAX_HISTORY_PER_INCIDENT)
            .map((entry) => ({
              at: validTime(entry.at) ? entry.at : null,
              type: String(entry.type),
              detail: clip(entry.detail, 160),
            }))
        : [],
    }
  }
  return { version: VERSION, updatedAt: raw.updatedAt || null, incidents }
}

const pushHistory = (incident, type, detail, at) => {
  incident.history.push({ at, type, detail: clip(detail, 160) })
  while (incident.history.length > MAX_HISTORY_PER_INCIDENT) incident.history.shift()
}

export function alertStatus(incident, now = Date.now()) {
  if (!incident || !incident.active) return 'resolved'
  const silenced = validTime(incident.silencedUntil)
  if (silenced && silenced > now) return 'silenced'
  if (validTime(incident.acknowledgedAt)) return 'acknowledged'
  return 'open'
}

export function decorateAlert(alert, incident, now = Date.now()) {
  if (!incident) {
    return {
      ...alert,
      status: 'open',
      occurrences: 1,
      firstSeenAt: null,
      lastSeenAt: null,
      acknowledgedAt: null,
      acknowledgedBy: '',
      silencedUntil: null,
      silenceReason: '',
    }
  }
  return {
    ...alert,
    status: alertStatus(incident, now),
    occurrences: incident.occurrences,
    firstSeenAt: incident.firstSeenAt,
    activeSince: incident.activeSince,
    lastSeenAt: incident.lastSeenAt,
    acknowledgedAt: incident.acknowledgedAt,
    acknowledgedBy: incident.acknowledgedBy,
    silencedUntil: incident.silencedUntil,
    silenceReason: incident.silenceReason,
  }
}

/**
 * 把当前实时告警合并进持久状态，返回带生命周期字段的告警。
 * 同一个告警持续存在时只刷新 lastSeenAt，不重复累加 occurrences。
 */
export function mergeInspectionState(state, alerts, now = Date.now()) {
  const at = iso(now)
  const currentIds = new Set()

  for (const alert of alerts) {
    const id = String(alert.id || '')
    if (!id) continue
    currentIds.add(id)
    const existing = state.incidents[id]
    if (existing) {
      const wasActive = existing.active
      existing.botName = alert.botName
      existing.platform = alert.platform
      existing.severity = alert.severity
      existing.title = alert.title
      existing.detail = alert.detail
      existing.action = alert.action
      existing.lastSeenAt = at
      if (!wasActive) {
        existing.active = true
        existing.activeSince = at
        existing.resolvedAt = null
        existing.occurrences += 1
        existing.acknowledgedAt = null
        existing.acknowledgedBy = ''
        existing.silencedUntil = null
        existing.silenceReason = ''
        pushHistory(existing, 'reopened', `第 ${existing.occurrences} 次出现`, at)
      }
      continue
    }

    state.incidents[id] = {
      id,
      botId: alert.botId,
      botName: alert.botName,
      platform: alert.platform,
      severity: alert.severity,
      code: alert.code,
      title: alert.title,
      detail: alert.detail,
      action: alert.action,
      active: true,
      occurrences: 1,
      firstSeenAt: at,
      activeSince: at,
      lastSeenAt: at,
      resolvedAt: null,
      acknowledgedAt: null,
      acknowledgedBy: '',
      silencedUntil: null,
      silenceReason: '',
      history: [],
    }
    pushHistory(state.incidents[id], 'opened', alert.detail, at)
  }

  for (const incident of Object.values(state.incidents)) {
    if (incident.active && !currentIds.has(incident.id)) {
      incident.active = false
      incident.resolvedAt = at
      pushHistory(incident, 'resolved', '告警已从当前队列消失', at)
    }
  }

  // 活跃告警全部保留；历史过多时只裁掉最久未见的已恢复告警。
  const all = Object.values(state.incidents)
  if (all.length > MAX_INCIDENTS) {
    const removable = all
      .filter((incident) => !incident.active)
      .sort((a, b) => (validTime(a.lastSeenAt) || 0) - (validTime(b.lastSeenAt) || 0))
    for (const incident of removable) {
      if (Object.keys(state.incidents).length <= MAX_INCIDENTS) break
      delete state.incidents[incident.id]
    }
  }

  state.updatedAt = at
  return alerts.map((alert) => decorateAlert(alert, state.incidents[alert.id], now))
}

export function summarizeInspectionAlerts(alerts, now = Date.now()) {
  const counts = { open: 0, acknowledged: 0, silenced: 0, openCritical: 0, openWarning: 0, openInfo: 0 }
  for (const alert of alerts) {
    const status = alert.status || alertStatus(null, now)
    if (status === 'resolved') continue
    if (status === 'silenced') counts.silenced += 1
    else if (status === 'acknowledged') counts.acknowledged += 1
    else counts.open += 1
    if (status !== 'silenced' && status !== 'acknowledged') {
      if (alert.severity === 'critical') counts.openCritical += 1
      else if (alert.severity === 'warning') counts.openWarning += 1
      else counts.openInfo += 1
    }
  }
  return counts
}

const actionError = (code, error, status = 400) => ({ ok: false, code, error, status })

export function applyInspectionAction(state, input, now = Date.now()) {
  const alertId = String(input.alertId || '')
  const action = String(input.action || '')
  const incident = state.incidents[alertId]
  if (!incident) return actionError('alert_not_found', '告警不存在或已超出保留范围', 404)
  if (!incident.active) return actionError('alert_resolved', '告警已恢复，不能修改处理状态', 409)

  const at = iso(now)
  if (action === 'ack') {
    if (!incident.acknowledgedAt) {
      incident.acknowledgedAt = at
      incident.acknowledgedBy = clip(input.by || 'local-operator', 40)
      pushHistory(incident, 'acknowledged', `由 ${incident.acknowledgedBy} 确认`, at)
    }
  } else if (action === 'unack') {
    if (incident.acknowledgedAt) {
      incident.acknowledgedAt = null
      incident.acknowledgedBy = ''
      pushHistory(incident, 'unacknowledged', '撤销确认', at)
    }
  } else if (action === 'silence') {
    const minutes = Number(input.minutes ?? 60)
    if (!Number.isInteger(minutes) || minutes < 1 || minutes > 1440) {
      return actionError('invalid_minutes', '静默时长需为 1–1440 分钟的整数')
    }
    incident.silencedUntil = iso(now + minutes * MINUTE)
    incident.silenceReason = clip(input.note || '', 120)
    pushHistory(incident, 'silenced', `${minutes} 分钟${incident.silenceReason ? ` · ${incident.silenceReason}` : ''}`, at)
  } else if (action === 'unsilence') {
    if (incident.silencedUntil) {
      incident.silencedUntil = null
      incident.silenceReason = ''
      pushHistory(incident, 'unsilenced', '取消静默', at)
    }
  } else {
    return actionError('invalid_action', '不支持的告警操作')
  }

  state.updatedAt = at
  return { ok: true, incident, status: alertStatus(incident, now) }
}

export function historyFromState(state, limit = 30) {
  return Object.values(state.incidents)
    .sort((a, b) => {
      if (a.active !== b.active) return a.active ? -1 : 1
      return (validTime(b.lastSeenAt) || 0) - (validTime(a.lastSeenAt) || 0)
    })
    .slice(0, Math.max(1, Math.min(100, Number(limit) || 30)))
}

export class InspectionStore {
  constructor(file) {
    this.file = file
    this.loadError = ''
    this.state = emptyInspectionState()
    this.load()
  }

  load() {
    if (!this.file || !existsSync(this.file)) return this.state
    try {
      const parsed = JSON.parse(readFileSync(this.file, 'utf8'))
      const normalized = normalizeState(parsed)
      if (!normalized) throw new Error('状态文件结构不符合预期')
      this.state = normalized
      return this.state
    } catch (err) {
      this.loadError = err.message
      this.state = emptyInspectionState()
      return this.state
    }
  }

  persist() {
    if (!this.file) return
    mkdirSync(dirname(this.file), { recursive: true })
    const tmp = `${this.file}.${process.pid}.tmp`
    writeFileSync(tmp, `${JSON.stringify(this.state, null, 2)}\n`)
    renameSync(tmp, this.file)
  }

  sync(alerts, now = Date.now()) {
    const result = mergeInspectionState(this.state, alerts, now)
    this.persist()
    return result
  }

  enrich(alerts, now = Date.now()) {
    return alerts.map((alert) => decorateAlert(alert, this.state.incidents[alert.id], now))
  }

  act(input, now = Date.now()) {
    const result = applyInspectionAction(this.state, input, now)
    if (result.ok) this.persist()
    return result
  }

  history(limit = 30) {
    return historyFromState(this.state, limit)
  }
}

export function createInspectionStore(file) {
  return new InspectionStore(file)
}
