/**
 * 巡检告警外部通知。
 *
 * - 只在新告警、重新打开、严重级别升高时发送；同一告警持续存在不重复；
 * - 一批新告警合并成一条消息，避免 9 个 Bot 同时故障时刷屏；
 * - 支持通用 JSON Webhook 与飞书自定义机器人文本消息；
 * - 发送失败不标记已发送，60 秒后下一轮巡检重试；状态里不保存 URL/token。
 */
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { feishuSignature, maskWebhookUrl } from './inspection-settings.mjs'

const MINUTE = 60_000
const RETRY_AFTER_MS = MINUTE
const MAX_DELIVERIES = 30
const SEVERITY_RANK = { critical: 0, warning: 1, info: 2 }

const emptyState = () => ({
  version: 1,
  updatedAt: null,
  sent: {},
  escalations: {},
  lastAttemptAt: null,
  lastFailureAt: null,
  lastResult: null,
  deliveries: [],
})

const validTime = (value) => {
  if (!value) return null
  const ms = new Date(value).getTime()
  return Number.isNaN(ms) ? null : ms
}

const normalizeState = (raw) => {
  if (!raw || typeof raw !== 'object') return emptyState()
  const sent = {}
  for (const [id, item] of Object.entries(raw.sent || {})) {
    if (!item || typeof item !== 'object') continue
    if (!Number.isFinite(Number(item.occurrence)) || !item.severity) continue
    sent[id] = {
      occurrence: Math.max(1, Number(item.occurrence)),
      severity: ['critical', 'warning', 'info'].includes(item.severity) ? item.severity : 'warning',
      at: validTime(item.at) ? item.at : null,
      firstAt: validTime(item.firstAt) ? item.firstAt : (validTime(item.at) ? item.at : null),
    }
  }
  const escalations = {}
  for (const [id, item] of Object.entries(raw.escalations || {})) {
    if (!item || typeof item !== 'object') continue
    escalations[id] = {
      count: Math.max(1, Number(item.count) || 1),
      at: validTime(item.at) ? item.at : null,
    }
  }
  return {
    version: 1,
    updatedAt: raw.updatedAt || null,
    sent,
    escalations,
    lastAttemptAt: validTime(raw.lastAttemptAt) ? raw.lastAttemptAt : null,
    lastFailureAt: validTime(raw.lastFailureAt) ? raw.lastFailureAt : null,
    lastResult: raw.lastResult && typeof raw.lastResult === 'object' ? raw.lastResult : null,
    deliveries: Array.isArray(raw.deliveries)
      ? raw.deliveries.filter((item) => item && item.at).slice(-MAX_DELIVERIES)
      : [],
  }
}

const intOr = (value, fallback) => {
  const number = Number(value)
  return Number.isFinite(number) ? number : fallback
}

const minutesOr = (value, fallback) => {
  const number = Number(value)
  if (!Number.isFinite(number)) return fallback
  return Math.min(1440, Math.max(0, Math.round(number)))
}

const policyOf = (config = {}) => ({
  ackReminderMinutes: minutesOr(config.ackReminderMinutes, 30),
  escalationMinutes: minutesOr(config.escalationMinutes, 60),
})

const summarize = (summary = {}) => ({
  critical: intOr(summary.critical, 0),
  warning: intOr(summary.warning, 0),
  info: intOr(summary.info, 0),
  online: intOr(summary.online, 0),
  total: intOr(summary.total, 0),
})

export function buildNotificationPayload({
  alerts = [],
  summary = {},
  supervisor = {},
  now = Date.now(),
  test = false,
  escalation = false,
  stage = 0,
} = {}) {
  const counts = summarize(summary)
  const time = new Date(now).toLocaleString('zh-CN', {
    hour12: false,
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    timeZone: 'Asia/Shanghai',
  })
  const alertRows = alerts.slice(0, 8).map((alert) => ({
    id: alert.id,
    botId: alert.botId,
    botName: alert.botName,
    platform: alert.platform,
    severity: alert.severity,
    title: alert.title,
    detail: alert.detail,
    occurrences: alert.occurrences || 1,
  }))
  const prefix = escalation ? `[未确认${stage ? `第 ${stage} 次` : ''}] ` : ''
  const lines = alertRows.map(
    (alert) => `・${prefix}[${alert.severity === 'critical' ? '严重' : '警告'}] ${alert.botName}（${alert.botId}）：${alert.title} — ${alert.detail}`,
  )
  const more = alerts.length > alertRows.length ? `\n其余 ${alerts.length - alertRows.length} 条请在巡检页查看。` : ''
  const header = test
    ? '【BotDeck 巡检】通知通道测试'
    : escalation
      ? `【BotDeck 巡检】未确认升级 · ${alerts.length} 条告警`
      : `【BotDeck 巡检】${counts.critical ? `严重 ${counts.critical} · ` : ''}新增 ${alerts.length} 条告警`
  const text = `${header}\n在线 ${counts.online}/${counts.total} · 严重 ${counts.critical} · 警告 ${counts.warning} · 提示 ${counts.info}\n${lines.join('\n')}${more}\n时间：${time}`

  return {
    event: 'botdeck.inspection.alerts',
    test,
    escalation,
    stage,
    at: new Date(now).toISOString(),
    supervisorPid: supervisor.pid || null,
    supervisorPort: supervisor.port || null,
    summary: counts,
    alerts: alertRows,
    text,
  }
}

