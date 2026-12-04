/**
 * 浏览器 dev / 无 Tauri 时的内存后端：只保留命令分发和 117 条 handler。
 *
 * 可变状态、演示数据与纯读模型在 `mock-state.ts`；这里不持有第二份状态。
 * 这样改某个域的数据时不用在一份 1900 行文件里翻 handler，也避免状态初始化和
 * 命令实现互相牵扯。事件总线仍走 `mock-events.ts`。
 */

import type {
  BotChatReply,
  BotSessionReply,
  BotSessionSummary,
  BotSessionTurn,
  BotSessionView,
  DeployResult,
  PluginView,
} from '../generated'
import type { Command, CommandOutputs, CommandType } from './ipc'
import { searchMatches } from './mock-search'
import { emitMockEvent } from './mock-events'
import {
  BOT_ID,
  BOT_NAME,
  BOT_PLATFORM,
  MOCK_SESSION_ID,
  MOCK_CONVERSATION,
  MOCK_BOT_HISTORY,
  mockListFeatures,
  mockListProjectFeatures,
  mockListFeatureDefaults,
  mockSetFeature,
  mockResetFeature,
  mockSetFeatureDefault,
  mockResetFeatureDefault,
  MOCK_JOBS,
  MOCK_WAITS,
  MOCK_TICKETS,
  FILES,
  VERSIONS,
  buildMockTree,
  mockCreateFile,
  mockRenameFile,
  mockDeleteFile,
  mockProjects,
  mockRunLogs,
  MOCK_RUN_LOG_LIMIT,
  mockReleases,
  mockPlugins,
  mockPluginCatalog,
  cancelledSearches,
  MOCK_DEVICE_SESSION_ID,
  MOCK_DEVICE_DEFAULT_MINUTES,
  MOCK_DEVICE_MAX_MINUTES,
  mockState,
  mockBreakpoints,
  normalizeMockProjectPath,
  mockBotSummary,
  mockBotRuntime,
  mockPlatformCatalog,
  mockKnowledgeSearch,
  mockBotCount,
  mockBotProcess,
  mockFindPlugin,
  mockInvokePluginTool,
  mockStudioProject,
  mockSetStudioProject,
  mockPublishRelease,
  mockRollbackRelease,
  mockBotProfile,
  mockBotRoleplay,
  mockBotSecretStatus,
  mockBotModelTest,
  mockHostProcess,
  mockInspectionSnapshot,
  mockInspectionSettings,
  mockSetInspectionSettings,
  mockMetricsSummary,
  mockMetricsTimeline,
  mockAppInfo,
  setMockStatus,
  injectedReplyLines,
  nextSearchId,
  mockDeviceStatus,
  cloneMockDeviceSettings,
  checkedMockDeviceSettings,
  mockDirListing,
  projectNameOf,
  versionOf,
  assertInsideProject,
  assertWritable,
  mockReplayReport,
  mockSaveFixture,
  mockRunFixture,
} from './mock-state'

export { subscribeMockEvents } from './mock-events'
export { MOCK_PROJECT_PATH, mockBreakpointsOf, simulateMockPause } from './mock-state'
type MockHandler<K extends CommandType> = (
  command: Extract<Command, { type: K }>,
) => CommandOutputs[K] | Promise<CommandOutputs[K]>

type MockHandlers = { [K in CommandType]: MockHandler<K> }

/**
 * `bot.create` / `bot.update` 共用同一条写路径：两者都是"只改给出的字段"，
 * 成功都回同一份 `BotProfileView`。放在 map 外是为了不让两个 case 各抄一遍。
 */
function createOrUpdateBot(
  command: Extract<Command, { type: 'bot.create' | 'bot.update' }>,
): CommandOutputs['bot.create'] {
  if (command.type === 'bot.update' && command.botId !== BOT_ID) {
    throw new Error('bot_update: 未知 bot')
  }
  if (command.name !== undefined && command.name !== null && command.name.trim().length === 0) {
    throw new Error(`${command.type}: 名称不能为空`)
  }
  if (command.profile) mockState.profileConfig = command.profile
  if (command.connection) {
    const next = { ...mockState.botConnection, groups: [...mockState.botConnection.groups] }
    if (command.connection.account !== undefined && command.connection.account !== null) {
      next.account = command.connection.account.trim() || null
    }
    if (command.connection.port !== undefined && command.connection.port !== null) {
      if (!Number.isInteger(command.connection.port) || command.connection.port < 1 || command.connection.port > 65535) {
        throw new Error(`${command.type}: port 必须是 1..=65535 的整数`)
      }
      next.port = command.connection.port
    }
    if (command.connection.groups !== undefined && command.connection.groups !== null) {
      next.groups = command.connection.groups
        .map((group) => group.trim())
        .filter((group) => group.length > 0)
    }
    if (command.connection.appId !== undefined && command.connection.appId !== null) {
      next.appId = command.connection.appId.trim() || null
    }
    if (command.connection.selfId !== undefined && command.connection.selfId !== null) next.selfId = command.connection.selfId
    if (command.connection.url !== undefined && command.connection.url !== null) {
      next.url = command.connection.url.trim() || null
    }
    if (command.connection.agentId !== undefined && command.connection.agentId !== null) {
      next.agentId = command.connection.agentId.trim() || null
    }
    if (command.connection.apiBase !== undefined && command.connection.apiBase !== null) {
      next.apiBase = command.connection.apiBase.trim() || null
    }
    mockState.botConnection = next
  }
  mockState.personaSource = 'bots'
  mockState.botsHash = `mock-bots-${Date.now()}`
  return mockBotProfile()
}

/** 成功只回 `data: null` 的命令共用同一个 handler，避免 18 条各写一遍。 */
const voidHandler = (): null => null

/** 浏览器 mock 的会话序号；真实核心由 `state.ids()` 分配 UUID。 */
let mockSessionSeq = 0

function mockSessionSummary(view: BotSessionView): BotSessionSummary {
  return {
    id: view.id,
    botId: view.botId,
    title: view.title,
    createdAt: view.createdAt,
    updatedAt: view.updatedAt,
    turnCount: view.turnCount,
    lastRole: view.lastRole,
    lastPreview: view.lastPreview,
    origin: view.origin,
  }
}

