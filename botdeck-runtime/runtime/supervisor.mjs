#!/usr/bin/env node
/**
 * BotDeck 进程管理器（运行层）
 *
 * - 每个 Bot 一条独立子进程（node bot-worker.mjs），各自绑定一个端口
 * - supervisor 只做四件事：拉起 / 停止 / 探活 / 收日志
 * - 崩溃自动拉起，健康检查连续失败自动重启
 * - HTTP API 契约与 core/（Rust 版）一致，前端只认 /api
 */
import { spawn } from 'node:child_process'
import { createServer } from 'node:http'
import { readFileSync, createWriteStream, writeFileSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { normalizeProfile } from './bot-profile.mjs'
import { catalogSummary, platformCatalogSummary, searchCapabilities, CAPABILITY_STATS } from './platform-capabilities.mjs'
import { invokeCapability, previewCapability } from './platform-gateway.mjs'
import { createRegistry } from './adapters/registry.mjs'
import { createAdapterHost } from './adapter-host.mjs'
import { capabilityReadinessWithAdapter } from './adapters/readiness.mjs'
import { BotPluginRegistry } from './plugins/bot-registry.mjs'
import { createPluginApi } from './plugins/api.mjs'
import { searchProjectKnowledge } from './knowledge-service.mjs'
import { resolveBotBindings, validateBotManifest } from './bot-manifest.mjs'
import { buildInspection, recoveryTargets, rememberCrash, rememberRestart } from './inspection.mjs'
import { createInspectionStore, summarizeInspectionAlerts } from './inspection-store.mjs'
import { createInspectionSettings } from './inspection-settings.mjs'
import { createInspectionNotifier } from './inspection-notify.mjs'
import { createInspectionRecoveryStore } from './inspection-recovery.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const cfg = JSON.parse(readFileSync(join(here, 'bots.json'), 'utf8'))
const S = cfg.supervisor
const WORKER = join(here, 'bot-worker.mjs')
const SUPERVISOR_PORT = Number(process.env.PORT || S.port || 8787)
const SUPERVISOR_STARTED = Date.now()

// 平台版图数据（runtime/platform-landscape.json，由另一条线维护）：按 mtime 缓存；
// 文件缺失时诚实返回 503，不用空数组冒充已接入版图。
const LANDSCAPE_FILE = join(here, 'platform-landscape.json')
let landscapeCache = { mtime: 0, data: null }
function readLandscape() {
  let stat
  try {
    stat = statSync(LANDSCAPE_FILE)
  } catch (err) {
    if (err.code === 'ENOENT') return { ok: false, status: 503, error: '平台版图数据缺失' }
    return { ok: false, status: 500, error: `版图数据读取失败：${err.message}` }
  }
  if (landscapeCache.data && landscapeCache.mtime === stat.mtimeMs) {
    return { ok: true, data: landscapeCache.data }
  }
  try {
    const data = JSON.parse(readFileSync(LANDSCAPE_FILE, 'utf8'))
    landscapeCache = { mtime: stat.mtimeMs, data }
    return { ok: true, data }
  } catch (err) {
    return { ok: false, status: 500, error: `版图数据解析失败：${err.message}` }
  }
}

const logStream = createWriteStream(join(here, 'runtime.log'), { flags: 'a' })
const clock = () => new Date().toLocaleTimeString('zh-CN', { hour12: false })
const logBuffer = []
let seq = 0

const log = (level, botId, text, meta = {}) => {
  const entry = { id: `L${++seq}`, at: clock(), ts: Date.now(), level, bot: botId, text, pluginId: meta.pluginId || '' }
  logBuffer.unshift(entry)
  while (logBuffer.length > S.logBuffer) logBuffer.pop()
  const line = `${entry.at} ${level.toUpperCase().padEnd(5)} ${String(botId).padEnd(6)} ${text}`
  console.log(line)
  logStream.write(`${new Date().toISOString()} ${line}\n`)
}

const alertStore = createInspectionStore(join(here, '.run', 'inspection-alerts.json'))
if (alertStore.loadError) {
  log('warn', 'supervisor', `巡检告警状态文件读取失败，已从空状态开始：${alertStore.loadError}`)
}
const inspectionSettings = createInspectionSettings(join(here, '.run', 'inspection-settings.json'))
if (inspectionSettings.loadError) {
  log('warn', 'supervisor', `巡检设置文件读取失败，已使用默认设置：${inspectionSettings.loadError}`)
}
const inspectionNotifier = createInspectionNotifier({
  settingsStore: inspectionSettings,
  stateFile: join(here, '.run', 'inspection-notify-state.json'),
})
if (inspectionNotifier.loadError) {
  log('warn', 'supervisor', `巡检通知状态读取失败，已从空状态开始：${inspectionNotifier.loadError}`)
}
const recoveryStore = createInspectionRecoveryStore(join(here, '.run', 'inspection-recovery.json'))
if (recoveryStore.loadError) {
  log('warn', 'supervisor', `巡检恢复任务读取失败，已从空状态开始：${recoveryStore.loadError}`)
}

const bots = new Map()

const makeState = (spec) => ({
  spec: {
    ...spec,
    profile: normalizeProfile(spec.profile, spec.platform, { name: spec.name, role: spec.role || '' }),
  },
  id: spec.id,
  port: spec.port,
  status: 'offline',
  desiredRunning: spec.autoStart !== false,
  child: null,
  pid: null,
  startedAt: 0,
  stopping: false,
  restarts: 0,
  crashes: 0,
  restartTimes: [],
  crashTimes: [],
  autoFails: 0,
  messages: 0,
  lastMessages: 0,
  latency: 0,
  lastProbe: null,
  window: [],
  failStreak: 0,
  slowStreak: 0,
  cpu: 0,
  cpuTicks: 0,
  cpuAt: 0,
  mem: 0,
  trend: new Array(18).fill(0),
  booted: false,
})

for (const spec of cfg.bots) {
  bots.set(spec.id, makeState(spec))
}

// 适配器注册表 + 宿主：registry 持有实例状态，host 负责生命周期、事件投递与 HTTP 路由。
// 启动时不自动 start 所有适配器（避免无凭据时刷日志），只随 bot 进程健康检查通过后联动拉起。
const registry = createRegistry({
  env: process.env,
  log: (level, text, meta = {}) => log(level, meta.botId || 'adapter', text),
  deliver: (event) => adapterHost?.deliver(event),
  bots: [...bots.values()].map((b) => ({ id: b.id, name: b.spec.name, platform: b.spec.platform, profile: b.spec.profile })),
})
const adapterHost = createAdapterHost({
  registry,
  resolveBot: (botId) => bots.get(botId) || null,
  fetchImpl: globalThis.fetch,
  log,
})
// 预热适配器元数据：只读模块导出，不建立连接，用于区分“模块缺失 / 模式未实现”。
registry.prime().catch((err) => log('warn', 'adapter', `适配器元数据预热失败：${err.message}`))

// Bot 插件注册表：每个 Bot 独立目录、独立 worker、独立启用状态。
const botPluginRegistry = new BotPluginRegistry({
  installedRoot: join(here, 'plugins', 'installed'),
  catalogDir: join(here, 'plugins', 'catalog'),
  canInstall: (botId) => Boolean(bots.get(botId)?.spec?.manifest),
  knowledgeSearch: (botId, query, options = {}) => {
    const bot = bots.get(botId)
    if (!bot) return { ok: false, code: 'bot_not_found', error: `没有找到 Bot ${botId}` }
    return searchProjectKnowledge({
      projectId: bot.spec.projectId || '',
      knowledgeBase: bot.spec.profile?.capability?.knowledgeBase || '',
      query,
      sourceId: options.sourceId || '',
      topK: options.topK,
      minScore: options.minScore,
    })
  },
  log: (level, text, meta = {}) => log(level, meta.botId || 'plugin', text, { pluginId: meta.pluginId }),
})
await botPluginRegistry.init([...bots.keys()])
const pluginApi = createPluginApi({
  registry: botPluginRegistry,
  onUninstall: async (botId, pluginId) => {
    const bot = bots.get(botId)
    const manifest = bot?.spec?.manifest
    if (!manifest) return { ok: true }
    const next = validateBotManifest({
      ...manifest,
      plugins: (manifest.plugins || []).filter((item) => item.id !== pluginId),
      capabilities: (manifest.capabilities || []).filter((item) => item.provider !== `plugin:${pluginId}`),
    })
    if (!next.ok) return { ok: false, error: next.errors.join('；') }
    bot.spec.manifest = next.manifest
    persistConfig()
    log('info', botId, `Bot manifest 已移除插件 ${pluginId}`)
    return { ok: true }
  },
})

/**
 * 解析 Bot 的 manifest 能力绑定。
 * 无 manifest 的旧 Bot 返回 legacy，不改变现有行为。
 */
async function botBindings(bot) {
  const manifest = bot?.spec?.manifest
  const validation = validateBotManifest(manifest)
  if (!validation.ok) {
    return { ok: false, legacy: false, errors: validation.errors, pluginIds: [], plugins: [], capabilities: [] }
  }
  return resolveBotBindings({ manifest, registry: await botPluginRegistry.ensureBot(bot.id) })
}

function botCapabilityError(bot, bindings) {
  return {
    ok: false,
    id: bot.id,
    error: 'Bot 能力不可用',
    code: 'capability_unavailable',
    errors: bindings.errors,
    capabilities: bindings.capabilities,
    plugins: bindings.plugins,
  }
}

function syncRegistryBots() {
  registry.setBots([...bots.values()].map((b) => ({ id: b.id, name: b.spec.name, platform: b.spec.platform, profile: b.spec.profile })))
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const human = (sec) => {
  if (!sec) return '—'
  if (sec < 60) return `${sec} 秒`
  if (sec < 3600) return `${Math.floor(sec / 60)} 分 ${sec % 60} 秒`
  if (sec < 86400) return `${Math.floor(sec / 3600)} 小时 ${Math.floor((sec % 3600) / 60)} 分`
  return `${Math.floor(sec / 86400)} 天 ${Math.floor((sec % 86400) / 3600)} 小时`
}

function attachPipes(child, bot) {
  const handleLine = (line) => {
    const trimmed = line.trim()
    if (!trimmed) return
    try {
      const evt = JSON.parse(trimmed)
      if (evt.t === 'log') {
        log(evt.level || 'info', bot.id, evt.text || '')
        return
      }
    } catch {
      /* 非 JSON 行原样收下 */
    }
    log('info', bot.id, trimmed)
  }

  let buf = ''
  child.stdout.setEncoding('utf8')
  child.stdout.on('data', (chunk) => {
    buf += chunk
    const lines = buf.split('\n')
    buf = lines.pop() || ''
    lines.forEach(handleLine)
  })

  child.stderr.setEncoding('utf8')
  child.stderr.on('data', (chunk) => {
    String(chunk)
      .split('\n')
      .filter(Boolean)
      .forEach((line) => log('error', bot.id, line.trim()))
  })
}

function startBot(bot, reason = 'manual') {
  if (bot.child) {
    bot.desiredRunning = true
    return bot
  }
  bot.desiredRunning = true
  const spec = bot.spec
  const child = spawn(
    process.execPath,
    [
      WORKER,
      '--id', bot.id,
      '--port', String(bot.port),
      '--platform', spec.platform,
      '--name', spec.name,
      '--groups', String(spec.groups ?? 0),
      '--latency', String(spec.latency ?? 40),
      '--drift', String(spec.drift ?? 16),
    ],
    {
      cwd: here,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: {
        ...process.env,
        BOT_ID: bot.id,
        BOT_PROFILE: JSON.stringify(spec.profile || {}),
        // 模拟入站默认关闭；只有显式打开 BOTDECK_SIMULATE_INBOUND=1 才让 worker 自造消息
        BOT_SIMULATE_INBOUND: process.env.BOTDECK_SIMULATE_INBOUND === '1' ? '1' : '0',
      },
    },
  )

  bot.child = child
  bot.pid = child.pid ?? null
  bot.startedAt = Date.now()
  bot.status = 'starting'
  bot.failStreak = 0
  bot.slowStreak = 0
  bot.window = []
  bot.messages = 0
  bot.lastMessages = 0
  // 新进程必须重新探活；旧 PID 的成功探针不能作为恢复任务的成功依据。
  bot.lastProbe = null
  if (bot.booted) {
    bot.restarts += 1
    rememberRestart(bot)
  }
  bot.booted = true

  const verb = reason === 'auto' ? '自动拉起' : reason === 'restart' ? '重启拉起' : '进程启动'
  log(reason === 'auto' ? 'warn' : 'info', bot.id, `${verb} · pid ${bot.pid} · port ${bot.port} · ${spec.platform}`)

  attachPipes(child, bot)

  child.once('error', (err) => log('error', bot.id, `spawn error · ${err.message}`))

  child.once('exit', (code, signal) => {
    if (bot.child !== child) return // 已被新进程替换
    bot.child = null
    bot.pid = null
    bot.status = 'offline'
    bot.cpu = 0
    bot.mem = 0

    if (bot.stopping) {
      log('info', bot.id, `进程已退出 · 端口 ${bot.port} 释放`)
      return
    }

    // 崩溃退出：先停掉绑定在 supervisor 进程里的适配器实例；自动拉起后随健康检查重新 start。
    adapterHost.stopFor(bot.id)
    bot.crashes += 1
    rememberCrash(bot)
    bot.autoFails += 1
    log('error', bot.id, `进程异常退出 · code ${code ?? '—'} signal ${signal ?? '—'}`)

    if (S.autoRestart && bot.autoFails <= S.maxAutoRestarts) {
      const delay = Math.min(3200, 700 + bot.autoFails * 350)
      bot.status = 'starting'
      log('warn', bot.id, `${delay}ms 后自动拉起 · 第 ${bot.autoFails} 次`)
      setTimeout(() => {
        if (!bot.child) startBot(bot, 'auto')
      }, delay)
    } else {
      log('error', bot.id, '超过自动拉起上限，保持离线，等待人工处理')
    }
  })

  return bot
}

async function stopBot(bot, reason = 'manual') {
  // 先停适配器（幂等），再结束进程；适配器停止失败不阻断进程退出。
  await adapterHost.stopFor(bot.id)
  const child = bot.child
  if (!child) {
    bot.status = 'offline'
    bot.pid = null
    return bot
  }
  bot.stopping = true
  bot.status = 'stopping'
  log('info', bot.id, reason === 'manual' ? '停止指令 · SIGTERM' : `${reason} · 结束进程`)

  await new Promise((resolve) => {
    let settled = false
    const done = () => {
      if (settled) return
      settled = true
      resolve()
    }
    child.once('exit', done)
    try {
      child.kill('SIGTERM')
    } catch {
      done()
    }
    setTimeout(() => {
      try {
        child.kill('SIGKILL')
      } catch {
        /* 已退出 */
      }
      setTimeout(done, 150)
    }, 2600)
  })

  if (bot.child === child) {
    bot.child = null
    bot.pid = null
  }
  bot.stopping = false
  bot.status = 'offline'
  bot.cpu = 0
  bot.mem = 0
  return bot
}

async function restartBot(bot, reason = 'manual') {
  const oldPid = bot.pid
  await stopBot(bot, reason)
  startBot(bot, 'restart')
  return { oldPid, newPid: bot.pid }
}

function readProc(pid) {
  try {
    const status = readFileSync(`/proc/${pid}/status`, 'utf8')
    const rssKb = Number(/VmRSS:\s+(\d+)\s+kB/.exec(status)?.[1] || 0)
    const stat = readFileSync(`/proc/${pid}/stat`, 'utf8')
    const rest = stat.slice(stat.lastIndexOf(')') + 2).split(' ')
    const ticks = Number(rest[11]) + Number(rest[12]) // utime + stime
    return { rssKb, ticks }
  } catch {
    return null
  }
}

function readMetrics(bot) {
  if (!bot.pid) return
  const proc = readProc(bot.pid)
  if (!proc) return
  bot.mem = Math.round(proc.rssKb / 1024)
  const now = Date.now()
  if (bot.cpuAt) {
    const dt = (now - bot.cpuAt) / 1000
    if (dt > 0.2) {
      const delta = Math.max(0, proc.ticks - bot.cpuTicks)
      bot.cpu = Math.min(100, Math.round(((delta / 100) / dt) * 1000) / 10)
    }
  }
  bot.cpuTicks = proc.ticks
  bot.cpuAt = now
}

async function probeBot(bot) {
  if (!bot.child || !bot.pid) return
  const t0 = performance.now()
  let body
  try {
    const res = await fetch(`http://127.0.0.1:${bot.port}/health`, {
      signal: AbortSignal.timeout(S.healthTimeoutMs),
    })
    if (!res.ok) throw new Error(`http ${res.status}`)
    body = await res.json()
  } catch (err) {
    bot.window.push(0)
    while (bot.window.length > 40) bot.window.shift()
    bot.failStreak += 1
    bot.slowStreak = 0
    bot.lastProbe = { ok: false, at: clock(), error: err.name === 'TimeoutError' ? 'timeout' : err.message, pid: bot.pid }

    if (bot.status === 'starting' && Date.now() - bot.startedAt < 5000) return
    if (bot.failStreak >= 2) bot.status = 'degraded'
    if (bot.failStreak >= 5) {
      log('error', bot.id, `连续 ${bot.failStreak} 次健康检查失败 · 触发重启`)
      bot.failStreak = 0
      await restartBot(bot, '健康检查失败')
    }
    return
  }

  const rtt = Math.round(performance.now() - t0)
  bot.window.push(1)
  while (bot.window.length > 40) bot.window.shift()
  bot.failStreak = 0
  bot.autoFails = 0
  bot.messages = Number(body.handled) || 0
  bot.latency = Number(body.latencyMs) || rtt
  bot.lastProbe = { ok: true, at: clock(), rtt, workerUptime: body.uptimeSec, pid: bot.pid }

  const delta = Math.max(0, bot.messages - bot.lastMessages)
  bot.lastMessages = bot.messages
  bot.trend = [...bot.trend.slice(-17), delta]

  if (bot.latency > 120) bot.slowStreak += 1
  else bot.slowStreak = 0

  const wasStarting = bot.status === 'starting'
  if (wasStarting) {
    log('info', bot.id, `健康检查通过 · ${bot.latency}ms · 进入服务`)
  }
  bot.status = bot.slowStreak >= 2 ? 'degraded' : 'online'
  if (wasStarting) {
    // worker 健康检查通过后再拉起适配器；启动失败只记日志，不让 bot 拉起失败。
    adapterHost.startFor(bot.id)
  }
}

function recoveryHealthForTask(task) {
  const bot = bots.get(task.botId)
  const adapter = registry.statusOf(task.botId)
  // 探活必须来自当前 PID，避免重启前残留的成功探针把恢复任务误判为成功。
  const probeOk = Boolean(bot?.lastProbe?.ok === true && bot.lastProbe.pid && bot.lastProbe.pid === bot.pid)
  return {
    processAlive: Boolean(bot?.child && bot.pid),
    processStatus: bot?.status || 'unknown',
    probeOk,
    adapterState: adapter?.state || 'unknown',
  }
}

let polling = false
async function pollAll() {
  if (polling) return
  polling = true
  try {
    for (const bot of bots.values()) {
      if (!bot.child || !bot.pid) continue
      readMetrics(bot)
      await probeBot(bot)
    }
  } finally {
    polling = false
  }
  const { completed } = recoveryStore.checkActive(recoveryHealthForTask)
  for (const task of completed) {
    log(
      task.state === 'succeeded' ? 'info' : 'warn',
      task.botId,
      `巡检恢复 · ${task.action === 'adapter' ? '重连适配器' : '重启实例'} · ${task.state} · ${task.reason || '—'}`,
    )
    void inspectionNotifier
      .notifyRecovery(task, { supervisor: { pid: process.pid, port: SUPERVISOR_PORT } })
      .then((result) => {
        if (result.sent) log('info', task.botId, `巡检恢复结果已通知 · ${result.status}`)
        else if (result.reason === 'send-failed') log('warn', task.botId, `巡检恢复结果通知失败 · ${result.error || '未知错误'}`)
      })
      .catch((err) => log('warn', task.botId, `巡检恢复结果通知异常 · ${err.message}`))
  }
}

function successRate(bot) {
  if (!bot.window.length) return bot.child ? 100 : 0
  const ok = bot.window.reduce((a, b) => a + b, 0)
  return Math.round((ok / bot.window.length) * 1000) / 10
}

function publicBot(bot) {
  const alive = !!bot.child
  const adapterStatus = registry.statusOf(bot.id)
  const adapter = adapterStatus
    ? {
        adapterId: adapterStatus.adapterId || '',
        label: adapterStatus.label || '',
        state: adapterStatus.state,
        implemented: adapterStatus.implemented !== false,
        lastError: adapterStatus.lastError || null,
      }
    : null
  return {
    id: bot.id,
    name: bot.spec.name,
    platform: bot.spec.platform,
    account: bot.spec.account,
    role: bot.spec.role || bot.spec.profile?.persona?.role || '',
    description: bot.spec.description || '',
    tags: bot.spec.tags || [],
    projectId: bot.spec.projectId || '',
    projectVersion: bot.spec.projectVersion || '',
    manifest: bot.spec.manifest || null,
    profile: bot.spec.profile,
    groups: bot.spec.groups ?? 0,
    status: bot.status,
    adapter,
    latency: alive ? bot.latency : 0,
    messages: bot.messages,
    successRate: successRate(bot),
    uptime: alive ? human(Math.round((Date.now() - bot.startedAt) / 1000)) : '—',
    cpu: bot.cpu,
    mem: bot.mem,
    trend: bot.trend,
    pid: bot.pid,
    port: bot.port,
    restarts: bot.restarts,
    crashes: bot.crashes,
    lastProbe: bot.lastProbe,
    desiredRunning: bot.desiredRunning !== false,
    autoStart: bot.spec.autoStart !== false,
    command: `node bot-worker.mjs --id ${bot.id} --port ${bot.port} --platform ${bot.spec.platform}`,
    supervisorPid: process.pid,
  }
}

function inspectionBot(bot) {
  const status = registry.statusOf(bot.id)
  return {
    id: bot.id,
    name: bot.spec.name,
    platform: bot.spec.platform,
    role: bot.spec.role || bot.spec.profile?.persona?.role || '',
    status: bot.status,
    desiredRunning: bot.desiredRunning !== false,
    pid: bot.pid,
    port: bot.port,
    uptime: bot.child ? human(Math.round((Date.now() - bot.startedAt) / 1000)) : '—',
    latency: bot.child ? bot.latency : 0,
    successRate: successRate(bot),
    messages: bot.messages,
    restarts: bot.restarts,
    crashes: bot.crashes,
    restartTimes: bot.restartTimes || [],
    crashTimes: bot.crashTimes || [],
    lastProbe: bot.lastProbe,
    adapter: status
      ? {
          adapterId: status.adapterId || '',
          label: status.label || '',
          state: status.state,
          implemented: status.implemented !== false,
          lastError: status.lastError || null,
          counters: status.counters || null,
          lastEventAt: status.lastEventAt || null,
        }
      : null,
  }
}

function inspectionPayload(windowMinutes = inspectionSettings.current().thresholds.windowMinutes) {
  const settings = inspectionSettings.current()
  const base = buildInspection({
    bots: [...bots.values()].map(inspectionBot),
    logs: logBuffer,
    windowMinutes,
    thresholds: settings.thresholds,
  })
  const alerts = alertStore.sync(base.alerts)
  const withRecovery = alerts.map((alert) => {
    const action = alert.action === 'restart_bot' ? 'bot' : alert.action === 'restart_adapter' ? 'adapter' : ''
    const recovery = action ? recoveryStore.latestFor(alert.botId, action) : null
    return {
      ...alert,
      recovery: recovery
        ? {
            taskId: recovery.id,
            state: recovery.state,
            attemptedAt: recovery.startedAt || recovery.createdAt,
            completedAt: recovery.completedAt,
            attempts: recovery.attempts,
            reason: recovery.reason || recovery.lastError || '',
          }
        : null,
    }
  })
  return {
    ...base,
    alerts: withRecovery,
    summary: { ...base.summary, alertState: summarizeInspectionAlerts(withRecovery) },
    alertHistory: alertStore.history(30),
    recovery: recoveryStore.public(),
    thresholds: settings.thresholds,
    notify: inspectionNotifier.status(),
    supervisorPid: process.pid,
    supervisorPort: SUPERVISOR_PORT,
    supervisorUptime: human(Math.round((Date.now() - SUPERVISOR_STARTED) / 1000)),
  }
}

function snapshot() {
  const list = [...bots.values()].sort((a, b) => a.id.localeCompare(b.id))
  const running = list.filter((b) => b.child)
  return {
    mode: 'live',
    supervisorPid: process.pid,
    supervisorPort: SUPERVISOR_PORT,
    supervisorUptime: human(Math.round((Date.now() - SUPERVISOR_STARTED) / 1000)),
    updatedAt: new Date().toISOString(),
    totals: {
      bots: list.length,
      running: running.length,
      restarts: list.reduce((a, b) => a + b.restarts, 0),
      crashes: list.reduce((a, b) => a + b.crashes, 0),
    },
    bots: list.map(publicBot),
  }
}

// 默认延迟（ms）：既有五平台为本地模拟 worker 的采样基线；
// slack / dingtalk 走公网 WSS 网关（Socket Mode / Stream），事件推送 RTT 偏高，按远端 SaaS 同类取 ~350ms；
// minecraft 为本机或局域网客户端协议往返，快于公网 SaaS、慢于本地模拟 worker，取 ~250ms。
const PLATFORM_DEFAULT_LATENCY = {
  qq: 42,
  feishu: 26,
  discord: 58,
  telegram: 72,
  wechat: 34,
  slack: 350,
  dingtalk: 350,
  minecraft: 250,
}
// 允许经 POST /api/bots 创建实例的平台白名单；mode 白名单由 bot-profile catalog（PLATFORM_CATALOG）校验，
// 新三平台对应 slack-socket-mode / dingtalk-stream / minecraft-client。
const PLATFORMS = ['qq', 'feishu', 'discord', 'telegram', 'wechat', 'slack', 'dingtalk', 'minecraft']

function persistConfig() {
  const data = {
    supervisor: cfg.supervisor,
    bots: [...bots.values()].map((b) => ({ ...b.spec, port: b.port })),
  }
  writeFileSync(join(here, 'bots.json'), JSON.stringify(data, null, 2))
}

function nextFreePort() {
  const used = new Set([...bots.values()].map((b) => b.port))
  for (let p = 6101; p <= 6199; p += 1) {
    if (!used.has(p)) return p
  }
  return 0
}

function nextBotId(platform) {
  let i = 1
  while (bots.has(`${platform}-${String(i).padStart(2, '0')}`)) i += 1
  return `${platform}-${String(i).padStart(2, '0')}`
}

async function waitSettled(bot, ms = 4500) {
  const t0 = Date.now()
  while (Date.now() - t0 < ms) {
    if (bot.status === 'online' || bot.status === 'degraded') return true
    await sleep(150)
  }
  return false
}

async function runAgent(prompt, botId) {
  const all = [...bots.values()]
  const mentioned = all.find((b) => prompt.includes(b.id))
  const target = mentioned || bots.get(botId) || all[0]
  const steps = []
  const intent = /重启|restart|reload/i.test(prompt)
    ? 'restart'
    : /停止|停掉|关闭|shutdown|stop/i.test(prompt)
      ? 'stop'
      : /启动|拉起|start|开机/i.test(prompt)
        ? 'start'
        : 'inspect'

  steps.push({ label: `解析意图 → ${intent} · 定位 ${target.spec.name} (${target.id})`, state: 'done' })

  if (intent === 'restart') {
    const oldPid = target.pid
    if (!target.child) {
      steps.push({ label: '当前没有进程，直接拉起', state: 'done' })
      startBot(target, 'manual')
    } else {
      steps.push({ label: `SIGTERM 旧进程 PID ${oldPid}`, state: 'done' })
      await stopBot(target, 'agent 重启指令')
      startBot(target, 'restart')
    }
    steps.push({ label: `新进程 PID ${target.pid} · 端口 ${target.port}`, state: 'done' })
    const ok = await waitSettled(target)
    steps.push({ label: `健康检查 ${ok ? '200' : '等待超时'} · rtt ${target.latency || '—'}ms`, state: ok ? 'done' : 'wait' })
    return {
      botId: target.id,
      reply: `${target.spec.name} 已重启：PID ${oldPid ?? '—'} → ${target.pid}，端口 ${target.port}，健康检查${ok ? `通过（${target.latency}ms）` : '仍在等待'}。`,
      steps,
    }
  }

  if (intent === 'stop') {
    const oldPid = target.pid
    target.desiredRunning = false
    if (!target.child) {
      steps.push({ label: '实例本来就没有进程', state: 'done' })
      return { botId: target.id, reply: `${target.spec.name} 当前已离线，没有可停止的进程。`, steps }
    }
    await stopBot(target, 'agent 停止指令')
    steps.push({ label: `PID ${oldPid} 已退出`, state: 'done' })
    steps.push({ label: `端口 ${target.port} 释放`, state: 'done' })
    return { botId: target.id, reply: `${target.spec.name} 已停止：原 PID ${oldPid} 退出，端口 ${target.port} 释放。`, steps }
  }

  if (intent === 'start') {
    if (target.child) {
      steps.push({ label: `已在运行 · PID ${target.pid}`, state: 'done' })
      return { botId: target.id, reply: `${target.spec.name} 已在运行（PID ${target.pid}，端口 ${target.port}），无需重复拉起。`, steps }
    }
    startBot(target, 'manual')
    steps.push({ label: `拉起进程 PID ${target.pid} · 端口 ${target.port}`, state: 'done' })
    const ok = await waitSettled(target)
    steps.push({ label: `健康检查 ${ok ? '200' : '等待中'}`, state: ok ? 'done' : 'wait' })
    return { botId: target.id, reply: `${target.spec.name} 已启动：PID ${target.pid}，端口 ${target.port}，${ok ? '健康检查通过' : '等待首次探活'}。`, steps }
  }

  const running = all.filter((b) => b.child)
  const ports = running.map((b) => `${b.id}:${b.port}`).join(' / ')
  const totalRestarts = all.reduce((a, b) => a + b.restarts, 0)
  const totalCrashes = all.reduce((a, b) => a + b.crashes, 0)
  steps.push({ label: `扫描 ${all.length} 个实例进程表`, state: 'done' })
  steps.push({ label: `运行中 ${running.length} 个 · ${ports}`, state: 'done' })
  steps.push({ label: `累计重启 ${totalRestarts} 次 · 崩溃 ${totalCrashes} 次`, state: 'done' })

  return {
    botId: target.id,
    reply: `${target.spec.name}：${target.status}，PID ${target.pid ?? '—'}，端口 ${target.port}，延迟 ${target.latency || '—'}ms，已处理 ${target.messages} 条，重启 ${target.restarts} 次、崩溃 ${target.crashes} 次。`,
    steps,
  }
}

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-methods': 'GET,POST,OPTIONS',
  'access-control-allow-headers': 'content-type',
}

const server = createServer(async (req, res) => {
  const url = new URL(req.url || '/', 'http://127.0.0.1')
  const send = (code, body) => {
    res.writeHead(code, { ...CORS, 'content-type': 'application/json; charset=utf-8' })
    res.end(JSON.stringify(body))
  }
  if (req.method === 'OPTIONS') {
    res.writeHead(204, CORS)
    return res.end()
  }

  try {
    if (url.pathname === '/api/health') {
      return send(200, { ok: true, service: 'botdeck-runtime', pid: process.pid, uptime: human(Math.round((Date.now() - SUPERVISOR_STARTED) / 1000)) })
    }

    // 插件路由：/api/plugins、/api/plugins/:id/enable|disable、/api/plugins/:id/tools/:toolId/invoke
    const pluginHandled = await pluginApi.handleApi({ url, req, res, send, readJson })
    if (pluginHandled) return

    // 适配器注册表路由（契约第 7 节）：/api/adapters[/:botId](/events|/start|stop|restart)、/coverage
    const adapterHandled = await adapterHost.handleApi({ url, req, res, send, readJson })
    if (adapterHandled) return

    if (url.pathname === '/api/bots' && req.method === 'GET') {
      return send(200, snapshot())
    }

    if (url.pathname === '/api/platforms' && req.method === 'GET') {
      return send(200, { ok: true, catalog: catalogSummary(), stats: CAPABILITY_STATS })
    }

    if (url.pathname === '/api/platforms/landscape' && req.method === 'GET') {
      const landscape = readLandscape()
      if (!landscape.ok) return send(landscape.status, { ok: false, error: landscape.error })
      return send(200, { ok: true, ...landscape.data })
    }

    const platformCaps = url.pathname.match(/^\/api\/platforms\/([^/]+)\/capabilities$/)
    if (platformCaps && req.method === 'GET') {
      const platform = decodeURIComponent(platformCaps[1])
      const summary = platformCatalogSummary(platform)
      if (!summary) return send(404, { ok: false, error: '不支持的平台' })
      const botId = url.searchParams.get('botId')
      const state = botId ? bots.get(botId) : null
      if (botId && !state) return send(404, { ok: false, error: 'bot not found' })
      const bot = state ? { platform: state.spec.platform, profile: state.spec.profile } : null
      const mode = bot?.profile?.connection?.mode || ''
      const adapter = registry.adapterStatusFor(platform, mode)
      const list = searchCapabilities({
        platform,
        keyword: url.searchParams.get('q') || '',
        group: url.searchParams.get('group') || '',
        kind: url.searchParams.get('kind') || '',
        mode: url.searchParams.get('mode') || '',
        risk: url.searchParams.get('risk') || '',
        limit: Math.min(Number(url.searchParams.get('limit') || 200), 200),
      }).map((cap) => ({
        ...cap,
        readiness: bot ? capabilityReadinessWithAdapter({ capability: cap, profile: bot.profile, adapter }) : null,
      }))
      return send(200, { ok: true, platform: summary, capabilities: list, bot: botId || null })
    }

    if (url.pathname === '/api/platforms/preview' && req.method === 'POST') {
      const body = await readJson(req)
      const state = body.botId ? bots.get(String(body.botId)) : null
      if (body.botId && !state) return send(404, { ok: false, error: 'bot not found' })
      const result = previewCapability({
        bot: state ? { platform: state.spec.platform, profile: state.spec.profile } : null,
        capabilityId: body.capabilityId,
        params: body.params || {},
        query: body.query || {},
        body: body.body,
      })
      return send(result.ok ? 200 : 400, result)
    }

    if (url.pathname === '/api/platforms/invoke' && req.method === 'POST') {
      const body = await readJson(req)
      const state = body.botId ? bots.get(String(body.botId)) : null
      if (!state) return send(404, { ok: false, error: 'bot not found' })
      const result = await invokeCapability({
        bot: { platform: state.spec.platform, profile: state.spec.profile },
        capabilityId: body.capabilityId,
        params: body.params || {},
        query: body.query || {},
        body: body.body,
        dryRun: body.dryRun !== false,
        confirm: body.confirm === true,
      })
      const code = result.status === 'credentials_missing' ? 428 : result.status === 'needs_confirm' ? 409 : result.ok ? 200 : 400
      return send(code, result)
    }

    if (url.pathname === '/api/logs' && req.method === 'GET') {
      const botId = url.searchParams.get('botId')
      const level = url.searchParams.get('level')
      const limit = Math.min(Number(url.searchParams.get('limit') || 60), 200)
      const pluginId = url.searchParams.get('pluginId')
      let list = logBuffer
      if (botId) list = list.filter((l) => l.bot === botId)
      if (pluginId) list = list.filter((l) => l.pluginId === pluginId)
      if (level && level !== 'all') list = list.filter((l) => l.level === level)
      return send(200, { logs: list.slice(0, limit) })
    }

    if (url.pathname === '/api/inspection' && req.method === 'GET') {
      const requested = url.searchParams.get('window')
      return send(200, inspectionPayload(requested ? Number(requested) : undefined))
    }

    if (url.pathname === '/api/inspection/settings' && req.method === 'GET') {
      return send(200, { ok: true, ...inspectionSettings.public(), notifyStatus: inspectionNotifier.status() })
    }

    if (url.pathname === '/api/inspection/settings' && req.method === 'PUT') {
      const body = await readJson(req)
      const before = inspectionSettings.current().notify
      const result = inspectionSettings.update(body)
      if (!result.ok) {
        return send(400, { ok: false, error: result.errors.join('；'), errors: result.errors })
      }
      const after = inspectionSettings.current().notify
      if (
        before.url !== after.url ||
        before.type !== after.type ||
        (!before.enabled && after.enabled)
      ) {
        inspectionNotifier.resetSent()
      }
      log('info', 'supervisor', '巡检设置已更新')
      return send(200, { ok: true, ...result.settings, notifyStatus: inspectionNotifier.status() })
    }

    if (url.pathname === '/api/inspection/notify' && req.method === 'GET') {
      return send(200, { ok: true, ...inspectionNotifier.status() })
    }

    if (url.pathname === '/api/inspection/notify/retry' && req.method === 'POST') {
      if (notifyBusy) return send(409, { ok: false, error: '通知正在发送，请稍后再试' })
      notifyBusy = true
      try {
        const payload = inspectionPayload()
        const result = await inspectionNotifier.dispatch({
          alerts: payload.alerts,
          summary: payload.summary,
          supervisor: { pid: payload.supervisorPid, port: payload.supervisorPort },
          force: true,
          trigger: 'retry',
        })
        log(result.sent ? 'info' : 'warn', 'supervisor', `巡检通知手动重试 · ${result.reason}${result.error ? ` · ${result.error}` : ''}`)
        return send(200, { ok: result.sent, result })
      } finally {
        notifyBusy = false
      }
    }

    if (url.pathname === '/api/inspection/notify/test' && req.method === 'POST') {
      const result = await inspectionNotifier.test()
      log(result.ok ? 'info' : 'warn', 'supervisor', `巡检通知测试 · ${result.ok ? '成功' : result.error || '失败'}`)
      return send(200, { ok: result.ok, result })
    }

    if (url.pathname === '/api/inspection/history' && req.method === 'GET') {
      const limit = Number(url.searchParams.get('limit') || 30)
      return send(200, {
        ok: true,
        alerts: alertStore.history(limit),
        storeUpdatedAt: alertStore.state.updatedAt,
      })
    }

    if (url.pathname === '/api/inspection/alerts' && req.method === 'POST') {
      const body = await readJson(req)
      const action = String(body.action || '')
      const allowed = new Set(['ack', 'unack', 'silence', 'unsilence'])
      if (!allowed.has(action)) return send(400, { ok: false, error: '不支持的告警操作' })
      const alertId = String(body.alertId || '')
      if (!alertId || alertId.length > 180) return send(400, { ok: false, error: 'alertId 不合法' })
      const current = inspectionPayload()
      const target = current.alerts.find((alert) => alert.id === alertId)
      if (!target) return send(409, { ok: false, error: '告警已恢复或不在当前队列' })
      const result = alertStore.act({
        alertId,
        action,
        minutes: body.minutes,
        note: body.note,
        by: body.by,
      })
      if (!result.ok) return send(result.status || 400, { ok: false, error: result.error, code: result.code })
      const next = inspectionPayload()
      const updated = next.alerts.find((alert) => alert.id === alertId) || alertStore.enrich([target])[0]
      const actionText =
        action === 'ack' ? '已确认' : action === 'unack' ? '已撤销确认' : action === 'silence' ? '已静默' : '已取消静默'
      log('info', updated.botId, `巡检告警 · ${actionText} · ${updated.title}`)
      return send(200, {
        ok: true,
        action,
        alert: updated,
        alertState: next.summary.alertState,
        storeUpdatedAt: alertStore.state.updatedAt,
      })
    }

    if (url.pathname === '/api/inspection/recovery' && req.method === 'GET') {
      const limit = Math.max(1, Math.min(80, Number(url.searchParams.get('limit') || 12)))
      return send(200, {
        ok: true,
        ...recoveryStore.public(limit),
        storeUpdatedAt: recoveryStore.state.updatedAt,
      })
    }

    if (url.pathname === '/api/inspection/recover' && req.method === 'POST') {
      const body = await readJson(req)
      const action = body.action === 'adapter' ? 'adapter' : 'bot'
      const explicit = Array.isArray(body.botIds)
        ? body.botIds.map((id) => String(id)).filter((id) => id && id.length <= 64)
        : []
      if (explicit.length > 20) return send(400, { ok: false, error: '一次最多恢复 20 个实例' })
      const actionCode = action === 'adapter' ? 'restart_adapter' : 'restart_bot'
      const currentAlerts = inspectionPayload().alerts
      const desired = explicit.length ? explicit : recoveryTargets(currentAlerts, actionCode)
      const derived = [...new Set(desired)].filter((id) =>
        currentAlerts.some((alert) => alert.botId === id && alert.action === actionCode),
      )
      if (!derived.length) {
        return send(409, {
          ok: false,
          error: action === 'adapter' ? '当前没有可重连的适配器' : '当前没有可重启的实例',
        })
      }

      const results = []
      for (const id of derived) {
        const bot = bots.get(id)
        if (!bot) {
          results.push({ botId: id, ok: false, error: 'bot not found' })
          continue
        }
        const created = recoveryStore.create({
          action,
          botId: id,
          botName: bot.spec.name,
          platform: bot.spec.platform,
          source: 'inspection',
        })
        if (!created.ok) {
          results.push({
            botId: id,
            ok: false,
            error: created.error,
            reason: created.error,
            inProgress: created.code === 'recovery_in_progress',
            recoveryTaskId: created.task?.id || null,
            recoveryState: created.task?.state || null,
          })
          continue
        }
        const task = created.task

        if (action === 'adapter') {
          try {
            const result = await adapterHost.control(id, 'restart')
            const ok = result.code < 400 && result.body?.ok !== false
            const reason = result.body?.reason || result.body?.error || ''
            const state = result.body?.state || registry.statusOf(id)?.state || ''
            if (ok) {
              recoveryStore.markRunning(task.id, {
                oldPid: bot.pid,
                newPid: bot.pid,
                note: `适配器重连已发起${state ? ` · ${state}` : ''}`,
              })
              results.push({
                botId: id,
                ok: true,
                code: result.code,
                state,
                reason,
                recoveryTaskId: task.id,
                recoveryState: 'running',
                note: '恢复任务已创建，等待进程与适配器健康检查',
              })
            } else {
              const error = reason || `适配器重连失败（HTTP ${result.code}）`
              recoveryStore.finish(task.id, 'failed', error)
              results.push({
                botId: id,
                ok: false,
                code: result.code,
                state,
                reason: error,
                error,
                recoveryTaskId: task.id,
                recoveryState: 'failed',
              })
            }
            log(
              ok ? 'info' : 'warn',
              id,
              `巡检恢复 · 重连适配器 · ${ok ? '已发起' : reason || '失败'}`,
            )
          } catch (err) {
            const error = err instanceof Error ? err.message : '适配器重连异常'
            recoveryStore.finish(task.id, 'failed', error)
            results.push({
              botId: id,
              ok: false,
              error,
              reason: error,
              recoveryTaskId: task.id,
              recoveryState: 'failed',
            })
            log('warn', id, `巡检恢复 · 重连适配器 · ${error}`)
          }
          continue
        }

        try {
          const restarted = await restartBot(bot, '巡检恢复')
          recoveryStore.markRunning(task.id, {
            oldPid: restarted.oldPid,
            newPid: restarted.newPid,
            note: '重启已发起，等待新 PID 探活与适配器连接',
          })
          results.push({
            botId: id,
            ok: true,
            oldPid: restarted.oldPid,
            newPid: restarted.newPid,
            status: bot.status,
            recoveryTaskId: task.id,
            recoveryState: 'running',
            note: '恢复任务已创建，等待新 PID 探活与适配器连接',
          })
          log(
            'info',
            id,
            `巡检恢复 · 重启实例 · PID ${restarted.oldPid ?? '—'} → ${restarted.newPid ?? '—'} · 等待健康检查`,
          )
        } catch (err) {
          const error = err instanceof Error ? err.message : '实例重启异常'
          recoveryStore.finish(task.id, 'failed', error)
          results.push({
            botId: id,
            ok: false,
            error,
            reason: error,
            recoveryTaskId: task.id,
            recoveryState: 'failed',
          })
          log('warn', id, `巡检恢复 · 重启实例 · ${error}`)
        }
      }

      return send(200, {
        ok: true,
        action,
        requested: derived.length,
        succeeded: results.filter((item) => item.ok).length,
        failed: results.filter((item) => !item.ok).length,
        results,
        recovery: recoveryStore.public(),
        note: '恢复任务已创建；健康检查最多 30 秒，结果会写回任务并推送通知',
      })
    }

    const capabilityRoute = url.pathname.match(/^\/api\/bots\/([^/]+)\/capabilities$/)
    if (capabilityRoute && req.method === 'GET') {
      const id = decodeURIComponent(capabilityRoute[1])
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })
      const bindings = await botBindings(bot)
      return send(200, {
        ok: bindings.ok,
        botId: id,
        legacy: bindings.legacy,
        errors: bindings.errors,
        manifest: bindings.manifest || null,
        capabilities: bindings.capabilities,
        plugins: bindings.plugins,
      })
    }

    const manifestRoute = url.pathname.match(/^\/api\/bots\/([^/]+)\/manifest$/)
    if (manifestRoute && req.method === 'GET') {
      const id = decodeURIComponent(manifestRoute[1])
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })
      const validation = validateBotManifest(bot.spec.manifest)
      const bindings = await botBindings(bot)
      return send(200, {
        ok: validation.ok && bindings.ok,
        botId: id,
        legacy: validation.legacy,
        errors: [...validation.errors, ...bindings.errors],
        manifest: bot.spec.manifest || null,
        plugins: bindings.plugins,
        capabilities: bindings.capabilities,
      })
    }

    if (manifestRoute && req.method === 'PUT') {
      const id = decodeURIComponent(manifestRoute[1])
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })
      const body = await readJson(req)
      const rawManifest = body && Object.prototype.hasOwnProperty.call(body, 'manifest') ? body.manifest : body
      const validation = validateBotManifest(rawManifest)
      if (!validation.ok) {
        return send(400, {
          ok: false,
          status: 'invalid_manifest',
          error: 'Bot manifest 校验失败',
          errors: validation.errors,
        })
      }
      if (!validation.legacy && validation.manifest.id !== id) {
        return send(400, {
          ok: false,
          status: 'manifest_id_mismatch',
          error: `manifest.id 必须是 ${id}`,
          errors: [`manifest.id 是 ${validation.manifest.id || '(空)'}`],
        })
      }
      bot.spec.manifest = validation.legacy ? null : validation.manifest
      persistConfig()
      const bindings = await botBindings(bot)
      log('info', id, validation.legacy ? 'Bot manifest 已清空' : `Bot manifest 已更新 · 插件 ${validation.manifest.plugins.map((item) => item.id).join(' / ') || '无'}`)
      return send(200, {
        ok: true,
        botId: id,
        legacy: validation.legacy,
        manifest: validation.manifest,
        errors: bindings.errors,
        plugins: bindings.plugins,
        capabilities: bindings.capabilities,
      })
    }

    const botToolRoute = url.pathname.match(/^\/api\/bots\/([^/]+)\/tools\/([^/]+)\/invoke$/)
    if (botToolRoute && req.method === 'POST') {
      const id = decodeURIComponent(botToolRoute[1])
      const toolId = decodeURIComponent(botToolRoute[2])
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })
      const bindings = await botBindings(bot)
      if (!bindings.ok) return send(503, botCapabilityError(bot, bindings))
      const capability = bindings.capabilities.find((item) => item.id === toolId)
      if (!capability) {
        return send(404, { ok: false, error: `Bot 没有声明能力 ${toolId}`, code: 'capability_not_declared' })
      }
      if (!capability.provider.startsWith('plugin:')) {
        return send(400, { ok: false, error: `能力 ${toolId} 不是插件工具`, code: 'not_plugin_capability' })
      }
      const pluginId = capability.provider.slice('plugin:'.length)
      const body = await readJson(req)
      const result = await botPluginRegistry.invoke(id, pluginId, toolId, body.args || {}, { approved: body.approved === true })
      const code =
        result.ok ? 200 :
        result.status === 'needs_approval' ? 409 :
        result.status === 'not_active' ? 503 :
        result.status === 'not_found' || result.status === 'tool_not_found' ? 404 :
        400
      return send(code, { ...result, botId: id, capabilityId: toolId })
    }

    const workerRoute = url.pathname.match(/^\/api\/bots\/([^/]+)\/(message|health)$/)
    if (workerRoute) {
      const id = decodeURIComponent(workerRoute[1])
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })
      if (!bot.child) return send(409, { ok: false, error: '实例未运行，先启动进程' })
      if (workerRoute[2] === 'message' && req.method !== 'POST') return send(405, { ok: false, error: 'method not allowed' })
      const body = workerRoute[2] === 'message' ? await readJson(req) : undefined
      const bindings = await botBindings(bot)
      const inputText = String(body?.text || body?.message || body?.content || '').trim()
      const userId = body?.userId || body?.user_id || 'anonymous'
      const groupId = body?.groupId || body?.group_id || ''
      const hookEvent = {
        ...(body || {}),
        text: inputText,
        userId,
        groupId,
        botId: id,
        platform: bot.spec.platform,
      }

      if (body && !bindings.ok) return send(503, botCapabilityError(bot, bindings))

      if (body && bindings.pluginIds.length) {
        const before = await botPluginRegistry.callHook(id, 'beforeReply', hookEvent, { pluginIds: bindings.pluginIds })
        const failed = before.find((item) => !item.ok)
        if (failed) {
          return send(503, {
            ok: false,
            id,
            error: `插件 ${failed.pluginId} beforeReply 失败：${failed.error || failed.status || 'unknown'}`,
            code: 'plugin_hook_failed',
            plugin: failed.pluginId,
          })
        }
        const blocked = before.find((item) => item.blocked)
        if (blocked) {
          log('warn', id, `插件 ${blocked.pluginId} 阻断消息 · ${blocked.reason || 'beforeReply'}`)
          return send(200, {
            ok: true,
            id,
            platform: bot.spec.platform,
            reply: `已由插件 ${blocked.pluginId} 阻断：${blocked.reason || '命中 beforeReply 规则'}`,
            source: `plugin:${blocked.pluginId}`,
            blocked: true,
            plugin: blocked.pluginId,
            handoff: true,
            citations: [],
            tools: bindings.capabilities.map((item) => item.id),
            trace: ['Bot 能力绑定解析', `插件 ${blocked.pluginId} beforeReply 阻断`],
            latencyMs: 0,
          })
        }
      }

      try {
        const upstream = await fetch(`http://127.0.0.1:${bot.port}/${workerRoute[2]}`, {
          method: body ? 'POST' : 'GET',
          headers: body ? { 'content-type': 'application/json' } : undefined,
          body: body ? JSON.stringify(body) : undefined,
          signal: AbortSignal.timeout(10_000),
        })
        const data = await upstream.json()
        if (body && data.ok && bindings.pluginIds.length) {
          const afterEvent = { ...hookEvent, reply: data.reply }
          const after = await botPluginRegistry.callHook(id, 'afterReply', afterEvent, { pluginIds: bindings.pluginIds })
          const failed = after.find((item) => !item.ok)
          if (failed) {
            return send(503, {
              ok: false,
              id,
              error: `插件 ${failed.pluginId} afterReply 失败：${failed.error || failed.status || 'unknown'}`,
              code: 'plugin_hook_failed',
              plugin: failed.pluginId,
            })
          }
          let reply = data.reply
          for (const item of after) {
            if (item.ok && item.event && typeof item.event.reply === 'string') reply = item.event.reply
          }
          data.reply = reply
          data.trace = [...(data.trace || []), ...after.map((item) => `插件 ${item.pluginId} afterReply`) ]
          data.plugins = after.map((item) => ({ id: item.pluginId, ok: item.ok }))
        }
        return send(upstream.status, data)
      } catch (err) {
        return send(502, { ok: false, error: `worker ${workerRoute[2]} 失败：${err.message}` })
      }
    }

    const route = url.pathname.match(/^\/api\/bots\/([^/]+)\/(start|stop|restart|crash)$/)
    if (route && req.method === 'POST') {
      const id = decodeURIComponent(route[1])
      const action = route[2]
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })

      if (action === 'start') {
        if (!bot.child) startBot(bot, 'manual')
        return send(200, { ok: true, action, bot: publicBot(bot) })
      }
      if (action === 'stop') {
        bot.desiredRunning = false
        await stopBot(bot, 'manual')
        return send(200, { ok: true, action, bot: publicBot(bot) })
      }
      if (action === 'restart') {
        const ids = await restartBot(bot, 'manual')
        return send(200, { ok: true, action, ...ids, bot: publicBot(bot) })
      }
      if (action === 'crash') {
        // 演示用：模拟进程被 kill -9，验证自动拉起
        if (!bot.child) return send(409, { ok: false, error: '没有运行中的进程' })
        const pid = bot.pid
        log('warn', id, `演示故障注入 · kill -9 PID ${pid}`)
        bot.child.kill('SIGKILL')
        return send(200, { ok: true, action, killedPid: pid })
      }
    }

    if (url.pathname === '/api/bots' && req.method === 'POST') {
      const body = await readJson(req)
      const name = String(body.name || '').trim()
      if (!name || name.length > 40) return send(400, { ok: false, error: '实例名称必填，且不超过 40 字' })
      const platform = String(body.platform || '')
      if (!PLATFORMS.includes(platform)) return send(400, { ok: false, error: '不支持的平台' })
      const groups = Number(body.groups ?? 0)
      if (!Number.isFinite(groups) || groups < 0 || groups > 999) {
        return send(400, { ok: false, error: '群 / 会话数需在 0–999' })
      }
      const port = body.port === undefined || body.port === '' ? nextFreePort() : Number(body.port)
      if (!Number.isInteger(port) || port < 6101 || port > 6199) {
        return send(400, { ok: false, error: '端口需在 6101–6199' })
      }
      if ([...bots.values()].some((b) => b.port === port)) {
        return send(409, { ok: false, error: `端口 ${port} 已被占用` })
      }

      const id = nextBotId(platform)
      const account = String(body.account || '').trim() || `${platform.toUpperCase()} · 新实例`
      const role = String(body.role || '').trim().slice(0, 40)
      const profile = normalizeProfile(body.profile, platform, { name, role, tone: String(body.tone || '') })
      const spec = {
        id,
        name,
        platform,
        account,
        role,
        description: String(body.description || '').trim().slice(0, 200),
        tags: Array.isArray(body.tags) ? body.tags.map((x) => String(x).trim()).filter(Boolean).slice(0, 12) : [],
        projectId: String(body.projectId || '').trim().slice(0, 80),
        projectVersion: String(body.projectVersion || '').trim().slice(0, 40),
        groups,
        port,
        latency: PLATFORM_DEFAULT_LATENCY[platform] || 40,
        drift: 16,
        autoStart: body.autoStart !== false,
        profile,
      }
      const bot = makeState(spec)
      bots.set(id, bot)
      await botPluginRegistry.ensureBot(id)
      syncRegistryBots()
      persistConfig()
      log('info', id, `新实例已登记 · ${name} · port ${port} · autoStart ${spec.autoStart}`)
      if (spec.autoStart) startBot(bot, 'manual')
      return send(201, { ok: true, bot: publicBot(bot) })
    }

    const one = url.pathname.match(/^\/api\/bots\/([^/]+)$/)

    if (one && req.method === 'PATCH') {
      const id = decodeURIComponent(one[1])
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })
      const body = await readJson(req)

      if (body.name !== undefined) {
        const name = String(body.name).trim()
        if (!name || name.length > 40) return send(400, { ok: false, error: '实例名称必填，且不超过 40 字' })
        bot.spec.name = name
      }
      if (body.account !== undefined) bot.spec.account = String(body.account).trim().slice(0, 60)
      if (body.description !== undefined) bot.spec.description = String(body.description).trim().slice(0, 200)
      if (body.tags !== undefined) bot.spec.tags = Array.isArray(body.tags) ? body.tags.map((x) => String(x).trim()).filter(Boolean).slice(0, 12) : []
      if (body.projectId !== undefined) bot.spec.projectId = String(body.projectId).trim().slice(0, 80)
      if (body.projectVersion !== undefined) bot.spec.projectVersion = String(body.projectVersion).trim().slice(0, 40)
      if (body.role !== undefined) bot.spec.role = String(body.role).trim().slice(0, 40)
      if (body.profile !== undefined) {
        bot.spec.profile = normalizeProfile(body.profile, bot.spec.platform, {
          name: bot.spec.name,
          role: bot.spec.role || bot.spec.profile?.persona?.role || '',
          tone: bot.spec.profile?.persona?.tone || '',
        })
        if (!bot.spec.role) bot.spec.role = bot.spec.profile.persona.role
      } else if (body.role !== undefined && bot.spec.profile) {
        bot.spec.profile.persona.role = bot.spec.role || bot.spec.profile.persona.role
      }
      if (body.groups !== undefined) {
        const groups = Number(body.groups)
        if (!Number.isFinite(groups) || groups < 0 || groups > 999) {
          return send(400, { ok: false, error: '群 / 会话数需在 0–999' })
        }
        bot.spec.groups = groups
      }
      if (body.autoStart !== undefined) bot.spec.autoStart = !!body.autoStart

      let nextPort = bot.port
      if (body.port !== undefined) {
        nextPort = Number(body.port)
        if (!Number.isInteger(nextPort) || nextPort < 6101 || nextPort > 6199) {
          return send(400, { ok: false, error: '端口需在 6101–6199' })
        }
        if ([...bots.values()].some((b) => b.id !== id && b.port === nextPort)) {
          return send(409, { ok: false, error: `端口 ${nextPort} 已被占用` })
        }
      }

      const wasRunning = !!bot.child
      if (nextPort !== bot.port) {
        if (wasRunning) await stopBot(bot, '端口配置变更')
        bot.port = nextPort
        bot.spec.port = nextPort
        if (wasRunning) startBot(bot, 'manual')
        log('info', id, `端口变更为 ${nextPort}${wasRunning ? ' · 已重启进程' : ''}`)
      }

      syncRegistryBots()
      persistConfig()
      return send(200, { ok: true, bot: publicBot(bot) })
    }

    if (one && req.method === 'DELETE') {
      const id = decodeURIComponent(one[1])
      const bot = bots.get(id)
      if (!bot) return send(404, { ok: false, error: 'bot not found' })
      await stopBot(bot, '实例删除')
      bots.delete(id)
      syncRegistryBots()
      persistConfig()
      log('warn', id, '实例已删除 · 配置与进程一并移除')
      return send(200, { ok: true, id })
    }

    if (url.pathname === '/api/agent' && req.method === 'POST') {
      const body = await readJson(req)
      const prompt = String(body.prompt || '').slice(0, 500)
      if (!prompt.trim()) return send(400, { ok: false, error: 'empty prompt' })
      const result = await runAgent(prompt, body.botId)
      return send(200, { ok: true, at: clock(), ...result })
    }

    return send(404, { ok: false, error: 'not found' })
  } catch (err) {
    log('error', 'supervisor', `API error · ${req.method} ${url.pathname}${url.search} · ${err.message}`)
    if (res.headersSent) return
    return send(500, { ok: false, error: err.message })
  }
})