const RECOVERY_LABELS = {
  queued: '排队中',
  running: '检查中',
  succeeded: '恢复成功',
  failed: '恢复失败',
  timeout: '恢复超时',
}
const RECOVERY_STATES = new Set(Object.keys(RECOVERY_LABELS))
const RECOVERY_ACTION_LABELS = { bot: '重启实例', adapter: '重连适配器' }

const formatTime = (value, fallback = '—') => {
  const ms = validTime(value)
  if (!ms) return fallback
  return new Date(ms).toLocaleString('zh-CN', {
    hour12: false,
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    timeZone: 'Asia/Shanghai',
  })
}

export function buildRecoveryPayload({ task, supervisor = {}, now = Date.now() } = {}) {
  const state = RECOVERY_STATES.has(task?.state) ? task.state : 'running'
  const action = task?.action === 'adapter' ? 'adapter' : 'bot'
  const label = RECOVERY_LABELS[state] || state
  const actionLabel = RECOVERY_ACTION_LABELS[action]
  const name = task?.botName ? `${task.botName}（${task.botId}）` : task?.botId || '未知实例'
  const pids = task?.oldPid || task?.newPid
    ? `\nPID：${task.oldPid ?? '—'} → ${task.newPid ?? '—'}`
    : ''
  const reason = task?.reason || task?.lastError || '—'
  const checks = Number(task?.attempts) || 0
  const text = `【BotDeck 巡检】${label} · ${actionLabel}\n实例：${name}${pids}\n原因：${reason}\n健康检查：${checks} 次 · 完成时间：${formatTime(task?.completedAt, '—')}\n时间：${formatTime(new Date(now).toISOString())}`

  return {
    event: 'botdeck.inspection.recovery',
    test: false,
    at: new Date(now).toISOString(),
    supervisorPid: supervisor.pid || null,
    supervisorPort: supervisor.port || null,
    recovery: {
      id: task?.id || '',
      action,
      actionLabel,
      botId: task?.botId || '',
      botName: task?.botName || '',
      state,
      stateLabel: label,
      oldPid: task?.oldPid ?? null,
      newPid: task?.newPid ?? null,
      attempts: Number(task?.attempts) || 0,
      reason,
      createdAt: task?.createdAt || null,
      startedAt: task?.startedAt || null,
      completedAt: task?.completedAt || null,
    },
    text,
  }
}

export class InspectionNotifier {
  constructor({ settingsStore, stateFile, fetchImpl, now = Date.now } = {}) {
    this.settingsStore = settingsStore
    this.stateFile = stateFile
    this.fetchImpl = fetchImpl || globalThis.fetch
    this.now = now
    this.state = emptyState()
    this.loadError = ''
    this.persistError = ''
    this.load()
  }

  load() {
    if (!this.stateFile || !existsSync(this.stateFile)) return this.state
    try {
      this.state = normalizeState(JSON.parse(readFileSync(this.stateFile, 'utf8')))
      return this.state
    } catch (err) {
      this.loadError = err.message
      this.state = emptyState()
      return this.state
    }
  }

  persist() {
    this.state.updatedAt = new Date(this.now()).toISOString()
    if (!this.stateFile) return
    try {
      mkdirSync(dirname(this.stateFile), { recursive: true })
      const tmp = `${this.stateFile}.${process.pid}.tmp`
      writeFileSync(tmp, `${JSON.stringify(this.state, null, 2)}\n`, { mode: 0o600 })
      renameSync(tmp, this.stateFile)
      this.persistError = ''
    } catch (err) {
      this.persistError = err.message
    }
  }

