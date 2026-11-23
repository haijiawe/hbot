// @vitest-environment jsdom
/**
 * 会话面（`features/workbench/conversations-view.tsx`）：只断言"读到的活动怎么画"。
 *
 * 三类信息曾经都缺失：会话只有 `externalId + kind`，用户看不出它最近有没有动、
 * 是不是在等自己回复。这里用固定时间钉住格式，避免测试跟着本机时区漂。
 */

import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Command, ConversationSummary } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { ConversationsView } from './conversations-view'

let rows: ConversationSummary[] = []
let failure: string | null = null

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  const stub = vi.fn(async (command: Command) => {
    if (command.type === 'bot_conversations') {
      if (failure !== null) throw new Error(failure)
      return rows
    }
    if (command.type === 'bot.list') return []
    return null
  })
  return { ...actual, dispatch: stub }
})

function conversation(overrides: Partial<ConversationSummary> = {}): ConversationSummary {
  return {
    conversationId: 'c-1',
    externalId: 'group-42',
    kind: 'group',
    inboundCount: 2,
    outboundCount: 1,
    lastInboundAt: new Date(2026, 10, 23, 9, 5).getTime(),
    lastOutboundAt: new Date(2026, 10, 23, 9, 0).getTime(),
    pendingWait: null,
    ...overrides,
  }
}

beforeEach(() => {
  rows = []
  failure = null
  useWorkspaceStore.setState({ projectRoot: '/proj', error: null })
  useRunStore.setState({
    botId: 'bot-1',
    bots: [
      {
        botId: 'bot-1',
        name: '演示 bot',
        platform: 'local',
        status: 'stopped',
        updatedAt: 1,
      },
    ],
    status: 'stopped',
  })
})

afterEach(cleanup)

describe('ConversationsView 活动摘要', () => {
  it('显示消息条数、最后活动与待回复提示', async () => {
    rows = [
      conversation({
        pendingWait: {
          waitId: 'w-1',
          key: 'order-number',
          prompt: '请把订单号发给我',
          deadline: new Date(2099, 0, 1, 10, 0).getTime(),
          createdAt: new Date(2026, 10, 23, 9, 6).getTime(),
        },
      }),
    ]
    render(<ConversationsView />)

    expect(await screen.findByText('group-42')).toBeTruthy()
    expect(screen.getByText('group · 入 2 · 出 1 · 最后活动 11-23 09:05')).toBeTruthy()
    expect(screen.getByText('请把订单号发给我（截止 01-01 10:00）')).toBeTruthy()
    expect(screen.getByText('待回复')).toBeTruthy()
  })

  it('截止时间已过但库里仍是 pending 时标「已超时」，不假装还在等', async () => {
    rows = [
      conversation({
        pendingWait: {
          waitId: 'w-2',
          key: 'order-number',
          prompt: '请把订单号发给我',
          deadline: new Date(2020, 0, 1, 10, 0).getTime(),
          createdAt: new Date(2019, 11, 31, 10, 0).getTime(),
        },
      }),
    ]
    render(<ConversationsView />)

    expect(await screen.findByText('已超时')).toBeTruthy()
  })

  it('没有任何消息时写「暂无活动」，不把 0 条画成空白', async () => {
    rows = [
      conversation({
        kind: 'private',
        inboundCount: 0,
        outboundCount: 0,
        lastInboundAt: null,
        lastOutboundAt: null,
      }),
    ]
    render(<ConversationsView />)

    expect(await screen.findByText('private · 入 0 · 出 0 · 暂无活动')).toBeTruthy()
  })
})

describe('ConversationsView 读取状态', () => {
  it('读失败给出错误与重试，不退回「还没有会话」', async () => {
    failure = 'IPC 断了'
    render(<ConversationsView />)

    expect(await screen.findByText('读取会话失败：IPC 断了')).toBeTruthy()
    expect(screen.getByRole('button', { name: '重试' })).toBeTruthy()
    expect(screen.queryByText(/还没有会话/)).toBeNull()
  })
})
