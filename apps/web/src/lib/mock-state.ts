/**
 * 浏览器 mock 的内存状态、演示数据与读模型。
 *
 * 命令分发和 111 条 handler 在 `ipc-mock.ts`；这里不 import 任何 handler，避免状态
 * 与命令实现互相牵扯。行为口径仍与真实核心对齐：路径守卫（项目内、不写 `hbot.d.ts`、
 * 不写 `.hbot/`）、版本号单调递增、搜索（`search_start` 回 `data: null`、命中走
 * `file.search` 事件、`column` 恒 1、`text` 是整行）、`bot.list` / `agent.send` 的
 * 返回形状（含会话 ID）。真实实现见 `crates/hbot-workspace` 与
 * `crates/hbot-rpc/src/app/handlers/`。
 *
 * 这里没有 `hbot://event` 通道，所以自带一条**内存事件总线**（`subscribeMockEvents` /
 * `emitMockEvent`）：`ipc.ts` 的 `onEvent` 在非 Tauri 分支订阅它，否则搜索面板在唯一
 * 能跑的模式下永远是空的。目前走这条总线的事件有两条：`file.search`（搜索）与
 * `run.log`（本地平台试跑的回复，`bot_inject` 之后按 `[reply] ` 前缀逐行推）。
 * `bot.status` 仍靠 `bot.list` 的返回值播种（与真机路径一致：UI 不自己编运行态）。
 *
 * 取消语义也照核心来：`search_cancel` 之后那条还没送出的事件**不再发**，也不补一条
 * "假结果"（`crates/hbot-rpc/src/app/handlers/files.rs` 的 `search` 在 cancelled 时直接返回）。
 */

import type {
  BotConnectionView,
  BotHistoryMessage,
  BotModelTestView,
  BotPersona,
  BotProcessView,
  BotProfileConfig,
  BotProfileView,
  BotRoleplayView,
  BotSecretStatusView,
  BotSessionView,
  DebugBreakpoint,
  DeviceSettings,
  DeviceStatus,
  DirEntry,
  DirListing,
  FeatureDefaultView,
  FeatureView,
  FixtureRunReport,
  HostProcessView,
  HostSettingsView,
  AppInfo,
  MetricsTimeline,
  InspectionRecoveryView,
  InspectionSettingsPatch,
  InspectionSettingsView,
  InspectionSnapshot,
  JobView,
  MetricsSummary,
  PluginCatalogEntryView,
  PluginInvokeResult,
  PluginView,
  ProjectFeatureView,
  ReleaseView,
  ReplayEntry,
  ReplayReport,
  RunLog,
  SavedFixture,
  StudioArtifactItem,
  StudioCheckItem,
  StudioLimitItem,
  StudioPlanItem,
  StudioProjectView,
  TicketView,
  WaitView,
} from '../generated'
import type {
  BotRuntimeView,
  BotStatus,
  ConversationSummary,
  FileNode,
} from './ipc'
import { emitMockEvent } from './mock-events'

export { subscribeMockEvents } from './mock-events'

export const BOT_ID = 'demo-bot'
export const BOT_NAME = '演示 bot'
/**
 * mock 的 bot 平台是 `local`：试跑链路（`bot_inject` → `[reply] ` 日志）只有本地平台
 * 才有，换成真实平台名会让"注入之后不该联网"这条语义在浏览器里显得没有依据。
 */
export const BOT_PLATFORM = 'local'
/** mock 的会话 ID：真机上由核心的 `state.ids()` 分配。 */
export const MOCK_SESSION_ID = 'mock-session'

/**
 * mock 里记下的断点（`file -> { line, condition }`，与核心的 `Breakpoints` 同语义：
 * 全量覆盖、空集移除、`condition: null` 是无条件）。
 *
 * 只用来让"点了 gutter 之后命令确实发出去了"这件事在浏览器里可复现；mock **不伪造
 * `debug.paused`**（docs/06-ide.md §6.2 的暂停语义要真跑起来才有），所以调试面板在 mock
 * 下始终停在"未在调试"。想看暂停面板长什么样，用下面的 `simulateMockPause` 手动造一条
 * 事件（只给测试与手动调试，不该有产品代码调用它）。
 */
export const mockBreakpoints = new Map<string, DebugBreakpoint[]>()

/**
 * mock 的设备会话（与核心的 `device_sessions` 同字段语义，见
 * `docs/09-device-capability.md` §3）。`null` = 没有会话。
 *
 * 两条 mock 纪律（与 `debug.paused` 同口径）：
 * 1. **空 `allowedApps` 必须真的拒绝**：空数组在核心那边是"全拒"，mock 收下它会让前端
 *    以为"无限制"这条路走得通，而这正是界面必须显式写清的语义。
 * 2. **不伪造 `device.status` 事件**：真实核心在授权/撤销/到期后推事件，mock 只在命令
 *    返回值里回状态。少造一条假事件，前端就不会靠"mock 恰好推了"来通过测试 ——
 *    浏览器里撤销之后面板停在旧状态是**诚实的**，别补一条假的把它圆过去。
 */
export interface MockDeviceSession {
  botId: string
  sessionId: string
  state: string
  sub: string[]
  allowedApps: string[]
  grantedAt: number
  deadline: number
}

/** 真机上会话 ID 由核心的 `state.ids()` 分配；mock 用固定串（一台机只有一个设备）。 */
export const MOCK_DEVICE_SESSION_ID = 'mock-device-session'
export const MOCK_DEVICE_DEFAULT_MINUTES = 5
/** 契约上限：`device_grant` 的 `minutes` 超过 30 → `-32002`（docs/09 §8.1）。 */
export const MOCK_DEVICE_MAX_MINUTES = 30

/** 当前 bot 的设备状态快照；没有会话时 `state: 'none'`（与核心一致，不是 `null`）。 */
export function mockDeviceStatus(botId: string): DeviceStatus {
  const session = mockState.device
  if (session === null || session.botId !== botId) {
    return {
      botId,
      sessionId: null,
      state: 'none',
      sub: [],
      allowedApps: [],
      grantedAt: null,
      deadline: null,
      remainingMs: null,
    }
  }
  return {
    botId,
    sessionId: session.sessionId,
    state: session.state,
    sub: [...session.sub],
    allowedApps: [...session.allowedApps],
    grantedAt: session.grantedAt,
    deadline: session.deadline,
    // 与核心一样按"现在到 deadline"算；UI 拿它当倒计时起点。
    remainingMs: Math.max(session.deadline - Date.now(), 0),
  }
}

/**
 * mock 里那份**内存**宿主设置（真机在 `<data_dir>/device.json`）。
 *
 * 为什么要在 mock 里真的存一份而不是每次回同一个常量：`device_settings_set` 的语义是
 * "写进去，之后所有窗口读到的是新的那份"。回常量会让浏览器里的保存按钮看起来点了没反应，
 * 前端测试也就永远测不出"保存之后 get 能读回新值"。
 *
 * 只在这一处判断"什么算合法"，判据照抄 docs/09-device-capability.md §4.2：不认识的能力名、
 * `maxMinutes` 超 30、`defaultMinutes > maxMinutes`、动作上限 < 1 —— 都当场拒绝，
 * 与核心一样不"就近取一个合法值"。
 */
export const MOCK_DEVICE_CAPABILITIES = ['screen', 'ocr', 'input', 'window', 'clipboard'] as const

/** 复制一份设置：调用方拿到的数组不该与 mock 的"磁盘"共享引用。 */
export function cloneMockDeviceSettings(settings: DeviceSettings): DeviceSettings {
  return {
    ...settings,
    capabilities: [...settings.capabilities],
    allowedApps: [...settings.allowedApps],
  }
}

/** 校验用的硬上限：与 `MOCK_DEVICE_MAX_MINUTES` 同一个数（契约 30 分钟）。 */
export function checkedMockDeviceSettings(next: DeviceSettings): DeviceSettings {
  const unknown = next.capabilities.filter(
    (name) => !MOCK_DEVICE_CAPABILITIES.some((known) => known === name),
  )
  if (unknown.length > 0) {
    throw new Error(`device_settings_set: 不认识的能力（${unknown.join('、')}，-32002）`)
  }
  if (
    !Number.isInteger(next.maxMinutes) ||
    next.maxMinutes < 1 ||
    next.maxMinutes > MOCK_DEVICE_MAX_MINUTES
  ) {
    throw new Error(
      `device_settings_set: maxMinutes 必须在 1..30 之间（收到 ${next.maxMinutes}，-32002）`,
    )
  }
  if (!Number.isInteger(next.defaultMinutes) || next.defaultMinutes < 1) {
    throw new Error(
      `device_settings_set: defaultMinutes 必须是正整数（收到 ${next.defaultMinutes}，-32002）`,
    )
  }
  if (next.defaultMinutes > next.maxMinutes) {
    throw new Error(
      `device_settings_set: defaultMinutes 不能大于 maxMinutes（${next.defaultMinutes} > ${next.maxMinutes}，-32002）`,
    )
  }
  if (!Number.isInteger(next.maxActionsPerSession) || next.maxActionsPerSession < 1) {
    throw new Error(
      `device_settings_set: maxActionsPerSession 至少为 1（收到 ${next.maxActionsPerSession}，-32002）`,
    )
  }
  if (next.allowedApps.some((app) => app.trim().length === 0)) {
    throw new Error('device_settings_set: allowedApps 里不能有空字符串（-32002）')
  }
  // 存副本：调用方之后改自己那份数组不该影响 mock 的"磁盘"。
  return cloneMockDeviceSettings(next)
}

/** mock 的初始人设；状态对象和 profile 都引用这一份。 */
export const initialPersona: BotPersona = {
  name: BOT_NAME,
  title: '演示客服',
  summary: '把用户问题整理成可执行的下一步，不承诺做不到的事。',
  boundaries: ['不代替用户做付款操作'],
  channels: ['local'],
  tags: ['demo', 'support'],
  source: null,
}

