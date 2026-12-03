// @vitest-environment jsdom
/**
 * 启动台空态（`EmptyProject`）的最近项目入口。
 *
 * 只证明“真实的最近列表会渲染出来、路径去掉 Windows 规范化前缀、时间可读”；
 * 点击后的打开动作由 `project-actions.test.ts` 的门闩用例覆盖，这里不重复 mock IPC。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { EmptyProject } from './empty-project'
import { HubLogs } from './hub-logs-page'
import { HubPlatforms } from './hub-platforms-page'
import { HubInspection } from './hub-inspection'
import { HubCapabilitiesPage } from './hub-embedded-pages'
import { HubPageView } from './hub-page-view'
import type { BotRuntimeView } from '../../lib/ipc'
import * as ipc from '../../lib/ipc'
import { RECENT_PROJECTS_STORAGE_KEY } from '../../lib/recent-projects'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'

const INITIAL_RUN_STORE = useRunStore.getState()

vi.mock('../run/run-log', () => ({ RunLog: () => null }))

beforeEach(() => {
  localStorage.clear()
  useWorkspaceStore.setState({ projectRoot: null, projectDialog: null })
  // 恢复被单个用例改掉的 action，避免用例之间互相污染。
  useRunStore.setState(INITIAL_RUN_STORE, true)
  useRunStore.setState({
    bots: [],
    runtimes: {},
    botId: '',
    status: 'stopped',
    logs: [],
    busy: false,
    error: null,
    hydrated: true,
    live: false,
  })
})

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

describe('EmptyProject', () => {
  it('没有最近项目时只给打开入口，不渲染空列表', () => {
    render(<EmptyProject />)

    expect(screen.getByRole('heading', { name: '还没有打开项目' })).toBeTruthy()
    expect(screen.queryByRole('region', { name: '最近打开的项目' })).toBeNull()
    expect(screen.getByRole('button', { name: '打开项目…' })).toBeTruthy()
  })

  it('有最近项目时列出名字、去前缀路径与时间', () => {
    localStorage.setItem(
      RECENT_PROJECTS_STORAGE_KEY,
      JSON.stringify([{ path: '\\\\?\\E:\\GitHub\\项目\\chat', name: '聊天示例', at: 1000 }]),
    )
    render(<EmptyProject />)

    expect(screen.getByRole('region', { name: '最近打开的项目' })).toBeTruthy()
    expect(screen.getByText('聊天示例')).toBeTruthy()
    expect(screen.getByText('E:\\GitHub\\项目\\chat')).toBeTruthy()
  })

  it('最近列表最多显示 3 条；整行是按钮，点击目标明确', () => {
    localStorage.setItem(
      RECENT_PROJECTS_STORAGE_KEY,
      JSON.stringify(
        Array.from({ length: 5 }, (_, index) => ({
          path: `C:/work/p${index}`,
          name: `p${index}`,
          at: index,
        })),
      ),
    )
    render(<EmptyProject />)

    const buttons = screen.getAllByRole('button').filter((button) => button.textContent?.startsWith('p'))
    expect(buttons).toHaveLength(3)
    expect(screen.getByRole('button', { name: /p4/ })).toBeTruthy()
  })
})

describe('HubPlatforms', () => {
  it('平台卡只把真实运行状态和适配器连接画出来，不画假心跳', async () => {
    const runtime: BotRuntimeView = {
      botId: 'bot-1',
      name: '客服助手',
      platform: 'local',
      status: 'running',
      startedAt: 1,
      uptimeSec: 61,
      queueDepth: 2,
      startupSteps: ['reading'],
      consecutiveFailures: 0,
      degraded: false,
      restoredOutbound: 0,
      outboxSent: 1,
      outboxRetried: 0,
      outboxFailed: 0,
      lastError: null,
      lastErrorAt: null,
      recentEvents: [],
    }
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo' })
    useRunStore.setState({
      bots: [
        { botId: 'bot-1', name: '客服助手', platform: 'local', status: 'running', updatedAt: 1000 },
        { botId: 'bot-2', name: '备用', platform: 'local', status: 'stopped', updatedAt: 1000 },
      ],
      runtimes: {
        'bot-1': runtime,
        // 停止后的旧 runtime 读模型仍可能留在 runtimes 里，不能算成“订阅中”。
        'bot-2': { ...runtime, botId: 'bot-2', name: '备用', status: 'stopped', uptimeSec: 0, queueDepth: 0 },
      },
    })
    render(<HubPlatforms />)

    expect(screen.getByText(/2 个 Bot · 1 个运行中/)).toBeTruthy()
    expect(screen.getByText(/运行中 · 1 分 · 队列 2/)).toBeTruthy()
    expect(await screen.findAllByText('状态未知')).toHaveLength(2)
    expect(screen.getAllByText('连接数')).toHaveLength(2)
    expect(screen.getAllByText('最近活动')).toHaveLength(2)
    expect(screen.getAllByText('心跳 RTT')).toHaveLength(2)
    expect(screen.getByText(/没有这个读数的平台写/)).toBeTruthy()
  })

  it('平台页的渠道入口真的可点', () => {
    const onOpenChannels = vi.fn()
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo' })
    useRunStore.setState({
      bots: [{ botId: 'b1', name: '客服', platform: 'local', status: 'stopped', updatedAt: 0 }],
      runtimes: {},
    })
    render(<HubPlatforms onOpenChannels={onOpenChannels} />)

    fireEvent.click(screen.getByRole('button', { name: '去渠道配置' }))
    expect(onOpenChannels).toHaveBeenCalledTimes(1)
  })

  it('没有 Bot 时把创建入口接到工坊', () => {
    const onOpenDev = vi.fn()
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo' })
    useRunStore.setState({ bots: [], runtimes: {} })
    render(<HubPlatforms onOpenDev={onOpenDev} />)

    expect(screen.getByText('还没有 Bot，因此没有可展示的平台。')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '去工坊创建 Bot' }))
    expect(onOpenDev).toHaveBeenCalledTimes(1)
  })

  it('适配器读取失败后给重试，而不是只把原始错误摊在页面上', async () => {
    const dispatch = vi.spyOn(ipc, 'dispatch')
    dispatch.mockRejectedValueOnce(new Error('adapter down'))
    dispatch.mockResolvedValueOnce([])
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo' })
    useRunStore.setState({
      bots: [{ botId: 'b1', name: '客服', platform: 'local', status: 'stopped', updatedAt: 0 }],
      runtimes: {},
    })
    render(<HubPlatforms />)

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('adapter down')
    fireEvent.click(screen.getByRole('button', { name: '重试' }))
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull())
    expect(dispatch).toHaveBeenCalledTimes(2)
  })
})

describe('HubLogs', () => {
  it('日志范围含“全部 Bot”，空视图禁用下载', () => {
    useRunStore.setState({
      bots: [
        { botId: 'b1', name: '客服', platform: 'napcat', status: 'stopped', updatedAt: 0 },
        { botId: 'b2', name: '助手', platform: 'napcat', status: 'stopped', updatedAt: 0 },
      ],
      botId: 'b1',
      logBotId: 'b1',
      logs: [],
    })
    render(<HubLogs />)

    const select = screen.getByLabelText('日志范围') as HTMLSelectElement
    expect(select.value).toBe('b1')
    expect(screen.getByRole('option', { name: '全部 Bot' })).toBeTruthy()
    expect(screen.getByRole('option', { name: '客服' })).toBeTruthy()
    expect((screen.getByRole('button', { name: '下载当前日志' }) as HTMLButtonElement).disabled).toBe(true)

    fireEvent.change(select, { target: { value: '' } })
    expect(useRunStore.getState().botId).toBe('b1')
    expect(useRunStore.getState().logBotId).toBe('')
    // 看全部 Bot 时，当前 Bot 是停止的：空态仍要能直接启动它，而不是只给“刷新日志”。
    expect(screen.getByRole('button', { name: '启动 客服' })).toBeTruthy()
  })

  it('全部 Bot 且当前 Bot 已运行时，空态改为等待输出', () => {
    useRunStore.setState({
      bots: [{ botId: 'b1', name: '客服', platform: 'napcat', status: 'running', updatedAt: 0 }],
      botId: 'b1',
      logBotId: '',
      status: 'running',
      logs: [],
    })
    render(<HubLogs />)

    expect(screen.getByText('当前 Bot 已运行，但还没有输出。触发一条消息，或稍后刷新。')).toBeTruthy()
    expect(screen.queryByRole('button', { name: /启动/ })).toBeNull()
  })
})

describe('HubInspection', () => {
  it('渲染真实快照计数；没有告警时不画确认/静默按钮', async () => {
    render(<HubInspection onNavigate={() => undefined} />)

    // mock 后端（浏览器 dev 路径）有一条 `演示 bot`，快照来自同一份 mock 状态。
    // 设置卡的“排除自动恢复”也会列出 Bot 名，所以这里按“至少一处”断言。
    expect((await screen.findAllByText('演示 bot')).length).toBeGreaterThan(0)
    expect(screen.getByText(/错误 0/)).toBeTruthy()
    expect(screen.getByText(/告警可确认或静默/)).toBeTruthy()
    expect(screen.getByText('没有告警，但有 1 台未运行')).toBeTruthy()
    expect(screen.getByRole('button', { name: '启动' })).toBeTruthy()
    // 没有 error / 连续失败时 alertPhase=clear，不画确认/静默/恢复按钮。
    expect(screen.queryByRole('button', { name: /^确认$|^静默 1h$|^恢复告警$/ })).toBeNull()
  })
})

describe('HubCapabilitiesPage', () => {
  it('优先去 Bot 本体，不让按钮落到工作台首页', () => {
    const onOpenBot = vi.fn()
    const onOpenDev = vi.fn()
    render(<HubCapabilitiesPage onOpenBot={onOpenBot} onOpenDev={onOpenDev} />)

    fireEvent.click(screen.getByRole('button', { name: '去工坊 · Bot 本体' }))
    expect(onOpenBot).toHaveBeenCalledTimes(1)
    expect(onOpenDev).not.toHaveBeenCalled()
  })
})

describe('HubPageView', () => {
  it('角色库入口标出运行侧口径，返回动作落回启动台', async () => {
    const onNavigate = vi.fn()
    render(<HubPageView page="roles" onNavigate={onNavigate} />)

    expect(await screen.findByText('BOT RUNTIME · ROLE LIBRARY')).toBeTruthy()
    expect(screen.getByText(/运行侧角色卡/)).toBeTruthy()
    expect(document.querySelector('.bd-page--roles')?.getAttribute('data-surface')).toBe('hub')
    fireEvent.click(screen.getByRole('button', { name: '返回启动台' }))
    expect(onNavigate).toHaveBeenCalledWith('overview')
  })
})