  notifyConfig() {
    return this.settingsStore?.current?.().notify || {
      enabled: false,
      url: '',
      token: '',
      type: 'generic',
      minSeverity: 'critical',
      ackReminderMinutes: 30,
      escalationMinutes: 60,
    }
  }

  resetSent() {
    this.state.sent = {}
    this.state.escalations = {}
    this.state.lastFailureAt = null
    this.persist()
  }

  status() {
    const settings = this.settingsStore?.public?.()?.notify || { enabled: false, urlMasked: '', configured: false, hasToken: false, type: 'generic', minSeverity: 'critical' }
    const lastFailure = validTime(this.state.lastFailureAt)
    return {
      ...settings,
      sentCount: Object.keys(this.state.sent).length,
      escalationCount: Object.keys(this.state.escalations).length,
      lastAttemptAt: this.state.lastAttemptAt,
      lastFailureAt: this.state.lastFailureAt,
      nextRetryAt: lastFailure ? new Date(lastFailure + RETRY_AFTER_MS).toISOString() : null,
      lastResult: this.state.lastResult,
      deliveries: this.state.deliveries.slice(-10).reverse(),
      loadError: this.loadError || '',
      persistError: this.persistError || '',
    }
  }

  async send(payload, { type, url, token, now = this.now() } = {}) {
    const startedAt = new Date(now).toISOString()
    let body
    const headers = { 'content-type': 'application/json', 'user-agent': 'BotDeck-Inspection/1.0' }
    if (type === 'feishu') {
      body = { msg_type: 'text', content: { text: payload.text } }
      if (token) Object.assign(body, feishuSignature(token, now))
    } else {
      body = payload
      if (token) headers.authorization = `Bearer ${token}`
    }
    try {
      const response = await this.fetchImpl(url, {
        method: 'POST',
        headers,
        body: JSON.stringify(body),
        signal: typeof AbortSignal !== 'undefined' && typeof AbortSignal.timeout === 'function' ? AbortSignal.timeout(8000) : undefined,
      })
      const responseText = typeof response.text === 'function' ? String(await response.text()).slice(0, 400) : ''
      return {
        ok: Boolean(response.ok),
        status: Number(response.status) || 0,
        at: startedAt,
        error: response.ok ? '' : `HTTP ${response.status}${responseText ? ` · ${responseText}` : ''}`,
        response: responseText,
      }
    } catch (err) {
      return { ok: false, status: 0, at: startedAt, error: err instanceof Error ? err.message : '网络请求失败', response: '' }
    }
  }

  pending(alerts, minSeverity) {
    return this.pendingEntries(alerts, minSeverity).map((entry) => entry.alert)
  }

  pendingEntries(alerts, minSeverity) {
    const minRank = minSeverity === 'warning' ? 1 : 0
    const policy = policyOf(this.notifyConfig())
    const now = this.now()
    const result = []
    for (const alert of alerts) {
      if ((alert.status || 'open') !== 'open') continue
      const rank = SEVERITY_RANK[alert.severity]
      if (rank === undefined || rank > minRank) continue
      const sent = this.state.sent[alert.id]
      if (!sent) {
        result.push({ alert, kind: 'new', stage: 0 })
        continue
      }
      const occurrence = Number(alert.occurrences) || 1
      if (occurrence > sent.occurrence) {
        result.push({ alert, kind: 'new', stage: 0 })
        continue
      }
      if (rank < (SEVERITY_RANK[sent.severity] ?? 99)) {
        result.push({ alert, kind: 'new', stage: 0 })
        continue
      }
      if (validTime(alert.acknowledgedAt)) continue
      const first = validTime(sent.firstAt) || validTime(sent.at) || validTime(alert.firstSeenAt || alert.activeSince)
      if (!first) continue
      const escalation = this.state.escalations[alert.id]
      const count = Math.max(0, Number(escalation?.count) || 0)
      if (policy.ackReminderMinutes > 0 && count < 1 && now >= first + policy.ackReminderMinutes * MINUTE) {
        result.push({ alert, kind: 'ack-reminder', stage: 1 })
        continue
      }
      if (
        policy.escalationMinutes > 0 &&
        count < 2 &&
        now >= first + policy.escalationMinutes * MINUTE
      ) {
        result.push({ alert, kind: 'escalation', stage: 2 })
      }
    }
    return result
  }

