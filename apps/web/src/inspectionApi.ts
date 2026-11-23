import type { BotStatus, Platform } from './types'

export type InspectionSeverity = 'critical' | 'warning' | 'info'
export type InspectionHealth = 'critical' | 'warning' | 'healthy' | 'stopped' | 'idle'
export type InspectionAction = 'restart_bot' | 'restart_adapter' | 'configure' | 'view_logs'
export type InspectionAlertStatus = 'open' | 'acknowledged' | 'silenced'
export type InspectionAlertAction = 'ack' | 'unack' | 'silence' | 'unsilence'

export interface InspectionAdapterError {
  message?: string
  kind?: string
  at?: string
}

export interface InspectionAdapterCounters {
  received?: number
  normalized?: number
  delivered?: number
  deduped?: number
  dropped?: number
  failed?: number
  reconnects?: number
}

export interface InspectionAdapter {
  label: string
  state: string
  implemented: boolean
  lastError: InspectionAdapterError | null
  counters: InspectionAdapterCounters | null
}

export interface InspectionBot {
  id: string
  name: string
  platform: Platform
  role: string
  status: BotStatus
  desiredRunning: boolean
  pid: number | null
  port: number
  uptime: string
  latency: number
  successRate: number
  messages: number
  restarts: number
  crashes: number
  lastProbe: { ok: boolean; at?: string; error?: string; rtt?: number } | null
  adapter: InspectionAdapter
  alertCount: number
  infoCount: number
  health: InspectionHealth
  criticalCount: number
  warningCount: number
}

export interface InspectionAlertRecovery {
  taskId: string
  state: InspectionRecoveryState
  attemptedAt: string | null
  completedAt: string | null
  attempts: number
  reason: string
}

export interface InspectionAlert {
  id: string
  botId: string
  botName: string
  platform: Platform
  severity: InspectionSeverity
  code: string
  title: string
  detail: string
  evidence: string[]
  action: InspectionAction
  since: string | null
  status?: InspectionAlertStatus
  occurrences?: number
  firstSeenAt?: string | null
  activeSince?: string | null
  lastSeenAt?: string | null
  acknowledgedAt?: string | null
  acknowledgedBy?: string
  silencedUntil?: string | null
  silenceReason?: string
  recovery?: InspectionAlertRecovery | null
}

export interface InspectionEvent {
  id: string
  at: string
  ts: number | null
  level: 'info' | 'warn' | 'error' | 'debug'
  botId: string
  text: string
  pluginId?: string
  count?: number
}

export interface InspectionRule {
  id: string
  severity: InspectionSeverity
  title: string
  threshold: string
}

export interface InspectionBotThresholdOverride {
  latencyWarnMs?: number
  successRateWarnPct?: number
  errorBurstCount?: number
  restartLoopCount?: number
  crashLoopCount?: number
}

export interface InspectionThresholds {
  windowMinutes: number
  latencyWarnMs: number
  successRateWarnPct: number
  errorBurstCount: number
  restartLoopCount: number
  crashLoopCount: number
  botOverrides?: Record<string, InspectionBotThresholdOverride>
}

export interface InspectionNotifyConfig {
  enabled: boolean
  type: 'generic' | 'feishu'
  minSeverity: 'critical' | 'warning'
  ackReminderMinutes: number
  escalationMinutes: number
  configured: boolean
  urlMasked: string
  hasToken: boolean
}

export interface InspectionNotifyResult {
  at: string
  ok: boolean
  status: number
  count: number
  trigger: string
  test: boolean
  url: string
  error: string
  nextRetryAt?: string | null
}

export interface InspectionNotifyStatus extends InspectionNotifyConfig {
  sentCount: number
  escalationCount?: number
  lastAttemptAt: string | null
  lastFailureAt: string | null
  nextRetryAt?: string | null
  lastResult: InspectionNotifyResult | null
  deliveries: InspectionNotifyResult[]
  loadError?: string
  persistError?: string
}

export interface InspectionSettingsData {
  ok: boolean
  version: number
  updatedAt: string | null
  thresholds: InspectionThresholds
  notify: InspectionNotifyConfig
  notifyStatus?: InspectionNotifyStatus
}