/**
 * 内存后端的全部可变状态。
 *
 * 放在一个对象里，是为了让 `ipc-mock.ts` 的 111 条 handler 只依赖一个稳定入口：
 * 状态字段增删时不用在多个模块之间传一堆 getter/setter；测试也能直接读同一份。
 */
export const mockState = {
  status: 'stopped' as BotStatus,
  updatedAt: Date.now(),
  /** 本轮启动时刻；停止后为 `null`，对应真机"没有 supervisor 就没有 uptime"。 */
  startedAt: null as number | null,
  surface: 'workbench',
  /** 工坊元数据版本：每次写成功 +1，用来让 mock hash 变化并触发重读。 */
  studioRevision: 0,
  studioBrief: '',
  studioSuccess: '',
  studioVersion: '',
  studioChannels: [] as string[],
  studioLimits: [] as StudioLimitItem[],
  studioPolicy: '',
  studioPlan: [] as StudioPlanItem[],
  studioArtifacts: [] as StudioArtifactItem[],
  studioChecks: [] as StudioCheckItem[],
  processMode: 'project',
  persona: initialPersona as BotPersona | null,
  manifestHash: 'mock-manifest-hash',
  botsHash: 'mock-bots-hash',
  personaSource: 'bots' as 'bots' | 'project',
  profileConfig: {
    persona: initialPersona,
    systemPrompt: '只回答演示项目里的问题。',
    model: { provider: null, model: null, temperature: null, baseUrl: null },
    knowledge: [],
    tools: [],
    permissions: { allow: [], deny: [] },
  } as BotProfileConfig,
  botApiKeyPresent: false,
  botApiKeyStorage: 'missing' as string,
  /** mock 的连接元数据：只存可回显部分，token/secret 不落内存。 */
  botConnection: {
    account: '10001',
    port: 3001,
    groups: ['123456'],
    appId: null,
    selfId: 10001,
  } as BotConnectionView,
  /** 是否随项目打开自动启动。 */
  botAutostart: false,
  /**
   * 浏览器 mock 的正式会话。真实核心落 `.hbot/bot_sessions/`；这里只保留同一份
   * `BotSessionView` 形状，刷新浏览器即清空，不伪造磁盘持久化。
   */
  botSessions: [] as BotSessionView[],
  alertAckedAt: null as number | null,
  alertSilencedUntil: null as number | null,
  alertUpdatedAt: null as number | null,
  /**
   * 浏览器 mock 的巡检设置：与真机 `.hbot/inspection.json` 同一形状。
   * `hash` 用修订号模拟，保存后换新值；旧 hash 再写会被拒绝。
   */
  inspectionSettings: {
    errorThreshold: 1,
    warningThreshold: 5,
    maxLastActivityAgeSec: null,
    notify: true,
    autoRecovery: {
      enabled: false,
      maxAttempts: 3,
      cooldownSec: 60,
      requireNoActiveTurn: true,
    },
    perBotDisabled: [],
    hash: 'mock-inspection-1',
  } as InspectionSettingsView,
  inspectionSettingsRevision: 1,
  /** mock 的真实恢复记录；没有自动恢复时不编行。 */
  inspectionRecoveries: [] as InspectionRecoveryView[],
  /**
   * 浏览器 mock 的宿主设置：形状与 `settings_get` 的安全投影逐字段对齐。
   * 真机读的是 `<data_dir>/agent.json`；mock 没有磁盘，只保留一份内存值。
   */
  hostSettings: {
    agentConfigPath: '（浏览器 mock 无 data_dir）/agent.json',
    baseUrl: null,
    model: null,
    provider: 'openai',
    maxSteps: 40,
    promptPricePerMillion: null,
    completionPricePerMillion: null,
    sandbox: 'workspace_write',
    allowedPrograms: [],
    apiKeyPresent: false,
    apiKeyStorage: 'missing',
    envOverrides: [],
    warnings: [],
  } as HostSettingsView,
  device: null as MockDeviceSession | null,
  /** mock 的初始设置：与核心默认值一致（总开关关、能力全不勾、应用不设上限）。 */
  deviceSettings: {
    enabled: false,
    capabilities: [],
    allowedApps: [],
    defaultMinutes: MOCK_DEVICE_DEFAULT_MINUTES,
    maxMinutes: MOCK_DEVICE_MAX_MINUTES,
    maxActionsPerSession: 10_000,
  } as DeviceSettings,
  searchSeq: 0,
}

/**
 * mock 里登记过的项目（内存表，重启即清空）。
 *
 * 内存后端没有真实文件系统：**打开任何路径都落到同一条演示项目上**（`TREE` / `FILES`
 * 就是它的内容）。所以这张表只用来守住两件事 ——
 * ① `project_open` 之后文件树立刻有东西可点（否则"打开成功但树是空的"看起来像没接通）；
 * ② `project_create` 对"已登记同路径"回 `-32003`，与核心一致。
 */
export interface MockProject {
  path: string
  name: string
  entry: string
}

export const mockProjects = new Map<string, MockProject>()

/** mock 的默认演示项目路径（任务要求给一条假路径，便于在浏览器里走完整流程）。 */
export const MOCK_PROJECT_PATH = 'C:/work/demo'

/** 归一化 mock 的项目路径：正斜杠、去尾部斜杠、去首尾空白。 */
export function normalizeMockProjectPath(path: string): string {
  const trimmed = path.trim().replace(/\\/g, '/')
  if (trimmed.length === 0) throw new Error('project_open: path 不能为空')
  return trimmed.replace(/\/+$/, '')
}

/**
 * mock 的「宿主目录」：`dir_list` 用。故意只有三层，够走通「起点 → 选一个 → 进入 → 上一级」。
 *
 * 与 `FILES` / `TREE` 的关系：`C:/work/demo` 就是那个演示项目根，所以「浏览到这里再选它」
 * 得到的路径与 `MOCK_PROJECT_PATH` 一致 —— 浏览器里手点一遍与粘贴路径是同一个结果。
 */
export const MOCK_DIRS: Record<string, { parent: string | null; entries: DirEntry[] }> = {
  'C:/work': {
    parent: null,
    entries: [
      { name: 'demo', path: 'C:/work/demo', isDir: true },
      { name: 'notes.txt', path: 'C:/work/notes.txt', isDir: false },
    ],
  },
  'C:/work/demo': {
    parent: 'C:/work',
    entries: [
      { name: 'src', path: 'C:/work/demo/src', isDir: true },
      { name: 'hbot.json', path: 'C:/work/demo/hbot.json', isDir: false },
      { name: 'README.md', path: 'C:/work/demo/README.md', isDir: false },
    ],
  },
  'C:/work/demo/src': {
    parent: 'C:/work/demo',
    entries: [{ name: 'main.ts', path: 'C:/work/demo/src/main.ts', isDir: false }],
  },
}

/** `dir_list` 的实现：起点 / 一层目录 / 不认识的路径 → -32001（与核心同样的拒绝）。 */
export function mockDirListing(path: string | null): DirListing {
  const requested = (path ?? '').trim().replace(/\\/g, '/')
  if (requested.length === 0) {
    // 核心的起点列表给家目录/工作目录；mock 给一条能走到演示项目的根。
    return { path: '', parent: null, entries: [{ name: 'C:/work', path: 'C:/work', isDir: true }] }
  }
  const listing = MOCK_DIRS[requested.replace(/\/+$/, '')]
  if (listing === undefined) throw new Error(`dir_list: 目录不存在（${requested}，-32001）`)
  return { path: requested.replace(/\/+$/, ''), parent: listing.parent, entries: listing.entries }
}

/** 从项目路径取末段当项目名（核心用 `hbot.json` 的 name，mock 没有清单文件）。 */
export function projectNameOf(path: string): string {
  const segments = path.split('/').filter((segment) => segment.length > 0)
  return segments[segments.length - 1] ?? 'project'
}

export const HBOT_JSON = `{
  "name": "hbot-demo",
  "entry": "src/main.ts",
  "platform": {
    "kind": "onebot11",
    "ws": "ws://127.0.0.1:3001"
  },
  "permissions": {
    "http": ["api.example.com"]
  },
  "limits": {
    "handlerMs": 2000,
    "heapMb": 32
  },
  "capabilities": {
    "state": {
      "kv": true,
      "history": true
    }
  }
}
`

export const TSCONFIG_JSON = `{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "strict": true,
    "noEmit": true,
    "types": ["hbot"]
  },
  "include": ["src", "tests", "hbot.d.ts"]
}
`

export const HBOT_DTS = `// @generated by \`cargo xtask gen\`; 不要手改。
export interface MessageContext {
  readonly messageId: string
  readonly text: string
  reply(text: string): Promise<void>
  log(message: string): void
}

export interface BotDefinition {
  onMessage?(ctx: MessageContext): Promise<void>
  onStart?(): Promise<void>
}

export function defineBot(definition: BotDefinition): BotDefinition
`

export const README_MD = `# hbot-demo

一个用 HBot 写的示例 bot：收到 \`hello\` 回复 \`world\`。

- 入口：\`src/main.ts\`
- 清单：\`hbot.json\`
- 只允许相对路径 import，运行时不装 npm 依赖。
`

export const MAIN_TS = [
  "import { defineBot } from 'hbot'",
  "import { onGroupMessage } from './handlers/message'",
  "import { buildReply } from './lib/reply'",
  '',
  'export default defineBot({',
  '  async onStart() {',
  "    console.log('bot started')",
  '  },',
  '',
  '  async onMessage(ctx) {',
  '    const reply = buildReply(ctx.text)',
  '    await onGroupMessage(ctx, reply)',
  '  },',
  '})',
  '',
].join('\n')

