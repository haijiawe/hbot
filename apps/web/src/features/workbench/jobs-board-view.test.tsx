// @vitest-environment jsdom
/**
 * 作业看板（`features/workbench/jobs-board-view.tsx`）：只断言「接线」。
 *
 * 两类接线曾经各错一次：
 * 1. 没选中 bot 的空态把用户指去「Bot」面 —— 那个面早就合并进首页了，照着找会找不到；
 * 2. 等待行直接打印 `pending · sender` 的英文原值，和同一页作业列的中文标签对不上。
 */

import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Command } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { JobsBoardView } from './jobs-board-view'

let waits: import('../../generated').WaitView[] = []

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  const stub = vi.fn(async (command: Command) => {
    if (command.type === 'bot_jobs') return []
    if (command.type === 'bot_waits') return waits
    if (command.type === 'bot.list') return []
    return null
  })
  return { ...actual, dispatch: stub }
})

function wait(overrides: Partial<import('../../generated').WaitView> = {}): import('../../generated').WaitView {
  return {
    id: 'w1' as import('../../generated').WaitView['id'],
    key: '确认收款',
    prompt: '请确认是否已收款',
    scope: 'sender',
    state: 'pending',
    conversation: 'c-001',
    deadline: 0,
    remindersLeft: 0,
    timeoutMs: 60_000,
    createdAt: 0,
    ...overrides,
  }
}

beforeEach(() => {
  waits = []
  useWorkspaceStore.setState({ projectRoot: '/proj', error: null })
  useRunStore.setState({ bots: [], botId: 'bot-1', status: 'stopped' })
})

afterEach(cleanup)

describe('JobsBoardView 空态与等待标签', () => {
  it('没选中 bot 时把用户指去「首页」（「Bot」面已经没有了）', () => {
    useRunStore.setState({ botId: '' })
    render(<JobsBoardView />)

    expect(screen.getByText(/还没有选中的 bot/).textContent).toContain('首页')
  })

  it('等待行显示中文状态与范围，未知值原样透出', async () => {
    waits = [wait(), wait({ id: 'w2' as import('../../generated').WaitView['id'], state: 'paused2', scope: 'everyone' })]
    render(<JobsBoardView />)

    expect(await screen.findByText('等待中 · 仅发送者 · c-001')).toBeTruthy()
    // 契约是开放字符串：不认识的原样显示，绝不替换成「未知」。
    expect(screen.getByText('paused2 · everyone · c-001')).toBeTruthy()
  })
})