export interface InspectionAlertState {
  open: number
  acknowledged: number
  silenced: number
  openCritical: number
  openWarning: number
  openInfo: number
}

export interface InspectionSummary {
  total: number
  online: number
  degraded: number
  offline: number
  healthy: number
  critical: number
  warning: number
  info: number
  errorsInWindow: number
  windowMinutes: number
  updatedAt: string
  alertState?: InspectionAlertState
}

export interface InspectionRecoveryCheck {
  at: string
  ok: boolean
  processAlive: boolean
  probeOk: boolean
  adapterState: string
  reason: string
}

export type InspectionRecoveryState = 'queued' | 'running' | 'succeeded' | 'failed' | 'timeout'

export interface InspectionRecoveryTask {
  id: string
  action: 'bot' | 'adapter'
  botId: string
  botName: string
  platform: string
  source: string
  state: InspectionRecoveryState
  createdAt: string
  startedAt: string | null
  completedAt: string | null
  deadlineAt: string | null
  oldPid: number | null
  newPid: number | null
  attempts: number
  lastCheckAt: string | null
  lastError: string
  reason: string
  checks: InspectionRecoveryCheck[]
}

export interface InspectionRecoverySummary {
  active: number
  succeeded: number
  failed: number
  timeout: number
  total: number
  updatedAt: string | null
}

export interface InspectionRecoveryData {
  tasks: InspectionRecoveryTask[]
  summary: InspectionRecoverySummary
}

export interface InspectionData {
  ok: boolean
  summary: InspectionSummary
  alerts: InspectionAlert[]
  bots: InspectionBot[]
  events: InspectionEvent[]
  rules: InspectionRule[]
  windowMinutes: number
  supervisorPid?: number
  supervisorPort?: number
  supervisorUptime?: string
  alertHistory?: InspectionAlertHistory[]
  recovery?: InspectionRecoveryData
  thresholds?: InspectionThresholds
  notify?: InspectionNotifyStatus
}

export interface InspectionAlertHistory {
  id: string
  botId: string
  botName: string
  platform: Platform
  severity: InspectionSeverity
  code: string
  title: string
  detail: string
  action: InspectionAction
  active: boolean
  occurrences: number
  firstSeenAt: string | null
  lastSeenAt: string | null
  resolvedAt: string | null
  acknowledgedAt: string | null
  acknowledgedBy: string
  silencedUntil: string | null
  silenceReason: string
}

export interface InspectionRecoveryResult {
  botId: string
  ok: boolean
  oldPid?: number | null
  newPid?: number | null
  status?: BotStatus
  state?: string
  code?: number
  reason?: string
  error?: string
  note?: string
  inProgress?: boolean
  recoveryTaskId?: string | null
  recoveryState?: InspectionRecoveryState | null
}

export interface InspectionAlertResponse {
  ok: boolean
  action: InspectionAlertAction
  alert: InspectionAlert
  alertState: InspectionAlertState
  storeUpdatedAt?: string | null
  error?: string
}

export interface InspectionRecoveryResponse {
  ok: boolean
  action: 'bot' | 'adapter'
  requested: number
  succeeded: number
  failed: number
  results: InspectionRecoveryResult[]
  recovery?: InspectionRecoveryData
  note?: string
  error?: string
}

const runtimeBase = ((import.meta.env.VITE_RUNTIME_API as string | undefined) ?? 'http://127.0.0.1:8787').replace(/\/$/, '')
const BASE = runtimeBase.endsWith('/api') ? runtimeBase : `${runtimeBase}/api`
const TIMEOUT_MS = 8000

