// @vitest-environment jsdom
/**
 * 角色扮演驾驶舱的边界：
 * - 没有角色卡时只显示真实空态，不补示例角色；
 * - 有角色卡时，角色卡 / 世界书 / 记忆 / 变量 / 提示词都从只读视图消费；
 * - 切换 Bot 时旧 Bot 的数据不能继续显示。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { BotRoleplayView } from '../../lib/ipc'
import { RoleplayCockpit } from './roleplay-cockpit'

vi.mock('../../lib/hub-api', () => ({
  getBotRoleplay: vi.fn(),
  saveBotRoleplay: vi.fn(),
  createBotRoleplayCard: vi.fn(),
  listBotRoleplayBackups: vi.fn(async () => ({
    backupRoot: '.hbot/backups/roleplay/bot-1',
    backups: [],
  })),
  restoreBotRoleplay: vi.fn(),
  listBotSessions: vi.fn(async () => []),
  createBotSession: vi.fn(async (botId: string) => ({
    id: 'session-1',
    botId,
    title: '新会话',
    createdAt: 1,
    updatedAt: 1,
    turnCount: 0,
    lastRole: null,
    lastPreview: '',
    turns: [],
  })),
  getBotSession: vi.fn(),
  chatBotSession: vi.fn(),
  regenerateBotSession: vi.fn(),
  renameBotSession: vi.fn(),
  deleteBotSession: vi.fn(),
  chatBot: vi.fn(async () => ({
    text: '',
    source: 'none',
    model: 'mock',
    promptTokens: 0,
    completionTokens: 0,
    context: null,
  })),
}))

import {
  createBotRoleplayCard,
  getBotRoleplay,
  listBotRoleplayBackups,
  restoreBotRoleplay,
  saveBotRoleplay,
} from '../../lib/hub-api'

const mockedView = vi.mocked(getBotRoleplay)
const mockedSave = vi.mocked(saveBotRoleplay)
const mockedCreate = vi.mocked(createBotRoleplayCard)
const mockedBackups = vi.mocked(listBotRoleplayBackups)
const mockedRestore = vi.mocked(restoreBotRoleplay)

function emptyView(botId = 'bot-1'): BotRoleplayView {
  return {
    botId,
    active: false,
    configured: false,
    reason: '没有可用的角色卡：character 为空。',
    origin: null,
    configPath: `.hbot/roleplay/${botId}.json`,
    variablesPath: `.hbot/roleplay/${botId}.vars.json`,
    memoryPath: `.hbot/roleplay/${botId}/memory.json`,
    worldPath: null,
    configHash: null,
    cardHash: null,
    variablesHash: null,
    memoryHash: null,
    card: null,
    cardEdit: null,
    worldBook: null,
    settings: null,
    variables: { chat: {}, global: {}, chatCount: 0, globalCount: 0 },
    memories: [],
    memoryCount: 0,
    preview: null,
  }
}

function activeView(botId = 'bot-1'): BotRoleplayView {
  return {
    botId,
    active: true,
    configured: true,
    reason: null,
    origin: 'sidecar',
    configPath: `.hbot/roleplay/${botId}.json`,
    variablesPath: `.hbot/roleplay/${botId}.vars.json`,
    memoryPath: `.hbot/roleplay/${botId}/memory.json`,
    worldPath: null,
    configHash: 'cfg-hash',
    cardHash: 'card-hash',
    variablesHash: 'vars-hash',
    memoryHash: 'memory-hash',
    card: {
      path: 'cards/al.json',
      name: '阿尔',
      firstMes: '灯还亮着。',
      firstMesChars: 6,
      description: '灰湾港口的守夜人。',
      descriptionChars: 9,
      personality: '寡言。',
      personalityChars: 3,
      scenario: '雨夜。',
      scenarioChars: 3,
      systemPrompt: '保持克制。',
      systemPromptChars: 5,
      postHistory: '不要替用户说话。',
      postHistoryChars: 8,
      creatorNotes: '作者备注不进入提示词。',
      creatorNotesChars: 11,
      alternateGreetings: 1,
      tags: ['港口'],
      worldEntries: [
        {
          keys: ['港口'],
          secondaryKeys: [],
          comment: '灰湾港',
          content: '港口叫灰湾。',
          contentChars: 6,
          enabled: true,
          constant: true,
          position: 'before_char',
          depth: 0,
          insertionOrder: 10,
        },
      ],
      regexScripts: 0,
      hasExamples: true,
      hasDepthPrompt: false,
    },
    cardEdit: {
      name: '阿尔',
      firstMes: '灯还亮着。',
      description: '灰湾港口的守夜人。',
      personality: '寡言。',
      scenario: '雨夜。',
      mesExample: '<START>\n{{char}}: 灯还亮着。',
      systemPrompt: '保持克制。',
      postHistory: '不要替用户说话。',
      creatorNotes: '作者备注不进入提示词。',
      tags: ['港口'],
      alternateGreetings: ['海雾还没散。'],
    },
    worldBook: null,
    settings: {
      enabled: true,
      armor: true,
      userName: '旅人',
      personaChars: 0,
      persona: '',
      maxContext: 4096,
      reserveTokens: 512,
      worldBudgetRatio: 0.25,
      memoryLimit: 3,
      scanDepth: 2,
      recursiveWorldInfo: true,
      maxRecursionSteps: 3,
      minActivations: 0,
      minActivationsDepthMax: 0,
      authorNoteChars: 0,
      authorNote: '',
      authorNoteDepth: 4,
      authorNoteInterval: 1,
      authorNoteRole: 'system',
      promptOrder: [
        'system',
        'persona',
        'world_before',
        'character_description',
        'character_personality',
        'scenario',
        'world_after',
        'memory',
        'author_note',
        'depth_prompt',
        'examples',
        'post_history',
      ],
      storyStringChars: 0,
      storyString: '',
      contextTemplateChars: 0,
      contextTemplate: '',
      tokenizer: 'estimate',
      utcOffsetMinutes: 480,
      time: '23:10',
      date: '2026-11-30',
      temperature: null,
    },
    variables: {
      chat: { hp: 12 },
      global: { day: 3 },
      chatCount: 1,
      globalCount: 1,
    },
    memories: [
      {
        id: 'm1',
        text: '钟楼的钥匙在第三块砖下面。',
        importance: 80,
        tags: ['线索'],
        createdAtMs: 1_800_000_000_000,
        updatedAtMs: 1_800_000_100_000,
      },
    ],
    memoryCount: 1,
    preview: {
      system: '灰湾港口的守夜人\n\n## 世界书\n港口叫灰湾。',
      systemTokens: 42,
      worldEntries: 1,
      depthEntries: 0,
      depthTokens: 0,
      overflow: false,
    },
  }
}

beforeEach(() => {
  mockedView.mockReset()
  mockedView.mockResolvedValue(emptyView())
  mockedSave.mockReset()
  mockedCreate.mockReset()
  mockedBackups.mockReset()
  mockedBackups.mockResolvedValue({ backupRoot: '.hbot/backups/roleplay/bot-1', backups: [] })
  mockedRestore.mockReset()
})

afterEach(cleanup)

describe('RoleplayCockpit', () => {
  it('没有角色卡时显示真实空态，不补默认角色', async () => {
    render(<RoleplayCockpit botId="bot-1" botName="演示 bot" onOpenCode={() => undefined} />)

    expect(await screen.findByRole('heading', { name: '这个 Bot 还没有角色卡' })).toBeTruthy()
    expect(screen.getByText('没有可用的角色卡：character 为空。')).toBeTruthy()
    expect(screen.getByText('.hbot/roleplay/bot-1.json')).toBeTruthy()
    expect(screen.queryByText('阿尔')).toBeNull()
    expect((screen.getByRole('button', { name: '打开配置' }) as HTMLButtonElement).disabled).toBe(true)
  })

  it('有角色卡时，各只读页签消费真实视图', async () => {
    mockedView.mockResolvedValue(activeView())
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    expect((await screen.findAllByRole('heading', { name: '阿尔' })).length).toBeGreaterThan(0)
    expect(screen.getByText('灯还亮着。')).toBeTruthy()
    expect(screen.getByText('灰湾港口的守夜人。')).toBeTruthy()

    fireEvent.click(screen.getByRole('tab', { name: /世界书/ }))
    expect(screen.getByText('港口叫灰湾。')).toBeTruthy()

    fireEvent.click(screen.getByRole('tab', { name: /记忆/ }))
    expect(screen.getByText('钟楼的钥匙在第三块砖下面。')).toBeTruthy()
    expect(screen.getByText('重要性 80')).toBeTruthy()

    fireEvent.click(screen.getByRole('tab', { name: /变量/ }))
    expect(screen.getByText('hp')).toBeTruthy()
    expect(screen.getByText('12')).toBeTruthy()

    fireEvent.click(screen.getByRole('tab', { name: /提示词/ }))
    expect(screen.getByLabelText('system 预览').textContent).toContain('灰湾港口的守夜人')
    expect(screen.getByText(/空扫描的 system 预览/)).toBeTruthy()
  })

  it('文件存在性以读模型哈希为准，不依赖被跳过的 .hbot 树', async () => {
    mockedView.mockResolvedValue(activeView())
    const onOpenCode = vi.fn()
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={onOpenCode} />)

    await screen.findAllByRole('heading', { name: '阿尔' })
    expect((screen.getByRole('button', { name: '打开配置' }) as HTMLButtonElement).disabled).toBe(false)
    const openButtons = screen.getAllByRole('button', { name: /^打开$/ })
    expect(openButtons).toHaveLength(3)
    fireEvent.click(openButtons[2]!)
    expect(onOpenCode).toHaveBeenCalledWith('.hbot/roleplay/bot-1/memory.json')
  })

  it('切换 Bot 时先清掉旧 Bot 的视图，避免旧结果更新新上下文', async () => {
    mockedView.mockResolvedValueOnce(activeView('bot-1'))
    let resolveSecond: (value: BotRoleplayView) => void = () => undefined
    mockedView.mockImplementationOnce(() => new Promise((resolve) => {
      resolveSecond = resolve
    }))
    const { rerender } = render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)
    expect((await screen.findAllByRole('heading', { name: '阿尔' })).length).toBeGreaterThan(0)

    rerender(<RoleplayCockpit botId="bot-2" botName="第二个 bot" onOpenCode={() => undefined} />)
    expect(screen.queryAllByRole('heading', { name: '阿尔' })).toHaveLength(0)
    expect(screen.getByText('正在读取当前 Bot 的角色扮演')).toBeTruthy()

    resolveSecond(emptyView('bot-2'))
    expect(await screen.findByRole('heading', { name: '这个 Bot 还没有角色卡' })).toBeTruthy()
  })

  it('空态可创建第一张角色卡，提交真实字段并带配置哈希', async () => {
    mockedView.mockResolvedValue(emptyView())
    mockedCreate.mockResolvedValue({ view: activeView(), backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="演示 bot" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('button', { name: /创建第一张角色卡/ }))
    fireEvent.change(screen.getByLabelText('角色名'), { target: { value: '灰湾守灯人' } })
    fireEvent.change(screen.getByLabelText(/^开场白/), { target: { value: '灯还亮着。' } })
    fireEvent.change(screen.getByLabelText('角色描述'), {
      target: { value: '在港口尽头守着一盏旧灯。' },
    })
    fireEvent.change(screen.getByLabelText(/^标签/), { target: { value: '港口, 雨夜' } })
    fireEvent.click(screen.getByRole('button', { name: '创建并启用' }))

    await waitFor(() => expect(mockedCreate).toHaveBeenCalledTimes(1))
    expect(mockedCreate).toHaveBeenCalledWith(
      'bot-1',
      expect.objectContaining({
        name: '灰湾守灯人',
        firstMes: '灯还亮着。',
        description: '在港口尽头守着一盏旧灯。',
        tags: ['港口', '雨夜'],
      }),
      null,
    )
    expect(await screen.findByText('灯还亮着。')).toBeTruthy()
  })

  it('编译顺序可下移并只提交 prompt_order', async () => {
    mockedView.mockResolvedValue(activeView())
    const saved = activeView()
    saved.settings = saved.settings === null ? null : {
      ...saved.settings,
      promptOrder: [
        'persona',
        'system',
        'world_before',
        'character_description',
        'character_personality',
        'scenario',
        'world_after',
        'memory',
        'author_note',
        'depth_prompt',
        'examples',
        'post_history',
      ],
    }
    mockedSave.mockResolvedValue({ view: saved, backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /提示词/ }))
    fireEvent.click(screen.getByRole('button', { name: /编辑编译设置/ }))
    fireEvent.click(screen.getByRole('button', { name: '下移 system' }))
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    expect(mockedSave).toHaveBeenCalledWith(
      'bot-1',
      'config',
      {
        prompt_order: [
          'persona',
          'system',
          'world_before',
          'character_description',
          'character_personality',
          'scenario',
          'world_after',
          'memory',
          'author_note',
          'depth_prompt',
          'examples',
          'post_history',
        ],
      },
      'cfg-hash',
    )
  })

  it('恢复默认写回核心默认编译顺序，而不是打开编辑器时的自定义顺序', async () => {
    const custom = activeView()
    custom.settings = custom.settings === null ? null : {
      ...custom.settings,
      promptOrder: [
        'persona',
        'system',
        'world_before',
        'character_description',
        'character_personality',
        'scenario',
        'world_after',
        'memory',
        'author_note',
        'depth_prompt',
        'examples',
        'post_history',
      ],
    }
    mockedView.mockResolvedValue(custom)
    mockedSave.mockResolvedValue({ view: activeView(), backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /提示词/ }))
    fireEvent.click(screen.getByRole('button', { name: /编辑编译设置/ }))
    const reset = screen.getByRole('button', { name: '恢复默认' })
    expect(reset.hasAttribute('disabled')).toBe(false)
    fireEvent.click(reset)
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    expect(mockedSave).toHaveBeenCalledWith(
      'bot-1',
      'config',
      {
        prompt_order: [
          'system',
          'persona',
          'world_before',
          'character_description',
          'character_personality',
          'scenario',
          'world_after',
          'memory',
          'author_note',
          'depth_prompt',
          'examples',
          'post_history',
        ],
      },
      'cfg-hash',
    )
  })

  it('保存角色卡只提交改动字段，并带上旧文件哈希', async () => {
    mockedView.mockResolvedValue(activeView())
    const saved = activeView()
    saved.cardHash = 'card-hash-2'
    if (saved.card !== null) saved.card.name = '阿尔·改'
    mockedSave.mockResolvedValue({
      view: saved,
      backupPath: '.hbot/backups/roleplay/bot-1/1800000000000-abcdef12',
    })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('button', { name: /编辑角色卡/ }))
    fireEvent.change(screen.getByLabelText('角色名'), { target: { value: '阿尔·改' } })
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    expect(mockedSave).toHaveBeenCalledWith('bot-1', 'card', { name: '阿尔·改' }, 'card-hash')
    expect(await screen.findByText(/已保存；写前快照/)).toBeTruthy()
  })

  it('保存冲突显示后端错误并保留编辑内容', async () => {
    mockedView.mockResolvedValue(activeView())
    mockedSave.mockRejectedValue(new Error('角色卡已在外部修改；先重新读取，再保存'))
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('button', { name: /编辑角色卡/ }))
    const description = screen.getByLabelText('角色描述') as HTMLTextAreaElement
    fireEvent.change(description, { target: { value: '灰湾港口的新守夜人。' } })
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    expect((await screen.findByRole('alert')).textContent).toContain('角色卡已在外部修改')
    expect(description.value).toBe('灰湾港口的新守夜人。')
  })

  it('新增记忆走 memory patch，保存成功后清空输入', async () => {
    mockedView.mockResolvedValue(activeView())
    const saved = activeView()
    saved.memoryHash = 'memory-hash-2'
    saved.memoryCount = 2
    saved.memories = [
      {
        id: 'm2',
        text: '海雾里有人敲钟。',
        importance: 60,
        tags: ['新线索'],
        createdAtMs: 1_800_000_200_000,
        updatedAtMs: 1_800_000_200_000,
      },
      ...saved.memories,
    ]
    mockedSave.mockResolvedValue({ view: saved, backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /记忆/ }))
    const text = screen.getByLabelText('正文') as HTMLTextAreaElement
    fireEvent.change(text, { target: { value: '海雾里有人敲钟。' } })
    fireEvent.change(screen.getByLabelText(/^标签/), { target: { value: '新线索' } })
    fireEvent.click(screen.getByRole('button', { name: /写入记忆/ }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    expect(mockedSave).toHaveBeenCalledWith(
      'bot-1',
      'memory',
      { action: 'add', text: '海雾里有人敲钟。', importance: 50, tags: ['新线索'] },
      'memory-hash',
    )
    await waitFor(() => expect(text.value).toBe(''))
  })

  it('世界书按来源编辑并提交完整条目，保留来源内下标', async () => {
    const view = activeView()
    view.worldBook = {
      sources: [
        {
          kind: 'card',
          path: 'cards/al.json',
          hash: 'card-hash',
          editable: true,
          entries: [
            {
              index: 0,
              keys: ['港口'],
              secondaryKeys: [],
              comment: '灰湾港',
              content: '港口叫灰湾。',
              enabled: true,
              constant: true,
              selectiveLogic: 0,
              insertionOrder: 10,
              position: 'before_char',
              depth: 4,
              scanDepth: null,
              sticky: 0,
              cooldown: 0,
              delay: 0,
              role: 'system',
              probability: 100,
              caseSensitive: false,
              matchWholeWords: false,
              useRegex: false,
              group: '',
              groupWeight: 100,
            },
          ],
        },
      ],
    }
    mockedView.mockResolvedValue(view)
    mockedSave.mockResolvedValue({ view, backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /世界书/ }))
    expect(screen.getAllByText('cards/al.json').length).toBeGreaterThan(0)
    fireEvent.click(screen.getByRole('button', { name: '编辑世界书' }))
    fireEvent.click(screen.getByText('灰湾港'))
    fireEvent.change(screen.getByDisplayValue('港口叫灰湾。'), { target: { value: '港口改名灰湾港。' } })
    fireEvent.change(screen.getByDisplayValue('10'), { target: { value: '5' } })
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    const call = mockedSave.mock.calls[0]!
    expect(call[0]).toBe('bot-1')
    expect(call[1]).toBe('world')
    expect(call[3]).toBe('card-hash')
    const patch = call[2] as { source: string; entries: Array<Record<string, unknown>> }
    expect(patch.source).toBe('card')
    expect(patch.entries).toHaveLength(1)
    expect(patch.entries[0]).toMatchObject({
      index: 0,
      keys: ['港口'],
      content: '港口改名灰湾港。',
      insertionOrder: 5,
      constant: true,
      scanDepth: null,
      position: 'before_char',
    })
    expect(await screen.findByText(/已保存/)).toBeTruthy()
  })

  it('编译设置只提交改动字段，并带配置哈希', async () => {
    mockedView.mockResolvedValue(activeView())
    const saved = activeView()
    saved.configHash = 'cfg-hash-2'
    mockedSave.mockResolvedValue({ view: saved, backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /提示词/ }))
    fireEvent.click(screen.getByRole('button', { name: /编辑编译设置/ }))
    fireEvent.change(screen.getByLabelText(/^温度/), { target: { value: '0.7' } })
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    expect(mockedSave).toHaveBeenCalledWith('bot-1', 'config', { temperature: 0.7 }, 'cfg-hash')
  })

  it('角色卡护甲默认开启，关闭时只提交 armor', async () => {
    mockedView.mockResolvedValue(activeView())
    mockedSave.mockResolvedValue({ view: activeView(), backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /提示词/ }))
    fireEvent.click(screen.getByRole('button', { name: /编辑编译设置/ }))
    const armor = screen.getByLabelText(/^角色卡护甲/) as HTMLInputElement
    expect(armor.checked).toBe(true)
    fireEvent.click(armor)
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    expect(mockedSave).toHaveBeenCalledWith('bot-1', 'config', { armor: false }, 'cfg-hash')
  })

  it('提示词页收起项目边界栏，避免编译设置被 aside 压窄', async () => {
    mockedView.mockResolvedValue(activeView())
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /提示词/ }))
    expect(screen.getByLabelText('system 预览')).toBeTruthy()
    expect(screen.queryByText('当前项目边界')).toBeNull()
  })

  it('f32 温度按可读精度展示，未改动时不会误提交', async () => {
    const view = activeView()
    view.settings!.temperature = 0.4000000059604645
    mockedView.mockResolvedValue(view)
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /提示词/ }))
    fireEvent.click(screen.getByRole('button', { name: /编辑编译设置/ }))
    expect((screen.getByLabelText(/^温度/) as HTMLInputElement).value).toBe('0.4')
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    expect((await screen.findByText('没有改动需要保存。')).textContent).toBe('没有改动需要保存。')
    expect(mockedSave).not.toHaveBeenCalled()
  })

  it('变量编辑先本地校验 JSON，合法后才提交整体替换', async () => {
    mockedView.mockResolvedValue(activeView())
    mockedSave.mockResolvedValue({ view: activeView(), backupPath: null })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    fireEvent.click(await screen.findByRole('tab', { name: /变量/ }))
    fireEvent.click(screen.getByRole('button', { name: /编辑变量/ }))
    const hp = screen.getByLabelText('变量 1 值') as HTMLTextAreaElement
    fireEvent.change(hp, { target: { value: '{' } })
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    expect((await screen.findByRole('alert')).textContent).toContain('不是合法 JSON')
    expect(mockedSave).not.toHaveBeenCalled()

    fireEvent.change(hp, { target: { value: '13' } })
    fireEvent.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(mockedSave).toHaveBeenCalledTimes(1))
    expect(mockedSave).toHaveBeenCalledWith(
      'bot-1',
      'variables',
      { chat: { hp: 13 }, global: { day: 3 } },
      'vars-hash',
    )
  })

  it('备份面板列出真实快照，恢复需要二次确认并带 botId', async () => {
    mockedView.mockResolvedValue(activeView())
    mockedBackups.mockResolvedValue({
      backupRoot: '.hbot/backups/roleplay/bot-1',
      backups: [
        {
          id: '1800000000000-abcdef12',
          createdAtMs: 1_800_000_000_000,
          section: 'card',
          files: ['.hbot/roleplay/bot-1.json'],
        },
      ],
    })
    const restored = activeView()
    restored.cardHash = 'card-hash-restored'
    mockedRestore.mockResolvedValue({ view: restored, backupPath: '.hbot/backups/roleplay/bot-1/restore' })
    render(<RoleplayCockpit botId="bot-1" botName="阿尔" onOpenCode={() => undefined} />)

    expect(await screen.findByText('写前备份')).toBeTruthy()
    fireEvent.click(await screen.findByRole('button', { name: '恢复' }))
    expect(mockedRestore).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: '确认恢复' }))

    await waitFor(() => expect(mockedRestore).toHaveBeenCalledWith('bot-1', '1800000000000-abcdef12'))
  })
})

