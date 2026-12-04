// @vitest-environment jsdom
/**
 * Agent 栏的行为契约（批次 8：P2 打磨，只测行为不测视觉）。
 *
 * 四组：
 * 1. **「新会话」先禁用**：sending / 有审批 / 有待审阅改动时按钮 disabled，理由进 title；
 *    同时 store 里的拒绝分支必须留着（两次渲染之间状态会变，事件可能在那一帧落地）——
 *    这条兜底本身已经由 `stores/agent-store.test.ts` 覆盖审批那一半，这里补"待审阅改动"。
 * 2. **跟随判据**：`shouldFollow` 必须与 `lib/log-window.ts` 的 `isAtBottom` 同源（4px 容差），
 *    不能在这里发明第二套"算不算到底"的数学。
 * 3. **跟随行为**：贴底时新消息滚到底；用户上滚后暂停并出现「跳到最新」；点它恢复。
 * 4. **死分支已删**：`messages` 为空时不再渲染「还没有对话」空态（生产路径永远至少一条开场白）。
 */

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { EditFile } from '../../generated'
import type { CoreEvent } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { isAtBottom } from '../../lib/log-window'
import { useAgentStore } from '../../stores/agent-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { AgentPanel, sessionCostText, shouldFollow } from './agent-panel'

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  return { ...actual, dispatch: vi.fn(async () => null) }
})

const { openProjectMock } = vi.hoisted(() => ({ openProjectMock: vi.fn() }))

// 打开项目的真实实现要走 journal flush 与 `project.open`；这里只验证卡片把点击交出去。
vi.mock('../../lib/project-actions', () => ({ openProject: openProjectMock }))

const FILES: EditFile[] = [
  {
    path: 'src/a.ts',
    hunks: [{ index: 0, oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, lines: ['-旧', '+新'] }],
  },
]

function approvalEvent(approvalId: string): CoreEvent {
  return { type: 'approval.request', approvalId, tool: 'write_file', args: {}, risk: 'high' }
}

function diffEvent(editId: string): CoreEvent {
  return { type: 'agent.diff', editId, files: FILES }
}

/** 事件由核心推来（不在 React 事件回调里），包一层 act 才会同步重渲染。 */
function ingest(event: CoreEvent): void {
  act(() => useAgentStore.getState().ingestEvent(event))
}

/** jsdom 没有布局：`scrollHeight` / `clientHeight` 恒为 0，要按场景自己钉。 */
function mockScrollMetrics(list: HTMLElement, scrollHeight: number, clientHeight: number): void {
  Object.defineProperty(list, 'scrollHeight', { configurable: true, value: scrollHeight })
  Object.defineProperty(list, 'clientHeight', { configurable: true, value: clientHeight })
}

beforeEach(() => {
  useAgentStore.setState({
    sessionId: null,
    sessions: [],
    messages: [{ id: 'welcome', role: 'system', text: '开场白', at: 1_700_000_000_000 }],
    draft: '',
    sending: false,
    cancelling: false,
    step: 0,
    tool: null,
    tools: [],
    edit: null,
    approval: null,
    error: null,
    streamId: null,
  })
  useWorkspaceStore.setState({ tabs: [], activePath: null, projectRoot: null, createdProject: null })
  vi.mocked(dispatch).mockClear()
  openProjectMock.mockReset()
})

afterEach(cleanup)

describe('Agent 栏：新会话按钮先禁用', () => {
  it('sending / 有审批 / 有待审阅改动时禁用，并把理由写进 title', () => {
    render(<AgentPanel />)
    const button = (): HTMLButtonElement =>
      screen.getByLabelText('开始新会话') as HTMLButtonElement

    // 初始：没有拦住它的东西 —— 可点，title 是"能做什么"的说明。
    expect(button().disabled).toBe(false)
    expect(button().title).toContain('开始新会话')

    act(() => useAgentStore.setState({ sending: true }))
    expect(button().disabled).toBe(true)
    expect(button().title).toContain('这一轮还没结束')

    act(() => useAgentStore.setState({ sending: false }))
    ingest(approvalEvent('approval-nav-1'))
    expect(button().disabled).toBe(true)
    expect(button().title).toContain('审批')

    // 审批处理掉、换成一张待审阅的 Diff 卡片。
    act(() => useAgentStore.setState({ approval: null }))
    ingest(diffEvent('edit-nav-1'))
    expect(button().disabled).toBe(true)
    expect(button().title).toContain('待审阅')

    // 已经接受过的改动不再拦（不是 pending）。
    act(() =>
      useAgentStore.setState((state) => ({
        edit: state.edit === null ? null : { ...state.edit, status: 'accepted' },
      })),
    )
    expect(button().disabled).toBe(false)
  })

  it('兜底：绕过禁用直接调 store 仍被拒绝，卡片与错误都留在原地', () => {
    render(<AgentPanel />)
    ingest(diffEvent('edit-nav-2'))

    act(() => useAgentStore.getState().newSession())

    const state = useAgentStore.getState()
    expect(state.edit?.status).toBe('pending')
    expect(state.error).toContain('改动')
    expect(screen.getByRole('alert').textContent).toContain('改动')
  })
})