async function request<T>(path: string, init?: RequestInit, timeoutMs = TIMEOUT_MS): Promise<T> {
  const controller = new AbortController()
  const external = init?.signal || null
  const timer = window.setTimeout(() => controller.abort(), timeoutMs)
  const onAbort = () => controller.abort()
  if (external) {
    if (external.aborted) controller.abort()
    else external.addEventListener('abort', onAbort, { once: true })
  }
  try {
    const res = await fetch(`${BASE}${path}`, {
      ...init,
      headers: { 'content-type': 'application/json', ...(init?.headers || {}) },
      signal: controller.signal,
    })
    const body = (await res.json().catch(() => null)) as (T & { error?: string; reason?: string }) | null
    if (!res.ok) throw new Error(body?.error || body?.reason || `${res.status} ${res.statusText}`)
    return (body ?? {}) as T
  } catch (err) {
    if (err instanceof DOMException && err.name === 'AbortError') {
      throw new Error(`巡检请求超过 ${timeoutMs}ms 未返回`)
    }
    throw err instanceof Error ? err : new Error('巡检请求失败')
  } finally {
    window.clearTimeout(timer)
    external?.removeEventListener('abort', onAbort)
  }
}

export async function fetchInspection(windowMinutes?: number, signal?: AbortSignal): Promise<InspectionData> {
  const query = windowMinutes === undefined ? '' : `?window=${encodeURIComponent(windowMinutes)}`
  return request<InspectionData>(`/inspection${query}`, { signal })
}

export async function recoverInspection(
  action: 'bot' | 'adapter',
  botIds?: string[],
  signal?: AbortSignal,
): Promise<InspectionRecoveryResponse> {
  return request<InspectionRecoveryResponse>(
    '/inspection/recover',
    {
      method: 'POST',
      body: JSON.stringify({ action, ...(botIds?.length ? { botIds } : {}) }),
      signal,
    },
    30_000,
  )
}

export async function fetchInspectionRecovery(
  limit = 12,
  signal?: AbortSignal,
): Promise<{ ok: boolean; tasks: InspectionRecoveryTask[]; summary: InspectionRecoverySummary; storeUpdatedAt?: string | null }> {
  return request(`/inspection/recovery?limit=${encodeURIComponent(limit)}`, { signal })
}

export async function updateInspectionAlert(
  alertId: string,
  action: InspectionAlertAction,
  options: { minutes?: number; note?: string } = {},
  signal?: AbortSignal,
): Promise<InspectionAlertResponse> {
  return request<InspectionAlertResponse>(
    '/inspection/alerts',
    {
      method: 'POST',
      body: JSON.stringify({ alertId, action, ...options }),
      signal,
    },
    12_000,
  )
}

export async function fetchInspectionSettings(signal?: AbortSignal): Promise<InspectionSettingsData> {
  return request<InspectionSettingsData>('/inspection/settings', { signal })
}

export async function saveInspectionSettings(
  patch: {
    thresholds?: Partial<InspectionThresholds>
    notify?: {
      enabled?: boolean
      type?: 'generic' | 'feishu'
      minSeverity?: 'critical' | 'warning'
      ackReminderMinutes?: number
      escalationMinutes?: number
      url?: string
      token?: string
      clearToken?: boolean
    }
  },
  signal?: AbortSignal,
): Promise<InspectionSettingsData & { notifyStatus: InspectionNotifyStatus }> {
  return request<InspectionSettingsData & { notifyStatus: InspectionNotifyStatus }>(
    '/inspection/settings',
    {
      method: 'PUT',
      body: JSON.stringify(patch),
      signal,
    },
    12_000,
  )
}

export async function testInspectionNotify(signal?: AbortSignal): Promise<{
  ok: boolean
  result: { ok: boolean; status: number; error: string; at: string; urlMasked: string; type: string }
}> {
  return request('/inspection/notify/test', { method: 'POST', body: '{}', signal }, 15_000)
}

export async function retryInspectionNotify(signal?: AbortSignal): Promise<{
  ok: boolean
  result: {
    sent: boolean
    reason: string
    count?: number
    pending?: number
    trigger?: string
    status?: number
    error?: string
  }
}> {
  return request('/inspection/notify/retry', { method: 'POST', body: '{}', signal }, 15_000)
}

export async function fetchInspectionNotify(signal?: AbortSignal): Promise<InspectionNotifyStatus & { ok: boolean }> {
  return request<InspectionNotifyStatus & { ok: boolean }>('/inspection/notify', { signal })
}
