// @vitest-environment jsdom
/**
 * 渠道会话只读真实账本：
 * - Bot 没跑时只提示，不发命令；
 * - 已跑时自动读 `bot_conversations`，随后轮询 `bot_history`；
 * - 注入仍只走 `bot_inject`，不把本地试聊文件混进来；
 * - 平台返回的入站/出站按时间顺序显示，不再从 `[reply]` 日志猜。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Command } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { BotLiveTrial } from './bot-live-trial'

const INITIAL_RUN_STORE = useRunStore.getState()

const INBOUND = {
  direction: 'inbound',
  messageId: 'in-1',
  text: '你好',
  senderId: 'user-1',
  at: 1,
  state: '',
}
const OUTBOUND = {
  direction: 'outbound',
  messageId: 'out-1',
  text: '收到',
  senderId: '',
  at: 2,
  state: 'pending',
}

function bot(status: 'stopped' | 'running') {
  return {
    botId: 'bot-1',
    name: '验收 Bot',
    platform: 'local',
    status,
    updatedAt: 1,
  }
}

let dispatchMock: ReturnType<typeof vi.fn>

beforeEach(() => {
  useRunStore.setState(INITIAL_RUN_STORE, true)
  useRunStore.setState({
    bots: [bot('running')],
    botId: 'bot-1',
    status: 'running',
    logs: [],
    busy: false,
    error: null,
    hydrated: true,
    live: false,
  })
  dispatchMock = vi.fn()
  window.__HBOT__ = { dispatch: dispatchMock as (command: Command) => Promise<unknown> }
})

afterEach(() => {
  cleanup()
  delete window.__HBOT__
})

function mockConversationAndHistory(
  conversations = [{ conversationId: 'conv-1', externalId: 'local:default', kind: 'private' }],
  history = [INBOUND, OUTBOUND],
): void {
  dispatchMock.mockImplementation(async (command: Command) => {
    if (command.type === 'bot_conversations') return conversations
    if (command.type === 'bot_history') return history
    if (command.type === 'bot.runtime') return null
    if (command.type === 'bot_inject') return null
    throw new Error(`unexpected command: ${command.type}`)
  })
}

describe('BotLiveTrial', () => {
  it('Bot 没跑时不发命令，只提示先启动', () => {
    useRunStore.setState({ bots: [bot('stopped')], status: 'stopped' })
    render(<BotLiveTrial botId="bot-1" />)

    fireEvent.click(screen.getByRole('button', { name: '读取会话' }))

    expect(screen.getByRole('alert').textContent).toContain('先在页头启动 Bot')
    expect(dispatchMock).not.toHaveBeenCalled()
  })

  it('自动读取真实账本，按顺序显示入站和出站', async () => {
    mockConversationAndHistory()
    render(<BotLiveTrial botId="bot-1" />)

    expect(await screen.findByText(/local:default/)).toBeTruthy()
    expect(await screen.findByText('你好')).toBeTruthy()
    expect(await screen.findByText('收到')).toBeTruthy()
    expect(screen.getAllByText(/玩家 user-1/).length).toBeGreaterThan(0)
    expect(screen.getByText(/只包含发给/)).toBeTruthy()
    expect(screen.getByText(/不是登录账号/)).toBeTruthy()
    expect(screen.getByText(/待发送/)).toBeTruthy()
    expect(screen.queryByText('上次的回复')).toBeNull()
    expect(dispatchMock).toHaveBeenCalledWith({
      type: 'bot_history',
      botId: 'bot-1',
      conversationId: 'conv-1',
      limit: 50,
    })
  })

  it('注入模拟入站消息后，等待真实账本刷新', async () => {
    mockConversationAndHistory()
    render(<BotLiveTrial botId="bot-1" />)

    await screen.findByText(/local:default/)
    fireEvent.change(screen.getByLabelText('模拟入站消息'), { target: { value: '再问一句' } })
    fireEvent.click(screen.getByRole('button', { name: '注入消息' }))

    await waitFor(() =>
      expect(dispatchMock).toHaveBeenLastCalledWith({
        type: 'bot_inject',
        botId: 'bot-1',
        conversationId: 'conv-1',
        text: '再问一句',
      }),
    )
    expect(screen.getByRole('status').textContent).toContain('等待 runtime 写入回复')
  })

  it('多个会话时可以选择目标', async () => {
    mockConversationAndHistory([
      { conversationId: 'conv-1', externalId: 'local:default', kind: 'private' },
      { conversationId: 'conv-2', externalId: 'feishu:group-1', kind: 'group' },
    ])
    render(<BotLiveTrial botId="bot-1" />)

    const select = await screen.findByRole('combobox', { name: '联调会话' })
    fireEvent.change(select, { target: { value: 'conv-2' } })
    expect(screen.getAllByText(/feishu:group-1/).length).toBeGreaterThan(0)
    expect((select as HTMLSelectElement).value).toBe('conv-2')
  })

  it('私聊会话 ID 与玩家 ID 不同时（飞书 p2p）不把 chat_id 当玩家', async () => {
    mockConversationAndHistory(
      [{ conversationId: 'conv-1', externalId: 'oc-chat-1', kind: 'private' }],
      [
        { ...INBOUND, messageId: 'in-feishu', senderId: 'ou-user-1', text: '飞书消息' },
        OUTBOUND,
      ],
    )
    render(<BotLiveTrial botId="bot-1" />)

    expect(await screen.findByText('飞书消息')).toBeTruthy()
    expect(screen.getByText(/会话：私聊 · oc-chat-1/)).toBeTruthy()
    expect(screen.getAllByText(/玩家 ou-user-1/).length).toBeGreaterThan(0)
    expect(screen.queryByText(/玩家 oc-chat-1/)).toBeNull()
  })

  it('群聊里多个发送者只报人数，不伪造单一玩家', async () => {
    mockConversationAndHistory(
      [{ conversationId: 'conv-1', externalId: 'group-1', kind: 'group' }],
      [
        { ...INBOUND, messageId: 'in-1', senderId: 'user-1', text: '甲' },
        { ...INBOUND, messageId: 'in-2', senderId: 'user-2', text: '乙' },
      ],
    )
    render(<BotLiveTrial botId="bot-1" />)

    expect(await screen.findByText('甲')).toBeTruthy()
    const header = screen.getByText(/发送者 2 人/).closest('p')
    expect(header).not.toBeNull()
    expect(header?.textContent).not.toContain('玩家')
  })

  it('注入失败时保留输入，不显示假回复', async () => {
    dispatchMock.mockImplementation(async (command: Command) => {
      if (command.type === 'bot_conversations') {
        return [{ conversationId: 'conv-1', externalId: 'local:default', kind: 'private' }]
      }
      if (command.type === 'bot_history') return []
      if (command.type === 'bot.runtime') return null
      throw new Error('runtime 没接住')
    })
    render(<BotLiveTrial botId="bot-1" />)

    await screen.findByText(/local:default/)
    const input = screen.getByLabelText('模拟入站消息') as HTMLTextAreaElement
    fireEvent.change(input, { target: { value: '再试一次' } })
    fireEvent.click(screen.getByRole('button', { name: '注入消息' }))

    expect((await screen.findByRole('alert')).textContent).toContain('runtime 没接住')
    expect(input.value).toBe('再试一次')
    expect(screen.queryByText('收到')).toBeNull()
  })
})
