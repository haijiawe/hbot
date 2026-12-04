/**
 * runStore：bot 运行状态与运行日志。
 *
 * 三条输入，职责分明：
 * - `bot.status` 事件是**唯一**的运行态真源（启停命令的返回值不再参与）；
 * - `bot.list` 只在打开项目 / 启停之后播种一次状态（`refresh()`），
 *   用来对齐"界面刚打开、核心其实早就在跑"，事件一到就以事件为准（`live`）；
 * - `logs.tail` 在首屏补读一次历史日志（`loadLogs()`），没有选中 bot 时读全项目
 *   （包含没有 bot 归属、`source = 'agent'` 的 Agent 行）。
 *
 * 不引用 workspaceStore / agentStore（AGENTS.md §0.10）。
 */

import { create } from 'zustand'
import type { LogLevel as LogLevelDto } from '../generated'
import { errorMessage } from '../lib/format'
import type { BotRuntimeView, BotStatus, BotSummary, CoreEvent, LogLine, LogLevel } from '../lib/ipc'
import { dispatch } from '../lib/ipc'
import { log } from '../lib/log'

/** 日志环形缓冲上限：10k 行 —— 够复现一次故障，又不至于把内存吃光。 */
export const MAX_LOG_LINES = 10_000

/** 首屏从数据库补读的日志条数：够看清最近一次运行，又不至于一次拉太多。 */
export const LOG_TAIL_LIMIT = 500

export interface InspectionNoticeState {
  id: number
  botId: string
  botName: string
  attempt: number
  outcome: string
  error: string | null
  at: number
}

export interface RunState {
  botId: string
  /**
   * 最近一条巡检自动恢复通知（`inspection.notice`）。
   *
   * 这是事件投影，不是巡检快照：状态栏和巡检页用它做即时提示；真正的投递历史仍以
   * `inspection_snapshot.notifications` 为准。`id` 单调递增，供 UI 去重。
   */
  inspectionNotice: InspectionNoticeState | null
  /**
   * 日志视图的范围。空串 = 全部 Bot（含 Agent 行），非空 = 只看这一台。
   *
   * 与 `botId` 分开：日志页的“全部 Bot”只是过滤条件，不能顺带把首页选中的
   * 当前 Bot 清掉；此前两者共用一个字段，切一次日志范围就会丢掉用户的选择。
   */
  logBotId: string
  /** 当前项目的全部 bot（`bot_list` 的完整结果，最少含声明未启动的那些）。 */
  bots: BotSummary[]
  /**
   * 每个 bot 的运行态读模型（`bot.runtime` 命令 + 事件）。
   *
   * 只放核心真的给出的字段；用 `runtimes[botId]` 读，没有就是"还没拉到"，
   * 不要拿 `status` 反推 uptime / 队列深度。
   */
  runtimes: Record<string, BotRuntimeView>
  status: BotStatus
  logs: LogLine[]
  /** 启停命令在途（只用于禁用按钮，不代表运行态）。 */
  busy: boolean
  error: string | null
  /** 已经用 `bot.list` 播种过（避免重复查询）。 */
  hydrated: boolean
  /** 收到过 `bot.status` 事件：此后 `bot.list` 不再覆盖状态。 */
  live: boolean

  /** 用 `bot.list` 对齐一次状态；事件优先，`live` 时不动 status。 */
  refresh: () => Promise<void>
  /**
   * 拉一次当前项目所有 bot 的运行指标（`bot.runtime`）。
   *
   * 网络/核心未实现时单条失败只记 warn，不让整块启动台变红；缺失的卡片指标仍是 `—`。
   */
  loadRuntimes: () => Promise<void>
  /** 换项目时清掉上一项目的选中 bot / 日志 / 运行态，避免跨项目串数据。 */
  resetProject: () => void
  /**
   * 选中一个 bot（首页/会话/作业看板都按它取数据）。
   *
   * 选中的是本进程的 UI 意图，不落库：刷新后如果这个 bot 还在列表里就保留，
   * 不在了就回落到列表第一条（避免界面停在一条已经不存在的记录上）。
   */
  selectBot: (botId: string) => void
  /** 只换日志范围（`''` = 全部 Bot），不动当前 Bot 的选择。 */
  selectLogBot: (botId: string) => void
  /** 从 `logs_tail` 补读一次历史日志；`logBotId` 为空时读全项目（含 Agent 行）。 */
  loadLogs: () => Promise<void>
  hydrate: () => Promise<void>
  start: () => Promise<void>
  stop: () => Promise<void>
  /** 把一条核心事件折进 store（未知事件原样忽略）。 */
  ingestEvent: (event: CoreEvent) => void
  clearLogs: () => void
  dismissError: () => void
}

/** 契约的 `LogLevel` 有五档，日志面板只有四档：`trace` 折成 `debug`。 */
function panelLevel(level: LogLevelDto): LogLevel {
  return level === 'trace' ? 'debug' : level
}

