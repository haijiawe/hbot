// @vitest-environment jsdom
/**
 * 正式会话面板：
 * - 首次打开选最近会话，没有会话自动新建；
 * - 发送/重生成把后端返回的完整会话写回 UI，并展示本轮提示词栈；
 * - 改名、删除确认、删最后一份自动补新会话；
 * - 失败时保留输入，不伪造成功。
 */

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type {
  BotChatReply,
  BotRoleplayView,
  BotSessionSummary,
  BotSessionView,
} from '../../lib/ipc'
import { emitMockEvent } from '../../lib/mock-events'
import {
  chatBotSession,
  createBotSession,
  deleteBotSession,
  getBotRoleplay,
  getBotSession,
  listBotSessions,
  regenerateBotSession,
  renameBotSession,
} from '../../lib/hub-api'
import { copyText } from '../../lib/clipboard'
import { BotChatPanel } from './bot-chat-panel'

vi.mock('../../lib/hub-api', () => ({
  chatBotSession: vi.fn(),
  createBotSession: vi.fn(),
  deleteBotSession: vi.fn(),
  getBotRoleplay: vi.fn(),
  getBotSession: vi.fn(),
  listBotSessions: vi.fn(),
  regenerateBotSession: vi.fn(),
  renameBotSession: vi.fn(),
}))

vi.mock('../../lib/clipboard', () => ({ copyText: vi.fn() }))

const mockedList = vi.mocked(listBotSessions)
const mockedGet = vi.mocked(getBotSession)
const mockedRoleplay = vi.mocked(getBotRoleplay)
const mockedCreate = vi.mocked(createBotSession)
const mockedChat = vi.mocked(chatBotSession)
const mockedRegenerate = vi.mocked(regenerateBotSession)
const mockedRename = vi.mocked(renameBotSession)
const mockedDelete = vi.mocked(deleteBotSession)
const mockedCopy = vi.mocked(copyText)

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
      senderId: null,
    },
  ]
  const last = turns.at(-1)
  return {
    id: 'session-1',
    botId: 'bot-1',
    title: '新对话',
    createdAt: 1,
    updatedAt: 2,
    origin: null,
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
    origin: view.origin ?? null,
  }
}

function roleplayView(alternates: string[] = []): BotRoleplayView {
  return {
    cardEdit: {
      name: '阿尔',
      firstMes: '灯还亮着。',
      description: '',
      personality: '',
      scenario: '',
      mesExample: '',
      systemPrompt: '',
      postHistory: '',
      creatorNotes: '',
      tags: [],
      alternateGreetings: alternates,
    },
  } as unknown as BotRoleplayView
}

beforeEach(() => {
  vi.clearAllMocks()
  mockedList.mockResolvedValue([])
  mockedGet.mockResolvedValue(sessionView())
  mockedRoleplay.mockResolvedValue(roleplayView())
  mockedCreate.mockResolvedValue(sessionView())
  mockedChat.mockResolvedValue({ session: sessionView(), reply: modelReply })
  mockedRegenerate.mockResolvedValue({ session: sessionView(), reply: modelReply })
  mockedRename.mockResolvedValue({ ...summaryOf(sessionView()), title: '守夜记录' })
  mockedDelete.mockResolvedValue({ deleted: true })
  mockedCopy.mockResolvedValue()
})

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

