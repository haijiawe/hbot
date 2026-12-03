/**
 * `runStore.loadLogs`：日志面板的首屏补读。
 *
 * 这里 mock `dispatch` 而不是走 `ipc-mock`，因为要断言"没有选中 bot 时命令里
 * `botId` 是 `null`"——mock 后端的固定 bot 会掩盖这一点。
 */

import { beforeEach, describe, expect, it, vi } from 'vitest'

const { dispatchMock } = vi.hoisted(() => ({ dispatchMock: vi.fn() }))

vi.mock('../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/ipc')>()
  return { ...actual, dispatch: dispatchMock }
})

import { LOG_TAIL_LIMIT, useRunStore } from './run-store'

beforeEach(() => {
  dispatchMock.mockReset()
  useRunStore.setState({
    botId: '',
    logBotId: '',
    status: 'stopped',
    logs: [],
    busy: false,
    error: null,
    hydrated: false,
    live: false,
  })
})

describe('runStore.loadLogs', () => {
  it('没有选中 bot 时传 null，并把 Agent 行标成 [agent]', async () => {
    dispatchMock.mockResolvedValue([
      {
        at: 1_700_000_000_000,
        level: 'info',
        line: '[session 3f2a…] agent 工具 fs_read 成功（1 ms）',
        source: 'agent',
      },
    ])

    await useRunStore.getState().loadLogs()

    expect(dispatchMock).toHaveBeenCalledWith({
      type: 'logs.tail',
      botId: null,
      limit: LOG_TAIL_LIMIT,
    })
    expect(useRunStore.getState().logs).toEqual([
      {
        level: 'info',
        source: '[agent]',
        message: '[session 3f2a…] agent 工具 fs_read 成功（1 ms）',
        at: 1_700_000_000_000,
      },
    ])
  })

  it('选中日志范围时按 bot 过滤，bot 行的 source 显示 bot id', async () => {
    useRunStore.setState({ logBotId: 'bot-1' })
    dispatchMock.mockResolvedValue([
      { at: 1_700_000_000_001, level: 'warn', line: '断线重连中', source: 'bot' },
    ])

    await useRunStore.getState().loadLogs()

    expect(dispatchMock).toHaveBeenCalledWith({
      type: 'logs.tail',
      botId: 'bot-1',
      limit: LOG_TAIL_LIMIT,
    })
    expect(useRunStore.getState().logs[0]?.source).toBe('bot-1')
  })

  it('读取失败写进 error，不清空已经显示的日志', async () => {
    useRunStore.setState({
      logs: [{ level: 'info', source: 'bot-1', message: '已有的行', at: 1 }],
    })
    dispatchMock.mockRejectedValue(new Error('db locked'))

    await useRunStore.getState().loadLogs()

    const state = useRunStore.getState()
    expect(state.error).toContain('读取日志失败')
    expect(state.logs.map((line) => line.message)).toEqual(['已有的行'])
  })
})
describe('runStore.selectBot', () => {
  const BOTS = [
    { botId: 'bot-2', name: 'b2', platform: 'local', status: 'running' as const, updatedAt: 0 },
  ]

  it('换 bot 立刻清空缓冲，并从库里补读这一台的历史', async () => {
    useRunStore.setState({
      bots: BOTS,
      botId: 'bot-1',
      logBotId: 'bot-1',
      logs: [{ level: 'info', source: 'bot-1', message: 'A 的行', at: 1 }],
    })
    dispatchMock.mockResolvedValue([
      { at: 2, level: 'info', line: 'B 的历史行', source: 'bot' },
    ])

    useRunStore.getState().selectBot('bot-2')

    // 同步清掉：A 的行不能留在 B 的标题下面（哪怕读盘还没回来）。
    expect(useRunStore.getState().logs).toEqual([])
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(dispatchMock).toHaveBeenCalledWith({
      type: 'logs.tail',
      botId: 'bot-2',
      limit: LOG_TAIL_LIMIT,
    })
    const state = useRunStore.getState()
    expect(state.botId).toBe('bot-2')
    expect(state.logBotId).toBe('bot-2')
    expect(state.status).toBe('running')
    expect(state.logs.map((line) => line.message)).toEqual(['B 的历史行'])
    expect(state.logs[0]?.source).toBe('bot-2')
  })

  it('同一台再选一次什么都不做（不重读、不清实时行）', () => {
    useRunStore.setState({
      bots: BOTS,
      botId: 'bot-2',
      logs: [{ level: 'info', source: 'bot-2', message: '正在看的行', at: 1 }],
    })

    useRunStore.getState().selectBot('bot-2')

    expect(dispatchMock).not.toHaveBeenCalled()
    expect(useRunStore.getState().logs.map((line) => line.message)).toEqual(['正在看的行'])
  })

  it('读盘期间又换了日志范围：上一台的响应不落地', async () => {
    let release: ((rows: unknown) => void) | undefined
    dispatchMock.mockImplementationOnce(
      () => new Promise((resolve) => { release = resolve }),
    )
    useRunStore.setState({ logBotId: 'bot-1' })

    const pending = useRunStore.getState().loadLogs()
    // 模拟用户在这次读盘还没回来时切到了 bot-2。
    useRunStore.setState({ logBotId: 'bot-2' })
    release?.([{ at: 2, level: 'info', line: 'A 的旧行', source: 'bot' }])
    await pending

    expect(useRunStore.getState().logs).toEqual([])
  })

  it('只换日志范围不动当前 Bot：日志页的“全部 Bot”不会清掉首页选择', async () => {
    useRunStore.setState({ botId: 'bot-1', logBotId: 'bot-1', logs: [] })
    dispatchMock.mockResolvedValue([])

    useRunStore.getState().selectLogBot('')

    const state = useRunStore.getState()
    expect(state.botId).toBe('bot-1')
    expect(state.logBotId).toBe('')
  })
})