describe('Agent 栏：消息渲染', () => {
  it('Agent 回复按 Markdown 渲染，代码块保留为 pre/code', async () => {
    useAgentStore.setState({
      messages: [
        {
          id: 'markdown-1',
          role: 'agent',
          text: '## 结果\n\n```ts\nconst answer = 42\n```',
          at: 1_700_000_000_000,
        },
      ],
    })

    render(<AgentPanel />)

    const code = await screen.findByText('const answer = 42', {}, { timeout: 5_000 })
    expect(
      within(code.closest('.bd-chat-markdown') as HTMLElement)
        .getByRole('heading', { level: 2 })
        .textContent,
    ).toBe('结果')
    expect(code.closest('pre')).not.toBeNull()
  })
})

describe('Agent 栏：消息流跟随', () => {
  it('shouldFollow 与 run-log 的 isAtBottom 同源（4px 容差）', () => {
    // 内容比视口短：没有滚动条，必然算贴底。
    expect(shouldFollow(0, 100, 100)).toBe(true)
    expect(shouldFollow(0, 100, 1000)).toBe(false)
    // 阈值边界：差 4px 仍贴底、差 5px 就不算。
    expect(shouldFollow(896, 100, 1000)).toBe(true)
    expect(shouldFollow(895, 100, 1000)).toBe(false)

    for (const [top, client, scroll] of [
      [0, 0, 0],
      [900, 100, 1000],
      [895, 100, 1000],
      [120, 480, 600],
    ] as const) {
      expect(shouldFollow(top, client, scroll)).toBe(isAtBottom(top, scroll, client))
    }
  })

  it('贴底时新消息自动滚到底；上滚后暂停跟随并出现「跳到最新」，点它恢复', async () => {
    const user = userEvent.setup()
    render(<AgentPanel />)
    const list = screen.getByLabelText('Agent 消息')
    mockScrollMetrics(list, 1000, 100)

    // 贴底：新消息到达 → 滚到底（scrollHeight - clientHeight）。
    ingest({ type: 'agent.delta', sessionId: 'session-1', text: '新的一段' })
    expect(list.scrollTop).toBe(900)
    expect(screen.queryByRole('button', { name: '跳到最新消息' })).toBeNull()

    // 用户往上滚：暂停跟随，浮标出现。
    list.scrollTop = 0
    fireEvent.scroll(list)
    const jump = screen.getByRole('button', { name: '跳到最新消息' })

    // 此时新消息到达，不许把用户拽回底部。
    ingest({ type: 'agent.delta', sessionId: 'session-1', text: '再来一段' })
    expect(list.scrollTop).toBe(0)

    // 点浮标：回到底部、恢复跟随（浮标消失）。
    await user.click(jump)
    expect(list.scrollTop).toBe(900)
    expect(screen.queryByRole('button', { name: '跳到最新消息' })).toBeNull()

    // 恢复跟随后，下一条消息继续贴底。
    ingest({ type: 'agent.delta', sessionId: 'session-1', text: '第三段' })
    expect(list.scrollTop).toBe(900)
  })

  it('用户自己滚回底部时自动恢复跟随（不必点浮标）', () => {
    render(<AgentPanel />)
    const list = screen.getByLabelText('Agent 消息')
    mockScrollMetrics(list, 1000, 100)

    list.scrollTop = 0
    fireEvent.scroll(list)
    expect(screen.getByRole('button', { name: '跳到最新消息' })).toBeTruthy()

    list.scrollTop = 900
    fireEvent.scroll(list)
    expect(screen.queryByRole('button', { name: '跳到最新消息' })).toBeNull()
  })
})

describe('Agent 栏：会话历史', () => {
  it('面板先于项目挂载时，打开项目后会重新读取会话列表', async () => {
    render(<AgentPanel />)
    expect(vi.mocked(dispatch)).toHaveBeenCalledWith({ type: 'agent_sessions' })
    const sessionsCalls = () =>
      vi
        .mocked(dispatch)
        .mock.calls.filter(([command]) => (command as { type?: string }).type === 'agent_sessions')
        .length
    const initialCalls = sessionsCalls()

    act(() => useWorkspaceStore.setState({ projectRoot: 'C:/work/demo' }))

    await waitFor(() => expect(sessionsCalls()).toBeGreaterThan(initialCalls))
    expect(vi.mocked(dispatch)).toHaveBeenCalledWith({ type: 'agent_sessions' })
  })

  it('下拉列出已落盘会话，删除当前会话后回到新会话', async () => {
    const user = userEvent.setup()
    act(() =>
      useAgentStore.setState({
        sessionId: 'session-old',
        sessions: [
          {
            sessionId: 'session-old',
            title: '旧会话',
            updatedAt: 1,
            messageCount: 2,
            busy: false,
            usage: { promptTokens: 0, completionTokens: 0, totalTokens: 0, turns: 0 },
          },
        ],
        messages: [{ id: 'm1', role: 'user', text: '旧消息', at: 1 }],
      }),
    )
    render(<AgentPanel />)

    const select = screen.getByLabelText('历史会话') as HTMLSelectElement
    expect(select.value).toBe('session-old')
    expect(screen.getByRole('option', { name: '旧会话' })).toBeTruthy()

    await user.click(screen.getByRole('button', { name: '删除当前会话' }))
    await waitFor(() => expect(useAgentStore.getState().sessionId).toBeNull())
    expect(select.value).toBe('')
    expect(screen.queryByRole('button', { name: '删除当前会话' })).toBeNull()
  })
})

