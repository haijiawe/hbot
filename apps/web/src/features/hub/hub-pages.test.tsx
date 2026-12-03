// @vitest-environment jsdom
/**
 * 启动台空态（`EmptyProject`）的最近项目入口。
 *
 * 只证明“真实的最近列表会渲染出来、路径去掉 Windows 规范化前缀、时间可读”；
 * 点击后的打开动作由 `project-actions.test.ts` 的门闩用例覆盖，这里不重复 mock IPC。
 */

import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { EmptyProject } from './empty-project'
import { HubLogs } from './hub-logs-page'
import { HubPlatforms } from './hub-platforms-page'
import { HubInspection } from './hub-inspection'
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

afterEach(cleanup)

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
      JSON.stringify([
        { path: '\\\\?\\E:\\GitHub\\项目\\chat', name: '聊天示例', at: 1000 },
      ]),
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
  it('平台卡只把 supervisor 事件订阅与真实运行指标画出来，不画假心跳', async () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo' })
    useRunStore.setState({
      bots: [
        { botId: 'bot-1', name: '客服助手', platform: 'local', status: 'running', updatedAt: 1000 },
        { botId: 'bot-2', name: '备用', platform: 'local', status: 'stopped', updatedAt: 1000 },
      ],
      runtimes: {
        'bot-1': {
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
        },
      },
    })
    render(<HubPlatforms />)

    expect(screen.getByText(/2 个 Bot · 1 个订阅中/)).toBeTruthy()
    expect(screen.getByText(/订阅中 · 1 分 · 队列 2/)).toBeTruthy()
    expect(screen.getByText(/端点只显示脱敏后的/)).toBeTruthy()
    expect(await screen.findAllByText(/连接数 —/)).toHaveLength(2)
    expect(screen.getAllByText(/最近活动 —/)).toHaveLength(2)
    expect(screen.getAllByText(/心跳 RTT 不适用/)).toHaveLength(2)
    expect(screen.getAllByText(/没有这个/)).toHaveLength(2)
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
    expect(screen.getByRole('button', { name: '重启' })).toBeTruthy()
    // 没有 error / 连续失败时 alertPhase=clear，不画确认/静默/恢复按钮。
    expect(screen.queryByRole('button', { name: /^确认$|^静默 1h$|^恢复告警$/ })).toBeNull()
  })
})