describe('BotChatPanel', () => {
  it('空对话给可点的开场句，点一下填入输入框并聚焦', async () => {
    const empty = sessionView({ turns: [] })
    mockedList.mockResolvedValue([summaryOf(empty)])
    mockedGet.mockResolvedValue(empty)

    render(<BotChatPanel botId="bot-1" botName="守夜人" />)

    await screen.findByText('从一句话开始')
    fireEvent.click(screen.getByRole('button', { name: '你现在能做什么？' }))

    const textarea = screen.getByPlaceholderText('问它一句；Enter 发送，Shift+Enter 换行') as HTMLTextAreaElement
    expect(textarea.value).toBe('你现在能做什么？')
    expect(document.activeElement).toBe(textarea)
  })

  it('平台会话只读展示 senderId 与平台回复，不提供本地输入框', async () => {
    const platform = sessionView({
      title: '测试群',
      origin: { platform: 'local', kind: 'group', conversationId: 'group-42' },
      turns: [
        {
          role: 'user',
          content: '晚上好',
          at: 1,
          model: null,
          promptTokens: 0,
          completionTokens: 0,
          source: 'platform_user',
          senderId: 'player-7',
        },
        {
          role: 'assistant',
          content: '晚上好，玩家 7',
          at: 2,
          model: null,
          promptTokens: 0,
          completionTokens: 0,
          source: 'platform_reply',
          senderId: null,
        },
      ],
    })
    mockedList.mockResolvedValue([summaryOf(platform)])
    mockedGet.mockResolvedValue(platform)

    render(<BotChatPanel botId="bot-1" botName="守夜人" />)

    await screen.findByText('晚上好')
    expect(screen.getByText('平台用户 player-7')).toBeTruthy()
    expect(screen.getByText('平台回复')).toBeTruthy()
    expect(screen.getByText(/平台会话：local · 群聊（group-42）/)).toBeTruthy()
    expect(screen.queryByPlaceholderText('问它一句；Enter 发送，Shift+Enter 换行')).toBeNull()
    expect(screen.getByRole('button', { name: '重新生成' }).hasAttribute('disabled')).toBe(true)
  })

  it('长会话只先渲染最近 80 条，往前翻才补历史', async () => {
    const turns = Array.from({ length: 100 }, (_, index) => ({
      role: index % 2 === 0 ? ('user' as const) : ('assistant' as const),
      content: `第 ${index} 条`,
      at: index + 1,
      model: index % 2 === 0 ? null : 'mock-chat',
      promptTokens: 0,
      completionTokens: 0,
      source: null,
      senderId: null,
    }))
    const long = sessionView({ turns })
    mockedList.mockResolvedValue([summaryOf(long)])
    mockedGet.mockResolvedValue(long)

    render(<BotChatPanel botId="bot-1" botName="守夜人" />)

    await screen.findByText('第 99 条')
    expect(screen.queryByText('第 0 条')).toBeNull()
    // 真正的窗口化：即使已经加载最近 80 条，也只挂载视口附近的消息。
    expect(screen.queryByText('第 60 条')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: '显示更早的 20 条' }))
    await screen.findByText('第 0 条')
  })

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
          senderId: null,
        },
        {
          role: 'assistant',
          content: modelReply.text,
          at: 4,
          model: modelReply.model,
          promptTokens: modelReply.promptTokens,
          completionTokens: modelReply.completionTokens,
          source: modelReply.source,
          senderId: null,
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

  it('模型增量先显示，命令返回后替换为权威轮次', async () => {
    const initial = sessionView({ title: '旧会话' })
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)
    let resolveChat: ((value: { session: BotSessionView; reply: BotChatReply }) => void) | null = null
    mockedChat.mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveChat = resolve
        }),
    )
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
          senderId: null,
        },
        {
          role: 'assistant',
          content: modelReply.text,
          at: 4,
          model: modelReply.model,
          promptTokens: modelReply.promptTokens,
          completionTokens: modelReply.completionTokens,
          source: modelReply.source,
          senderId: null,
        },
      ],
    })

    render(<BotChatPanel botId="bot-1" botName="守夜人" />)
    await screen.findByText('灯还亮着。')
    const textarea = screen.getByPlaceholderText('问它一句；Enter 发送，Shift+Enter 换行')
    fireEvent.change(textarea, {
      target: { value: '在吗' },
    })
    fireEvent.click(screen.getByRole('button', { name: '发送' }))
    await screen.findByText('正在生成…')
    // 乐观气泡已经显示用户这句话；输入框应立刻清空，失败时再回填。
    expect((textarea as HTMLTextAreaElement).value).toBe('')

    act(() => {
      emitMockEvent({
        type: 'bot.chat.delta',
        botId: 'bot-1',
        sessionId: 'session-1',
        text: '我',
      })
    })
    act(() => {
      emitMockEvent({
        type: 'bot.chat.delta',
        botId: 'bot-1',
        sessionId: 'session-1',
        text: '在。',
      })
    })
    await screen.findByText('我在。')

    await act(async () => {
      resolveChat?.({ session: after, reply: modelReply })
    })
    await screen.findByText('mock-chat · 输入 123 / 输出 4 tokens')
    expect(screen.queryByText('生成中…')).toBeNull()
  })

  it('没有会话时自动新建，而不是留一个空白面板', async () => {
    mockedCreate.mockResolvedValue(sessionView({ title: '第一份会话' }))

    render(<BotChatPanel botId="bot-1" />)

    await screen.findByText('灯还亮着。')
    expect(mockedList).toHaveBeenCalledWith('bot-1')
    expect(mockedCreate).toHaveBeenCalledWith('bot-1')
    expect(screen.getByRole('option', { name: '第一份会话' })).toBeTruthy()
  })

  it('有备选开场白时先让用户选，再按选中的原文创建', async () => {
    const initial = sessionView()
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)
    mockedRoleplay.mockResolvedValue(roleplayView(['海雾还没散。']))
    mockedCreate.mockResolvedValue(sessionView({ id: 'session-2', title: '新对话' }))

    render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('灯还亮着。')
    fireEvent.click(screen.getByRole('button', { name: '新对话' }))

    expect(await screen.findByRole('group', { name: '选择开场白' })).toBeTruthy()
    expect(screen.getByText('默认开场白')).toBeTruthy()
    fireEvent.click(screen.getByText('备选开场白 1'))

    await waitFor(() =>
      expect(mockedCreate).toHaveBeenCalledWith('bot-1', null, '海雾还没散。'),
    )
  })

  it('选择器里的空白对话明确传空串，不偷偷回落到默认开场白', async () => {
    const initial = sessionView()
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)
    mockedRoleplay.mockResolvedValue(roleplayView(['海雾还没散。']))
    mockedCreate.mockResolvedValue(sessionView({ id: 'session-2', turns: [] }))

    render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('灯还亮着。')
    fireEvent.click(screen.getByRole('button', { name: '新对话' }))
    fireEvent.click(await screen.findByRole('button', { name: '空白对话' }))

    await waitFor(() => expect(mockedCreate).toHaveBeenCalledWith('bot-1', null, ''))
  })

  it('没有备选开场白时保持一键新建，不弹选择器', async () => {
    const initial = sessionView()
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)
    mockedCreate.mockResolvedValue(sessionView({ id: 'session-2', title: '第二份会话' }))

    render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('灯还亮着。')
    fireEvent.click(screen.getByRole('button', { name: '新对话' }))

    await waitFor(() =>
      expect(mockedCreate).toHaveBeenCalledWith('bot-1', null, '灯还亮着。'),
    )
    expect(screen.queryByRole('group', { name: '选择开场白' })).toBeNull()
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

  it('消息按 Markdown 渲染，但原始 HTML 不会变成可执行节点', async () => {
    const initial = sessionView({
      turns: [
        {
          role: 'assistant',
          content: '**粗体**\n\n`code`\n\n| 列 | 值 |\n| --- | --- |\n| a | 1 |\n\n<script>window.__xss = 1</script>',
          at: 2,
          model: 'mock-chat',
          promptTokens: 1,
          completionTokens: 2,
          source: 'model',
          senderId: null,
        },
      ],
    })
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)

    const { container } = render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('粗体')
    expect(container.querySelector('strong')?.textContent).toBe('粗体')
    expect(container.querySelector('code')?.textContent).toBe('code')
    expect(container.querySelector('table')).toBeTruthy()
    expect(container.querySelector('script')).toBeNull()
  })

  it('复制消息调用统一剪贴板入口，并给出可见反馈', async () => {
    const initial = sessionView()
    mockedList.mockResolvedValue([summaryOf(initial)])
    mockedGet.mockResolvedValue(initial)

    render(<BotChatPanel botId="bot-1" />)
    await screen.findByText('灯还亮着。')
    fireEvent.click(screen.getByRole('button', { name: '复制这条消息' }))

    await waitFor(() => expect(mockedCopy).toHaveBeenCalledWith('灯还亮着。'))
    expect(await screen.findByRole('button', { name: '已复制这条消息' })).toBeTruthy()
  })
})