export const REPLY_TS = [
  '/** 纯函数：把入站文本变成一句回复；不依赖宿主 API。 */',
  'export function buildReply(text: string): string {',
  '  const trimmed = text.trim()',
  "  if (trimmed.length === 0) return '你什么都没说。'",
  "  if (trimmed === 'hello') return 'world'",
  '  return `收到：${trimmed}`',
  '}',
  '',
].join('\n')

export const HANDLER_TS = [
  "import type { MessageContext } from 'hbot'",
  '',
  '/** 群消息处理：这里只做回复，真正的平台差异由适配器负责。 */',
  'export async function onGroupMessage(ctx: MessageContext, reply: string): Promise<void> {',
  '  ctx.log(`inbound: ${ctx.text}`)',
  '  await ctx.reply(reply)',
  '}',
  '',
].join('\n')

export const TEST_TS = [
  "import { describe, expect, it } from 'hbot/test'",
  "import { buildReply } from '../src/lib/reply'",
  '',
  "describe('buildReply', () => {",
  "  it('replies world to hello', () => {",
  "    expect(buildReply('hello')).toBe('world')",
  '  })',
  '})',
  '',
].join('\n')

export const FILES = new Map<string, string>([
  ['hbot.json', HBOT_JSON],
  ['tsconfig.json', TSCONFIG_JSON],
  ['hbot.d.ts', HBOT_DTS],
  ['README.md', README_MD],
  ['src/main.ts', MAIN_TS],
  ['src/lib/reply.ts', REPLY_TS],
  ['src/handlers/message.ts', HANDLER_TS],
  ['tests/message.test.ts', TEST_TS],
])

export const VERSIONS = new Map<string, number>(
  [...FILES.keys()].map((path, index) => [path, index + 1]),
)

export const TREE: FileNode[] = [
  { name: 'hbot.json', path: 'hbot.json', kind: 'file' },
  { name: 'hbot.d.ts', path: 'hbot.d.ts', kind: 'file' },
  { name: 'tsconfig.json', path: 'tsconfig.json', kind: 'file' },
  { name: 'README.md', path: 'README.md', kind: 'file' },
  {
    name: 'src',
    path: 'src',
    kind: 'dir',
    children: [
      { name: 'main.ts', path: 'src/main.ts', kind: 'file' },
      {
        name: 'handlers',
        path: 'src/handlers',
        kind: 'dir',
        children: [{ name: 'message.ts', path: 'src/handlers/message.ts', kind: 'file' }],
      },
      {
        name: 'lib',
        path: 'src/lib',
        kind: 'dir',
        children: [{ name: 'reply.ts', path: 'src/lib/reply.ts', kind: 'file' }],
      },
    ],
  },
  {
    name: 'tests',
    path: 'tests',
    kind: 'dir',
    children: [{ name: 'message.test.ts', path: 'tests/message.test.ts', kind: 'file' }],
  },
]

export function versionOf(path: string): number {
  const version = VERSIONS.get(path)
  if (version === undefined) throw new Error(`文件不存在：${path}`)
  return version
}

/**
 * 写盘守卫：与 `hbot-workspace` 的规则对齐（docs/06-ide.md §4.2）。
 * 契约是"拒绝"而不是"静默失败"。
 */
/** 归一化项目内路径；越界（绝对路径、盘符、`..`）直接拒绝，读与写共用。 */
export function assertInsideProject(path: string): string {
  const normalized = path.replace(/\\/g, '/')
  const segments = normalized.split('/')
  const absolute = normalized.startsWith('/') || /^[A-Za-z]:/.test(normalized)
  if (normalized.length === 0 || absolute || segments.includes('..')) {
    throw new Error(`拒绝：路径必须位于项目内（${path}）`)
  }
  return normalized
}

export function assertWritable(path: string): void {
  const normalized = assertInsideProject(path)
  const segments = normalized.split('/')
  if (segments[0] === '.hbot') {
    throw new Error(`拒绝写入：${path} 属于运行数据（.hbot/）`)
  }
  if (normalized === 'hbot.d.ts') {
    throw new Error('拒绝写入：hbot.d.ts 由核心生成，请改 Rust 侧 dts.rs')
  }
}

/**
 * 从当前 `FILES` 重新生成文件树。
 *
 * 之前 `workspace.tree` 直接返回静态 `TREE`；文件 CRUD 接上后，树必须跟着内存
 * 文件表变化，否则新建/重命名/删除在浏览器 mock 里看起来"成功了但树没动"。
 */
export function buildMockTree(): FileNode[] {
  type MutableNode = FileNode & { children?: MutableNode[] }
  const root: MutableNode[] = []

  for (const path of [...FILES.keys()].sort()) {
    const segments = path.split('/')
    let level = root
    segments.forEach((segment, index) => {
      const currentPath = segments.slice(0, index + 1).join('/')
      const isFile = index === segments.length - 1
      let node = level.find((item) => item.path === currentPath)
      if (node === undefined) {
        node = isFile
          ? { name: segment, path: currentPath, kind: 'file' }
          : { name: segment, path: currentPath, kind: 'dir', children: [] }
        level.push(node)
      }
      if (!isFile) {
        if (node.children === undefined) node.children = []
        level = node.children as MutableNode[]
      }
    })
  }

  return root as FileNode[]
}

/** mock 的新建文件：目标已存在报冲突，不覆盖。 */
export function mockCreateFile(path: string, content: string): { path: string; content: string; version: number } {
  const normalized = assertInsideProject(path)
  assertWritable(normalized)
  if (FILES.has(normalized)) throw new Error(`文件已存在：${normalized}`)
  FILES.set(normalized, content)
  VERSIONS.set(normalized, 1)
  return { path: normalized, content, version: 1 }
}

/** mock 的重命名 / 移动：源必须存在，目标必须不存在。 */
export function mockRenameFile(from: string, to: string): void {
  const source = assertInsideProject(from)
  const target = assertInsideProject(to)
  assertWritable(target)
  if (!FILES.has(source)) throw new Error(`文件不存在：${source}`)
  if (FILES.has(target)) throw new Error(`文件已存在：${target}`)
  FILES.set(target, FILES.get(source) as string)
  VERSIONS.set(target, versionOf(source))
  FILES.delete(source)
  VERSIONS.delete(source)
}

/** mock 的删除：只保留移入回收站这一档，与当前核心一致。 */
export function mockDeleteFile(path: string): void {
  const normalized = assertInsideProject(path)
  assertWritable(normalized)
  if (!FILES.has(normalized)) throw new Error(`文件不存在：${normalized}`)
  FILES.delete(normalized)
  VERSIONS.delete(normalized)
}

/** mock outbox 计数器：只随启停增长，别在每次查询时编随机数。 */
export const mockOutbox = { sent: 0, retried: 0, failed: 0 }

export function mockBotSummary() {
  return {
    botId: BOT_ID,
    name: BOT_NAME,
    platform: BOT_PLATFORM,
    status: mockState.status,
    updatedAt: mockState.updatedAt,
  }
}

/**
 * mock 的运行态读模型。
 *
 * 真机未运行时指标字段是 `null`；mock 也照这个来，不把 0 当"没数据"。
 * `queueDepth` / `startupSteps` 只在运行中才有值，和真机的 supervisor 快照同口径。
 */
export function mockBotRuntime(): BotRuntimeView {
  const running = mockState.status === 'running'
  return {
    botId: BOT_ID,
    name: BOT_NAME,
    platform: BOT_PLATFORM,
    status: mockState.status,
    startedAt: running ? mockState.startedAt : null,
    uptimeSec:
      running && mockState.startedAt !== null
        ? Math.max(0, Math.floor((Date.now() - mockState.startedAt) / 1000))
        : null,
    queueDepth: running ? 0 : null,
    hostPid: running ? 4321 : null,
    isolateMemoryBytes: running ? 1_048_576 : null,
    isolateCount: running ? 1 : null,
    cpuPercent: running ? 2.4 : null,
    startupSteps: running ? ['bot_row', 'conversations', 'subscribe', 'recover_outbox', 'replay_inbound', 'reading'] : [],
    consecutiveFailures: running ? 0 : null,
    degraded: running ? false : null,
    restoredOutbound: running ? 0 : null,
    outboxSent: running ? mockOutbox.sent : null,
    outboxRetried: running ? mockOutbox.retried : null,
    outboxFailed: running ? mockOutbox.failed : null,
    lastError: null,
    lastErrorAt: null,
    recentEvents: [],
  }
}