function sessionView(turns: BotSessionTurn[], title: string, createdAt: number): BotSessionView {
  const last = turns.at(-1) ?? null
  return {
    id: `mock-bot-session-${++mockSessionSeq}`,
    botId: BOT_ID,
    title,
    createdAt,
    updatedAt: Date.now(),
    turnCount: turns.length,
    lastRole: last?.role ?? null,
    lastPreview: last ? last.content.slice(0, 80) : '',
    origin: null,
    turns,
  }
}

function findMockSession(sessionId: string): BotSessionView {
  const session = mockState.botSessions.find((item) => item.id === sessionId)
  if (!session) throw new Error(`bot_session: 未知会话（${sessionId}）`)
  return session
}

function mockSessionReply(text: string): BotChatReply {
  const personaName = mockState.profileConfig.persona?.name
  return {
    text: `${personaName ? `我是${personaName}。` : ''}（mock）收到：${text}`,
    model: 'mock-chat',
    promptTokens: Math.max(1, Math.ceil(text.length / 4)),
    completionTokens: 8,
    source: 'model',
    context: null,
  }
}

function pushMockExchange(session: BotSessionView, text: string): BotChatReply {
  const now = Date.now()
  const hadUser = session.turns.some((turn) => turn.role === 'user')
  const userTurn: BotSessionTurn = {
    role: 'user',
    content: text,
    at: now,
    model: null,
    promptTokens: 0,
    completionTokens: 0,
    source: null,
    senderId: null,
  }
  const reply = mockSessionReply(text)
  const assistantTurn: BotSessionTurn = {
    role: 'assistant',
    content: reply.text,
    at: now,
    model: reply.model,
    promptTokens: reply.promptTokens,
    completionTokens: reply.completionTokens,
    source: reply.source,
    senderId: null,
  }
  session.turns.push(userTurn, assistantTurn)
  session.updatedAt = now
  session.turnCount = session.turns.length
  session.lastRole = 'assistant'
  session.lastPreview = assistantTurn.content.slice(0, 80)
  if (!hadUser && session.title === '新对话') {
    session.title = text.trim().slice(0, 30) || '新对话'
  }
  return reply
}

/**
 * 117 条 UI 命令的 mock 处理器。
 *
 * `satisfies MockHandlers` 是编译期闸门：`CommandType` 新增一条命令时，这里没有
 * 对应 handler 会直接报错，而不是落到运行时的「未实现的命令」。`ipc-mock.ts`
 * 不再是 73 个 `case` 的 switch；行为实现仍留在本文件的内存状态旁边。
 */
/** 浏览器 mock 的评测用例文件；只活在当前页面，不伪装成磁盘文件。 */
let mockEvaluationCases: CommandOutputs['evaluation_cases_read'] = {
  path: '.hbot/eval/cases.json',
  cases: [],
  hash: '',
}

/** 演示 KV 里实际存在的对局键；清掉后 `bot_kv_list` 不再返回它们。 */
const MOCK_RPG_SESSION_KEYS = new Set<string>([
  'rpg:session:demo-conversation:demo-ranger',
])
const clearedMockRpgSessions = new Set<string>()

