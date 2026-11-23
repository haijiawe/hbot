/**
 * 运行巡检聚合：只做纯计算，不启动进程、不访问磁盘。
 * supervisor 负责传入真实 bot 状态与日志，返回结果直接给 /api/inspection。
 */

const MINUTE = 60_000
const DEFAULT_WINDOW_MINUTES = 15
const MAX_EVENTS = 30
const MAX_TIMES = 20

export const DEFAULT_THRESHOLDS = Object.freeze({
  windowMinutes: 15,
  latencyWarnMs: 150,
  successRateWarnPct: 90,
  errorBurstCount: 5,
  restartLoopCount: 3,
  crashLoopCount: 2,
})

const numberInRange = (value, fallback, min, max) => {
  const number = Number(value)
  if (!Number.isFinite(number)) return fallback
  return Math.min(max, Math.max(min, Math.round(number)))
}

export function inspectionRules(thresholds = {}) {
  const latency = numberInRange(thresholds.latencyWarnMs, DEFAULT_THRESHOLDS.latencyWarnMs, 50, 2000)
  const success = numberInRange(thresholds.successRateWarnPct, DEFAULT_THRESHOLDS.successRateWarnPct, 50, 100)
  const errorBurst = numberInRange(thresholds.errorBurstCount, DEFAULT_THRESHOLDS.errorBurstCount, 1, 100)
  const restartLoop = numberInRange(thresholds.restartLoopCount, DEFAULT_THRESHOLDS.restartLoopCount, 1, 10)
  const crashLoop = numberInRange(thresholds.crashLoopCount, DEFAULT_THRESHOLDS.crashLoopCount, 1, 10)
  return [
  {
    id: 'bot_offline',
    severity: 'critical',
    title: '实例离线',
    threshold: '期望运行，但进程不存在',
  },
  {
    id: 'health_degraded',
    severity: 'warning',
    title: '实例抖动',
    threshold: `状态 degraded 或探活成功率低于 ${success}%`,
  },
  {
    id: 'latency_high',
    severity: 'warning',
    title: '心跳延迟偏高',
    threshold: `延迟 ≥ ${latency}ms`,
  },
  {
    id: 'restart_loop',
    severity: 'critical',
    title: '重启风暴',
    threshold: `10 分钟内重启 ≥ ${restartLoop} 次`,
  },
  {
    id: 'crash_loop',
    severity: 'critical',
    title: '崩溃风暴',
    threshold: `10 分钟内异常退出 ≥ ${crashLoop} 次`,
  },
  {
    id: 'log_error_burst',
    severity: 'warning',
    title: '错误日志爆发',
    threshold: `巡检窗口内错误日志 ≥ ${errorBurst} 条`,
  },
  {
    id: 'adapter_error',
    severity: 'critical',
    title: '适配器连接失败',
    threshold: '适配器 state=error',
  },
  {
    id: 'adapter_reconnecting',
    severity: 'warning',
    title: '适配器重连中',
    threshold: '适配器 state=reconnecting',
  },
  {
    id: 'adapter_stopped',
    severity: 'warning',
    title: '适配器未启动',
    threshold: '实例在线但适配器 state=stopped',
  },
  {
    id: 'adapter_credentials_missing',
    severity: 'info',
    title: '适配器待配置',
    threshold: '适配器 state=credentials_missing',
  },
  {
    id: 'adapter_not_implemented',
    severity: 'info',
    title: '适配器未实现',
    threshold: '适配器 state=not_implemented',
  },
  {
    id: 'probe_failed',
    severity: 'warning',
    title: '最近一次健康检查失败',
    threshold: 'lastProbe.ok=false',
  },
  ]
}

export const INSPECTION_RULES = inspectionRules()

const SEVERITY_ORDER = { critical: 0, warning: 1, info: 2 }
const ADAPTER_LABELS = {
  error: '连接失败',
  credentials_missing: '缺少凭据',
  reconnecting: '重连中',
  degraded: '降级',
  stopped: '未启动',
  not_implemented: '未实现',
  ready: '就绪',
  online: '在线',
}

const timeLabel = (ts) =>
  new Date(ts).toLocaleTimeString('zh-CN', {
    hour12: false,
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    timeZone: 'Asia/Shanghai',
  })

const errorText = (error) => {
  if (!error) return ''
  if (typeof error === 'string') return error
  return error.message || error.reason || error.kind || JSON.stringify(error)
}

const errorAtText = (value) => {
  if (!value) return ''
  const ts = new Date(value).getTime()
  return Number.isNaN(ts) ? String(value) : timeLabel(ts)
}

const countInWindow = (times, from) =>
  Array.isArray(times) ? times.filter((ts) => Number(ts) >= from).length : 0