  recordDelivery(result, { count, trigger, test = false, url = '' } = {}) {
    const atMs = validTime(result.at) || this.now()
    const record = {
      at: result.at,
      ok: result.ok,
      status: result.status,
      count,
      trigger,
      test,
      url: maskWebhookUrl(url),
      error: result.error || '',
      nextRetryAt: result.ok ? null : new Date(atMs + RETRY_AFTER_MS).toISOString(),
    }
    this.state.lastAttemptAt = result.at
    this.state.lastResult = record
    if (!result.ok) this.state.lastFailureAt = result.at
    else this.state.lastFailureAt = null
    this.state.deliveries.push(record)
    while (this.state.deliveries.length > MAX_DELIVERIES) this.state.deliveries.shift()
  }

  async dispatch({ alerts = [], summary = {}, supervisor = {}, force = false } = {}) {
    const config = this.notifyConfig()
    if (!config.enabled || !config.url) return { sent: false, reason: 'disabled' }
    const candidates = this.pendingEntries(alerts, config.minSeverity)
    if (!candidates.length) return { sent: false, reason: 'no-new-alert' }
    const now = this.now()
    if (!force && this.state.lastFailureAt) {
      const last = new Date(this.state.lastFailureAt).getTime()
      if (Number.isFinite(last) && now - last < RETRY_AFTER_MS) {
        return { sent: false, reason: 'retry-wait', pending: candidates.length }
      }
    }

    const escalation = candidates.some((entry) => entry.kind !== 'new')
    const stage = Math.max(0, ...candidates.map((entry) => entry.stage || 0))
    const payload = buildNotificationPayload({
      alerts: candidates.map((entry) => entry.alert),
      summary,
      supervisor,
      now,
      escalation,
      stage,
    })
    const result = await this.send(payload, { type: config.type, url: config.url, token: config.token, now })
    this.recordDelivery(result, {
      count: candidates.length,
      trigger: escalation ? 'escalation' : 'dispatch',
      url: config.url,
    })
    if (result.ok) {
      for (const entry of candidates) {
        const alert = entry.alert
        this.state.sent[alert.id] = {
          occurrence: Number(alert.occurrences) || 1,
          severity: alert.severity,
          at: result.at,
          firstAt: entry.kind === 'new'
            ? result.at
            : (this.state.sent[alert.id]?.firstAt || this.state.sent[alert.id]?.at || result.at),
        }
        if (entry.kind === 'new') {
          delete this.state.escalations[alert.id]
        } else {
          this.state.escalations[alert.id] = {
            count: Math.max(entry.stage || 1, Number(this.state.escalations[alert.id]?.count) || 1),
            at: result.at,
          }
        }
      }
    }
    this.persist()
    return {
      sent: result.ok,
      reason: result.ok ? 'sent' : 'send-failed',
      count: candidates.length,
      pending: candidates.length,
      trigger: escalation ? 'escalation' : 'dispatch',
      status: result.status,
      error: result.error || '',
    }
  }

  async notifyRecovery(task, { supervisor = {} } = {}) {
    const config = this.notifyConfig()
    if (!config.enabled || !config.url) return { sent: false, reason: 'disabled' }
    const now = this.now()
    const payload = buildRecoveryPayload({ task, supervisor, now })
    const result = await this.send(payload, { type: config.type, url: config.url, token: config.token, now })
    this.recordDelivery(result, { count: 1, trigger: 'recovery', url: config.url })
    this.persist()
    return {
      sent: result.ok,
      reason: result.ok ? 'sent' : 'send-failed',
      state: task?.state || '',
      taskId: task?.id || '',
      status: result.status,
      error: result.error || '',
    }
  }

  async test() {
    const config = this.notifyConfig()
    if (!config.url) return { ok: false, error: '还没有配置 Webhook URL', status: 0 }
    const now = this.now()
    const payload = buildNotificationPayload({
      test: true,
      now,
      summary: { critical: 1, warning: 1, info: 0, online: 8, total: 9 },
      alerts: [
        {
          id: 'test:notification',
          botId: 'botdeck',
          botName: 'BotDeck 巡检',
          platform: 'system',
          severity: 'critical',
          title: '通知通道测试',
          detail: '这是一条测试消息，不代表真实故障',
          occurrences: 1,
        },
      ],
      supervisor: { pid: process.pid, port: 8090 },
    })
    const result = await this.send(payload, { type: config.type, url: config.url, token: config.token, now })
    this.recordDelivery(result, { count: 1, trigger: 'test', test: true, url: config.url })
    this.persist()
    return {
      ok: result.ok,
      status: result.status,
      error: result.error || '',
      at: result.at,
      urlMasked: maskWebhookUrl(config.url),
      type: config.type,
    }
  }
}

export function createInspectionNotifier(options) {
  return new InspectionNotifier(options)
}