/** mock 的平台目录：10 个适配器与后端 `platform_catalog` 同形，能力边界如实写。 */
export function mockPlatformCatalog() {
  return [
    {
      id: 'onebot11',
      name: 'OneBot 11',
      status: 'native',
      adapter: 'OneBot 11 正向 WebSocket',
      connectionFields: ['url'],
      capabilities: [
        'receive',
        'send',
        'health',
        'ws-ping',
        'group:mute',
        'group:unmute',
        'group:kick',
        'group:recall',
        'group:set_card',
        'group:set_admin',
        'group:set_whole_ban',
        'group:set_title',
        'group:approve_join',
        'group:reject_join',
      ],
      note: '演示适配器：正向 WS 收发，被动回复绑定 reply_to；入群审批要带申请事件的 flag 与 sub_type。',
    },
    {
      id: 'qq_official',
      name: 'QQ 官方机器人',
      status: 'native',
      adapter: 'QQ 开放平台机器人',
      connectionFields: ['appId', 'clientSecret'],
      capabilities: [
        'receive',
        'send',
        'health',
        'op-ack',
        'group:mute',
        'group:unmute',
        'group:kick',
        'group:recall',
        'group:approve_join',
        'group:reject_join',
        'group:add_blacklist',
        'group:remove_blacklist',
      ],
      note: '演示适配器：openid 与 OneBot 的群号是两套命名空间；群黑名单接口是平台内邀能力。',
    },
    {
      id: 'local',
      name: '本地试跑',
      status: 'native',
      adapter: '进程内 local 适配器',
      connectionFields: [],
      capabilities: ['receive', 'send', 'inject'],
      note: '演示适配器：只由 bot_inject 注入消息，不连平台。',
    },
    {
      id: 'webhook',
      name: '通用 Webhook',
      status: 'native',
      adapter: '通用 HTTP 回调',
      connectionFields: ['token', 'port', 'url'],
      capabilities: ['receive', 'send', 'health', 'http-server', 'hmac', 'attachment'],
      note: '演示适配器：文本与 base64 附件出站；HMAC 签名 + 5 分钟重放窗口。',
    },
    {
      id: 'telegram',
      name: 'Telegram',
      status: 'native',
      adapter: 'Telegram Bot API long-poll',
      connectionFields: ['token', 'apiBase'],
      capabilities: [
        'receive',
        'send',
        'health',
        'long-poll',
        'attachment',
        'group:mute',
        'group:unmute',
        'group:kick',
        'group:recall',
        'group:set_whole_ban',
        'group:set_title',
        'group:approve_join',
        'group:reject_join',
      ],
      note: '演示适配器：文本与图片/文件出站；long-poll 指数退避；入站媒体结构化 file_id。',
    },
    {
      id: 'feishu',
      name: '飞书',
      status: 'native',
      adapter: '飞书事件订阅 v1',
      connectionFields: ['appId', 'clientSecret', 'token', 'encryptKey', 'port', 'apiBase'],
      capabilities: [
        'receive',
        'send',
        'health',
        'challenge',
        'attachment',
        'group:kick',
        'group:recall',
        'group:set_admin',
        'group:set_whole_ban',
      ],
      note: '演示适配器：文本与图片/文件出站；支持 Encrypt Key 加密回调；群管支持踢人、撤回、管理员和全员禁言。',
    },
    {
      id: 'wecom',
      name: '企业微信',
      status: 'native',
      adapter: '企业微信回调（AES-256-CBC）',
      connectionFields: ['appId', 'agentId', 'clientSecret', 'token', 'encryptKey', 'port'],
      capabilities: [
        'receive',
        'send',
        'health',
        'callback-verify',
        'attachment',
        'group:kick',
      ],
      note: '演示适配器：文本与图片/文件出站；XML 解密；没有原生引用字段，reply_to 明确拒绝；群管支持本应用群聊踢人。',
    },
    {
      id: 'dingtalk',
      name: '钉钉',
      status: 'native',
      adapter: '钉钉 Stream 模式',
      connectionFields: ['appId', 'clientSecret'],
      capabilities: ['receive', 'send', 'health', 'ws-gateway', 'attachment'],
      note: '演示适配器：文本与图片/文件出站；单聊用 senderStaffId；reply_to 走 sessionWebhook 被动回复。',
    },
    {
      id: 'discord',
      name: 'Discord',
      status: 'native',
      adapter: 'Discord Gateway v10',
      connectionFields: ['appId', 'token', 'apiBase'],
      capabilities: [
        'receive',
        'send',
        'health',
        'ws-gateway',
        'heartbeat',
        'attachment',
        'group:mute',
        'group:unmute',
        'group:kick',
        'group:recall',
        'group:set_card',
      ],
      note: '演示适配器：文本与图片/文件出站；支持 message_reference 引用；群管支持 timeout / kick / 撤回 / 改昵称。',
    },
    {
      id: 'custom',
      name: '自定义 Bot',
      status: 'native',
      adapter: '项目内外部进程（stdio JSONL）',
      connectionFields: ['customBot'],
      capabilities: ['receive', 'send', 'health', 'external-process', 'stdio-jsonl'],
      note: '演示适配器：项目内 Node 子进程；命令必须是 agent.json 的 pluginNode；适合任意平台 SDK、私有协议与需要常驻连接的服务。',
    },
  ]
}

