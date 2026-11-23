import { seedBots, seedLogs, platformMeta } from '../data'
import { seedProjects } from '../studioData'
import landscapeJson from './platform-landscape.json'
import type {
  AdapterEvent,
  AdapterInstance,
  AdapterLastError,
  AdapterState,
  AgentToolDefinition,
  Bot,
  Platform,
  LandscapeData,
} from '../types'
import type {
  InspectionAlert,
  InspectionBot,
  InspectionData,
  InspectionNotifyStatus,
  InspectionSettingsData,
  InspectionThresholds,
} from '../inspectionApi'

/**
 * UI 参考工程的数据层：把 BotDeck 原来的 HTTP 接口替换成浏览器内的静态夹具。
 * 目的只有一个——让全部页面在没有 Node / Rust 后端时也能稳定展示真实布局与交互。
 * 这不是生产实现，也没有伪造“已连接外部平台”的状态。
 */

const now = () => new Date().toISOString()
const ago = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString()
const clock = () => new Date().toLocaleTimeString('zh-CN', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' })

/**
 * 默认展示 P2.10 的实机快照（8 在线 / 1 抖动 / 4 警告 / 6 待配置），
 * 和 shots/inspection-p210-final.png 对齐；`?snapshot=seed` 回到 4 在线的种子态。
 */
const searchParams = new URLSearchParams(location.search)
const hashParams = new URLSearchParams(location.hash.replace(/^#/, ''))
const historical = (searchParams.get('snapshot') || hashParams.get('snapshot')) !== 'seed'
const P210_PIDS: Record<string, number> = {
  'qq-01': 41630, 'qq-02': 41631, 'fs-01': 41633, 'dc-01': 41639, 'tg-01': 41636,
  'wx-01': 41632, 'mc-01': 41634, 'slack-01': 41635, 'dd-01': 41637,
}
const P210_LATENCY: Record<string, number> = {
  'qq-01': 22, 'qq-02': 138, 'fs-01': 15, 'dc-01': 47, 'tg-01': 58,
  'wx-01': 31, 'mc-01': 96, 'slack-01': 44, 'dd-01': 37,
}
const P210_ADAPTER: Record<string, AdapterState> = {
  'qq-01': 'reconnecting', 'qq-02': 'reconnecting', 'mc-01': 'reconnecting',
  'fs-01': 'not_configured', 'dc-01': 'not_configured', 'tg-01': 'not_configured',
  'wx-01': 'not_configured', 'slack-01': 'not_configured', 'dd-01': 'not_configured',
}
const P210_PROBE_AT = '19:59:14'
const P210_SNAPSHOT_AT = '2026-11-23T19:59:16+08:00'

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json; charset=utf-8' },
  })

const platformOf = (bot: Bot): Platform => bot.platform

const runtimeBots: Bot[] = historical
  ? seedBots.map((bot, index) => ({
      ...bot,
      status: bot.id === 'qq-02' ? 'degraded' : 'online',
      pid: P210_PIDS[bot.id] ?? 41630 + index,
      latency: P210_LATENCY[bot.id] ?? bot.latency,
      successRate: 100,
      restarts: 0,
      crashes: 0,
    }))
  : seedBots

const adapterStateOf = (bot: Bot): AdapterState => {
  if (historical) return P210_ADAPTER[bot.id] || 'not_configured'
  if (bot.status === 'online') return 'connected'
  if (bot.status === 'degraded') return 'reconnecting'
  if (bot.status === 'starting') return 'connecting'
  if (bot.status === 'stopping') return 'stopped'
  return 'not_configured'
}

const adapterReason = (bot: Bot) => {
  const state = adapterStateOf(bot)
  if (state === 'reconnecting') return '最近一次心跳超时，正在重连'
  if (state === 'not_configured') return '适配器未配置，等待凭据'
  if (state === 'connected') return '心跳正常'
  return '适配器等待连接'
}

const adapterLabel: Record<Platform, string> = {
  qq: 'OneBot 11 · 反向 WS',
  feishu: '飞书长连接',
  discord: 'Discord Gateway',
  telegram: 'Telegram 长轮询',
  wechat: '企微 Webhook',
  slack: 'Slack Socket Mode',
  dingtalk: '钉钉 Stream',
  minecraft: 'Minecraft Java',
}

const adapters: AdapterInstance[] = runtimeBots.map((bot) => ({
  botId: bot.id,
  platform: platformOf(bot),
  mode: bot.profile?.connection.mode || 'local',
  adapterId: `${bot.platform}-local`,
  label: adapterLabel[bot.platform],
  state: adapterStateOf(bot),
  reason: adapterReason(bot),
  since: adapterStateOf(bot) === 'connected' ? ago(30) : null,
  implemented: true,
  subscribedEvents: [{ capabilityId: 'message.receive', native: 'message' }],
  counters: {
    received: Math.max(12, bot.messages),
    delivered: Math.max(10, Math.round(bot.messages * 0.96)),
    deduped: Math.max(0, Math.round(bot.messages * 0.02)),
    failed: bot.status === 'degraded' ? 3 : 0,
    reconnects: bot.status === 'degraded' ? 2 : 0,
  },
  lastEventAt: bot.status === 'offline' ? null : (historical ? P210_PROBE_AT : clock()),
  lastError:
    adapterStateOf(bot) === 'reconnecting'
      ? { kind: 'heartbeat_timeout', message: bot.platform === 'minecraft' ? 'Minecraft 服务器心跳超时，正在重连' : '反向 WS 心跳超时 1 次', at: historical ? '19:59:12' : clock() }
      : null,
  endpoint: bot.profile?.connection.endpoint || '',
  actions: bot.platform === 'minecraft' ? [{ id: 'chat', label: '发送游戏内消息', risk: 'write', argsHint: 'text' }] : [],
}))

const adapterById = (id: string) => adapters.find((adapter) => adapter.botId === id)
const adapterEvents = (botId: string): AdapterEvent[] =>
  seedLogs.slice(0, 8).map((log, index) => ({
    id: `ev-${botId}-${index}`,
    adapterId: `${botId}-local`,
    botId,
    platform: (seedBots.find((bot) => bot.id === botId)?.platform || 'qq') as Platform,
    mode: 'local',
    kind: 'message',
    type: log.level,
    text: log.text,
    userId: 'u-1024',
    userName: '端侧用户',
    groupId: 'g-2048',
    chatId: 'c-4096',
    messageId: `m-${index}`,
    at: log.at,
    nativeType: 'message',
  }))

const inventory = runtimeBots.map((bot) => ({
  id: bot.id,
  name: bot.name,
  platform: bot.platform,
  role: bot.role || '运行实例',
  status: bot.status,
  desiredRunning: bot.status !== 'offline',
  pid: bot.pid,
  port: bot.port,
  uptime: bot.uptime,
  latency: bot.latency,
  successRate: bot.successRate,
  messages: bot.messages,
  restarts: bot.restarts,
  crashes: bot.crashes,
  lastProbe: bot.status === 'offline' ? null : { ok: true, at: historical ? P210_PROBE_AT : clock(), rtt: bot.latency },
  adapter: {
    label: adapterLabel[bot.platform],
    state: adapterStateOf(bot),
    implemented: true,
    lastError:
      adapterStateOf(bot) === 'reconnecting'
        ? { message: bot.platform === 'minecraft' ? 'Minecraft 服务器心跳超时，正在重连' : '反向 WS 心跳超时 1 次', kind: 'heartbeat_timeout', at: historical ? '19:59:12' : clock() }
        : null,
    counters: {
      received: bot.messages,
      normalized: bot.messages,
      delivered: Math.round(bot.messages * 0.96),
      deduped: 0,
      dropped: 0,
      failed: bot.status === 'degraded' ? 3 : 0,
      reconnects: bot.status === 'degraded' ? 2 : 0,
    },
  },
  alertCount: 0,
  infoCount: 0,
  health: historical
    ? (bot.id === 'qq-02' ? 'warning' : (bot.id === 'qq-01' || bot.id === 'mc-01' ? 'idle' : 'healthy'))
    : (bot.status === 'online' ? 'healthy' : bot.status === 'degraded' ? 'warning' : 'stopped'),
  criticalCount: 0,
  warningCount: 0,
})) satisfies InspectionBot[]

const historicalAlerts: InspectionAlert[] = [
  {
    id: 'alert-p210-qq01-adapter',
    botId: 'qq-01',
    botName: '主号 · 社群客服',
    platform: 'qq',
    severity: 'warning',
    code: 'adapter.reconnecting',
    title: '主号适配器重连中',
    detail: '反向 WS 心跳超时 1 次，适配器正在重连；进程本身在线。',
    evidence: ['adapter=reconnecting', 'pid=41630', 'last_probe=19:59:14'],
    action: 'restart_adapter',
    since: '2026-11-23T19:57:10+08:00',
    status: 'open',
    occurrences: 2,
    firstSeenAt: '2026-11-23T19:57:10+08:00',
    lastSeenAt: '2026-11-23T19:59:14+08:00',
  },
  {
    id: 'alert-p210-qq02-jitter',
    botId: 'qq-02',
    botName: '小号 · 活动推送',
    platform: 'qq',
    severity: 'warning',
    code: 'process.jitter',
    title: '实例心跳抖动',
    detail: '当前 138ms；适配器重连后仍未恢复稳定。',
    evidence: ['latency=138ms', 'pid=41631', 'adapter=reconnecting'],
    action: 'restart_bot',
    since: '2026-11-23T19:54:32+08:00',
    status: 'open',
    occurrences: 3,
    firstSeenAt: '2026-11-23T19:48:12+08:00',
    lastSeenAt: '2026-11-23T19:59:14+08:00',
  },
  {
    id: 'alert-p210-qq02-adapter',
    botId: 'qq-02',
    botName: '小号 · 活动推送',
    platform: 'qq',
    severity: 'warning',
    code: 'adapter.reconnecting',
    title: '适配器重连未完成',
    detail: '最近一次心跳超时后进入重连；等待适配器重新 connected。',
    evidence: ['adapter=reconnecting', 'pid=41631', 'reconnects=2'],
    action: 'restart_adapter',
    since: '2026-11-23T19:55:02+08:00',
    status: 'open',
    occurrences: 2,
    firstSeenAt: '2026-11-23T19:55:02+08:00',
    lastSeenAt: '2026-11-23T19:59:14+08:00',
  },
  {
    id: 'alert-p210-mc01-adapter',
    botId: 'mc-01',
    botName: 'Minecraft · 服内助手',
    platform: 'minecraft',
    severity: 'warning',
    code: 'adapter.reconnect_timeout',
    title: 'Minecraft 适配器恢复超时',
    detail: '30 秒内未达到健康条件：适配器仍为 reconnecting。',
    evidence: ['adapter=reconnecting', 'pid=41634', 'recovery=timeout'],
    action: 'restart_adapter',
    since: '2026-11-23T19:18:23+08:00',
    status: 'open',
    occurrences: 2,
    firstSeenAt: '2026-11-23T19:18:23+08:00',
    lastSeenAt: '2026-11-23T19:20:41+08:00',
  },
]

const historicalPending = ['fs-01', 'dc-01', 'tg-01', 'wx-01', 'slack-01', 'dd-01']
const historicalInfoAlerts: InspectionAlert[] = historicalPending.map((botId, index) => {
  const bot = runtimeBots.find((item) => item.id === botId)!
  return {
    id: `alert-p210-pending-${botId}`,
    botId,
    botName: bot.name,
    platform: bot.platform,
    severity: 'info',
    code: 'adapter.not_configured',
    title: '适配器待配置',
    detail: '实例进程在线，但平台凭据或接入地址尚未补齐；补全后适配器才会接入。',
    evidence: [`adapter=${P210_ADAPTER[botId]}`, `pid=${bot.pid}`, 'credentials=pending'],
    action: 'configure',
    since: `2026-11-23T19:${String(40 + index).padStart(2, '0')}:00+08:00`,
    status: 'open',
    occurrences: 1,
    firstSeenAt: `2026-11-23T19:${String(40 + index).padStart(2, '0')}:00+08:00`,
    lastSeenAt: '2026-11-23T19:59:14+08:00',
  }
})

const seedAlerts: InspectionAlert[] = [
  {
    id: 'alert-wx-credentials',
    botId: 'wx-01',
    botName: '企微 · 客户接待',
    platform: 'wechat',
    severity: 'critical',
    code: 'adapter.credentials_missing',
    title: '企微应用凭据缺失，适配器无法接入',
    detail: 'CorpID / Secret 未配置，客户消息无法进入运行层。',
    evidence: ['adapter=not_configured', 'last_probe=未启动', 'credentials=missing'],
    action: 'configure',
    since: ago(18),
    status: 'open',
    occurrences: 3,
    firstSeenAt: ago(46),
    lastSeenAt: ago(18),
  },
  {
    id: 'alert-qq-latency',
    botId: 'qq-02',
    botName: '小号 · 活动推送',
    platform: 'qq',
    severity: 'warning',
    code: 'latency.warn',
    title: '心跳延迟高于实例阈值',
    detail: '当前 168ms，实例阈值 150ms；已连续 3 个巡检窗口超过阈值。',
    evidence: ['latency=168ms', 'threshold=150ms', 'reconnects=2'],
    action: 'restart_adapter',
    since: ago(6),
    status: 'open',
    occurrences: 3,
    firstSeenAt: ago(33),
    lastSeenAt: ago(6),
  },
  {
    id: 'alert-mc-config',
    botId: 'mc-01',
    botName: 'Minecraft · 服内助手',
    platform: 'minecraft',
    severity: 'info',
    code: 'adapter.not_configured',
    title: 'Minecraft 适配器未配置',
    detail: '实例处于手动停止状态；配置服务器地址后可启动。',
    evidence: ['desired_running=false', 'adapter=not_configured'],
    action: 'configure',
    since: ago(12),
    status: 'open',
    occurrences: 1,
    firstSeenAt: ago(12),
    lastSeenAt: ago(12),
  },
]

const alerts: InspectionAlert[] = historical ? [...historicalAlerts, ...historicalInfoAlerts] : seedAlerts

for (const bot of inventory) {
  const own = alerts.filter((alert) => alert.botId === bot.id)
  bot.criticalCount = own.filter((alert) => alert.severity === 'critical').length
  bot.warningCount = own.filter((alert) => alert.severity === 'warning').length
  bot.infoCount = own.filter((alert) => alert.severity === 'info').length
  bot.alertCount = bot.criticalCount + bot.warningCount
}

const thresholds: InspectionThresholds = {
  windowMinutes: 15,
  latencyWarnMs: 150,
  successRateWarnPct: 90,
  errorBurstCount: 5,
  restartLoopCount: 3,
  crashLoopCount: 2,
  botOverrides: {
    'mc-01': { latencyWarnMs: 300, successRateWarnPct: 80 },
  },
}

const notify = {
  enabled: true,
  type: 'generic' as const,
  minSeverity: 'warning' as const,
  ackReminderMinutes: 1,
  escalationMinutes: 2,
  configured: true,
  urlMasked: 'http://127.0.0.1:9912/…',
  hasToken: true,
}

const notifyStatus: InspectionNotifyStatus = {
  ...notify,
  sentCount: 4,
  escalationCount: 1,
  lastAttemptAt: ago(2),
  lastFailureAt: null,
  nextRetryAt: null,
  lastResult: {
    at: ago(2),
    ok: true,
    status: 200,
    count: 1,
    trigger: 'dispatch',
    test: false,
    url: notify.urlMasked,
    error: '',
  },
  deliveries: [
    {
      at: ago(2),
      ok: true,
      status: 200,
      count: 1,
      trigger: 'dispatch',
      test: false,
      url: notify.urlMasked,
      error: '',
    },
    {
      at: ago(12),
      ok: true,
      status: 200,
      count: 1,
      trigger: 'escalation',
      test: false,
      url: notify.urlMasked,
      error: '',
    },
    {
      at: ago(37),
      ok: false,
      status: 0,
      count: 1,
      trigger: 'test',
      test: true,
      url: notify.urlMasked,
      error: 'connect ECONNREFUSED 127.0.0.1:9912',
      nextRetryAt: ago(27),
    },
  ],
}

const settings: InspectionSettingsData = {
  ok: true,
  version: 4,
  updatedAt: ago(60),
  thresholds,
  notify,
  notifyStatus,
}

const historicalRecovery = {
  summary: { active: 0, succeeded: 2, failed: 0, timeout: 2, total: 4, updatedAt: '2026-11-23T19:59:16+08:00' },
  tasks: [
    {
      id: 'p210-recover-qq02-1',
      action: 'bot' as const,
      botId: 'qq-02',
      botName: '小号 · 活动推送',
      platform: 'qq',
      source: 'manual',
      state: 'succeeded' as const,
      createdAt: '2026-11-23T19:20:39+08:00',
      startedAt: '2026-11-23T19:20:39+08:00',
      completedAt: '2026-11-23T19:21:41+08:00',
      deadlineAt: '2026-11-23T19:21:39+08:00',
      oldPid: 34488,
      newPid: 35435,
      attempts: 1,
      lastCheckAt: '2026-11-23T19:21:41+08:00',
      lastError: '',
      reason: '进程在线、当前 PID 探活通过；适配器 reconnecting 由独立告警跟踪',
      checks: [
        { at: '2026-11-23T19:21:41+08:00', ok: true, processAlive: true, probeOk: true, adapterState: 'reconnecting', reason: '进程恢复完成' },
      ],
    },
    {
      id: 'p210-recover-mc01-2',
      action: 'adapter' as const,
      botId: 'mc-01',
      botName: 'Minecraft · 服内助手',
      platform: 'minecraft',
      source: 'manual',
      state: 'timeout' as const,
      createdAt: '2026-11-23T19:19:41+08:00',
      startedAt: '2026-11-23T19:19:41+08:00',
      completedAt: '2026-11-23T19:20:41+08:00',
      deadlineAt: '2026-11-23T19:20:41+08:00',
      oldPid: 34518,
      newPid: 34518,
      attempts: 1,
      lastCheckAt: '2026-11-23T19:20:41+08:00',
      lastError: '30 秒内未达到健康条件：适配器 reconnecting',
      reason: '30 秒内未达到健康条件：适配器 reconnecting',
      checks: [
        { at: '2026-11-23T19:20:41+08:00', ok: false, processAlive: true, probeOk: true, adapterState: 'reconnecting', reason: '适配器仍为 reconnecting' },
      ],
    },
    {
      id: 'p210-recover-mc01-1',
      action: 'adapter' as const,
      botId: 'mc-01',
      botName: 'Minecraft · 服内助手',
      platform: 'minecraft',
      source: 'manual',
      state: 'timeout' as const,
      createdAt: '2026-11-23T19:17:23+08:00',
      startedAt: '2026-11-23T19:17:23+08:00',
      completedAt: '2026-11-23T19:18:23+08:00',
      deadlineAt: '2026-11-23T19:18:23+08:00',
      oldPid: 34518,
      newPid: 34518,
      attempts: 1,
      lastCheckAt: '2026-11-23T19:18:23+08:00',
      lastError: '30 秒内未达到健康条件：适配器 reconnecting',
      reason: '30 秒内未达到健康条件：适配器 reconnecting',
      checks: [
        { at: '2026-11-23T19:18:23+08:00', ok: false, processAlive: true, probeOk: true, adapterState: 'reconnecting', reason: '适配器仍为 reconnecting' },
      ],
    },
    {
      id: 'p210-recover-qq02-0',
      action: 'bot' as const,
      botId: 'qq-02',
      botName: '小号 · 活动推送',
      platform: 'qq',
      source: 'manual',
      state: 'succeeded' as const,
      createdAt: '2026-11-23T19:14:28+08:00',
      startedAt: '2026-11-23T19:14:28+08:00',
      completedAt: '2026-11-23T19:15:30+08:00',
      deadlineAt: '2026-11-23T19:15:28+08:00',
      oldPid: 34086,
      newPid: 34188,
      attempts: 1,
      lastCheckAt: '2026-11-23T19:15:30+08:00',
      lastError: '',
      reason: '进程在线、当前 PID 探活通过；适配器 reconnecting 由独立告警跟踪',
      checks: [
        { at: '2026-11-23T19:15:30+08:00', ok: true, processAlive: true, probeOk: true, adapterState: 'reconnecting', reason: '进程恢复完成' },
      ],
    },
  ],
}

const inspection = (): InspectionData => {
  const online = inventory.filter((bot) => bot.status === 'online').length
  const degraded = inventory.filter((bot) => bot.status === 'degraded').length
  const offline = inventory.filter((bot) => bot.status === 'offline').length
  const critical = alerts.filter((alert) => alert.severity === 'critical' && (alert.status || 'open') === 'open').length
  const warning = alerts.filter((alert) => alert.severity === 'warning' && (alert.status || 'open') === 'open').length
  const info = alerts.filter((alert) => alert.severity === 'info' && (alert.status || 'open') === 'open').length

  return {
    ok: true,
    summary: {
      total: inventory.length,
      online,
      degraded,
      offline,
      healthy: inventory.filter((bot) => bot.health === 'healthy').length,
      critical,
      warning,
      info,
      errorsInWindow: historical ? 16 : seedLogs.filter((log) => log.level === 'error').length,
      windowMinutes: thresholds.windowMinutes,
      updatedAt: historical ? P210_SNAPSHOT_AT : now(),
      alertState: {
        open: critical + warning + info,
        acknowledged: 0,
        silenced: 0,
        openCritical: critical,
        openWarning: warning,
        openInfo: info,
      },
    },
    alerts,
    bots: inventory,
    events: seedLogs.map((log, index) => ({
      id: `event-${index}`,
      at: log.at,
      ts: Date.now() - index * 60_000,
      level: log.level,
      botId: log.bot,
      text: log.text,
      count: log.level === 'warn' ? 2 : 1,
    })),
    rules: [
      { id: 'rule-process', severity: 'critical', title: '进程退出', threshold: '连续 2 个窗口无 PID' },
      { id: 'rule-latency', severity: 'warning', title: '心跳延迟', threshold: '> 150ms 连续 3 次' },
      { id: 'rule-success', severity: 'warning', title: '成功率', threshold: '< 90% 单窗口' },
      { id: 'rule-error', severity: 'warning', title: '错误日志爆发', threshold: '15 分钟内 ≥ 5 条' },
      { id: 'rule-restart', severity: 'critical', title: '重启风暴', threshold: '10 分钟内 ≥ 3 次' },
      { id: 'rule-crash', severity: 'critical', title: '崩溃风暴', threshold: '10 分钟内 ≥ 2 次' },
    ],
    windowMinutes: thresholds.windowMinutes,
    supervisorPid: historical ? 41612 : 4321,
    supervisorPort: 8787,
    supervisorUptime: historical ? '1 天 3 小时' : '6 天 4 小时',
    thresholds,
    notify: notifyStatus,
    recovery: historical ? historicalRecovery : {
      summary: { active: 1, succeeded: 2, failed: 0, timeout: 0, total: 3, updatedAt: now() },
      tasks: [
        {
          id: 'recover-qq-02',
          action: 'adapter',
          botId: 'qq-02',
          botName: '小号 · 活动推送',
          platform: 'qq',
          source: 'manual',
          state: 'running',
          createdAt: ago(1),
          startedAt: ago(1),
          completedAt: null,
          deadlineAt: ago(-1),
          oldPid: 4301,
          newPid: 4301,
          attempts: 2,
          lastCheckAt: ago(1),
          lastError: '',
          reason: '等待适配器重新 connected',
          checks: [
            { at: ago(1), ok: false, processAlive: true, probeOk: true, adapterState: 'reconnecting', reason: '等待适配器 connected' },
          ],
        },
        {
          id: 'recover-fs-01',
          action: 'bot',
          botId: 'fs-01',
          botName: '飞书 · 内部助手',
          platform: 'feishu',
          source: 'manual',
          state: 'succeeded',
          createdAt: ago(42),
          startedAt: ago(41),
          completedAt: ago(40),
          deadlineAt: ago(39),
          oldPid: 4302,
          newPid: 4302,
          attempts: 1,
          lastCheckAt: ago(40),
          lastError: '',
          reason: '进程在线且当前 PID 探活通过',
          checks: [{ at: ago(40), ok: true, processAlive: true, probeOk: true, adapterState: 'connected', reason: '恢复完成' }],
        },
      ],
    },
  }
}

const tools: AgentToolDefinition[] = [
  {
    name: 'workspace.map',
    label: '读取工作区地图',
    description: '列出项目目录、关键入口和契约位置，不改动文件。',
    risk: 'read',
    role: 'planner',
    schema: { parameters: { type: 'object', properties: { projectId: { type: 'string', description: '工坊项目 ID' } }, required: ['projectId'] } },
  },
  {
    name: 'workspace.search',
    label: '搜索代码',
    description: '按原文搜索项目文件，返回命中行号与片段。',
    risk: 'read',
    role: 'planner',
    schema: { parameters: { type: 'object', properties: { query: { type: 'string' }, glob: { type: 'string' } }, required: ['query'] } },
  },
  {
    name: 'workspace.patch',
    label: '最小替换',
    description: '对唯一匹配的代码段做最小替换，写入前需要人工确认。',
    risk: 'write',
    role: 'operator',
    schema: { parameters: { type: 'object', properties: { path: { type: 'string' }, oldText: { type: 'string' }, newText: { type: 'string' } }, required: ['path', 'oldText', 'newText'] } },
  },
  {
    name: 'knowledge.search',
    label: '检索项目知识',
    description: '在项目知识库里做受控检索，返回片段、相关度和引用。',
    risk: 'read',
    role: 'operator',
    schema: { parameters: { type: 'object', properties: { projectId: { type: 'string' }, query: { type: 'string' }, limit: { type: 'number', minimum: 1, maximum: 10 } }, required: ['projectId', 'query'] } },
  },
  {
    name: 'evaluation.run',
    label: '运行评测集',
    description: '运行项目评测用例，记录通过率、失败原因和 trace。',
    risk: 'write',
    role: 'critic',
    schema: { parameters: { type: 'object', properties: { projectId: { type: 'string' }, suite: { type: 'string' } }, required: ['projectId'] } },
  },
  {
    name: 'contract.check',
    label: '跑契约闸门',
    description: '检查清单、健康接口、调用契约和幂等回放。',
    risk: 'read',
    role: 'critic',
    schema: { parameters: { type: 'object', properties: { projectId: { type: 'string' } }, required: ['projectId'] } },
  },
  {
    name: 'platform.adapter.control',
    label: '控制平台适配器',
    description: '启动、停止或重连指定实例的适配器，需人工审批。',
    risk: 'high',
    role: 'operator',
    schema: { parameters: { type: 'object', properties: { botId: { type: 'string' }, action: { type: 'string', enum: ['start', 'stop', 'restart'] } }, required: ['botId', 'action'] } },
  },
  {
    name: 'release.promote',
    label: '晋升发布版本',
    description: '把发布候选切到预发或生产，必须人工审批。',
    risk: 'high',
    role: 'operator',
    schema: { parameters: { type: 'object', properties: { projectId: { type: 'string' }, environment: { type: 'string', enum: ['staging', 'production'] } }, required: ['projectId', 'environment'] } },
  },
]

const projects = seedProjects.map((project) => ({ ...project }))

const projectPayload = () => ({ ok: true, projects })

const route = (path: string, method: string, init?: RequestInit): Response => {
  const queryless = path.split('?')[0]

  if (queryless === '/api/bots' && method === 'GET') {
    return json({
      mode: 'live',
      supervisorPid: 4321,
      supervisorPort: 8787,
      totals: {
        bots: runtimeBots.length,
        running: runtimeBots.filter((bot) => bot.status !== 'offline').length,
        restarts: runtimeBots.reduce((sum, bot) => sum + bot.restarts, 0),
        crashes: runtimeBots.reduce((sum, bot) => sum + bot.crashes, 0),
      },
      updatedAt: historical ? P210_SNAPSHOT_AT : now(),
      bots: runtimeBots,
    })
  }

  if (queryless === '/api/bots' && method === 'POST') {
    return json({ ok: true, bot: runtimeBots[0] })
  }

  if (queryless.startsWith('/api/bots/')) {
    const rest = queryless.slice('/api/bots/'.length)
    if (rest.endsWith('/message')) {
      return json({ ok: true, reply: 'BotDeck：这里演示消息回复气泡，没有调用真实模型。', source: 'mock', latencyMs: 42 })
    }
    return json({ ok: true, bot: runtimeBots.find((bot) => bot.id === rest.split('/')[0]) || runtimeBots[0] })
  }

  if (queryless === '/api/logs' && method === 'GET') {
    return json({ logs: seedLogs })
  }

  if (queryless === '/api/adapters' && method === 'GET') {
    return json({ ok: true, adapters })
  }
  if (queryless.startsWith('/api/adapters/')) {
    const rest = queryless.slice('/api/adapters/'.length)
    const id = rest.split('/')[0]
    if (rest.endsWith('/events')) return json({ ok: true, events: adapterEvents(id) })
    return json({
      ok: true,
      adapter: adapterById(id) || adapters[0],
      recentEvents: adapterEvents(id),
      recentErrors: adapterById(id)?.lastError ? [adapterById(id)!.lastError as AdapterLastError] : [],
    })
  }

  if (queryless === '/api/platforms/landscape' && method === 'GET') {
    return json({ available: true, reachable: true, status: 200, data: landscapeJson as LandscapeData })
  }

  if (queryless === '/api/inspection' && method === 'GET') return json(inspection())
  if (queryless === '/api/inspection/settings' && method === 'GET') return json(settings)
  if (queryless === '/api/inspection/settings' && method === 'PUT') {
    if (init?.body) {
      try {
        const patch = JSON.parse(String(init.body)) as { thresholds?: Partial<InspectionThresholds>; notify?: Partial<typeof notify> }
        if (patch.thresholds) Object.assign(settings.thresholds, patch.thresholds)
        if (patch.notify) Object.assign(settings.notify, patch.notify)
      } catch {
        // UI 参考工程：坏请求也不抛错，保持页面可继续演示。
      }
    }
    return json({ ...settings, notifyStatus })
  }
  if (queryless === '/api/inspection/notify/test' && method === 'POST') {
    return json({ ok: true, result: { ok: true, status: 200, error: '', at: now(), urlMasked: notify.urlMasked, type: 'generic' } })
  }
  if (queryless === '/api/inspection/notify/retry' && method === 'POST') {
    return json({ ok: true, result: { sent: true, reason: '', count: 1, pending: 0, trigger: 'retry', status: 200, error: '' } })
  }
  if (queryless === '/api/inspection/notify' && method === 'GET') return json({ ok: true, ...notifyStatus })
  if (queryless === '/api/inspection/recover' && method === 'POST') {
    return json({
      ok: true,
      results: seedBots.slice(0, 2).map((bot, index) => ({ botId: bot.id, ok: true, inProgress: index === 0, taskId: `mock-${bot.id}` })),
    })
  }
  if (queryless === '/api/inspection/recovery' && method === 'GET') {
    return json({ ok: true, tasks: inspection().recovery?.tasks || [], summary: inspection().recovery?.summary })
  }
  if (queryless === '/api/inspection/alerts' && method === 'POST') return json({ ok: true })
  if (queryless === '/api/inspection/history' && method === 'GET') return json({ ok: true, history: [] })

  if (queryless === '/api/agent' && method === 'POST') {
    return json({
      reply: '这是 BotDeck：Agent 面板保留真实布局与步骤结构，回复内容为静态演示。',
      steps: [
        { label: '读取当前页面上下文', state: 'done' },
        { label: '匹配可用只读工具', state: 'done' },
        { label: '生成下一步建议', state: 'wait' },
      ],
      at: new Date().toLocaleTimeString('zh-CN', { hour12: false, hour: '2-digit', minute: '2-digit' }),
    })
  }

  if (queryless === '/studio-api/projects' && method === 'GET') return json(projectPayload())
  if (queryless === '/studio-api/projects' && method === 'POST') return json({ ok: true })
  if (queryless === '/studio-api/bootstrap' && method === 'POST') return json({ ok: true, created: 0, total: projects.length })
  if (queryless === '/studio-api/agent/tools' && method === 'GET') return json({ ok: true, tools })

  if (queryless.startsWith('/studio-api/projects/')) {
    const rest = queryless.slice('/studio-api/projects/'.length)
    const id = rest.split('/')[0]
    const project = projects.find((item) => item.id === id) || projects[0]
    if (rest.endsWith('/surface') && method === 'PUT') return json({ ok: true, project })
    if (rest.endsWith('/trial') && method === 'POST') {
      return json({
        ok: true,
        result: {
          engine: 'simulation',
          output: '试跑完成：4/4 步通过，未调用外部平台。',
          status: 'succeeded',
          trace: [
            { label: '加载项目契约', detail: 'manifest + contract v1', state: 'done' },
            { label: '模拟真实事件', detail: 'message.receive', state: 'done' },
            { label: '检查回复与转人工', detail: '通过', state: 'done' },
          ],
          usage: { steps: 3, tokens: 128, cost_usd: 0.0002 },
          at: now(),
        },
      })
    }
    return json({ ok: true, project })
  }

  if (queryless === '/studio-api/agent/runs' && method === 'GET') {
    return json({ ok: true, runs: [], total: 0 })
  }
  if (queryless.startsWith('/studio-api/agent/') && method === 'POST') {
    return json({ ok: true, run: { id: 'mock-run', status: 'done', plan: [], toolCalls: [], approvals: [] } })
  }

  if (queryless === '/studio-api/plugins' && method === 'GET') {
    return json({ ok: true, plugins: [], catalog: [] })
  }
  if (queryless === '/api/plugins' && method === 'GET') {
    return json({ ok: true, plugins: [], catalog: [] })
  }

  if (queryless === '/api/platforms' || queryless === '/api/platform-capabilities') {
    return json({ ok: false, error: 'BotDeck：平台目录使用前端本地目录' }, 404)
  }

  // 其余写操作一律返回成功，避免参考工程里因为缺少后端出现红字。
  if (method !== 'GET') return json({ ok: true })
  return json({ ok: false, error: `UI mock 未覆盖：${method} ${queryless}` }, 404)
}

export function installUiMock() {
  if (typeof window === 'undefined') return
  const current = window.fetch
  if ((current as typeof current & { __botdeckUiMock?: boolean }).__botdeckUiMock) return

  const mockFetch: typeof window.fetch = async (input, init) => {
    const raw =
      typeof input === 'string'
        ? input
        : input instanceof URL
          ? input.href
          : input.url
    let path = raw
    try {
      path = new URL(raw, location.href).pathname + new URL(raw, location.href).search
    } catch {
      // 保留原始 path
    }
    if (path.startsWith('/api/') || path === '/api' || path.startsWith('/studio-api/') || path === '/studio-api') {
      const method = (init?.method || 'GET').toUpperCase()
      await Promise.resolve()
      return route(path, method, init)
    }
    return current(input, init)
  }
  ;(mockFetch as typeof mockFetch & { __botdeckUiMock?: boolean }).__botdeckUiMock = true
  window.fetch = mockFetch
}