export const MOCK_HANDLERS = {
  'workspace.tree': () =>
    // 只有一条演示项目（见 `MockProject` 的注释）：无论 `project_open` 打开的是哪个
    // 路径，树都来自当前内存文件表。真机上这里由核心按"当前 project 根"现扫。
    buildMockTree(),

  'fs.read': (command) => {
    const path = assertInsideProject(command.path)
    const content = FILES.get(path)
    if (content === undefined) throw new Error(`文件不存在：${command.path}`)
    return { path, content, version: versionOf(path) }
  },

  'fs.write': (command) => {
    assertWritable(command.path)
    const path = command.path.replace(/\\/g, '/')
    FILES.set(path, command.content)
    const version = versionOf(path) + 1
    VERSIONS.set(path, version)
    return { path, version }
  },

  'file.create': (command) => mockCreateFile(command.path, command.content),

  'file.rename': (command) => {
    mockRenameFile(command.from, command.to)
    return null
  },

  'file.delete': (command) => {
    // mock 的内存文件表没有真实回收站；toTrash 两档都在这里从视图移除。
    mockDeleteFile(command.path)
    return null
  },

  'search.start': (command) => {
    // 命中先算出来（非法正则在这里抛，和核心一样走错误行），事件用 `queueMicrotask`
    // 送出：保证它在 `dispatch` 的 Promise 结算之后到达，与真机的顺序一致。
    const matches = searchMatches(FILES, command.query, command.regex, command.globs)
    const searchId = nextSearchId()
    if (cancelledSearches.size > 64) cancelledSearches.clear()
    queueMicrotask(() => {
      // `delete` 兼顾"已经取消过"的判定与集合清理。
      if (cancelledSearches.delete(searchId)) return
      emitMockEvent({ type: 'file.search', searchId, matches })
    })
    return null
  },

  'search.cancel': (command) => {
    cancelledSearches.add(command.searchId)
    return null
  },

  diagnostics: (command) => {
    // mock 没有 TS 编译器（真机由 `hbot_code::compile_project` 出诊断），所以这里恒回
    // 空集；但**照核心的契约补推一条 `diagnostics` 事件**（`files.rs` 的 `diagnostics`
    // 无论 items 是否为空都会推），否则问题面板在浏览器里永远等不到"刷新完成"。
    const eventPath = command.path ?? ''
    queueMicrotask(() => {
      emitMockEvent({ type: 'diagnostics', path: eventPath, items: [] })
    })
    return []
  },

  // 真机上是 `bot_list`：行来自 hbot-store 的 bot 表 + 本进程的 supervisor 状态。
  'bot.list': () => [mockBotSummary()],

  // 运行态读模型：与真机一致，未运行也返回对象，只是指标字段为 null。
  'bot.runtime': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_runtime: 未知 bot（${command.botId}）`)
    return mockBotRuntime()
  },

  'bot.profile': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_profile: 未知 bot（${command.botId}）`)
    return mockBotProfile()
  },

  'bot.roleplay': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_roleplay: 未知 bot（${command.botId}）`)
    return mockBotRoleplay()
  },

  'bot.roleplay-save': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_roleplay_save: 未知 bot（${command.botId}）`)
    throw new Error('bot_roleplay_save: 浏览器 mock 没有 .hbot/roleplay，不能保存角色扮演数据')
  },

  'bot.roleplay-backups': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_roleplay_backups: 未知 bot（${command.botId}）`)
    return { backupRoot: `.hbot/backups/roleplay/${BOT_ID}`, backups: [] }
  },

  'bot.roleplay-restore': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_roleplay_restore: 未知 bot（${command.botId}）`)
    throw new Error('bot_roleplay_restore: 浏览器 mock 没有 .hbot/roleplay，不能恢复备份')
  },

  'bot.roleplay-card-create': (command) => {
    if (command.botId !== BOT_ID) {
      throw new Error(`bot_roleplay_card_create: 未知 bot（${command.botId}）`)
    }
    throw new Error(
      'bot_roleplay_card_create: 浏览器 mock 没有 .hbot/roleplay，不能创建角色卡',
    )
  },

  'bot.roleplay-import': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_roleplay_import: 未知 bot（${command.botId}）`)
    throw new Error('bot_roleplay_import: 浏览器 mock 没有项目文件，不能导入角色卡/世界书')
  },

  'bot.roleplay-export': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_roleplay_export: 未知 bot（${command.botId}）`)
    throw new Error('bot_roleplay_export: 浏览器 mock 没有项目文件，不能导出角色卡/世界书')
  },

  'bot.manifest-set': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_manifest_set: 未知 bot（${command.botId}）`)
    throw new Error('bot_manifest_set: 浏览器 mock 没有项目 hbot.json，不能保存能力声明')
  },

  'bot.chat': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_chat: 未知 bot（${command.botId}）`)
    if (command.messages.length === 0) {
      return { text: '', model: '', promptTokens: 0, completionTokens: 0, source: 'none', context: null }
    }
    const last = command.messages[command.messages.length - 1]
    if (!last || last.role !== 'user' || last.content.trim() === '') {
      throw new Error('bot_chat: 最后一条必须是非空 user 消息')
    }
    const persona = mockState.profileConfig.persona
    const reply: BotChatReply = {
      text: `${persona?.name ? `我是${persona.name}。` : ''}（mock）收到：${last.content.trim()}`,
      model: 'mock-chat',
      promptTokens: last.content.length,
      completionTokens: 12,
      source: 'model',
      context: null,
    }
    return reply
  },

  'bot.session-list': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_session_list: 未知 bot（${command.botId}）`)
    return [...mockState.botSessions]
      .sort((left, right) => right.updatedAt - left.updatedAt)
      .map(mockSessionSummary)
  },

  'bot.session-create': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_session_create: 未知 bot（${command.botId}）`)
    const title = command.title?.trim() || '新对话'
    if (title.length > 60) throw new Error('bot_session_create: 标题最多 60 个字符')
    // 浏览器 mock 没有真实角色卡；不内置示例开场白，新建就是空会话。
    const session = sessionView([], title, Date.now())
    mockState.botSessions.push(session)
    return { ...session, turns: [] }
  },

  'bot.session-get': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_session_get: 未知 bot（${command.botId}）`)
    return findMockSession(command.sessionId)
  },

  'bot.session-chat': async (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_session_chat: 未知 bot（${command.botId}）`)
    const text = command.text.trim()
    if (text.length === 0) throw new Error('bot_session_chat: 消息正文不能为空')
    const session = findMockSession(command.sessionId)
    const reply = pushMockExchange(session, text)
    // 浏览器预览没有真实 SSE，用同一事件契约分片回放，确保流式 UI 能验收。
    for (const chunk of reply.text.match(/.{1,6}/gu) ?? []) {
      await new Promise((resolve) => globalThis.setTimeout(resolve, 8))
      emitMockEvent({
        type: 'bot.chat.delta',
        botId: command.botId,
        sessionId: command.sessionId,
        text: chunk,
      })
    }
    return { session, reply } satisfies BotSessionReply
  },

  'bot.session-regenerate': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_session_regenerate: 未知 bot（${command.botId}）`)
    const session = findMockSession(command.sessionId)
    const last = session.turns.at(-1)
    const user = session.turns.at(-2)
    if (!last || last.role !== 'assistant' || !user || user.role !== 'user') {
      throw new Error('bot_session_regenerate: 最后一条必须是 assistant，且前面有用户消息')
    }
    const reply = mockSessionReply(user.content)
    const assistant: BotSessionTurn = {
      role: 'assistant',
      content: reply.text,
      at: Date.now(),
      model: reply.model,
      promptTokens: reply.promptTokens,
      completionTokens: reply.completionTokens,
      source: reply.source,
      senderId: null,
    }
    session.turns[session.turns.length - 1] = assistant
    session.updatedAt = assistant.at
    session.lastPreview = assistant.content.slice(0, 80)
    return { session, reply } satisfies BotSessionReply
  },

  'bot.session-rename': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_session_rename: 未知 bot（${command.botId}）`)
    const title = command.title.trim()
    if (title.length === 0 || title.length > 60) {
      throw new Error('bot_session_rename: 标题长度必须为 1..=60')
    }
    const session = findMockSession(command.sessionId)
    session.title = title
    session.updatedAt = Date.now()
    return mockSessionSummary(session)
  },

  'bot.session-delete': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_session_delete: 未知 bot（${command.botId}）`)
    const index = mockState.botSessions.findIndex((item) => item.id === command.sessionId)
    if (index < 0) return { deleted: false }
    mockState.botSessions.splice(index, 1)
    return { deleted: true }
  },

  'bot.secret-set': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_secret_set: 未知 bot（${command.botId}）`)
    const key = command.apiKey.trim()
    if (key.length === 0) {
      mockState.botApiKeyPresent = false
      mockState.botApiKeyStorage = 'missing'
    } else {
      mockState.botApiKeyPresent = true
      // 浏览器没有 DPAPI；如实模拟“明文文件”这一档。
      mockState.botApiKeyStorage = 'file'
    }
    return mockBotSecretStatus()
  },

  'bot.secret-status': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_secret_status: 未知 bot（${command.botId}）`)
    return mockBotSecretStatus()
  },

  'bot.model-test': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_model_test: 未知 bot（${command.botId}）`)
    return mockBotModelTest()
  },

  'bot.profile-set': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_profile_set: 未知 bot（${command.botId}）`)
    if (command.baseHash !== undefined && command.baseHash !== null && command.baseHash !== mockState.botsHash) {
      throw new Error('bot_profile_set: bots.json 已被外部改动（baseHash 不匹配）')
    }
    mockState.profileConfig = command.profile
    mockState.personaSource = 'bots'
    mockState.botsHash = `mock-bots-${Date.now()}`
    return mockBotProfile()
  },

  'bot.create': createOrUpdateBot,
  'bot.update': createOrUpdateBot,
  bot_autostart_set: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_autostart_set: 未知 bot（${command.botId}）`)
    if (command.baseHash !== undefined && command.baseHash !== null && command.baseHash !== mockState.botsHash) {
      throw new Error('bot_autostart_set: bots.json 已被外部改动（baseHash 不匹配）')
    }
    mockState.botAutostart = command.autostart
    mockState.botsHash = `mock-bots-${Date.now()}`
    return mockBotProfile()
  },

  'bot.delete': (command) => {
    if (command.botId !== BOT_ID) throw new Error('bot_delete: 未知 bot')
    throw new Error('bot_delete: 演示后端只有这一个 bot，不能删除')
  },

  'bot.persona-set': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_persona_set: 未知 bot（${command.botId}）`)
    if (command.persona.name.trim().length === 0) throw new Error('bot_persona_set: 人设名不能为空')
    if (command.baseHash !== undefined && command.baseHash !== null && command.baseHash !== mockState.manifestHash) {
      throw new Error('bot_persona_set: hbot.json 已被外部改动（baseHash 不匹配）')
    }
    mockState.persona = command.persona
    mockState.profileConfig = { ...mockState.profileConfig, persona: command.persona }
    mockState.personaSource = 'project'
    mockState.manifestHash = `mock-manifest-${Date.now()}`
    return mockBotProfile()
  },

  host_process: () => mockHostProcess(),

  adapter_list: () => {
    const runtime = mockBotRuntime()
    const running = runtime.status === 'running' || runtime.status === 'degraded'
    return [
      {
        botId: BOT_ID,
        name: BOT_NAME,
        platform: BOT_PLATFORM,
        connected: running,
        detail: running ? 'mock 适配器已订阅' : '未启动：本进程没有活的适配器实例',
        endpoint: null,
        connections: null,
        lastActivityAgeSec: running ? 12 : null,
        connectLatencyMs: null,
        heartbeatRttMs: null,
      },
    ]
  },

  // 启停只回"命令已接受"（真机 `data: null`），运行态由 `bot.status` 事件推进；
  // mock 在这里改内部状态**并补推一条 `bot.status`**：真机核心启停后总会推它，
  // 少了这条，浏览器里的状态栏/试跑面板会永远停在 stopped。
  'bot.start': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_start: 未知 bot（${command.botId}）`)
    setMockStatus('running')
    queueMicrotask(() => {
      emitMockEvent({ type: 'bot.status', botId: BOT_ID, status: 'running', error: null })
      emitMockEvent({ type: 'bot.runtime', runtime: mockBotRuntime() })
    })
    return null
  },

  'bot.stop': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_stop: 未知 bot（${command.botId}）`)
    setMockStatus('stopped')
    queueMicrotask(() => {
      emitMockEvent({ type: 'bot.status', botId: BOT_ID, status: 'stopped', error: null })
      emitMockEvent({ type: 'bot.runtime', runtime: mockBotRuntime() })
    })
    return null
  },

  // 本地平台的会话是固定的（见 `MOCK_CONVERSATION`）：真机上这条命令查的是适配器
  // 登记过的会话表，空数组是合法结果（还没登记过任何会话）。
  bot_conversations: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_conversations: 未知 bot（${command.botId}）`)
    return [MOCK_CONVERSATION]
  },

  bot_features: (command) => mockListFeatures(command.botId, command.conversationId),

  project_features: () => mockListProjectFeatures(),

  bot_feature_set: (command) =>
    mockSetFeature(
      command.botId,
      command.conversationId,
      command.featureId,
      command.enabled,
      command.config,
    ),

  bot_feature_reset: (command) =>
    mockResetFeature(command.botId, command.conversationId, command.featureId),

  bot_feature_defaults: (command) => mockListFeatureDefaults(command.botId),

  bot_feature_default_set: (command) =>
    mockSetFeatureDefault(
      command.botId,
      command.featureId,
      command.enabled,
      command.config,
    ),

  bot_feature_default_reset: (command) =>
    mockResetFeatureDefault(command.botId, command.featureId),

  // 真实账本的演示数据：一进一出，时间升序。和真机一样，空数组合法，outbound
  // 只代表已入队；送达状态仍在 `bot_runtime` 的 outboxSent/outboxFailed。
  bot_history: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_history: 未知 bot（${command.botId}）`)
    if (command.conversationId !== MOCK_CONVERSATION.conversationId) {
      throw new Error(`bot_history: 会话不存在（${command.conversationId}）`)
    }
    return MOCK_BOT_HISTORY.slice(-Math.max(0, command.limit))
  },

  // 试跑的核心：把注入的文本逐行回显成 `[reply] ` 日志，并照真机顺序推 `run.log` 事件。
  // 事件用 `queueMicrotask` 送出，保证它在 `dispatch` 的 Promise 结算之后到达
  // （与 `search.start` 同一个理由：run-store 先拿到"命令成功"，再收日志）。
  bot_inject: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_inject: 未知 bot（${command.botId}）`)
    // 只认内部 UUID：把 `externalId`（`local:default`）传进来必须被拒 —— 真机是
    // `get_conversation` 查不到 → -32001，UI 若拿错字段，mock 不该替它兜住。
    if (command.conversationId !== MOCK_CONVERSATION.conversationId) {
      throw new Error(`bot_inject: 会话不存在（${command.conversationId}）`)
    }
    if (mockState.status !== 'running') {
      // 真机上注入一个没在跑的 bot 是拒绝而不是静默丢弃（试跑面板会把它显示成错误）。
      throw new Error('bot_inject: bot 未在运行（先点「开始试跑」）')
    }
    const lines = injectedReplyLines(command.text)
    if (lines.length === 0) throw new Error('bot_inject: text 不能为空')
    const at = Date.now()
    const rows = lines.map((line, index) => ({
      botId: command.botId,
      at: at + index,
      level: 'info' as const,
      line,
      source: 'bot',
    }))
    mockRunLogs.push(...rows)
    if (mockRunLogs.length > MOCK_RUN_LOG_LIMIT) {
      mockRunLogs.splice(0, mockRunLogs.length - MOCK_RUN_LOG_LIMIT)
    }
    queueMicrotask(() => {
      for (const row of rows) {
        emitMockEvent({
          type: 'run.log',
          botId: row.botId,
          level: row.level,
          line: row.line,
          at: row.at,
        })
      }
    })
    return null
  },

  // 作业与等待：mock 只有演示数据（没有作业引擎），所以这里回固定几条。
  // 未知 bot 一律抛错，与 `bot_conversations` 同一条纪律：界面拿错 ID 时不该看到数据。
  bot_jobs: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_jobs: 未知 bot（${command.botId}）`)
    return command.limit > 0 ? MOCK_JOBS.slice(0, command.limit) : MOCK_JOBS
  },

  bot_job_retry: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_job_retry: 未知 bot（${command.botId}）`)
    const job = MOCK_JOBS.find((item) => item.id === command.jobId)
    if (!job) throw new Error(`bot_job_retry: 未知作业（${command.jobId}）`)
    if (job.state !== 'failed' && job.state !== 'cancelled') {
      throw new Error(`bot_job_retry: 作业当前状态是 ${job.state}，不能重试`)
    }
    job.state = 'pending'
    job.attempts = 0
    job.nextAt = Date.now()
    job.lastError = null
    return { ...job }
  },

  bot_job_cancel: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_job_cancel: 未知 bot（${command.botId}）`)
    const job = MOCK_JOBS.find((item) => item.id === command.jobId)
    if (!job) throw new Error(`bot_job_cancel: 未知作业（${command.jobId}）`)
    if (job.state !== 'pending') {
      throw new Error(`bot_job_cancel: 作业当前状态是 ${job.state}，不能取消`)
    }
    job.state = 'cancelled'
    return { ...job }
  },

  bot_waits: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_waits: 未知 bot（${command.botId}）`)
    return command.limit > 0 ? MOCK_WAITS.slice(0, command.limit) : MOCK_WAITS
  },

  bot_tickets: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_tickets: 未知 bot（${command.botId}）`)
    return command.limit > 0 ? MOCK_TICKETS.slice(0, command.limit) : MOCK_TICKETS
  },

  bot_ticket_set_status: (command) => {
    if (command.botId !== BOT_ID) {
      throw new Error(`bot_ticket_set_status: 未知 bot（${command.botId}）`)
    }
    if (!['open', 'closed', 'cancelled'].includes(command.status)) {
      throw new Error(`bot_ticket_set_status: 未知状态（${command.status}）`)
    }
    const ticket = MOCK_TICKETS.find((item) => item.id === command.ticketId)
    if (!ticket) throw new Error(`bot_ticket_set_status: 未知工单（${command.ticketId}）`)
    if (ticket.status !== command.expectedStatus) {
      throw new Error(
        `bot_ticket_set_status: 工单状态已经变成 ${ticket.status}，请刷新后再操作`,
      )
    }
    if (ticket.status === command.status) {
      throw new Error('bot_ticket_set_status: 新状态与旧状态相同')
    }
    ticket.status = command.status
    return { ...ticket }
  },

  bot_player_clear_sessions: (command) => {
    if (command.botId !== BOT_ID) {
      throw new Error(`bot_player_clear_sessions: 未知 bot（${command.botId}）`)
    }
    if (command.keys.length === 0 || command.keys.length > 128) {
      throw new Error('bot_player_clear_sessions: keys 必须为 1..=128 条')
    }
    const suffix = `:${command.senderId}`
    let cleared = 0
    for (const key of new Set(command.keys)) {
      if (
        !key.startsWith('rpg:session:') ||
        !key.endsWith(suffix) ||
        !MOCK_RPG_SESSION_KEYS.has(key)
      ) {
        throw new Error(`bot_player_clear_sessions: 不是该玩家的演示对局（${key}）`)
      }
      if (!clearedMockRpgSessions.has(key)) {
        clearedMockRpgSessions.add(key)
        cleared += 1
      }
    }
    return { cleared }
  },

  // 浏览器预览没有真实 bot_kv；给两条 RPG 演示档，形状与 qq-community-test 的
  // rpg:profile / rpg:session 一致，方便检查排行榜和详情面板。
  bot_kv_list: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_kv_list: 未知 bot（${command.botId}）`)
    if (command.prefix.trim().length === 0) throw new Error('bot_kv_list: prefix 不能为空')
    const now = Date.now()
    const entries = [
      {
        key: 'rpg:profile:demo-ranger',
        valueJson: JSON.stringify({
          version: 1,
          name: '雾林游侠',
          classId: 'ranger',
          level: 4,
          exp: 36,
          hp: 18,
          maxHp: 20,
          mp: 5,
          maxMp: 6,
          atk: 7,
          def: 3,
          gold: 88,
          potions: 2,
          weapon: '榆木长弓',
          forestKills: 2,
          caveKills: 1,
          bossDefeated: false,
          defeated: false,
          createdAt: now - 86_400_000 * 9,
          updatedAt: now - 3_600_000,
        }),
        updatedAt: now - 3_600_000,
        expiresAt: null,
      },
      {
        key: 'rpg:session:demo-conversation:demo-ranger',
        valueJson: JSON.stringify({
          version: 1,
          scene: 'cave',
          battle: {
            enemyId: 'bat',
            hp: 4,
            maxHp: 10,
            round: 2,
            log: '洞穴毒蝠扑下来，你侧身躲开。',
          },
          lastMessageId: 'demo-message-1',
          lastAction: 'attack',
          lastActionAt: now - 3_600_000,
        }),
        updatedAt: now - 3_600_000,
        expiresAt: now + 21_600_000,
      },
      {
        key: 'rpg:profile:demo-mage',
        valueJson: JSON.stringify({
          version: 1,
          name: '灰烬法师',
          classId: 'mage',
          level: 3,
          exp: 24,
          hp: 12,
          maxHp: 18,
          mp: 7,
          maxMp: 10,
          atk: 5,
          def: 2,
          gold: 42,
          potions: 1,
          weapon: '焦木法杖',
          forestKills: 1,
          caveKills: 0,
          bossDefeated: false,
          defeated: false,
          createdAt: now - 86_400_000 * 5,
          updatedAt: now - 7_200_000,
        }),
        updatedAt: now - 7_200_000,
        expiresAt: null,
      },
    ]
    const matched = entries.filter(
      (entry) =>
        entry.key.startsWith(command.prefix) && !clearedMockRpgSessions.has(entry.key),
    )
    return {
      entries: command.limit > 0 ? matched.slice(0, command.limit) : matched,
      truncated: false,
    }
  },

  // 巡检快照：与真机同口径的只读聚合，数据来自同一个 mockState.status / mockRunLogs。
  inspection_snapshot: () => mockInspectionSnapshot(),
  inspection_settings_get: () => mockInspectionSettings(),
  inspection_settings_set: (command) =>
    mockSetInspectionSettings(command.patch, command.baseHash ?? null),

  // 工坊项目聚合：mock 的项目只有一套演示文件，所以这里从同一份 FILES / bot 状态拼。
  studio_project: () => mockStudioProject(),

  studio_surface_set: (command) => {
    mockState.surface = command.surface
    mockState.studioRevision += 1
    return { surface: mockState.surface, studioHash: `mock-studio-${mockState.surface}-${mockState.studioRevision}` }
  },

  studio_project_set: (command) => mockSetStudioProject(command),

  platform_catalog: () => mockPlatformCatalog(),

  knowledge_search: (command) => mockKnowledgeSearch(command.botId, command.query, command.limit),

  evaluation_cases_read: () => ({ ...mockEvaluationCases, cases: [...mockEvaluationCases.cases] }),

  evaluation_cases_save: (command) => {
    mockEvaluationCases = {
      path: '.hbot/eval/cases.json',
      cases: command.cases.map((item) => ({ ...item, expect: [...item.expect] })),
      hash: `mock-eval-${mockEvaluationCases.cases.length + 1}-${command.cases.length}`,
    }
    return { ...mockEvaluationCases, cases: [...mockEvaluationCases.cases] }
  },

  evaluation_run: (command) => {
    // 浏览器 mock 没有真实的评试用例文件；返回空报告而不是按序号造通过率。
    return {
      botId: command.botId,
      total: 0,
      passed: 0,
      failed: 0,
      cases: [],
    }
  },

  agent_run_ledger: () => ({ entries: [], scanned: 0 }),

  agent_tool_list: () => ({
    tools: [
      ...['read_file', 'write_file', 'edit_file', 'list_dir', 'create_dir', 'search', 'run_command', 'http_fetch', 'read_screen', 'operate_screen', 'read_log_tail'].map(
        (name) => ({
          name,
          source: 'builtin',
          description: `内置工具 ${name}（mock 只给名字）`,
          risk: ['read_file', 'list_dir', 'search', 'read_screen'].includes(name)
            ? 'read'
            : 'write',
        }),
      ),
      ...mockPlugins
        .filter((plugin) => plugin.enabled && plugin.valid)
        .flatMap((plugin) =>
          plugin.tools.map((tool) => ({
            name: `plugin__${plugin.id}__${tool.id}`,
            source: 'plugin',
            description: tool.description,
            risk: tool.risk,
          })),
        ),
    ],
    note: '浏览器 mock：内置工具按名字列出；真机按本轮 SandboxConfig 与插件目录装配。',
  }),

  plugin_list: () =>
    mockPlugins.map((plugin) => ({ ...plugin, tools: plugin.tools.map((tool) => ({ ...tool })) })),

  plugin_catalog: () =>
    mockPluginCatalog.map((entry) => ({
      ...entry,
      installed: mockPlugins.some((plugin) => plugin.id === entry.id),
    })),

  plugin_install: (command) => {
    if (mockPlugins.some((plugin) => plugin.id === command.pluginId)) {
      throw new Error(`plugin_install: 已安装（${command.pluginId}）`)
    }
    const entry = mockPluginCatalog.find((item) => item.id === command.pluginId)
    if (entry === undefined) throw new Error(`plugin_install: 目录里没有（${command.pluginId}）`)
    const installed: PluginView = {
      id: entry.id,
      name: entry.name,
      version: entry.version,
      description: entry.description,
      enabled: true,
      valid: true,
      error: null,
      tools: [],
      dir: `.hbot/plugins/${entry.id}`,
    }
    mockPlugins.push(installed)
    return installed
  },

  plugin_uninstall: (command) => {
    const index = mockPlugins.findIndex((plugin) => plugin.id === command.pluginId)
    if (index >= 0) mockPlugins.splice(index, 1)
    return null
  },

  plugin_set_enabled: (command) => {
    const plugin = mockFindPlugin(command.pluginId)
    plugin.enabled = command.enabled
    return { ...plugin, tools: plugin.tools.map((tool) => ({ ...tool })) }
  },

  plugin_invoke_tool: (command) =>
    mockInvokePluginTool(command.pluginId, command.toolId, command.args ?? {}),

  release_list: () => [...mockReleases],

  bot_process_model: () => mockBotProcess(),

  bot_process_mode_set: (command) => {
    if (command.mode !== 'project' && command.mode !== 'bot') {
      throw new Error(`bot_process_mode_set: 未知模式（${command.mode}）`)
    }
    if (command.mode === 'bot' && mockBotCount() !== 1) {
      throw new Error(`bot_process_mode_set: bot 模式要求恰好一个 Bot，当前 ${mockBotCount()} 个`)
    }
    mockState.processMode = command.mode
    return mockBotProcess()
  },

  release_publish: () => mockPublishRelease(),

  release_rollback: (command) => mockRollbackRelease(command.version),

  release_deploy: (command) => {
    if (mockState.status === 'running') throw new Error('release_deploy: 先停止 Bot 再部署')
    const release = mockReleases.find((item) => item.version === command.version)
    if (release === undefined) throw new Error(`release_deploy: 版本不存在（${command.version}）`)
    let target: URL
    try {
      target = new URL(command.target)
    } catch {
      throw new Error(`release_deploy: 目标不是合法 URL（${command.target}）`)
    }
    const loopback = ['localhost', '127.0.0.1', '[::1]'].includes(target.hostname)
    if (target.protocol !== 'https:' && !(target.protocol === 'http:' && loopback)) {
      throw new Error('release_deploy: 只有回环地址允许 http，其它目标必须 https')
    }
    const result: DeployResult = {
      version: release.version,
      target: target.toString(),
      status: 200,
      fileCount: release.fileCount,
      sizeBytes: release.sizeBytes,
      artifactHash: release.artifactHash,
      durationMs: 1,
    }
    return result
  },

  inspection_alert_set: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`inspection_alert_set: 未知 bot（${command.botId}）`)
    const now = Date.now()
    if (command.action === 'ack') {
      mockState.alertAckedAt = now
      mockState.alertSilencedUntil = null
    } else if (command.action === 'silence') {
      const minutes = command.silenceMinutes ?? 0
      if (minutes < 1 || minutes > 1440) throw new Error(`silenceMinutes=${minutes} 超出范围（1–1440）`)
      mockState.alertSilencedUntil = now + minutes * 60_000
    } else {
      mockState.alertAckedAt = null
      mockState.alertSilencedUntil = null
    }
    mockState.alertUpdatedAt = now
    return null
  },

  // 宿主设置：mock 只改内存，形状与真机的安全投影一致。校验照核心的写路径来，
  // 免得浏览器里“非法值也能保存”给出一份与真机相反的体验。
  settings_get: () => ({ ...mockState.hostSettings }),

  // 本地最小指标集：与真机同形状的只读演示值（mock 不维护第二张指标表）。
  metrics_summary: () => mockMetricsSummary(),
  metrics_timeline: (command) => mockMetricsTimeline(command.hours),
  app_info: () => mockAppInfo(),

  settings_set: (command) => {
    const patch = command.settings
    const next = { ...mockState.hostSettings }
    if (patch.baseUrl !== null) {
      const value = patch.baseUrl.trim().replace(/\/+$/, '')
      if (!/^https?:\/\//.test(value)) throw new Error(`baseUrl 必须是 http(s) 地址，当前是 \`${patch.baseUrl}\``)
      next.baseUrl = value
    }
    if (patch.model !== null) {
      const value = patch.model.trim()
      if (!value) throw new Error('model 不能为空')
      next.model = value
    }
    if (patch.provider !== null) {
      if (patch.provider !== 'openai' && patch.provider !== 'anthropic') {
        throw new Error(`provider 只能是 openai / anthropic，当前是 \`${patch.provider}\``)
      }
      next.provider = patch.provider
    }
    if (patch.maxSteps !== null) {
      if (patch.maxSteps <= 0) throw new Error('maxSteps 必须大于 0')
      next.maxSteps = patch.maxSteps
    }
    if (patch.promptPricePerMillion !== null) {
      if (!Number.isFinite(patch.promptPricePerMillion) || patch.promptPricePerMillion < 0) {
        throw new Error('promptPricePerMillion 必须是大于等于 0 的有限数字')
      }
      next.promptPricePerMillion = patch.promptPricePerMillion
    }
    if (patch.completionPricePerMillion !== null) {
      if (!Number.isFinite(patch.completionPricePerMillion) || patch.completionPricePerMillion < 0) {
        throw new Error('completionPricePerMillion 必须是大于等于 0 的有限数字')
      }
      next.completionPricePerMillion = patch.completionPricePerMillion
    }
    if (patch.sandbox !== null) {
      if (!['read_only', 'workspace_write', 'danger'].includes(patch.sandbox)) {
        throw new Error(`sandbox 只能是 read_only / workspace_write / danger，当前是 \`${patch.sandbox}\``)
      }
      next.sandbox = patch.sandbox
    }
    if (patch.allowedPrograms !== null) {
      const programs = Array.from(new Set(patch.allowedPrograms.map((item) => item.trim()).filter(Boolean)))
      const interpreter = programs.find((name) => ['cmd', 'cmd.exe', 'powershell', 'pwsh', 'sh', 'bash', 'node', 'python'].includes(name.toLowerCase()))
      if (interpreter) throw new Error(`白名单不能包含解释器/外壳程序：${interpreter}`)
      next.allowedPrograms = programs
    }
    // 与核心一致：空串清除，非空写入。浏览器没有系统密钥保护，非空时来源是
    // `file`（真机 Windows 会是 `dpapi`）；mock 不存密钥值。
    if (patch.apiKey !== null) {
      next.apiKeyPresent = patch.apiKey.trim().length > 0
      next.apiKeyStorage = next.apiKeyPresent ? 'file' : 'missing'
    }
    mockState.hostSettings = next
    return { ...mockState.hostSettings }
  },

  // mock 没有 SQLite：只回本进程里试跑过的那批 run log（真机按 bot 过滤查数据库）。
  'logs.tail': (command) => {
    const rows =
      command.botId === null
        ? mockRunLogs
        : mockRunLogs.filter((row) => row.botId === command.botId)
    const tail = command.limit > 0 ? rows.slice(-command.limit) : rows
    return tail.map((row) => ({
      at: row.at,
      level: row.level,
      line: row.line,
      source: row.source,
    }))
  },

  'agent.send': (command) => {
    const sessionId = command.sessionId ?? MOCK_SESSION_ID
    // mock 没有真实模型：按新契约发一轮 running → 一条明确标注的占位 delta → finished，
    // 让“回合只由 agent.turn 收口”在浏览器里也能走完，而不是永远卡在“运行中…”。
    setTimeout(() => {
      emitMockEvent({ type: 'agent.turn', sessionId, state: 'running', error: null })
      emitMockEvent({
        type: 'agent.delta',
        sessionId,
        text: '（浏览器 mock 没有真实模型；这条只是占位回复。）',
      })
      emitMockEvent({ type: 'agent.turn', sessionId, state: 'finished', error: null })
    }, 0)
    return { sessionId }
  },

  'agent.cancel': voidHandler,
  'agent.approve': voidHandler,
  agent_session_delete: voidHandler,
  'edit.apply': voidHandler,
  'edit.reject': voidHandler,

  agent_sessions: () =>
    // 浏览器 mock 没有持久化目录：返回空列表（合法结果），不伪造历史会话。
    [],

  agent_sessions_page: () =>
    // 同上：分页也返回空页；游标由真桌面端的会话文件提供。
    [],

  agent_sessions_prune: (command) =>
    // 预演默认 true；mock 没有文件可删，返回 0 候选。
    ({
      dryRun: command.dryRun ?? true,
      candidates: 0,
      removed: [],
      skippedBusy: 0,
    }),

  agent_session_load: (command) => {
    throw new Error(
      `agent_session_load: 浏览器 mock 没有持久化会话（${command.sessionId}，-32001）`,
    )
  },

  'debug.set-breakpoints': (command) => {
    // 全量覆盖：空数组 = 移除该文件（与核心 `Breakpoints::set` 一致）。
    // 条件原样记下（`null` = 无条件），mock 不求值任何表达式。
    mockBreakpoints.set(command.file, command.breakpoints.map((entry) => ({ ...entry })))
    return null
  },

  'debug.resume': voidHandler,
  'debug.step': voidHandler,

  // 设备能力：状态与授权有 `data`，撤销与请求只回 null（docs/09 §8.1）。
  // 真机的这四条目前还是桩（`crates/hbot-rpc/src/app/handlers/device.rs`），
  // 但**形状**已经冻结，所以 mock 按最终契约实现，前端测试才有东西可测。
  deviceStatus: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`device_status: 未知 bot（${command.botId}）`)
    return mockDeviceStatus(command.botId)
  },

  deviceGrant: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`device_grant: 未知 bot（${command.botId}）`)
    // 空列表 = 全拒而不是"无限制"：在这里拒绝，前端才不会以为空数组是放行。
    if (command.allowedApps.length === 0) {
      throw new Error('device_grant: allowedApps 不能为空（空数组等于全拒，-32002）')
    }
    const minutes = command.minutes ?? MOCK_DEVICE_DEFAULT_MINUTES
    if (!Number.isInteger(minutes) || minutes <= 0 || minutes > MOCK_DEVICE_MAX_MINUTES) {
      throw new Error(`device_grant: minutes 必须在 1..30 之间（收到 ${minutes}，-32002）`)
    }
    const grantedAt = Date.now()
    mockState.device = {
      botId: command.botId,
      sessionId: MOCK_DEVICE_SESSION_ID,
      state: 'active',
      sub: [...command.sub],
      allowedApps: [...command.allowedApps],
      grantedAt,
      deadline: grantedAt + minutes * 60_000,
    }
    return mockDeviceStatus(command.botId)
  },

  deviceRevoke: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`device_revoke: 未知 bot（${command.botId}）`)
    // 幂等：没有会话时也回成功（核心 `device_revoke` 同语义）。
    mockState.device = null
    return null
  },

  deviceRequest: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`device_request: 未知 bot（${command.botId}）`)
    // mock 不自动放行、也不假造 `device.request` 事件：请求必须由人点「允许」。
    return null
  },

  // 宿主设置：get 读回内存里那份，set 校验后**真的覆盖**它（见 `checkedMockDeviceSettings`）。
  // 不额外推 `device.settings` 事件，理由与 `device.status` 同一条（上面的 mock 纪律）：
  // 保存成功已经把生效值回给了调用方，前端不该靠"mock 恰好推了事件"才正确。
  deviceSettingsGet: () => cloneMockDeviceSettings(mockState.deviceSettings),

  deviceSettingsSet: (command) => {
    mockState.deviceSettings = checkedMockDeviceSettings(command.settings)
    return cloneMockDeviceSettings(mockState.deviceSettings)
  },

  // 打开项目：核心规范化路径并切换 workspace（`system.rs` 的 `project_open`）。
  // mock 只有一条演示项目，所以任何路径都登记到这同一张表上——`TREE` / `FILES`
  // 就是它的内容，于是"打开项目之后树不是空的"在浏览器里也成立。
  'project.open': (command) => {
    const path = normalizeMockProjectPath(command.path)
    if (!mockProjects.has(path)) {
      mockProjects.set(path, { path, name: projectNameOf(path), entry: 'src/main.ts' })
    }
    return { path }
  },

  // 新建项目：核心会 scaffold 目录并回 `ProjectSummary`；mock 不写盘，只登记 + 回摘要。
  // "已登记同路径"照核心回 -32003（目录非空那条也算它）。
  'project.create': (command) => {
    const path = normalizeMockProjectPath(command.path)
    const name = command.name.trim()
    if (name.length === 0) throw new Error('project_create: name 不能为空')
    if (command.template && command.preset) {
      throw new Error('project_create: template 与 preset 只能二选一（-32002）')
    }
    if (mockProjects.has(path)) {
      throw new Error(`project_create: 该路径已登记为项目（${path}，-32003）`)
    }
    mockProjects.set(path, { path, name, entry: 'src/main.ts' })
    return { path, name, entry: 'src/main.ts' }
  },

  // 连接远程 runtime：mock 不建真连接，只回连接键，让 UI 能走通“切换项目”的状态路径。
  'project.connect_remote': (command) => {
    const url = command.url.trim()
    if (url.length === 0) throw new Error('project_connect_remote: url 不能为空（-32002）')
    if (command.token.trim().length === 0) {
      throw new Error('project_connect_remote: token 不能为空（-32002）')
    }
    return { path: `remote://${url}` }
  },

  // 目录浏览：宿主级、不碰 `mockProjects`（选项目的时候还没有项目）。
  'dir.list': (command) => mockDirListing(command.path),

  // 回放：不联网、不写库，一次回整份对账报告（没有事件可等）。
  // botId 照 device 系列同样校验：拿空串/别的 bot 去回放，等于对着不存在的 bot 跑一遍历史。
  replay_run: (command) => {
    if (command.botId.length === 0) throw new Error('replay_run: botId 不能为空（-32002）')
    if (command.botId !== BOT_ID) throw new Error(`replay_run: 未知 bot（${command.botId}）`)
    return mockReplayReport(command.botId, command.from, command.limit)
  },

  // 夹具：写一份、再读一份（见上面那节）。两条命令的路径守卫都与核心同一套
  // （项目内 + `.json`），所以越界路径在 mock 里也会被拒 —— 前端测试才测得到错误分支。
  replaySaveFixture: (command) =>
    mockSaveFixture(command.botId, command.from, command.limit, command.path),

  fixtureRun: (command) => mockRunFixture(command.botId, command.path),
} satisfies MockHandlers

/** mock 分发：与 `dispatch()` 的返回类型一致，由 ipc.ts 收窄。 */
export async function mockDispatch(command: Command): Promise<CommandOutputs[CommandType]> {
  const handler = MOCK_HANDLERS[command.type] as
    | ((command: Command) => CommandOutputs[CommandType] | Promise<CommandOutputs[CommandType]>)
    | undefined
  // 类型上 `MOCK_HANDLERS` 已覆盖全部命令；这条只在外部把非法对象传进 dispatch 时兜底，
  // 保持旧 switch 的 `default` 语义（明确报“未实现”，而不是 TypeError: not a function）。
  if (handler === undefined) throw new Error(`未实现的命令：${JSON.stringify(command)}`)
  return await handler(command)
}

