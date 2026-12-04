/**
 * runStore 的事件归约（无浏览器：`dispatch` 在 node 下走 `ipc-mock`）。
 *
 * 这条链路的要害是"运行态只有一个真源"：`bot.status` 事件推进状态，
 * `bot.list` 只在没收到过事件时播种一次。测试直接打 `ingestEvent`，
 * 不经过任何组件，所以能覆盖到 UI 看不见的边界（别 bot 的事件、error 留存、环形上界）。
 */

import { beforeEach, describe, expect, it } from 'vitest'
import type { BotRuntimeView, CoreEvent } from '../lib/ipc'
import { MAX_LOG_LINES, useRunStore } from './run-store'

/** 造一条 `bot.status` 事件（默认是本 store 认的那个 bot）。 */
function botStatus(
  status: 'stopped' | 'starting' | 'running' | 'stopping' | 'degraded',
  error: string | null = null,
  botId = 'bot-1',
): CoreEvent {
  return { type: 'bot.status', botId, status, error }
}

/** 造一条 `run.log` 事件。 */
function runLog(
  line: string,
  level: 'trace' | 'debug' | 'info' | 'warn' | 'error' = 'info',
  botId = 'bot-1',
): CoreEvent {
  return { type: 'run.log', botId, level, line, at: 1_700_000_000_000 }
}

function ingest(event: CoreEvent): void {
  useRunStore.getState().ingestEvent(event)
}

/** 造一份运行读模型；默认是"在跑"的那一档。 */
function runtimeView(botId = 'bot-1', status: 'running' | 'stopped' = 'running'): BotRuntimeView {
  const running = status === 'running'
  return {
    botId,
    name: '测试 bot',
    platform: 'local',
    status,
    startedAt: running ? 1_700_000_000_000 : null,
    uptimeSec: running ? 42 : null,
    hostPid: running ? 4321 : null,
    isolateMemoryBytes: running ? 2_621_440 : null,
    isolateCount: running ? 2 : null,
    queueDepth: running ? 3 : null,
    startupSteps: running ? ['reading'] : [],
    consecutiveFailures: running ? 0 : null,
    degraded: running ? false : null,
    restoredOutbound: running ? 1 : null,
    outboxSent: running ? 7 : null,
    outboxRetried: running ? 2 : null,
    outboxFailed: running ? 0 : null,
    lastError: running ? null : '测试启动失败',
    lastErrorAt: running ? null : 1_700_000_000_000,
    recentEvents: running
      ? [{ kind: 'started', at: 1_700_000_000_000, message: 'Bot 已启动' }]
      : [{ kind: 'start_failed', at: 1_700_000_000_000, message: '测试启动失败' }],
  }
}

beforeEach(() => {
  useRunStore.setState({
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
  })
})

describe('runStore.ingestEvent', () => {
  it('bot.status 推进运行态，并记住这是事件给的（live）', () => {
    ingest(botStatus('running'))

    const state = useRunStore.getState()
    expect(state.botId).toBe('bot-1')
    expect(state.status).toBe('running')
    expect(state.live).toBe(true)
  })

  it('bot.status 的 error 文本可见，且下一条无错误的事件不会把它清掉', () => {
    ingest(botStatus('stopped', '适配器连不上：ws 握手超时'))
    expect(useRunStore.getState().error).toBe('适配器连不上：ws 握手超时')

    // 状态事件是连续的：没有新错误时保留旧文本，等用户自己关。
    ingest(botStatus('stopped', null))
    expect(useRunStore.getState().error).toBe('适配器连不上：ws 握手超时')

    useRunStore.getState().dismissError()
    expect(useRunStore.getState().error).toBeNull()
  })

  it('别的 bot 的状态不影响当前 bot', () => {
    ingest(botStatus('running', null, 'bot-1'))
    ingest(botStatus('stopped', '另一个 bot 挂了', 'bot-2'))

    const state = useRunStore.getState()
    expect(state.botId).toBe('bot-1')
    expect(state.status).toBe('running')
    expect(state.error).toBeNull()
  })

  it('run.log 进日志缓冲，trace 折成 debug（面板只有四档）', () => {
    ingest(runLog('收到一条私聊', 'trace'))

    expect(useRunStore.getState().logs).toEqual([
      { level: 'debug', source: 'bot-1', message: '收到一条私聊', at: 1_700_000_000_000 },
    ])
  })

  it('别的 bot 的日志不进当前日志范围', () => {
    useRunStore.setState({ logBotId: 'bot-1' })
    ingest(runLog('当前 bot 的日志'))
    ingest(runLog('别人的日志', 'info', 'bot-2'))

    expect(useRunStore.getState().logs.map((line) => line.message)).toEqual(['当前 bot 的日志'])
  })

  it('日志缓冲保持 10k 行上界：多了丢最旧的', () => {
    const full = Array.from({ length: MAX_LOG_LINES }, (_, index) => ({
      level: 'info' as const,
      source: 'bot-1',
      message: `旧 ${index}`,
      at: index,
    }))
    useRunStore.setState({ botId: 'bot-1', logBotId: 'bot-1', logs: full })

    ingest(runLog('新的一行'))

    const logs = useRunStore.getState().logs
    expect(logs).toHaveLength(MAX_LOG_LINES)
    expect(logs[0]?.message).toBe('旧 1')
    expect(logs[logs.length - 1]?.message).toBe('新的一行')
  })
})