function readJson(req) {
  return new Promise((resolve, reject) => {
    let raw = ''
    req.on('data', (c) => {
      raw += c
      if (raw.length > 1e6) reject(new Error('payload too large'))
    })
    req.on('end', () => {
      try {
        resolve(raw ? JSON.parse(raw) : {})
      } catch (err) {
        reject(err)
      }
    })
    req.on('error', reject)
  })
}

let notifyBusy = false
const notifyTimer = setInterval(() => {
  if (notifyBusy) return
  notifyBusy = true
  const payload = inspectionPayload()
  inspectionNotifier
    .dispatch({
      alerts: payload.alerts,
      summary: payload.summary,
      supervisor: { pid: payload.supervisorPid, port: payload.supervisorPort },
    })
    .then((result) => {
      if (result.sent) {
        log('info', 'supervisor', `巡检通知 · 已发送 ${result.count} 条${result.trigger === 'escalation' ? '未确认升级' : '新告警'}`)
      } else if (result.reason === 'send-failed') log('warn', 'supervisor', `巡检通知失败 · ${result.error || '未知错误'}`)
    })
    .catch((err) => log('warn', 'supervisor', `巡检通知异常 · ${err.message}`))
    .finally(() => {
      notifyBusy = false
    })
}, 15_000)

server.listen(SUPERVISOR_PORT, '127.0.0.1', () => {
  log('info', 'supervisor', `BotDeck runtime listening on 127.0.0.1:${SUPERVISOR_PORT} · node ${process.version}`)
  for (const bot of bots.values()) {
    if (bot.spec.autoStart !== false) startBot(bot, 'boot')
  }
  setTimeout(pollAll, 900)
})

setInterval(pollAll, Number(S.probeIntervalMs) || 2000)

const shutdown = async (signal) => {
  clearInterval(notifyTimer)
  log('warn', 'supervisor', `${signal} · 停止所有实例`)
  await Promise.all([...bots.values()].map((b) => stopBot(b, 'supervisor 退出')))
  await registry.stopAll()
  await botPluginRegistry.stopAll()
  server.close()
  logStream.end()
  setTimeout(() => process.exit(0), 500)
}
process.on('SIGTERM', () => shutdown('SIGTERM'))
process.on('SIGINT', () => shutdown('SIGINT'))