const trimTimes = (list) => {
  while (list.length > MAX_TIMES) list.shift()
  return list
}

export const rememberRestart = (bot, now = Date.now()) => {
  if (!Array.isArray(bot.restartTimes)) bot.restartTimes = []
  bot.restartTimes.push(now)
  trimTimes(bot.restartTimes)
}

export const rememberCrash = (bot, now = Date.now()) => {
  if (!Array.isArray(bot.crashTimes)) bot.crashTimes = []
  bot.crashTimes.push(now)
  trimTimes(bot.crashTimes)
}

/**
 * @param {object} input
 * @param {Array} input.bots 由 supervisor 组装的运行态快照
 * @param {Array} input.logs 带 ts 的日志条目
 * @param {number} input.now 当前毫秒时间戳
 * @param {number} input.windowMinutes 巡检窗口
 */
export function buildInspection({
  bots = [],
  logs = [],
  now = Date.now(),
  windowMinutes = DEFAULT_WINDOW_MINUTES,
  thresholds = {},
} = {}) {
  const minutes = Math.min(60, Math.max(1, Number(windowMinutes) || DEFAULT_WINDOW_MINUTES))
  const latencyWarnMs = numberInRange(thresholds.latencyWarnMs, DEFAULT_THRESHOLDS.latencyWarnMs, 50, 2000)
  const successRateWarnPct = numberInRange(thresholds.successRateWarnPct, DEFAULT_THRESHOLDS.successRateWarnPct, 50, 100)
  const errorBurstCount = numberInRange(thresholds.errorBurstCount, DEFAULT_THRESHOLDS.errorBurstCount, 1, 100)
  const restartLoopCount = numberInRange(thresholds.restartLoopCount, DEFAULT_THRESHOLDS.restartLoopCount, 1, 10)
  const crashLoopCount = numberInRange(thresholds.crashLoopCount, DEFAULT_THRESHOLDS.crashLoopCount, 1, 10)
  const thresholdForBot = (botId) => {
    const override = thresholds.botOverrides?.[botId] || {}
    return {
      latencyWarnMs: numberInRange(override.latencyWarnMs, latencyWarnMs, 50, 2000),
      successRateWarnPct: numberInRange(override.successRateWarnPct, successRateWarnPct, 50, 100),
      errorBurstCount: numberInRange(override.errorBurstCount, errorBurstCount, 1, 100),
      restartLoopCount: numberInRange(override.restartLoopCount, restartLoopCount, 1, 10),
      crashLoopCount: numberInRange(override.crashLoopCount, crashLoopCount, 1, 10),
    }
  }
  const from = now - minutes * MINUTE
  const tenMinutesAgo = now - 10 * MINUTE
  const alerts = []
  const perBot = new Map()

  const pushAlert = (bot, alert) => {
    const entry = {
      id: `${alert.code}:${bot.id}`,
      botId: bot.id,
      botName: bot.name,
      platform: bot.platform,
      severity: alert.severity,
      code: alert.code,
      title: alert.title,
      detail: alert.detail,
      evidence: alert.evidence || [],
      action: alert.action || 'view_logs',
      since: alert.since || null,
    }
    alerts.push(entry)
    if (alert.severity !== 'info') {
      const set = perBot.get(bot.id) || new Set()
      set.add(alert.severity)
      perBot.set(bot.id, set)
    }
  }

  const adapterOf = (bot) => bot.adapter || {}
  const adapterState = (bot) => String(adapterOf(bot).state || '')
  const adapterLabel = (bot) => adapterOf(bot).label || ADAPTER_LABELS[adapterState(bot)] || adapterState(bot) || '未知'
  const lastErrorText = (bot) => errorText(adapterOf(bot).lastError)
  const lastErrorAt = (bot) => adapterOf(bot).lastError?.at || null

  for (const bot of bots) {
    const desired = bot.desiredRunning !== false
    const t = thresholdForBot(bot.id)
    const errorLogs = logs.filter(
      (item) => item.bot === bot.id && item.level === 'error' && Number(item.ts || 0) >= from,
    )

    if (desired && bot.status === 'offline') {
      pushAlert(bot, {
        severity: 'critical',
        code: 'bot_offline',
        title: '实例离线',
        detail: `期望运行，但进程不存在；最近一次探活 ${bot.lastProbe?.at || '—'}`,
        evidence: [`PID ${bot.pid ?? '—'}`, `端口 ${bot.port}`, `累计重启 ${bot.restarts} 次`, `异常退出 ${bot.crashes} 次`],
        action: 'restart_bot',
      })
    }

    if (bot.status === 'degraded') {
      pushAlert(bot, {
        severity: 'warning',
        code: 'health_degraded',
        title: '实例抖动',
        detail: `状态 degraded · 成功率 ${bot.successRate ?? 0}% · 延迟 ${bot.latency ?? 0}ms`,
        evidence: [`成功率 ${bot.successRate ?? 0}%`, `延迟 ${bot.latency ?? 0}ms`, `最近探活 ${bot.lastProbe?.at || '—'}`],
        action: 'restart_bot',
      })
    } else if (Number(bot.successRate) > 0 && Number(bot.successRate) < t.successRateWarnPct) {
      pushAlert(bot, {
        severity: 'warning',
        code: 'health_degraded',
        title: '实例抖动',
        detail: `探活成功率 ${bot.successRate}%，低于 ${t.successRateWarnPct}% 阈值`,
        evidence: [`成功率 ${bot.successRate}%`, `延迟 ${bot.latency ?? 0}ms`],
        action: 'restart_bot',
      })
    }

    if (bot.status !== 'offline' && Number(bot.latency) >= t.latencyWarnMs) {
      pushAlert(bot, {
        severity: 'warning',
        code: 'latency_high',
        title: '心跳延迟偏高',
        detail: `${bot.latency}ms，超过 ${t.latencyWarnMs}ms 阈值`,
        evidence: [`当前延迟 ${bot.latency}ms`],
        action: 'view_logs',
      })
    }

    const restarts = countInWindow(bot.restartTimes, tenMinutesAgo)
    if (restarts >= t.restartLoopCount) {
      pushAlert(bot, {
        severity: 'critical',
        code: 'restart_loop',
        title: '重启风暴',
        detail: `10 分钟内重启 ${restarts} 次`,
        evidence: [`累计重启 ${bot.restarts} 次`, `窗口内 ${restarts} 次`],
        action: 'restart_bot',
      })
    }

    const crashes = countInWindow(bot.crashTimes, tenMinutesAgo)
    if (crashes >= t.crashLoopCount) {
      pushAlert(bot, {
        severity: 'critical',
        code: 'crash_loop',
        title: '崩溃风暴',
        detail: `10 分钟内异常退出 ${crashes} 次`,
        evidence: [`累计异常退出 ${bot.crashes} 次`, `窗口内 ${crashes} 次`],
        action: 'restart_bot',
      })
    }

    const state = adapterState(bot)
    if (state === 'error') {
      pushAlert(bot, {
        severity: 'critical',
        code: 'adapter_error',
        title: '适配器连接失败',
        detail: lastErrorText(bot) || `${adapterLabel(bot)} 连接失败`,
        evidence: [
          `适配器 ${adapterLabel(bot)}`,
          bot.adapter?.counters ? `失败 ${bot.adapter.counters.failed || 0} 条` : '',
          lastErrorAt(bot) ? `最近错误 ${errorAtText(lastErrorAt(bot))}` : '',
        ].filter(Boolean),
        action: 'restart_adapter',
        since: lastErrorAt(bot),
      })
    } else if (state === 'reconnecting') {
      pushAlert(bot, {
        severity: 'warning',
        code: 'adapter_reconnecting',
        title: '适配器重连中',
        detail: `${adapterLabel(bot)} 正在重连`,
        evidence: [`适配器 ${adapterLabel(bot)}`],
        action: 'restart_adapter',
      })
    } else if (state === 'stopped' && bot.status === 'online' && desired) {
      pushAlert(bot, {
        severity: 'warning',
        code: 'adapter_stopped',
        title: '适配器未启动',
        detail: `${adapterLabel(bot)} 尚未启动，实例进程在线`,
        evidence: [`适配器 ${adapterLabel(bot)}`],
        action: 'restart_adapter',
      })
    } else if (state === 'credentials_missing') {
      pushAlert(bot, {
        severity: 'info',
        code: 'adapter_credentials_missing',
        title: '适配器待配置',
        detail: `${adapterLabel(bot)} 缺少凭据，补全后才会建立连接`,
        evidence: [`适配器 ${adapterLabel(bot)}`],
        action: 'configure',
      })
    } else if (state === 'not_implemented') {
      pushAlert(bot, {
        severity: 'info',
        code: 'adapter_not_implemented',
        title: '适配器未实现',
        detail: `${adapterLabel(bot)} 当前模式没有实现`,
        evidence: [`适配器 ${adapterLabel(bot)}`],
        action: 'view_logs',
      })
    }

    if (bot.status !== 'offline' && bot.lastProbe && bot.lastProbe.ok === false) {
      pushAlert(bot, {
        severity: 'warning',
        code: 'probe_failed',
        title: '最近一次健康检查失败',
        detail: bot.lastProbe.error || '探活失败',
        evidence: [`探活时间 ${bot.lastProbe.at || '—'}`],
        action: 'view_logs',
      })
    }

    // 适配器已经报错时不再重复报错误日志爆发，避免同一故障刷两遍。
    if (errorLogs.length >= t.errorBurstCount && state !== 'error' && state !== 'reconnecting') {
      pushAlert(bot, {
        severity: 'warning',
        code: 'log_error_burst',
        title: '错误日志爆发',
        detail: `${minutes} 分钟内 ${errorLogs.length} 条错误日志（阈值 ${t.errorBurstCount} 条）`,
        evidence: [errorLogs[0]?.text || ''],
        action: 'view_logs',
        since: errorLogs[errorLogs.length - 1]?.ts ? timeLabel(errorLogs[errorLogs.length - 1].ts) : null,
      })
    }
  }

  alerts.sort((a, b) => {
    const severity = SEVERITY_ORDER[a.severity] - SEVERITY_ORDER[b.severity]
    if (severity) return severity
    return a.botId.localeCompare(b.botId)
  })

  const botRows = bots.map((bot) => {
    const severities = perBot.get(bot.id) || new Set()
    const infoCount = alerts.filter((alert) => alert.botId === bot.id && alert.severity === 'info').length
    const criticalCount = alerts.filter((alert) => alert.botId === bot.id && alert.severity === 'critical').length
    const warningCount = alerts.filter((alert) => alert.botId === bot.id && alert.severity === 'warning').length
    const health = severities.has('critical')
      ? 'critical'
      : severities.has('warning')
        ? 'warning'
        : bot.status === 'online'
          ? 'healthy'
          : bot.desiredRunning === false
            ? 'stopped'
            : 'idle'
    return {
      id: bot.id,
      name: bot.name,
      platform: bot.platform,
      role: bot.role || '',
      status: bot.status,
      desiredRunning: bot.desiredRunning !== false,
      pid: bot.pid,
      port: bot.port,
      uptime: bot.uptime,
      latency: bot.latency,
      successRate: bot.successRate,
      messages: bot.messages,
      restarts: bot.restarts,
      crashes: bot.crashes,
      lastProbe: bot.lastProbe,
      adapter: {
        label: adapterLabel(bot),
        state: adapterState(bot),
        implemented: adapterOf(bot).implemented !== false,
        lastError: adapterOf(bot).lastError || null,
        counters: adapterOf(bot).counters || null,
      },
      alertCount: criticalCount + warningCount,
      infoCount,
      health,
      criticalCount,
      warningCount,
    }
  })

  const interesting = /启动|重启|停止|退出|健康检查|监听|连接|重连|状态 ->|适配器|进程|端口|就绪|失败|超时|错误|ready|connected|reconnecting/i
  const seenEvents = new Map()
  const eventLogs = []
  for (const item of logs) {
    if (Number(item.ts || 0) < from) continue
    const text = String(item.text || '')
    if (/heartbeat/i.test(text)) continue
    if (item.level !== 'warn' && item.level !== 'error' && !interesting.test(text)) continue
    const key = `${item.bot}|${item.level}|${item.text}`
    const existing = seenEvents.get(key)
    if (existing) {
      existing.count += 1
      continue
    }
    const row = {
      id: item.id,
      at: item.ts ? timeLabel(item.ts) : item.at,
      ts: item.ts || null,
      level: item.level,
      botId: item.bot,
      text: item.text,
      pluginId: item.pluginId || '',
      count: 1,
    }
    seenEvents.set(key, row)
    eventLogs.push(row)
    if (eventLogs.length >= MAX_EVENTS) break
  }

  const summary = {
    total: bots.length,
    online: bots.filter((bot) => bot.status === 'online').length,
    degraded: bots.filter((bot) => bot.status === 'degraded').length,
    offline: bots.filter((bot) => bot.status === 'offline').length,
    healthy: botRows.filter((bot) => bot.health === 'healthy').length,
    critical: alerts.filter((alert) => alert.severity === 'critical').length,
    warning: alerts.filter((alert) => alert.severity === 'warning').length,
    info: alerts.filter((alert) => alert.severity === 'info').length,
    errorsInWindow: logs.filter((item) => item.level === 'error' && Number(item.ts || 0) >= from).length,
    windowMinutes: minutes,
    updatedAt: new Date(now).toISOString(),
  }

  return {
    ok: true,
    summary,
    alerts,
    bots: botRows,
    events: eventLogs,
    rules: inspectionRules(thresholds),
    windowMinutes: minutes,
  }
}

/**
 * 只把可执行、且目标仍存在的告警目标交给恢复接口。
 * configure 需要人补凭据，view_logs 是只读入口，不进入批量恢复。
 */
export function recoveryTargets(alerts = [], action = 'restart_bot') {
  const ids = new Set()
  for (const alert of alerts) {
    if (alert.action === action && alert.botId) ids.add(alert.botId)
  }
  return [...ids].sort()
}