describe('Agent 栏：本会话用量', () => {
  const usage = { promptTokens: 1_000_000, completionTokens: 200_000, totalTokens: 1_200_000, turns: 2 }

  it('没有配置单价时明确显示“未配置单价”，不冒充 0 成本', () => {
    expect(sessionCostText(usage, null, null)).toBe('未配置单价')
    expect(sessionCostText(usage, 0, 0)).toBe('未配置单价')
  })

  it('按用户自填的每百万单价估算，输入与输出分别计费', () => {
    expect(sessionCostText(usage, 3, 15)).toBe('估算 6')
    expect(sessionCostText(usage, 3, null)).toBe('估算 3')
  })

  it('恢复会话后展示已落盘的用量与回合数', async () => {
    vi.mocked(dispatch).mockResolvedValueOnce({
      sessionId: 'session-old',
      title: '旧会话',
      updatedAt: 1,
      messages: [],
      tools: [],
      usage,
    })
    await act(async () => {
      await useAgentStore.getState().openSession('session-old')
    })
    render(<AgentPanel />)
    expect(screen.getByText('1,000,000 输入')).toBeTruthy()
    expect(screen.getByText('2 回合')).toBeTruthy()
  })
})

describe('Agent 栏：清理历史会话', () => {
  it('必须先预演再确认；空规则本地拦下，预演结果原样展示', async () => {
    const user = userEvent.setup()
    vi.mocked(dispatch).mockImplementation(async (command) => {
      if ((command as { type?: string }).type === 'agent_sessions_prune') {
        return { dryRun: true, candidates: 2, removed: [], skippedBusy: 1 }
      }
      return null
    })
    render(<AgentPanel />)
    await user.click(screen.getByRole('button', { name: '清理历史会话' }))

    const dialog = await screen.findByRole('dialog', { name: '清理历史会话' })
    expect(dialog).toBeTruthy()

    await user.click(screen.getByRole('button', { name: '预演' }))
    expect(screen.getByRole('alert').textContent).toContain('至少填写一条')

    await user.type(screen.getByLabelText('最多保留条数'), '5')
    await user.click(screen.getByRole('button', { name: '预演' }))
    expect(screen.getByRole('status').textContent).toContain('命中 2 个')
    expect(screen.getByRole('status').textContent).toContain('运行中跳过 1 个')
  })
})

describe('Agent 栏：Agent 创建项目卡片', () => {
  function createdEvent(): CoreEvent {
    return { type: 'project.created', path: 'C:/work/created', name: '新项目' }
  }

  it('项目创建事件显示卡片；回合未结束禁用，结束后点击走 openProject 并清掉卡片', async () => {
    const user = userEvent.setup()
    openProjectMock.mockResolvedValue('C:/work/created')
    act(() => useAgentStore.setState({ sending: true }))
    render(<AgentPanel />)

    act(() => useWorkspaceStore.getState().ingestEvent(createdEvent()))
    expect(screen.getByLabelText('Agent 已创建项目').textContent).toContain('新项目')
    const open = screen.getByRole('button', { name: '打开项目' }) as HTMLButtonElement
    expect(open.disabled).toBe(true)
    expect(open.title).toContain('这一轮还没结束')

    act(() => useAgentStore.setState({ sending: false }))
    await waitFor(() => expect(open.disabled).toBe(false))
    await user.click(open)

    expect(openProjectMock).toHaveBeenCalledWith('C:/work/created')
    await waitFor(() => expect(screen.queryByLabelText('Agent 已创建项目')).toBeNull())
  })

  it('可以关闭卡片而不打开；项目仍留在磁盘上，由用户自己决定', () => {
    render(<AgentPanel />)
    act(() => useWorkspaceStore.getState().ingestEvent(createdEvent()))
    fireEvent.click(screen.getByRole('button', { name: '关闭项目提示' }))
    expect(screen.queryByLabelText('Agent 已创建项目')).toBeNull()
    expect(openProjectMock).not.toHaveBeenCalled()
  })
})

describe('Agent 栏：空态死分支已删', () => {
  it('messages 为空时不再渲染「还没有对话」（生产路径永远至少一条开场白）', () => {
    act(() => useAgentStore.setState({ messages: [] }))
    render(<AgentPanel />)

    expect(screen.queryByText(/还没有对话/)).toBeNull()
    const list = screen.getByLabelText('Agent 消息')
    expect(list.querySelector('ul')).not.toBeNull()
  })
})
