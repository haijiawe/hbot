// @vitest-environment jsdom
/**
 * 正式会话面板：
 * - 首次打开选最近会话，没有会话自动新建；
 * - 发送/重生成把后端返回的完整会话写回 UI，并展示本轮提示词栈；
 * - 改名、删除确认、删最后一份自动补新会话；
 * - 失败时保留输入，不伪造成功。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { BotChatReply, BotSessionSummary, BotSessionView } from '../../lib/ipc'
import {
  chatBotSession,
  createBotSession,
  deleteBotSession,
  getBotSession,
  listBotSessions,
  regenerateBotSession,
  renameBotSession,
} from '../../lib/hub-api'
import { BotChatPanel } from './bot-chat-panel'

vi.mock('../../lib/hub-api', () => ({
  chatBotSession: vi.fn(),
  createBotSession: vi.fn(),
  deleteBotSession: vi.fn(),
  getBotSession: vi.fn(),
  listBotSessions: vi.fn(),
  regenerateBotSession: vi.fn(),
  renameBotSession: vi.fn(),
}))

const mockedList = vi.mocked(listBotSessions)
const mockedGet = vi.mocked(getBotSession)
const mockedCreate = vi.mocked(createBotSession)
const mockedChat = vi.mocked(chatBotSession)
const mockedRegenerate = vi.mocked(regenerateBotSession)
const mockedRename = vi.mocked(renameBotSession)
const mockedDelete = vi.mocked(deleteBotSession)

const greeting: BotChatReply = {
  text: '灯还亮着。',
  model: 'roleplay:first_mes',
  promptTokens: 0,
  completionTokens: 0,
  source: 'first_mes',
  context: null,
}

const modelReply: BotChatReply = {
  text: '我在。',
  model: 'mock-chat',
  promptTokens: 123,
  completionTokens: 4,
  source: 'model',
  context: {
    kind: 'roleplay',
    cardPath: 'cards/grey-harbor.json',
    origin: 'sidecar',
    systemTokens: 80,
    exampleTokens: 0,
    historyTokens: 0,
    depthTokens: 6,
    worldEntries: 1,
    worldHits: ['灰湾港'],
    memoryEntries: 2,
    memoryHits: ['钟楼的钥匙在第三块砖下面。', '北门日出才开。'],
    depthEntries: 1,
    overflow: false,
    variables: [{ scope: 'chat', key: 'mood', value: '"calm"' }],
    messages: [
      { role: 'system', content: '你是守夜人。' },
      { role: 'user', content: '在吗' },
    ],
  },
}

function sessionView(overrides: Partial<BotSessionView> = {}): BotSessionView {
  const turns = overrides.turns ?? [
    {
      role: 'assistant',
      content: greeting.text,
      at: 2,
      model: greeting.model,
      promptTokens: 0,
      completionTokens: 0,
      source: greeting.source,
    },
  ]
  const last = turns.at(-1)
  return {
    id: 'session-1',
    botId: 'bot-1',
    title: '新对话',
    createdAt: 1,
    updatedAt: 2,
    ...overrides,
    turns,
    turnCount: turns.length,
    lastRole: last?.role ?? null,
    lastPreview: last?.content.slice(0, 80) ?? '',
  }
}

function summaryOf(view: BotSessionView): BotSessionSummary {
  return {
    id: view.id,
    botId: view.botId,
    title: view.title,
    createdAt: view.createdAt,
    updatedAt: view.updatedAt,
    turnCount: view.turnCount,
    lastRole: view.lastRole,
    lastPreview: view.lastPreview,
  }
}

beforeEach(() => {
  vi.clearAllMocks()
  mockedList.mockResolvedValue([])
  mockedGet.mockResolvedValue(sessionView())
  mockedCreate.mockResolvedValue(sessionView())
  mockedChat.mockResolvedValue({ session: sessionView(), reply: modelReply })
  mockedRegenerate.mockResolvedValue({ session: sessionView(), reply: modelReply })
  mockedRename.mockResolvedValue({ ...summaryOf(sessionView()), title: '守夜记录' })
  mockedDelete.mockResolvedValue({ deleted: true })
})

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

describe('BotChatPanel', () => {
  it('打开最近会话，发送后展示本轮真实的提示词栈与统计', async () => {
    const initial = sessionView({ title: '旧会话' })
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)
    const after = sessionView({
      title: '在吗',
      updatedAt: 3,
      turns: [
        ...initial.turns,
        {
          role: 'user',
          content: '在吗',
          at: 3,
          model: null,
          promptTokens: 0,
          completionTokens: 0,
          source: null,
        },
        {
          role: 'assistant',
          content: modelReply.text,
          at: 4,
          model: modelReply.model,
          promptTokens: modelReply.promptTokens,
          completionTokens: modelReply.completionTokens,
          source: modelReply.source,
        },
      ],
    })
    mockedChat.mockResolvedValue({ session: after, reply: modelReply })

    render(<BotChatPanel botId="bot-1" botName="守夜人" />)

    await screen.findByText('灯还亮着。')
    expect(mockedGet).toHaveBeenCalledWith('bot-1', 'session-1')
    fireEvent.change(screen.getByPlaceholderText('问它一句；Enter 发送，Shift+Enter 换行'), {
      target: { value: '在吗' },
    })
    fireEvent.click(screen.getByRole('button', { name: '发送' }))

    expect(mockedChat).toHaveBeenCalledWith('bot-1', 'session-1', '在吗')
    const summary = await screen.findByText('本轮上下文 · sidecar · 2 条消息')
    expect(screen.getByText(/system 80 \/ 历史 0 \/ 深度 6 tokens/)).toBeTruthy()
    expect(screen.getByText('角色卡：cards/grey-harbor.json')).toBeTruthy()
    expect(screen.getByText('世界书命中：灰湾港')).toBeTruthy()

    fireEvent.click(summary)
    expect(screen.getByText('你是守夜人。')).toBeTruthy()
    expect(screen.getByText('钟楼的钥匙在第三块砖下面。')).toBeTruthy()
    expect(screen.getByText('chat.mood')).toBeTruthy()
    expect(screen.getByText('"calm"')).toBeTruthy()
  })

  it('没有会话时自动新建，而不是留一个空白面板', async () => {
    mockedCreate.mockResolvedValue(sessionView({ title: '第一份会话' }))

    render(<BotChatPanel botId="bot-1" />)

    await screen.findByText('灯还亮着。')
    expect(mockedList).toHaveBeenCalledWith('bot-1')
    expect(mockedCreate).toHaveBeenCalledWith('bot-1')
    expect(screen.getByRole('option', { name: '第一份会话' })).toBeTruthy()
  })

  it('改名只改标题，并更新会话下拉里的选项', async () => {
    const initial = sessionView({ title: '新对话' })
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)

    render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('灯还亮着。')
    fireEvent.click(screen.getByRole('button', { name: '重命名' }))
    fireEvent.change(screen.getByLabelText('对话标题'), { target: { value: '守夜记录' } })
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedRename).toHaveBeenCalledWith('bot-1', 'session-1', '守夜记录'))
    expect(await screen.findByRole('option', { name: '守夜记录' })).toBeTruthy()
    expect(screen.queryByLabelText('对话标题')).toBeNull()
  })

  it('删除先确认；取消时保留会话，确认后才调用后端', async () => {
    const initial = sessionView()
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)
    mockedCreate.mockResolvedValue(sessionView({ id: 'session-2', title: '新对话' }))

    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false)
    render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('灯还亮着。')

    fireEvent.click(screen.getByRole('button', { name: '删除' }))
    expect(confirm).toHaveBeenCalledTimes(1)
    expect(mockedDelete).not.toHaveBeenCalled()
    expect(screen.getByText('灯还亮着。')).toBeTruthy()

    confirm.mockReturnValue(true)
    mockedDelete.mockResolvedValue({ deleted: true })
    fireEvent.click(screen.getByRole('button', { name: '删除' }))
    await waitFor(() => expect(mockedDelete).toHaveBeenCalledWith('bot-1', 'session-1'))
    await waitFor(() => expect(mockedCreate).toHaveBeenCalledWith('bot-1'))
  })

  it('发送失败保留输入，并显示错误', async () => {
    const initial = sessionView()
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)
    mockedChat.mockRejectedValue(new Error('没有可用的模型配置'))

    render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('灯还亮着。')
    const textarea = screen.getByPlaceholderText('问它一句；Enter 发送，Shift+Enter 换行')
    fireEvent.change(textarea, { target: { value: '在吗' } })
    fireEvent.click(screen.getByRole('button', { name: '发送' }))

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('没有可用的模型配置')
    expect((textarea as HTMLTextAreaElement).value).toBe('在吗')
  })
})