describe('runStore.refresh', () => {
  it('用 bot_list 播种一次状态（没收到事件时以快照为准）', async () => {
    await useRunStore.getState().refresh()

    const state = useRunStore.getState()
    expect(state.hydrated).toBe(true)
    // mock 后端的固定 bot（真机上这一行来自 hbot-store 的 bot 表）。
    expect(state.botId).toBe('demo-bot')
    expect(state.status).toBe('stopped')
  })

  it('收到过事件之后，bot_list 不再覆盖状态', async () => {
    ingest(botStatus('running'))

    await useRunStore.getState().refresh()

    const state = useRunStore.getState()
    expect(state.botId).toBe('bot-1')
    expect(state.status).toBe('running')
  })
})

describe('runStore runtime', () => {
  it('bot.runtime 写入读模型；停止事件清掉旧指标但保留诊断', () => {
    useRunStore.setState({
      bots: [{ botId: 'bot-1', name: '测试 bot', platform: 'local', status: 'running', updatedAt: 1 }],
    })
    ingest({ type: 'bot.runtime', runtime: runtimeView() })

    const running = useRunStore.getState().runtimes['bot-1']
    expect(running?.queueDepth).toBe(3)
    expect(running?.outboxSent).toBe(7)

    ingest(botStatus('stopped'))
    const stopped = useRunStore.getState().runtimes['bot-1']
    expect(stopped?.status).toBe('stopped')
    expect(stopped?.queueDepth).toBeNull()
    expect(stopped?.uptimeSec).toBeNull()
    expect(stopped?.recentEvents).toHaveLength(1)
  })

  it('别的项目 / 别的 bot 的 runtime 事件不带进来', () => {
    useRunStore.setState({
      bots: [{ botId: 'bot-1', name: '测试 bot', platform: 'local', status: 'stopped', updatedAt: 1 }],
    })
    ingest({ type: 'bot.runtime', runtime: runtimeView('bot-2') })

    expect(useRunStore.getState().runtimes).toEqual({})
  })

  it('loadRuntimes 按当前 bot.list 拉取（mock 未运行时指标为 null）', async () => {
    useRunStore.setState({
      bots: [{ botId: 'demo-bot', name: '演示 bot', platform: 'local', status: 'stopped', updatedAt: 1 }],
    })
    await useRunStore.getState().loadRuntimes()

    expect(useRunStore.getState().runtimes['demo-bot']?.botId).toBe('demo-bot')
  })
  it('inspection.notice 投影成最近通知，并保留 Bot 展示名与递增 id', () => {
    useRunStore.setState({
      bots: [{ botId: 'bot-1', name: '演示 Bot', platform: 'local', status: 'running', updatedAt: 1 }],
    })
    const event: CoreEvent = {
      type: 'inspection.notice',
      botId: 'bot-1',
      attempt: 2,
      outcome: 'started',
      error: null,
      at: 1_700_000_000_000,
    }
    ingest(event)
    ingest({ ...event, attempt: 3, outcome: 'failed', error: '适配器没有起来' })

    const notice = useRunStore.getState().inspectionNotice
    expect(notice?.botName).toBe('演示 Bot')
    expect(notice?.id).toBe(2)
    expect(notice?.attempt).toBe(3)
    expect(notice?.outcome).toBe('failed')
    expect(notice?.error).toBe('适配器没有起来')
  })
})

describe('runStore.resetProject', () => {
  it('换项目清掉上一台的选中 bot、运行态与日志，避免串项目', () => {
    useRunStore.setState({
      bots: [{ botId: 'old', name: '旧 Bot', platform: 'local', status: 'running', updatedAt: 1 }],
      runtimes: { old: runtimeView('old') },
      botId: 'old',
      inspectionNotice: {
        id: 1,
        botId: 'old',
        botName: '旧 Bot',
        attempt: 1,
        outcome: 'started',
        error: null,
        at: 1,
      },
      status: 'running',
      logs: [{ source: 'old', level: 'info', message: '旧日志', at: 1 }],
      hydrated: true,
      live: true,
    })

    useRunStore.getState().resetProject()

    const state = useRunStore.getState()
    expect(state.bots).toEqual([])
    expect(state.runtimes).toEqual({})
    expect(state.botId).toBe('')
    expect(state.inspectionNotice).toBeNull()
    expect(state.status).toBe('stopped')
    expect(state.logs).toEqual([])
    expect(state.hydrated).toBe(false)
    expect(state.live).toBe(false)
  })
})