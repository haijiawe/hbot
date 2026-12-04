// @vitest-environment jsdom
/**
 * 会话覆盖面的最小回归：标题与优先级说清楚，切 Bot 时旧请求不覆盖新数据。
 */

import { act, cleanup, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ConversationSummary } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { ConversationsView } from './conversations-view'

vi.mock('../../lib/ipc', () => ({ dispatch: vi.fn() }))

const INITIAL_WORKSPACE = useWorkspaceStore.getState()
const INITIAL_RUN = useRunStore.getState()

function conversation(id: string, externalId: string): ConversationSummary {
  return { conversationId: id, externalId, kind: 'private' }
}

beforeEach(() => {
  vi.mocked(dispatch).mockReset()
  useWorkspaceStore.setState(INITIAL_WORKSPACE, true)
  useRunStore.setState(INITIAL_RUN, true)
  useWorkspaceStore.setState({ projectRoot: 'E:/demo' })
  useRunStore.setState({ botId: 'bot-a', bots: [], refresh: vi.fn() })
})

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

describe('ConversationsView', () => {
  it('标题叫会话覆盖，并写明三层优先级', async () => {
    vi.mocked(dispatch).mockResolvedValue([])
    render(<ConversationsView />)

    expect(screen.getByRole('heading', { name: '会话覆盖' })).toBeTruthy()
    expect(await screen.findByText('覆盖优先级')).toBeTruthy()
    expect(screen.getByText(/本会话覆盖 → Bot 默认 → 项目清单默认/)).toBeTruthy()
    expect(screen.getByLabelText('配置归属与优先级')).toBeTruthy()
    await waitFor(() => expect(dispatch).toHaveBeenCalledWith({ type: 'bot_conversations', botId: 'bot-a' }))
  })

  it('切 Bot 后旧会话晚到，不覆盖新 Bot 的列表', async () => {
    let resolveA: (value: ConversationSummary[]) => void = () => undefined
    let resolveB: (value: ConversationSummary[]) => void = () => undefined
    const a = new Promise<ConversationSummary[]>((resolve) => {
      resolveA = resolve
    })
    const b = new Promise<ConversationSummary[]>((resolve) => {
      resolveB = resolve
    })
    vi.mocked(dispatch).mockImplementation((command) =>
      command.type === 'bot_conversations' && command.botId === 'bot-a' ? a : b,
    )

    render(<ConversationsView />)
    act(() => useRunStore.setState({ botId: 'bot-b' }))
    await waitFor(() => expect(dispatch).toHaveBeenCalledTimes(2))

    resolveB([conversation('b-1', 'b:default')])
    expect(await screen.findByText('b:default')).toBeTruthy()

    resolveA([conversation('a-1', 'a:default')])
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(screen.queryByText('a:default')).toBeNull()
    expect(screen.getByText('b:default')).toBeTruthy()
  })
})