/** mock 的知识检索：从演示文件里按子串找段落，命中必须真的来自 FILES。 */
export function mockKnowledgeSearch(botId: string, query: string, limit: number) {
  const hits: {
    sourceId: string
    path: string
    snippet: string
    score: number
  }[] = []
  for (const [path, content] of FILES) {
    if (!path.startsWith('docs/')) continue
    const lower = content.toLowerCase()
    if (!lower.includes(query.toLowerCase())) continue
    const start = Math.max(0, lower.indexOf(query.toLowerCase()) - 40)
    hits.push({
      sourceId: path.replace(/^docs\//, '').replace(/\.md$/, ''),
      path,
      snippet: content.slice(start, start + 240),
      score: lower.split(query.toLowerCase()).length - 1,
    })
  }
  hits.sort((left, right) => right.score - left.score)
  return {
    botId,
    query,
    sources: [],
    hits: hits.slice(0, limit),
    scannedChunks: hits.length,
  }
}

/** mock 的本地发布版本；只在浏览器内存里，重载即清空（真机落盘见 `app/releases.rs`）。 */
export const mockReleases: ReleaseView[] = []
export const mockReleaseArtifacts = new Map<string, Map<string, string>>()

export function mockBotCount(): number {
  return 1
}

export function mockBotProcess(): BotProcessView {
  const scope = mockState.processMode === 'bot' ? 'bot' : 'project'
  return {
    mode: mockState.processMode,
    runtimeScope: scope,
    botCount: mockBotCount(),
    hostPid: null,
    note:
      scope === 'bot'
        ? '演示后端只有一个 Bot；真机上该 runtime 进程就是它的独占进程。'
        : '一个项目根一个 runtime 进程；同一进程内多个 Bot 各用独立 isolate。',
  }
}

/** mock 的运行时插件；真机读 `.hbot/plugins/<id>/plugin.json`。 */
export const mockPlugins: PluginView[] = [
  {
    id: 'kb-answer',
    name: '知识回答',
    version: '1.0.0',
    description: '用项目知识源回答一个问题（示例插件）。',
    enabled: true,
    valid: true,
    error: null,
    tools: [
      {
        id: 'ask',
        label: '问答',
        description: '输入 question，返回命中的知识片段。',
        risk: 'read',
        transport: 'command',
        timeoutMs: 5000,
        hasSchema: true,
      },
    ],
    dir: '.hbot/plugins/kb-answer',
  },
]

export const mockPluginCatalog: PluginCatalogEntryView[] = [
  {
    id: 'kb-answer',
    name: '知识回答',
    version: '1.0.0',
    description: '用项目知识源回答一个问题（示例插件）。',
    installed: true,
    error: null,
  },
  {
    id: 'http-ping',
    name: 'HTTP Ping',
    version: '1.0.0',
    description: 'POST 一次自定义 HTTPS 检查。',
    installed: false,
    error: null,
  },
]

export function mockFindPlugin(pluginId: string): PluginView {
  const plugin = mockPlugins.find((item) => item.id === pluginId)
  if (plugin === undefined) throw new Error(`plugin: 未知插件（${pluginId}）`)
  return plugin
}

export function mockInvokePluginTool(
  pluginId: string,
  toolId: string,
  args: Record<string, unknown>,
): PluginInvokeResult {
  const plugin = mockFindPlugin(pluginId)
  if (!plugin.enabled) throw new Error(`plugin_invoke_tool: 插件未启用（${pluginId}）`)
  const tool = plugin.tools.find((item) => item.id === toolId)
  if (tool === undefined) throw new Error(`plugin_invoke_tool: 未知工具（${toolId}）`)
  return {
    pluginId,
    toolId,
    ok: true,
    durationMs: 3,
    output: `mock ${pluginId}.${toolId} 收到参数 ${JSON.stringify(args)}`,
    error: null,
  }
}

export function mockStudioProject(): StudioProjectView {
  const runtime = mockBotRuntime()
  return {
    projectRoot: MOCK_PROJECT_PATH,
    projectName: 'hbot-demo',
    fileCount: FILES.size,
    manifest: {
      name: 'hbot-demo',
      entry: 'src/main.ts',
      platform: 'onebot11',
      manifestHash: mockState.manifestHash,
    },
    manifestError: null,
    bots: [{ summary: mockBotSummary(), runtime }],
    surface: mockState.surface,
    brief: mockState.studioBrief,
    success: mockState.studioSuccess,
    version: mockState.studioVersion,
    channels: mockState.studioChannels,
    limits: mockState.studioLimits,
    policy: mockState.studioPolicy,
    plan: mockState.studioPlan,
    artifacts: mockState.studioArtifacts,
    checks: mockState.studioChecks,
    agentSteps: [],
    derivedArtifacts: mockReleases.map((release) => ({
      id: `release-${release.version}`,
      path: '',
      kind: 'release',
      source: 'release_list',
      note: `${release.fileCount} 个文件 · ${release.sizeBytes} 字节 · ${release.artifactHash}`,
      at: release.createdAt,
    })),
    derivedChecks: [
      {
        id: `health-${runtime.botId}`,
        name: `健康 · ${runtime.name}`,
        status: runtime.status === 'running' ? 'pass' : 'unknown',
        source: 'health',
        detail: `运行态：${runtime.status}`,
        at: runtime.startedAt ?? Date.now(),
      },
    ],
    studioHash: mockStudioHash(),
    studioError: null,
  }
}

function mockStudioHash(): string {
  return `mock-studio-${mockState.surface}-${mockState.studioRevision}`
}

/**
 * mock 的 `studio_project_set`：patch 语义与核心一致，`null`/缺省不改。
 *
 * 只做形状与明显越界的拒绝；真实长度/状态校验以核心为准，mock 不另造一套规则表。
 */
export function mockSetStudioProject(patch: {
  brief?: string | null
  success?: string | null
  version?: string | null
  channels?: string[] | null
  limits?: StudioLimitItem[] | null
  policy?: string | null
  plan?: StudioPlanItem[] | null
  artifacts?: StudioArtifactItem[] | null
  checks?: StudioCheckItem[] | null
}): { surface: string; studioHash: string } {
  if (patch.brief != null) mockState.studioBrief = patch.brief.trim()
  if (patch.success != null) mockState.studioSuccess = patch.success.trim()
  if (patch.version != null) mockState.studioVersion = patch.version.trim()
  if (patch.channels != null) mockState.studioChannels = patch.channels.map((item) => item.trim()).filter(Boolean)
  if (patch.limits != null) mockState.studioLimits = patch.limits.map((item) => ({ ...item }))
  if (patch.policy != null) mockState.studioPolicy = patch.policy.trim()
  if (patch.plan != null) mockState.studioPlan = patch.plan.map((item) => ({ ...item }))
  if (patch.artifacts != null) mockState.studioArtifacts = patch.artifacts.map((item) => ({ ...item }))
  if (patch.checks != null) mockState.studioChecks = patch.checks.map((item) => ({ ...item }))
  mockState.studioRevision += 1
  return { surface: mockState.surface, studioHash: mockStudioHash() }
}

export function mockPublishRelease(): ReleaseView {
  if (mockState.status === 'running') throw new Error('release_publish: 先停止 Bot 再发布')
  const version = `v${mockReleases.length + 1}`
  const sizeBytes = [...FILES.values()].reduce(
    (total, content) => total + new TextEncoder().encode(content).length,
    0,
  )
  const release: ReleaseView = {
    version,
    createdAt: Date.now(),
    artifactHash: `mock-${version}-${Date.now()}`,
    manifestHash: mockState.manifestHash,
    fileCount: FILES.size,
    sizeBytes,
    botsHash: `mock-bots-${mockState.manifestHash.slice(0, 8)}`,
    botsCount: 1,
  }
  mockReleases.unshift(release)
  mockReleaseArtifacts.set(version, new Map(FILES))
  return release
}

export function mockRollbackRelease(version: string): ReleaseView {
  if (mockState.status === 'running') throw new Error('release_rollback: 先停止 Bot 再回滚')
  const release = mockReleases.find((item) => item.version === version)
  const artifact = mockReleaseArtifacts.get(version)
  if (release === undefined || artifact === undefined) {
    throw new Error(`release_rollback: 版本不存在（${version}）`)
  }
  FILES.clear()
  for (const [path, content] of artifact) FILES.set(path, content)
  VERSIONS.clear()
  let nextVersion = 1
  for (const path of FILES.keys()) VERSIONS.set(path, nextVersion++)
  return release
}

/** mock 的 key 状态：只做 present/storage，正文从不进内存。 */
export function mockBotSecretStatus(): BotSecretStatusView {
  return {
    present: mockState.botApiKeyPresent,
    storage: mockState.botApiKeyStorage,
  }
}

/** mock 的模型探针：有 Bot 端点 + key 报 `bot`，否则报 `project`。 */
export function mockBotModelTest(): BotModelTestView {
  const baseUrl = mockState.profileConfig.model.baseUrl?.trim() ?? ''
  return {
    model: mockState.profileConfig.model.model?.trim() || 'mock-model',
    source: baseUrl.length > 0 && mockState.botApiKeyPresent ? 'bot' : 'project',
    latencyMs: 1,
    reply: 'OK',
  }
}

/** mock 的项目级资料：身份来自 demo bot，人设来自上面的内存状态。 */
export function mockBotProfile(): BotProfileView {
  return {
    botId: BOT_ID,
    name: BOT_NAME,
    platform: BOT_PLATFORM,
    status: mockState.status,
    projectRoot: '/mock/project',
    projectName: '演示项目',
    entry: 'src/main.ts',
    persona: mockState.profileConfig.persona ?? mockState.persona,
    personaSource: mockState.personaSource,
    profile: mockState.profileConfig,
    profileError: null,
    capabilities: ['history', 'kv', 'ai'],
    manifestError: null,
    manifestHash: mockState.manifestHash,
    botsHash: mockState.botsHash,
    apiKeyPresent: mockState.botApiKeyPresent,
    apiKeyStorage: mockState.botApiKeyStorage,
    connection: { ...mockState.botConnection, groups: [...mockState.botConnection.groups] },
    autostart: mockState.botAutostart,
  }
}

/**
 * mock 的角色扮演只读视图。
 *
 * 浏览器 mock 项目没有 `.hbot/roleplay` 文件，所以如实返回未配置空态；
 * 不内置示例角色卡，避免开发页把假角色当成真实项目内容。
 */
export function mockBotRoleplay(): BotRoleplayView {
  return {
    botId: BOT_ID,
    active: false,
    configured: false,
    reason: 'mock 项目没有 .hbot/roleplay 配置；打开真实项目后按文件读取。',
    origin: null,
    configPath: `.hbot/roleplay/${BOT_ID}.json`,
    variablesPath: `.hbot/roleplay/${BOT_ID}.vars.json`,
    memoryPath: `.hbot/roleplay/${BOT_ID}/memory.json`,
    worldPath: null,
    configHash: null,
    cardHash: null,
    variablesHash: null,
    memoryHash: null,
    card: null,
    cardEdit: null,
    worldBook: null,
    settings: null,
    variables: {
      chat: {},
      global: {},
      chatCount: 0,
      globalCount: 0,
    },
    memories: [],
    memoryCount: 0,
    preview: null,
  }
}

/**
 * mock 的启动台消息曲线：给最近 6 个真实小时桶，形状与 `metrics_timeline` 一致。
 * 只造有消息的桶（与真机“没数据不补 0 点”同口径）。
 */
export function mockMetricsTimeline(hours: number): MetricsTimeline {
  const now = Date.now()
  const bucketMs = 60 * 60 * 1000
  const since = now - Math.max(1, Math.min(168, hours)) * bucketMs
  const base = Math.floor(now / bucketMs) * bucketMs
  const points = [5, 4, 3, 2, 1, 0].map((offset, index) => ({
    at: base - offset * bucketMs,
    inbound: [0, 2, 1, 4, 3, 6][index] ?? 0,
    outbound: [0, 1, 2, 1, 2, 3][index] ?? 0,
  }))
  return { generatedAt: now, since, bucketMs, points }
}

/** mock 的关于信息：版本来自构建号固定值，数据目录明确标为浏览器 mock。 */
export function mockAppInfo(): AppInfo {
  return {
    name: 'hbot',
    version: '0.1.0',
    build: 'mock-build',
    license: 'Apache-2.0',
    platform: 'web-mock',
    dataDir: '（浏览器 mock 无 data_dir）',
  }
}

/** mock 的宿主进程指标：进程同壳，这里给的是浏览器进程的占位值（不是每个 Bot 的 PID）。 */
export function mockHostProcess(): HostProcessView {
  return {
    pid: 4242,
    name: 'hbot-mock',
    cpuPercent: 1.5,
    memoryBytes: 64 * 1024 * 1024,
    virtualMemoryBytes: 256 * 1024 * 1024,
    uptimeSec: Math.max(1, Math.floor(performance.now() / 1000)),
  }
}

export function setMockStatus(status: BotStatus): void {
  mockState.status = status
  mockState.updatedAt = Date.now()
  mockState.startedAt = status === 'running' ? Date.now() : null
}

/** mock 的巡检设置读模型；与真机一样返回带 hash 的完整视图。 */
export function mockInspectionSettings(): InspectionSettingsView {
  return {
    ...mockState.inspectionSettings,
    autoRecovery: { ...mockState.inspectionSettings.autoRecovery },
    perBotDisabled: [...mockState.inspectionSettings.perBotDisabled],
    hash: `mock-inspection-${mockState.inspectionSettingsRevision}`,
  }
}

/**
 * mock 的巡检设置写入：patch 语义（`null`/缺省不改），旧 hash 冲突时抛错。
 *
 * 这里不做核心那套完整长度/范围校验；边界以 Rust 单测为准，mock 只拦明显越界，
 * 免得浏览器演示能写进真机不会接受的值。
 */
export function mockSetInspectionSettings(
  patch: InspectionSettingsPatch,
  baseHash: string | null,
): InspectionSettingsView {
  const current = mockInspectionSettings()
  if (baseHash !== null && baseHash !== current.hash) {
    throw new Error(`巡检设置已被修改（expected ${baseHash}, found ${current.hash}）；刷新后再改`)
  }
  const next: InspectionSettingsView = {
    ...current,
    errorThreshold: patch.errorThreshold ?? current.errorThreshold,
    warningThreshold: patch.warningThreshold ?? current.warningThreshold,
    maxLastActivityAgeSec:
      patch.maxLastActivityAgeSec === undefined
        ? current.maxLastActivityAgeSec
        : patch.maxLastActivityAgeSec === 0
          ? null
          : patch.maxLastActivityAgeSec,
    notify: patch.notify ?? current.notify,
    autoRecovery: patch.autoRecovery
      ? { ...patch.autoRecovery }
      : { ...current.autoRecovery },
    perBotDisabled: patch.perBotDisabled
      ? [...patch.perBotDisabled]
      : [...current.perBotDisabled],
  }
  mockState.inspectionSettingsRevision += 1
  mockState.inspectionSettings = {
    ...next,
    hash: `mock-inspection-${mockState.inspectionSettingsRevision}`,
  }
  return mockInspectionSettings()
}

/**
 * mock 的巡检快照：用同一份 `mockState.status` / `mockRunLogs` 拼出来，不编第二套数据源。
 *
 * 与真机一致：只读聚合，不派发恢复；`failing` 的判据是“连续失败 > 0 或窗口内有 error”。
 */
export function mockInspectionSnapshot(): InspectionSnapshot {
  const runtime = mockBotRuntime()
  const recentLogs = mockRunLogs.filter((row) => row.botId === BOT_ID)
  const recentErrors = recentLogs.filter((row) => row.level === 'error').length
  const recentWarnings = recentLogs.filter((row) => row.level === 'warn').length
  const lastLogAt = recentLogs.at(-1)?.at ?? null
  const lastErrorAt = recentLogs.filter((row) => row.level === 'error').at(-1)?.at ?? null
  const failing = (runtime.consecutiveFailures ?? 0) > 0 || recentErrors > 0
  const now = Date.now()
  const errorAfterState =
    lastErrorAt !== null && mockState.alertUpdatedAt !== null && lastErrorAt > mockState.alertUpdatedAt
  let alertPhase: InspectionSnapshot['bots'][number]['alertPhase'] = 'clear'
  if (failing) {
    if (mockState.alertSilencedUntil !== null && mockState.alertSilencedUntil > now && !errorAfterState) {
      alertPhase = 'silenced'
    } else if (mockState.alertAckedAt !== null && !errorAfterState) {
      alertPhase = 'acknowledged'
    } else {
      alertPhase = 'open'
    }
  }
  const settings = mockInspectionSettings()
  const latest = [...mockState.inspectionRecoveries]
    .sort((a, b) => b.attemptedAt - a.attemptedAt)
    .find((row) => row.botId === BOT_ID)
  return {
    generatedAt: now,
    window: 200,
    bots: [
      {
        botId: BOT_ID,
        name: BOT_NAME,
        platform: BOT_PLATFORM,
        status: runtime.status,
        uptimeSec: runtime.uptimeSec,
        queueDepth: runtime.queueDepth,
        consecutiveFailures: runtime.consecutiveFailures,
        degraded: runtime.degraded,
        restoredOutbound: runtime.restoredOutbound,
        recentErrors,
        recentWarnings,
        recentLogs: recentLogs.length,
        lastLogAt,
        lastErrorAt,
        alertPhase,
        acknowledgedAt: mockState.alertAckedAt,
        silencedUntil: mockState.alertSilencedUntil,
        errorThresholdHit: recentErrors >= settings.errorThreshold,
        warningThresholdHit: recentWarnings >= settings.warningThreshold,
        lastActivityAgeSec:
          lastLogAt === null ? null : Math.max(0, Math.floor((now - lastLogAt) / 1000)),
        stale:
          settings.maxLastActivityAgeSec !== null &&
          lastLogAt !== null &&
          now - lastLogAt > settings.maxLastActivityAgeSec * 1000,
        recoveryAttempts: latest?.attempt ?? 0,
        recoveryExhausted:
          latest !== undefined &&
          latest.outcome === 'failed' &&
          latest.attempt >= settings.autoRecovery.maxAttempts,
        lastRecoveryAt: latest?.attemptedAt ?? null,
        nextRecoveryAt:
          settings.autoRecovery.enabled &&
          latest !== undefined &&
          !latest.outcome.startsWith('started') &&
          latest.attempt < settings.autoRecovery.maxAttempts
            ? latest.attemptedAt + settings.autoRecovery.cooldownSec * 1000
            : null,
      },
    ],
    running: runtime.status === 'running' ? 1 : 0,
    degraded: runtime.degraded === true ? 1 : 0,
    failing: failing ? 1 : 0,
    settings,
    recoveries: [...mockState.inspectionRecoveries].sort((a, b) => b.attemptedAt - a.attemptedAt),
    notifications: [],
  }
}

// ---------------------------------------------------------------------------
// 本地平台试跑：会话 + `[reply] ` 日志（`bot_inject` 的唯一可观察产出）
// ---------------------------------------------------------------------------

/**
 * 本地平台的固定会话（与后端契约逐字段对齐，别按"顺手"改）。
 *
 * 两个 id 不是一回事：
 * - `conversationId` 是**内部 UUID**（核心的 conversations 表主键，`bot_inject` 要的是它）；
 * - `externalId` 才是平台侧的 `local:default` 字面量（`local::DEFAULT_CONVERSATION_EXTERNAL_ID`）。
 *
 * 真机上 `local` 平台的 `bot_start` 内部会幂等地把这行建好（重复 start 不会堆孤儿，
 * `conversationId` 也不变），所以这里固定一个 UUID 形状的值，UI 拿它去注入才和真机同路。
 * `kind` 是开放字符串（`private` / `group` / `channel`），不要当枚举用。
 */
export const MOCK_CONVERSATION: ConversationSummary = {
  conversationId: '11111111-1111-4111-8111-111111111111',
  externalId: 'local:default',
  kind: 'private',
}

/**
 * 演示功能包：与 `community` 模板里的 `src/features/*` 同形。
 *
 * mock 不编译 TypeScript，也没有 isolate，所以这里只是**状态读模型**：用来在浏览器里
 * 把「Bot 默认 + 会话覆盖」的两层面板画出来，不代表功能包真的在跑。
 */
type MockFeatureDefinition = {
  id: string
  name: string
  description: string
  defaultEnabled: boolean
  commands: string[]
  capabilities: string[]
}

const MOCK_FEATURE_DEFS: MockFeatureDefinition[] = [
  {
    id: 'system',
    name: '系统菜单',
    description: '帮助与已启用功能列表',
    defaultEnabled: true,
    commands: ['帮助', 'help', '功能'],
    capabilities: ['state.kv'],
  },
  {
    id: 'checkin',
    name: '每日签到',
    description: '每天签到领积分，查看自己的积分',
    defaultEnabled: true,
    commands: ['签到', 'checkin', '我的', 'me'],
    capabilities: ['state.kv'],
  },
]

/** Bot 默认：`featureId -> { enabled, config }`；当前 mock 只有一个 bot。 */
const mockBotFeatureDefaults = new Map<
  string,
  { enabled: boolean; config: Record<string, unknown>; updatedAt: number }
>()

/** 会话覆盖：`conversationId -> featureId -> { enabled, config }`。 */
const mockFeatureOverrides = new Map<
  string,
  Map<string, { enabled: boolean; config: Record<string, unknown>; updatedAt: number }>
>()

/** `project_features` 的 mock：只读项目目录，不带任何状态。 */
export function mockListProjectFeatures(): ProjectFeatureView[] {
  return MOCK_FEATURE_DEFS.map((definition) => ({
    ...definition,
    manifestPath: `src/features/${definition.id}/feature.json`,
    sourcePath: `src/features/${definition.id}/index.ts`,
  }))
}

/** `bot_feature_defaults` 的 mock：Bot 默认 > 清单默认。 */
export function mockListFeatureDefaults(botId: string): FeatureDefaultView[] {
  if (botId !== BOT_ID) throw new Error(`bot_feature_defaults: 未知 bot（${botId}）`)
  return MOCK_FEATURE_DEFS.map((definition) => {
    const current = mockBotFeatureDefaults.get(definition.id)
    return {
      ...definition,
      enabled: current?.enabled ?? definition.defaultEnabled,
      config: current?.config ?? {},
      updatedAt: current?.updatedAt ?? null,
    }
  })
}

/** `bot_features` 的 mock：本会话覆盖 > Bot 默认 > 清单默认。 */
export function mockListFeatures(botId: string, conversationId: string): FeatureView[] {
  if (botId !== BOT_ID) throw new Error(`bot_features: 未知 bot（${botId}）`)
  if (conversationId !== MOCK_CONVERSATION.conversationId) {
    throw new Error(`bot_features: 会话不存在（${conversationId}）`)
  }
  const overrides = mockFeatureOverrides.get(conversationId)
  return MOCK_FEATURE_DEFS.map((definition) => {
    const override = overrides?.get(definition.id)
    const currentDefault = mockBotFeatureDefaults.get(definition.id)
    const botEnabled = currentDefault?.enabled ?? definition.defaultEnabled
    return {
      ...definition,
      botEnabled,
      botUpdatedAt: currentDefault?.updatedAt ?? null,
      enabled: override?.enabled ?? botEnabled,
      config: override?.config ?? currentDefault?.config ?? {},
      updatedAt: override?.updatedAt ?? null,
    }
  })
}

/** `bot_feature_default_set` 的 mock：写 Bot 默认后返回完整列表。 */
export function mockSetFeatureDefault(
  botId: string,
  featureId: string,
  enabled: boolean,
  config: Record<string, unknown> | null,
): FeatureDefaultView[] {
  const current = mockListFeatureDefaults(botId)
  const target = current.find((feature) => feature.id === featureId)
  if (!target) throw new Error(`bot_feature_default_set: 功能包不存在（${featureId}）`)
  mockBotFeatureDefaults.set(featureId, {
    enabled,
    config: config ?? target.config,
    updatedAt: Date.now(),
  })
  return mockListFeatureDefaults(botId)
}

/** `bot_feature_default_reset` 的 mock：删除 Bot 默认；不存在也成功。 */
export function mockResetFeatureDefault(
  botId: string,
  featureId: string,
): FeatureDefaultView[] {
  const current = mockListFeatureDefaults(botId)
  if (!current.some((feature) => feature.id === featureId)) {
    throw new Error(`bot_feature_default_reset: 功能包不存在（${featureId}）`)
  }
  mockBotFeatureDefaults.delete(featureId)
  return mockListFeatureDefaults(botId)
}

/** `bot_feature_set` 的 mock：写覆盖后返回完整列表。 */
export function mockSetFeature(
  botId: string,
  conversationId: string,
  featureId: string,
  enabled: boolean,
  config: Record<string, unknown> | null,
): FeatureView[] {
  const current = mockListFeatures(botId, conversationId)
  const target = current.find((feature) => feature.id === featureId)
  if (!target) throw new Error(`bot_feature_set: 功能包不存在（${featureId}）`)
  let overrides = mockFeatureOverrides.get(conversationId)
  if (!overrides) {
    overrides = new Map()
    mockFeatureOverrides.set(conversationId, overrides)
  }
  overrides.set(featureId, {
    enabled,
    config: config ?? target.config,
    updatedAt: Date.now(),
  })
  return mockListFeatures(botId, conversationId)
}

/** `bot_feature_reset` 的 mock：删除覆盖后返回完整列表；覆盖不存在也成功。 */
export function mockResetFeature(
  botId: string,
  conversationId: string,
  featureId: string,
): FeatureView[] {
  const current = mockListFeatures(botId, conversationId)
  if (!current.some((feature) => feature.id === featureId)) {
    throw new Error(`bot_feature_reset: 功能包不存在（${featureId}）`)
  }
  mockFeatureOverrides.get(conversationId)?.delete(featureId)
  return mockListFeatures(botId, conversationId)
}

/**
 * `bot_history` 的演示账本：一进一出，时间升序。
 *
 * `outbound` 的 `state` 是逐条送达状态（`pending` / `sent` / `failed`）；入站恒为空串。
 * mock 把出站标成 `pending`，不伪造成“平台已送达”。
 */
export const MOCK_BOT_HISTORY: BotHistoryMessage[] = [
  {
    direction: 'inbound',
    messageId: 'mock-in-1',
    text: '你好',
    senderId: 'mock-user',
    at: 1_700_000_000_000,
    state: '',
  },
  {
    direction: 'outbound',
    messageId: 'mock-out-1',
    text: '你好，我是演示 bot。',
    senderId: '',
    at: 1_700_000_001_000,
    state: 'pending',
  },
]

/**
 * 回复前缀的真源是 `crates/hbot-adapters/src/platforms/local/mod.rs` 的 `REPLY_PREFIX`。
 * UI 侧只按它过滤（`features/tryrun/replies.ts`），mock 也用它拼假回复 —— 两处字符串
 * 必须一致，否则浏览器里能跑通的链路到真机就一条都读不出来。
 */
export const REPLY_PREFIX = '[reply] '

/** mock 的运行日志（`logs.tail` 的数据源）；真机是 SQLite 的 run_log 表。 */
export const mockRunLogs: Array<RunLog & { botId: string }> = []

/** mock 的运行日志缓冲上界：与真机的 `logs_tail` 语义对齐（只留最近的一段）。 */
export const MOCK_RUN_LOG_LIMIT = 5_000

/**
 * 作业与等待面板的演示数据（`bot_jobs` / `bot_waits` 的数据源）。
 *
 * mock 里**没有作业引擎**（没有 isolate、没有 tick、没有 SQLite），所以这些行只能是
 * 演示：形状与真机一致，状态取几条典型值，用来在浏览器里把面板画出来。
 * 别把它接到 `bot.start` 上假装"作业真的会跑" —— 那会让 mock 下的面板骗人。
 */
export const mockViewStart = Date.now()
export const MOCK_JOBS: JobView[] = [
  {
    id: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa1',
    name: 'digest',
    state: 'pending',
    attempts: 0,
    budgetMs: 60_000,
    conversation: 'local:default',
    nextAt: mockViewStart - 1_000,
    lastError: null,
    createdAt: mockViewStart - 30_000,
  },
  {
    id: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa2',
    name: 'daily-report',
    state: 'running',
    attempts: 1,
    budgetMs: 120_000,
    conversation: null,
    nextAt: mockViewStart,
    lastError: null,
    createdAt: mockViewStart - 90_000,
  },
  {
    id: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa3',
    name: 'digest',
    state: 'failed',
    attempts: 3,
    budgetMs: 60_000,
    conversation: 'local:default',
    nextAt: mockViewStart - 600_000,
    lastError: 'HBOT_JOBS_FAILED: 清单里没有 onJob 钩子',
    createdAt: mockViewStart - 900_000,
  },
]

export const MOCK_WAITS: WaitView[] = [
  {
    id: 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb1',
    key: 'order-no',
    prompt: '请把订单号发给我',
    scope: 'conversation',
    state: 'pending',
    conversation: 'local:default',
    deadline: mockViewStart + 60_000,
    remindersLeft: 1,
    timeoutMs: 60_000,
    createdAt: mockViewStart - 5_000,
  },
  {
    id: 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb2',
    key: 'shipping-address',
    prompt: '收货地址发我一下',
    scope: 'sender',
    state: 'expired',
    conversation: 'local:default',
    deadline: mockViewStart - 120_000,
    remindersLeft: 0,
    timeoutMs: 60_000,
    createdAt: mockViewStart - 300_000,
  },
]

/** 人工工单面板的演示数据（`bot_tickets` 的数据源，来自 chat / workflow 模板的 KV 约定）。 */
export const MOCK_TICKETS: TicketView[] = [
  {
    id: 'TDEMO001',
    conversationId: 'cccccccc-cccc-4ccc-8ccc-ccccccccccc1',
    senderId: '10001',
    text: '我要投诉，东西一直没发货',
    reason: '命中高风险关键词',
    status: 'open',
    createdAt: mockViewStart - 12_000,
  },
  {
    id: 'TDEMO002',
    conversationId: 'cccccccc-cccc-4ccc-8ccc-ccccccccccc2',
    senderId: '10002',
    text: '账号被盗了，密码要改吗',
    reason: '命中高风险关键词',
    status: 'closed',
    createdAt: mockViewStart - 600_000,
  },
  {
    id: 'RDEMO003',
    conversationId: 'cccccccc-cccc-4ccc-8ccc-ccccccccccc3',
    senderId: '10003',
    text: '类型：退款\n称呼：张三\n联系电话：13800138000\n事项：订单 A123，申请退款',
    reason: '流程：退款',
    status: 'cancelled',
    createdAt: mockViewStart - 3_600_000,
  },
  {
    id: 'CDEMO004',
    conversationId: 'cccccccc-cccc-4ccc-8ccc-ccccccccccc4',
    senderId: '10004',
    text: '转人工：发票抬头开错了',
    reason: '转人工',
    status: 'claimed',
    createdAt: mockViewStart - 180_000,
  },
]

/**
 * 把注入的文本变成 bot 的回复行：**每行一条**，前缀 `[reply] `。
 *
 * 末尾换行不算"又多一条空回复"（`a\n` 是一行）；中间的空行保留，因为 `ctx.reply` 真的
 * 会逐行写出来 —— `[reply] ` 后面是空正文这件事 UI 也要能显示（见 `extractReplies` 的测试）。
 */
export function injectedReplyLines(text: string): string[] {
  const lines = text.split(/\r?\n/)
  while (lines.length > 0 && (lines[lines.length - 1] ?? '').trim().length === 0) lines.pop()
  return lines.map((line) => `${REPLY_PREFIX}收到：${line}`)
}

// ---------------------------------------------------------------------------
// 事件总线（mock 没有 `hbot://event`，用内存订阅模拟）
// ---------------------------------------------------------------------------

/** 订阅 mock 事件由 `mock-events.ts` 提供，这里重新导出以兼容现有调用方。 */

/** mock 记下的某个文件的断点（测试用；顺序与写入时一致）。 */
export function mockBreakpointsOf(file: string): DebugBreakpoint[] {
  return (mockBreakpoints.get(file) ?? []).map((entry) => ({ ...entry }))
}

/**
 * 手动造一条 `debug.paused`（**只给测试与手动调试用**，产品代码不该调用）。
 *
 * 为什么不是 mock 自己推：`docs/06-ide.md` §6.2 的暂停语义是"worker 真的卡在断点上"，
 * mock 没有插桩执行器，自动伪造只会让浏览器里看起来能调试、真机上却不会。所以暂停
 * 事件留一个显式入口：要验证调试面板（含"命中的条件"）时，由测试/人明确造一条。
 */
export function simulateMockPause(pause: {
  botId?: string
  file: string
  line: number
  /** 命中的条件原文；`null`/省略 = 无条件断点或单步暂停。 */
  condition?: string | null
}): void {
  emitMockEvent({
    type: 'debug.paused',
    botId: pause.botId ?? BOT_ID,
    file: pause.file,
    line: pause.line,
    condition: pause.condition ?? null,
    scopes: [],
    callStack: [{ name: 'onMessage', file: pause.file, line: pause.line, column: 1 }],
  })
}

// ---------------------------------------------------------------------------
// 搜索（`search_start` 回 `data: null`，命中合成一条 `file.search`）
// ---------------------------------------------------------------------------

export function nextSearchId(): string {
  mockState.searchSeq += 1
  return `mock-search-${mockState.searchSeq}`
}

/** 已取消、但事件还没送出的搜索 ID：送出前丢掉，模拟核心"取消后不再推"。 */
export const cancelledSearches = new Set<string>()

/**
 * mock 分发的回放基线时间（固定值，不用 `Date.now()`）。
 *
 * 为什么固定：面板把 `receivedAt` 格式化成时钟，卡在"现在"上会让断言随运行时刻漂移；
 * 三条事件彼此相隔一分钟，也顺手覆盖了"按时间顺序读"这条读法。
 */
export const MOCK_REPLAY_BASE_AT = 1_735_689_600_000

/**
 * mock 的回放条目：三种状态（`match` / `diff` / `error`）**各一条**。
 *
 * 为什么必须造出差异：回放面板的全部价值在于「历史 vs 重跑」的对照。若 mock 回一份全一致的
 * 报告，浏览器里永远看不到「多出 / 缺少 / 顺序不同」的标记 —— 这块 UI 在唯一能跑的模式下
 * 就无法验证（真机要跑起来才有数据）。
 */
export const MOCK_REPLAY_ENTRIES: readonly ReplayEntry[] = [
  {
    inboundId: 'mock-inbound-1',
    externalId: 'local:default',
    conversationExternalId: 'local:default',
    receivedAt: MOCK_REPLAY_BASE_AT,
    status: 'match',
    historical: ['在的，有什么可以帮你'],
    replayed: ['在的，有什么可以帮你'],
    same: ['在的，有什么可以帮你'],
    extra: [],
    missing: [],
    reordered: [],
    error: null,
  },
  {
    inboundId: 'mock-inbound-2',
    externalId: 'local:default',
    conversationExternalId: 'local:default',
    receivedAt: MOCK_REPLAY_BASE_AT + 60_000,
    status: 'diff',
    historical: ['收到，我看一下', '查到了：今天有 3 条待办', '稍后给你详细列表'],
    replayed: ['查到了：今天有 3 条待办', '收到，我看一下', '另外提醒你喝水'],
    same: [],
    extra: ['另外提醒你喝水'],
    missing: ['稍后给你详细列表'],
    reordered: [
      { text: '收到，我看一下', historicalIndex: 0, replayedIndex: 1 },
      { text: '查到了：今天有 3 条待办', historicalIndex: 1, replayedIndex: 0 },
    ],
    error: null,
  },
  {
    inboundId: 'mock-inbound-3',
    externalId: 'local:default',
    conversationExternalId: 'local:default',
    receivedAt: MOCK_REPLAY_BASE_AT + 120_000,
    status: 'error',
    historical: [],
    replayed: [],
    same: [],
    extra: [],
    missing: [],
    reordered: [],
    error: 'handler 抛错：TypeError: reply 不是函数（模拟改了 reply.ts 的签名）',
  },
]

/**
 * 造一份回放报告：`from` 按 `receivedAt` 下限过滤，`limit` 截断条数。
 *
 * 计数与 `entries` 取自**同一批**数据（截断之后的），所以面板上的统计永远和下面列出的条目对得上；
 * 真机核心是否对"整批"统计属于契约细节，UI 不依赖这一点。
 */
export function mockReplayReport(
  botId: string,
  from: number | null,
  limit: number | null,
): ReplayReport {
  // 0 / 负数不是"全量"而是非法参数（契约：`limit: null` 才是全量，`0` 是 -32002）。
  // 前端会先拦一道，但 mock 也照核心的形状拒一次 —— 两层都在，UI 的拦截才不是唯一防线。
  if (limit !== null && (!Number.isInteger(limit) || limit <= 0)) {
    throw new Error(`replay_run: limit 必须是正整数或 null（收到 ${limit}，-32002）`)
  }
  const inRange = MOCK_REPLAY_ENTRIES.filter(
    (entry) => from === null || entry.receivedAt >= from,
  )
  const entries = (limit === null ? inRange : inRange.slice(0, limit)).map((entry) => ({
    ...entry,
    historical: [...entry.historical],
    replayed: [...entry.replayed],
    same: [...entry.same],
    extra: [...entry.extra],
    missing: [...entry.missing],
    reordered: entry.reordered.map((change) => ({ ...change })),
  }))
  const count = (pick: (entry: ReplayEntry) => number): number =>
    entries.reduce((total, entry) => total + pick(entry), 0)
  return {
    project: MOCK_PROJECT_PATH,
    bot: botId,
    from,
    limit,
    events: entries.length,
    matchedEvents: entries.filter((entry) => entry.status === 'match').length,
    differingEvents: entries.filter((entry) => entry.status !== 'match' && entry.status !== 'error')
      .length,
    failedEvents: entries.filter((entry) => entry.status === 'error').length,
    same: count((entry) => entry.same.length),
    extra: count((entry) => entry.extra.length),
    missing: count((entry) => entry.missing.length),
    reordered: count((entry) => entry.reordered.length),
    entries,
  }
}

// ---------------------------------------------------------------------------
// 夹具：一份**内存文件系统** + 确定性重跑
// ---------------------------------------------------------------------------

/**
 * 夹具里一条事件的形状（与核心 `hbot_bot::event_json` 的十个键一致）。
 *
 * 注意它不是 `generated/` 里的 DTO —— 事件是 isolate 的入参，从来不过 wire，
 * 所以本地补一个最小接口；多出来的键核心会忽略，mock 也不造。
 */
export interface MockFixtureEvent {
  botId: string
  conversationId: string
  messageId: string
  externalId: string
  senderId: string
  /** 事件里 `text` 缺失时核心会补空串（`event_json` 的语义），所以这里也恒为字符串。 */
  text: string
  kind: string
  conversationExternalId: string
  receivedAt: number
  payload: { text: string }
}

/**
 * mock 的夹具"磁盘"：项目内相对路径 → 文件内容（事件数组）。
 *
 * 为什么真的存一份而不是每次回同一个常量：面板的「保存为夹具…」之后紧跟「运行夹具…」是
 * 一条连续操作，回常量会让第二次点击看起来像"没读到我刚存的那份"。同理，`fixture_run`
 * 读不到路径就**报错**（真机是 `-32002`），不静默造一份假夹具。
 */
export const mockFixtureFiles = new Map<string, MockFixtureEvent[]>()

/**
 * 夹具路径守卫：项目内 + `.json` 结尾。
 *
 * 与 `assertWritable` 的区别是这里**允许** `.hbot/` —— 夹具的默认位置就是
 * `.hbot/fixtures/`（它是运行数据，不是源码），真机也只对它做"项目内"这一条要求。
 */
export function assertFixturePath(path: string): string {
  const normalized = assertInsideProject(path)
  if (!normalized.toLowerCase().endsWith('.json')) {
    throw new Error(`夹具路径必须以 .json 结尾（${path}，-32002）`)
  }
  return normalized
}

/**
 * mock 的"handler"：把事件文本变成回复，**确定性**、没有随机量。
 *
 * 空文本会让它抛错 —— 这不是为了凑 `errors > 0`，而是照 `MOCK_REPLAY_ENTRIES` 里那条
 * error 条目（当时 handler 抛错，历史回复为空）保持同一条线索：夹具从回放条目导出，
 * 重跑时那条仍然炸。界面因此能在浏览器里看到"出错高亮"这条路径。
 */
export function mockFixtureHandler(text: string): string[] {
  if (text.trim().length === 0) {
    throw new Error('handler 抛错：事件没有文本，mock 的 handler 拒绝空文本')
  }
  return [`pong:${text}`]
}

/**
 * 造一批事件（`replay_save_fixture` 的"读库"那一步）。
 *
 * 数据源就是 `MOCK_REPLAY_ENTRIES`：mock 没有 SQLite，回放的历史与夹具的历史必须是
 * 同一批，否则"存了再跑"和"直接回放"在浏览器里会给出两套说法。
 */
export function mockFixtureEvents(
  botId: string,
  from: number | null,
  limit: number | null,
): MockFixtureEvent[] {
  if (limit !== null && (!Number.isInteger(limit) || limit <= 0)) {
    throw new Error(`replay_save_fixture: limit 必须是正整数或 null（收到 ${limit}，-32002）`)
  }
  const inRange = MOCK_REPLAY_ENTRIES.filter((entry) => from === null || entry.receivedAt >= from)
  const picked = limit === null ? inRange : inRange.slice(0, limit)
  return picked.map((entry, index) => {
    const text = entry.historical[0] ?? ''
    return {
      botId,
      conversationId: MOCK_CONVERSATION.conversationId,
      messageId: `mock-message-${index + 1}`,
      externalId: entry.externalId,
      senderId: '10086',
      text,
      kind: 'private',
      conversationExternalId: entry.conversationExternalId,
      receivedAt: entry.receivedAt,
      payload: { text },
    }
  })
}

/** 存夹具：校验路径与参数 → 写进内存 → 回 `SavedFixture`。 */
export function mockSaveFixture(
  botId: string,
  from: number | null,
  limit: number | null,
  path: string,
): SavedFixture {
  if (botId.length === 0) throw new Error('replay_save_fixture: botId 不能为空（-32002）')
  if (botId !== BOT_ID) throw new Error(`replay_save_fixture: 未知 bot（${botId}）`)
  const target = assertFixturePath(path)
  const events = mockFixtureEvents(botId, from, limit)
  if (events.length === 0) {
    throw new Error('replay_save_fixture: 这个范围里没有可保存的历史入站（-32001）')
  }
  mockFixtureFiles.set(target, events)
  return { path: target, events: events.length }
}

/** 跑夹具：只读那份内存文件，逐条过 `mockFixtureHandler`，一条出错不影响其余。 */
export function mockRunFixture(botId: string, path: string): FixtureRunReport {
  if (botId.length === 0) throw new Error('fixture_run: botId 不能为空（-32002）')
  // 故意**不**校验 botId 是不是演示 bot：这条命令在真机上不查库，库里没有那个 bot
  // 也照跑。mock 若在这里拒了，前端就会误以为"夹具重跑要求库里先有 bot"。
  const target = assertFixturePath(path)
  const events = mockFixtureFiles.get(target)
  if (events === undefined) {
    throw new Error(`fixture_run: 读不了夹具文件（${target}，不存在或不是 JSON 数组，-32002）`)
  }

  let replies = 0
  let errors = 0
  const entries = events.map((event, index) => {
    const text = event.text.trim().length === 0 ? null : event.text
    let entryReplies: string[] = []
    let error: string | null = null
    try {
      entryReplies = mockFixtureHandler(event.text)
      replies += entryReplies.length
    } catch (failure) {
      errors += 1
      error = failure instanceof Error ? failure.message : String(failure)
    }
    return {
      index,
      externalId: event.externalId,
      text,
      replies: entryReplies,
      error,
    }
  })

  return { path: target, events: events.length, replies, errors, entries }
}

/**
 * 浏览器 mock 的本地指标：只给固定演示值，形状与核心 `metrics_summary` 一致。
 *
 * 不按 mock 的日志现算——真机指标来自 `metrics` 表，日志只是旁证；mock 里现算会
 * 让设置页在两个后端看到不同的空/满状态，反而掩盖"真机没采集"的缺口。
 */
export function mockMetricsSummary(): MetricsSummary {
  const now = Date.now()
  return {
    generatedAt: now,
    windowStart: now - 30 * 24 * 60 * 60 * 1000,
    windowDays: 30,
    firstMessageSamples: 3,
    firstMessageP50Ms: 12_000,
    firstMessageP95Ms: 21_000,
    sessionCrashes: 0,
    agentRepairAttempts: 2,
    agentRepairSuccesses: 1,
    aiPromptTokens: 1_840,
    aiCompletionTokens: 640,
    aiCalls: 4,
  }
}