/** 追加一行日志并保持环形缓冲上界。 */
function appendLine(existing: LogLine[], line: LogLine): LogLine[] {
  if (existing.length < MAX_LOG_LINES) return [...existing, line]
  // 满了就丢掉最旧的一行：slice 一次比 shift 便宜，也不会留下稀疏数组。
  return [...existing.slice(existing.length - MAX_LOG_LINES + 1), line]
}

export const useRunStore = create<RunState>()((set, get) => ({
  botId: '',
  logBotId: '',
  bots: [],
  runtimes: {},
  inspectionNotice: null,
  status: 'stopped',
  logs: [],
  busy: false,
  error: null,
  hydrated: false,
  live: false,

  selectBot(botId) {
    // 同一台再点一次什么都不做：缓冲里已经全是它的行，重读只会冲掉用户正在看的位置。
    if (get().botId === botId) return
    const found = get().bots.find((bot) => bot.botId === botId)
    // 换 bot 就是换日志视图：A 的行不能留在 B 的标题下（`logs.tail` 本来就按 bot 过滤），
    // 所以先清缓冲、再从库里补读这一台的历史 —— 不清就只剩"换过来之后的新行"，
    // 用户会以为这个 bot 从没输出过（任务书 §7 P1-1）。
    set({ botId, logBotId: botId, status: found ? found.status : get().status, logs: [] })
    void get().loadLogs()
  },
  selectLogBot(logBotId) {
    if (get().logBotId === logBotId) return
    set({ logBotId, logs: [] })
    void get().loadLogs()
  },
  resetProject() {
    // botId / logs / status 全是“当前项目”的视图；换项目时不清，上一台的日志会挂到
    // 新项目标题下（2026-11-25 真机从临时项目切回 examples/chat 时复现）。
    set({
      bots: [],
      runtimes: {},
      botId: '',
      logBotId: '',
      inspectionNotice: null,
      status: 'stopped',
      logs: [],
      busy: false,
      error: null,
      hydrated: false,
      live: false,
    })
  },
  async refresh() {
    try {
      const bots = await dispatch({ type: 'bot.list' })
      // 保留当前选中项（它可能不是第一台），只有在列表里找不到时才回落第一条。
      const selected = bots.find((bot) => bot.botId === get().botId) ?? bots[0]
      if (!selected) {
        // 新项目没有 bot：选中项与旧日志必须一起清掉，不能继续读旧 botId 的日志。
        set({
          bots,
          runtimes: {},
          botId: '',
          logBotId: '',
          status: 'stopped',
          logs: [],
          hydrated: true,
          live: false,
        })
        return
      }
      // 日志范围指向的 bot 已经不在了：回落到当前 Bot，避免一直读一台不存在的 bot。
      const currentLogBotId = get().logBotId
      const logBotId =
        currentLogBotId.length === 0 || bots.some((bot) => bot.botId === currentLogBotId)
          ? currentLogBotId
          : selected.botId
      // 事件已经到过就别用快照覆盖它（快照可能比事件旧）。
      if (get().live) {
        set({ bots, logBotId, hydrated: true })
        await get().loadLogs()
        void get().loadRuntimes()
        return
      }
      set({ bots, botId: selected.botId, logBotId, status: selected.status, hydrated: true })
      await get().loadLogs()
      void get().loadRuntimes()
    } catch (error) {
      // 查不到列表不是致命错误（可能还没打开项目），但必须让用户看见。
      set({ hydrated: true, error: `读取 bot 列表失败：${errorMessage(error)}` })
    }
  },

  async loadRuntimes() {
    const bots = get().bots
    if (bots.length === 0) {
      set({ runtimes: {} })
      return
    }
    let failures = 0
    const rows = await Promise.all(
      bots.map(async (bot) => {
        try {
          return await dispatch({ type: 'bot.runtime', botId: bot.botId })
        } catch (error) {
          // 单台查不到不该让整块启动台变红；下一轮轮询会重试，卡片先保持 `—`。
          failures += 1
          log.warn(`[run-store] 读取 ${bot.botId} 运行指标失败：${errorMessage(error)}`)
          return null
        }
      }),
    )
    const current = new Set(get().bots.map((bot) => bot.botId))
    const runtimes: Record<string, BotRuntimeView> = {}
    for (const row of rows) {
      if (row && current.has(row.botId)) runtimes[row.botId] = row
    }
    if (failures > 0) {
      log.warn(`[run-store] ${failures}/${bots.length} 个 bot 运行指标读取失败`)
    }
    set({ runtimes })
  },

  async loadLogs() {
    const logBotId = get().logBotId
    try {
      const rows = await dispatch({
        type: 'logs.tail',
        // 没有选中日志范围时读全项目：Agent 行没有 bot 归属，只有 null 视图看得到。
        botId: logBotId.length > 0 ? logBotId : null,
        limit: LOG_TAIL_LIMIT,
      })
      const lines: LogLine[] = rows.map((row) => ({
        level: panelLevel(row.level),
        // Agent 行用 `[agent]` 前缀和普通 bot 日志区分开。
        source: row.source === 'agent' ? '[agent]' : logBotId || 'bot',
        message: row.line,
        at: row.at,
      }))
      // 读盘期间可能又换了日志范围：这批行属于上一台，落地就会把别人的日志顶上来。
      if (get().logBotId !== logBotId) return
      set({ logs: lines })
    } catch (error) {
      set({ error: `读取日志失败：${errorMessage(error)}` })
    }
  },

  async hydrate() {
    if (get().hydrated) return
    await get().refresh()
  },

  async start() {
    if (get().busy) return
    if (get().botId.length === 0) await get().refresh()
    const botId = get().botId
    if (botId.length === 0) {
      // 没有 bot 就没什么可启动的：说清楚，不要发一条 bot_start '' 让核心报参数错。
      set({ error: '启动失败：还没有可启动的 bot（先打开项目）' })
      return
    }
    set({ busy: true, error: null })
    try {
      // 只发命令：运行态由 `bot.status` 事件推进，返回值（`null`）不参与。
      await dispatch({ type: 'bot.start', botId })
      set({ busy: false })
      await get().refresh()
    } catch (error) {
      // 失败原因来自核心（-32003 已在运行 / -32006 未上线 / 启动期错误），原文展示。
      set({ busy: false, error: `启动失败：${errorMessage(error)}` })
      // 启动失败的诊断在 runtime 里（lastError + 事件流）；重拉一次，别让用户
      // 只看到状态栏一句话而诊断卡是空的。
      await get().loadRuntimes()
    }
  },

  async stop() {
    if (get().busy) return
    const botId = get().botId
    if (botId.length === 0) return
    set({ busy: true, error: null })
    try {
      await dispatch({ type: 'bot.stop', botId })
      set({ busy: false })
      await get().refresh()
    } catch (error) {
      set({ busy: false, error: `停止失败：${errorMessage(error)}` })
    }
  },

  ingestEvent(event) {
    switch (event.type) {
      case 'bot.status': {
        const state = get()
        const bots = state.bots.map((bot) =>
          bot.botId === event.botId ? { ...bot, status: event.status } : bot,
        )
        // 停止后旧的 uptime / 队列深度不再成立：清掉这一台的读模型，等下一次
        // `bot.runtime`（启动事件或轮询）再填。其它状态（starting/stopping）保留，
        // 免得指标在启停过渡期间闪成 `—`。
        let runtimes = state.runtimes
        if (event.status === 'stopped') {
          const next = { ...state.runtimes }
          const previous = next[event.botId]
          // 停止后旧的 uptime / 队列深度不再成立；但最后一次错误与事件流要留下，
          // 否则「启动失败 → 状态变 stopped → 诊断同时消失」会把原因正好抹掉。
          if (previous && (previous.lastError || previous.recentEvents.length > 0)) {
            next[event.botId] = {
              ...previous,
              status: event.status,
              startedAt: null,
              uptimeSec: null,
              hostPid: null,
              isolateMemoryBytes: null,
              isolateCount: null,
              cpuPercent: null,
              queueDepth: null,
              startupSteps: [],
              consecutiveFailures: null,
              degraded: null,
              restoredOutbound: null,
              outboxSent: null,
              outboxRetried: null,
              outboxFailed: null,
            }
          } else {
            delete next[event.botId]
          }
          runtimes = next
        }
        // 只认当前 bot：多 bot 时别的 bot 的状态不该改这条状态栏。
        if (state.botId.length > 0 && state.botId !== event.botId) {
          set({ bots, runtimes })
          return
        }
        set({
          bots,
          runtimes,
          botId: event.botId,
          status: event.status,
          live: true,
          // 错误文本只由事件给：没有新错误时保留旧文本，等用户关掉（否则一闪就没了）。
          error: event.error ?? state.error,
        })
        return
      }

      case 'bot.runtime': {
        const state = get()
        // 只接当前项目列表里有的 bot：切项目后旧事件的迟到包不能把上一项目的卡片带回来。
        if (!state.bots.some((bot) => bot.botId === event.runtime.botId)) return
        set({ runtimes: { ...state.runtimes, [event.runtime.botId]: event.runtime } })
        return
      }

      case 'inspection.notice': {
        const state = get()
        const bot = state.bots.find((row) => row.botId === event.botId)
        // 切项目后旧事件迟到：当前列表已经加载但找不到这台，不把上一项目的通知带回来。
        if (state.bots.length > 0 && !bot) return
        set({
          inspectionNotice: {
            id: (state.inspectionNotice?.id ?? 0) + 1,
            botId: event.botId,
            botName: bot?.name ?? event.botId.slice(0, 8),
            attempt: event.attempt,
            outcome: event.outcome,
            error: event.error,
            at: event.at,
          },
        })
        return
      }

      case 'run.log': {
        const state = get()
        if (state.logBotId.length > 0 && state.logBotId !== event.botId) return
        const line: LogLine = {
          level: panelLevel(event.level),
          source: event.botId,
          message: event.line,
          at: event.at,
        }
        // 日志范围是视图，不是“当前 Bot”：收到日志不能顺手改掉首页的选中项。
        set({ logs: appendLine(state.logs, line) })
        return
      }

      default:
        return
    }
  },

  clearLogs() {
    set({ logs: [] })
  },

  dismissError() {
    set({ error: null })
  },
}))