/**
 * 浏览器 dev / 无 Tauri 时的内存后端（M0 占位）。
 *
 * 行为与真实核心对齐的部分：路径守卫（项目内、不写 `hbot.d.ts`、不写 `.hbot/`）、
 * 版本号单调递增、搜索（`search_start` 回 `data: null`、命中走 `file.search` 事件、
 * `column` 恒 1、`text` 是整行）、`bot.list` / `agent.send` 的返回形状（含会话 ID）。
 * 真实实现见 `crates/hbot-workspace` 与 `crates/hbot-rpc/src/app/handlers/`。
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
  BotPersona,
  BotProcessView,
  BotProfileConfig,
  BotChatReply,
  BotProfileView,
  DebugBreakpoint,
  DeployResult,
  DeviceSettings,
  DirEntry,
  DirListing,
  DeviceStatus,
  FixtureRunReport,
  HostProcessView,
  HostSettingsView,
  InspectionSnapshot,
  JobView,
  PluginCatalogEntryView,
  PluginInvokeResult,
  PluginView,
  ReleaseView,
  ReplayEntry,
  ReplayReport,
  RunLog,
  SavedFixture,
  StudioProjectView,
  TicketView,
  WaitView,
} from '../generated'
import type {
  BotRuntimeView,
  BotStatus,
  Command,
  CommandOutputs,
  CommandType,
  ConversationSummary,
  FileNode,
} from './ipc'
import { searchMatches } from './mock-search'
import { emitMockEvent } from './mock-events'

export { subscribeMockEvents } from './mock-events'

const BOT_ID = 'demo-bot'
const BOT_NAME = '演示 bot'
/**
 * mock 的 bot 平台是 `local`：试跑链路（`bot_inject` → `[reply] ` 日志）只有本地平台
 * 才有，换成真实平台名会让"注入之后不该联网"这条语义在浏览器里显得没有依据。
 */
const BOT_PLATFORM = 'local'
/** mock 的会话 ID：真机上由核心的 `state.ids()` 分配。 */
const MOCK_SESSION_ID = 'mock-session'

/**
 * mock 里记下的断点（`file -> { line, condition }`，与核心的 `Breakpoints` 同语义：
 * 全量覆盖、空集移除、`condition: null` 是无条件）。
 *
 * 只用来让"点了 gutter 之后命令确实发出去了"这件事在浏览器里可复现；mock **不伪造
 * `debug.paused`**（docs/06-ide.md §6.2 的暂停语义要真跑起来才有），所以调试面板在 mock
 * 下始终停在"未在调试"。想看暂停面板长什么样，用下面的 `simulateMockPause` 手动造一条
 * 事件（只给测试与手动调试，不该有产品代码调用它）。
 */
const mockBreakpoints = new Map<string, DebugBreakpoint[]>()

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
interface MockDeviceSession {
  botId: string
  sessionId: string
  state: string
  sub: string[]
  allowedApps: string[]
  grantedAt: number
  deadline: number
}

let mockDevice: MockDeviceSession | null = null

/** 真机上会话 ID 由核心的 `state.ids()` 分配；mock 用固定串（一台机只有一个设备）。 */
const MOCK_DEVICE_SESSION_ID = 'mock-device-session'
const MOCK_DEVICE_DEFAULT_MINUTES = 5
/** 契约上限：`device_grant` 的 `minutes` 超过 30 → `-32002`（docs/09 §8.1）。 */
const MOCK_DEVICE_MAX_MINUTES = 30

/** 当前 bot 的设备状态快照；没有会话时 `state: 'none'`（与核心一致，不是 `null`）。 */
function mockDeviceStatus(botId: string): DeviceStatus {
  const session = mockDevice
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
const MOCK_DEVICE_CAPABILITIES = ['screen', 'ocr', 'input', 'window', 'clipboard'] as const

/** 复制一份设置：调用方拿到的数组不该与 mock 的"磁盘"共享引用。 */
function cloneMockDeviceSettings(settings: DeviceSettings): DeviceSettings {
  return {
    ...settings,
    capabilities: [...settings.capabilities],
    allowedApps: [...settings.allowedApps],
  }
}

/** 校验用的硬上限：与 `MOCK_DEVICE_MAX_MINUTES` 同一个数（契约 30 分钟）。 */
function checkedMockDeviceSettings(next: DeviceSettings): DeviceSettings {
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

/** mock 的初始设置：与核心默认值一致（总开关关、能力全不勾、应用不设上限）。 */
let mockDeviceSettings: DeviceSettings = {
  enabled: false,
  capabilities: [],
  allowedApps: [],
  defaultMinutes: MOCK_DEVICE_DEFAULT_MINUTES,
  maxMinutes: MOCK_DEVICE_MAX_MINUTES,
  maxActionsPerSession: 10_000,
}

/**
 * mock 里登记过的项目（内存表，重启即清空）。
 *
 * 内存后端没有真实文件系统：**打开任何路径都落到同一条演示项目上**（`TREE` / `FILES`
 * 就是它的内容）。所以这张表只用来守住两件事 ——
 * ① `project_open` 之后文件树立刻有东西可点（否则"打开成功但树是空的"看起来像没接通）；
 * ② `project_create` 对"已登记同路径"回 `-32003`，与核心一致。
 */
interface MockProject {
  path: string
  name: string
  entry: string
}

const mockProjects = new Map<string, MockProject>()

/** mock 的默认演示项目路径（任务要求给一条假路径，便于在浏览器里走完整流程）。 */
export const MOCK_PROJECT_PATH = 'C:/work/demo'

/** 归一化 mock 的项目路径：正斜杠、去尾部斜杠、去首尾空白。 */
function normalizeMockProjectPath(path: string): string {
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
const MOCK_DIRS: Record<string, { parent: string | null; entries: DirEntry[] }> = {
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
function mockDirListing(path: string | null): DirListing {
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
function projectNameOf(path: string): string {
  const segments = path.split('/').filter((segment) => segment.length > 0)
  return segments[segments.length - 1] ?? 'project'
}

const HBOT_JSON = `{
  "name": "hbot-demo",
  "entry": "src/main.ts",
  "platform": "onebot11",
  "permissions": {
    "http": ["api.example.com"],
    "kv": true
  },
  "limits": {
    "steps": 12,
    "memoryMb": 32
  }
}
`

const TSCONFIG_JSON = `{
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

const HBOT_DTS = `// @generated by \`cargo xtask gen\`; 不要手改。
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

const README_MD = `# hbot-demo

一个用 HBot 写的示例 bot：收到 \`hello\` 回复 \`world\`。

- 入口：\`src/main.ts\`
- 清单：\`hbot.json\`
- 只允许相对路径 import，运行时不装 npm 依赖。
`

const MAIN_TS = [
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

const REPLY_TS = [
  '/** 纯函数：把入站文本变成一句回复；不依赖宿主 API。 */',
  'export function buildReply(text: string): string {',
  '  const trimmed = text.trim()',
  "  if (trimmed.length === 0) return '你什么都没说。'",
  "  if (trimmed === 'hello') return 'world'",
  '  return `收到：${trimmed}`',
  '}',
  '',
].join('\n')

const HANDLER_TS = [
  "import type { MessageContext } from 'hbot'",
  '',
  '/** 群消息处理：这里只做回复，真正的平台差异由适配器负责。 */',
  'export async function onGroupMessage(ctx: MessageContext, reply: string): Promise<void> {',
  '  ctx.log(`inbound: ${ctx.text}`)',
  '  await ctx.reply(reply)',
  '}',
  '',
].join('\n')

const TEST_TS = [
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

const FILES = new Map<string, string>([
  ['hbot.json', HBOT_JSON],
  ['tsconfig.json', TSCONFIG_JSON],
  ['hbot.d.ts', HBOT_DTS],
  ['README.md', README_MD],
  ['src/main.ts', MAIN_TS],
  ['src/lib/reply.ts', REPLY_TS],
  ['src/handlers/message.ts', HANDLER_TS],
  ['tests/message.test.ts', TEST_TS],
])

const VERSIONS = new Map<string, number>(
  [...FILES.keys()].map((path, index) => [path, index + 1]),
)

const TREE: FileNode[] = [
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

function versionOf(path: string): number {
  const version = VERSIONS.get(path)
  if (version === undefined) throw new Error(`文件不存在：${path}`)
  return version
}

/**
 * 写盘守卫：与 `hbot-workspace` 的规则对齐（docs/06-ide.md §4.2）。
 * 契约是"拒绝"而不是"静默失败"。
 */
/** 归一化项目内路径；越界（绝对路径、盘符、`..`）直接拒绝，读与写共用。 */
function assertInsideProject(path: string): string {
  const normalized = path.replace(/\\/g, '/')
  const segments = normalized.split('/')
  const absolute = normalized.startsWith('/') || /^[A-Za-z]:/.test(normalized)
  if (normalized.length === 0 || absolute || segments.includes('..')) {
    throw new Error(`拒绝：路径必须位于项目内（${path}）`)
  }
  return normalized
}

function assertWritable(path: string): void {
  const normalized = assertInsideProject(path)
  const segments = normalized.split('/')
  if (segments[0] === '.hbot') {
    throw new Error(`拒绝写入：${path} 属于运行数据（.hbot/）`)
  }
  if (normalized === 'hbot.d.ts') {
    throw new Error('拒绝写入：hbot.d.ts 由核心生成，请改 Rust 侧 dts.rs')
  }
}

/** mock 的 bot 运行态：只有 `bot.start` / `bot.stop` 能改它，UI 不参与。 */
let mockStatus: BotStatus = 'stopped'
let mockUpdatedAt = Date.now()
/** 本轮启动时刻；停止后为 `null`，对应真机"没有 supervisor 就没有 uptime"。 */
let mockStartedAt: number | null = null
/** mock outbox 计数器：只随启停增长，别在每次查询时编随机数。 */
const mockOutbox = { sent: 0, retried: 0, failed: 0 }

function mockBotSummary() {
  return {
    botId: BOT_ID,
    name: BOT_NAME,
    platform: BOT_PLATFORM,
    status: mockStatus,
    updatedAt: mockUpdatedAt,
  }
}

/**
 * mock 的运行态读模型。
 *
 * 真机未运行时指标字段是 `null`；mock 也照这个来，不把 0 当"没数据"。
 * `queueDepth` / `startupSteps` 只在运行中才有值，和真机的 supervisor 快照同口径。
 */
function mockBotRuntime(): BotRuntimeView {
  const running = mockStatus === 'running'
  return {
    botId: BOT_ID,
    name: BOT_NAME,
    platform: BOT_PLATFORM,
    status: mockStatus,
    startedAt: running ? mockStartedAt : null,
    uptimeSec:
      running && mockStartedAt !== null
        ? Math.max(0, Math.floor((Date.now() - mockStartedAt) / 1000))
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
  }
}

/** mock 的平台目录：只列本项目真有的 3 个适配器，不假装其余 6 个可用。 */
function mockPlatformCatalog() {
  return [
    {
      id: 'onebot11',
      name: 'OneBot 11',
      status: 'native',
      adapter: 'OneBot 11 正向 WebSocket',
      connectionFields: ['url'],
      capabilities: ['receive', 'send', 'health', 'ws-ping'],
      note: '演示适配器：正向 WS 收发，被动回复绑定 reply_to。',
    },
    {
      id: 'qq_official',
      name: 'QQ 官方机器人',
      status: 'native',
      adapter: 'QQ 开放平台机器人',
      connectionFields: ['appId', 'clientSecret'],
      capabilities: ['receive', 'send', 'health', 'op-ack'],
      note: '演示适配器：openid 与 OneBot 的群号是两套命名空间。',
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
  ]
}

/** mock 的知识检索：从演示文件里按子串找段落，命中必须真的来自 FILES。 */
function mockKnowledgeSearch(botId: string, query: string, limit: number) {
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
const mockReleases: ReleaseView[] = []
const mockReleaseArtifacts = new Map<string, Map<string, string>>()

/** mock 的工坊工作面；真机写 `.hbot/studio.json`，这里只留内存。 */
let mockSurface = 'workbench'

/** mock 的进程模式；演示后端始终一个 Bot。 */
let mockProcessMode = 'project'

function mockBotCount(): number {
  return 1
}

function mockBotProcess(): BotProcessView {
  const scope = mockProcessMode === 'bot' ? 'bot' : 'project'
  return {
    mode: mockProcessMode,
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
const mockPlugins: PluginView[] = [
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

const mockPluginCatalog: PluginCatalogEntryView[] = [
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

function mockFindPlugin(pluginId: string): PluginView {
  const plugin = mockPlugins.find((item) => item.id === pluginId)
  if (plugin === undefined) throw new Error(`plugin: 未知插件（${pluginId}）`)
  return plugin
}

function mockInvokePluginTool(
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

function mockStudioProject(): StudioProjectView {
  const runtime = mockBotRuntime()
  return {
    projectRoot: MOCK_PROJECT_PATH,
    projectName: 'hbot-demo',
    fileCount: FILES.size,
    manifest: {
      name: 'hbot-demo',
      entry: 'src/main.ts',
      platform: 'onebot11',
      manifestHash: mockManifestHash,
    },
    manifestError: null,
    bots: [{ summary: mockBotSummary(), runtime }],
    surface: mockSurface,
    studioHash: `mock-studio-${mockSurface}`,
    studioError: null,
  }
}

function mockPublishRelease(): ReleaseView {
  if (mockStatus === 'running') throw new Error('release_publish: 先停止 Bot 再发布')
  const version = `v${mockReleases.length + 1}`
  const sizeBytes = [...FILES.values()].reduce(
    (total, content) => total + new TextEncoder().encode(content).length,
    0,
  )
  const release: ReleaseView = {
    version,
    createdAt: Date.now(),
    artifactHash: `mock-${version}-${Date.now()}`,
    manifestHash: mockManifestHash,
    fileCount: FILES.size,
    sizeBytes,
    botsHash: `mock-bots-${mockManifestHash.slice(0, 8)}`,
    botsCount: 1,
  }
  mockReleases.unshift(release)
  mockReleaseArtifacts.set(version, new Map(FILES))
  return release
}

function mockRollbackRelease(version: string): ReleaseView {
  if (mockStatus === 'running') throw new Error('release_rollback: 先停止 Bot 再回滚')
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

/** mock 的清单人设：`null` = 清单没有 `persona`（与真机“不伪造默认人设”同口径）。 */
let mockPersona: BotPersona | null = {
  name: BOT_NAME,
  title: '演示客服',
  summary: '把用户问题整理成可执行的下一步，不承诺做不到的事。',
  boundaries: ['不代替用户做付款操作'],
  channels: ['local'],
  tags: ['demo', 'support'],
  source: null,
}
let mockManifestHash = 'mock-manifest-hash'
let mockBotsHash = 'mock-bots-hash'
let mockPersonaSource: 'bots' | 'project' = 'bots'
let mockProfileConfig: BotProfileConfig = {
  persona: mockPersona,
  systemPrompt: '只回答演示项目里的问题。',
  model: { provider: null, model: null, temperature: null },
  knowledge: [],
  tools: [],
  permissions: { allow: [], deny: [] },
}

/** mock 的项目级资料：身份来自 demo bot，人设来自上面的内存状态。 */
function mockBotProfile(): BotProfileView {
  return {
    botId: BOT_ID,
    name: BOT_NAME,
    platform: BOT_PLATFORM,
    status: mockStatus,
    projectRoot: '/mock/project',
    projectName: '演示项目',
    entry: 'src/main.ts',
    persona: mockProfileConfig.persona ?? mockPersona,
    personaSource: mockPersonaSource,
    profile: mockProfileConfig,
    profileError: null,
    capabilities: ['history', 'kv', 'ai'],
    manifestError: null,
    manifestHash: mockManifestHash,
    botsHash: mockBotsHash,
  }
}

/** mock 的宿主进程指标：进程同壳，这里给的是浏览器进程的占位值（不是每个 Bot 的 PID）。 */
function mockHostProcess(): HostProcessView {
  return {
    pid: 4242,
    name: 'hbot-mock',
    cpuPercent: 1.5,
    memoryBytes: 64 * 1024 * 1024,
    virtualMemoryBytes: 256 * 1024 * 1024,
    uptimeSec: Math.max(1, Math.floor(performance.now() / 1000)),
  }
}

function setMockStatus(status: BotStatus): void {
  mockStatus = status
  mockUpdatedAt = Date.now()
  mockStartedAt = status === 'running' ? Date.now() : null
}

/**
 * mock 的巡检快照：用同一份 `mockStatus` / `mockRunLogs` 拼出来，不编第二套数据源。
 *
 * 与真机一致：只读聚合，不派发恢复；`failing` 的判据是“连续失败 > 0 或窗口内有 error”。
 */
function mockInspectionSnapshot(): InspectionSnapshot {
  const runtime = mockBotRuntime()
  const recentLogs = mockRunLogs.filter((row) => row.botId === BOT_ID)
  const recentErrors = recentLogs.filter((row) => row.level === 'error').length
  const recentWarnings = recentLogs.filter((row) => row.level === 'warn').length
  const lastLogAt = recentLogs.at(-1)?.at ?? null
  const lastErrorAt = recentLogs.filter((row) => row.level === 'error').at(-1)?.at ?? null
  const failing = (runtime.consecutiveFailures ?? 0) > 0 || recentErrors > 0
  const now = Date.now()
  const errorAfterState =
    lastErrorAt !== null && mockAlertUpdatedAt !== null && lastErrorAt > mockAlertUpdatedAt
  let alertPhase: InspectionSnapshot['bots'][number]['alertPhase'] = 'clear'
  if (failing) {
    if (mockAlertSilencedUntil !== null && mockAlertSilencedUntil > now && !errorAfterState) {
      alertPhase = 'silenced'
    } else if (mockAlertAckedAt !== null && !errorAfterState) {
      alertPhase = 'acknowledged'
    } else {
      alertPhase = 'open'
    }
  }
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
        acknowledgedAt: mockAlertAckedAt,
        silencedUntil: mockAlertSilencedUntil,
      },
    ],
    running: runtime.status === 'running' ? 1 : 0,
    degraded: runtime.degraded === true ? 1 : 0,
    failing: failing ? 1 : 0,
  }
}

let mockAlertAckedAt: number | null = null
let mockAlertSilencedUntil: number | null = null
let mockAlertUpdatedAt: number | null = null

/**
 * 浏览器 mock 的宿主设置：形状与 `settings_get` 的安全投影逐字段对齐。
 *
 * 真机读的是 `<data_dir>/agent.json`；mock 没有磁盘，只保留一份内存值。`apiKey`
 * 永远只给 `apiKeyPresent`，没有值可漏；`envOverrides` 在浏览器里是空的。
 */
let mockHostSettings: HostSettingsView = {
  agentConfigPath: '（浏览器 mock 无 data_dir）/agent.json',
  baseUrl: null,
  model: null,
  provider: 'openai',
  maxSteps: 40,
  sandbox: 'workspace_write',
  allowedPrograms: [],
  apiKeyPresent: false,
  apiKeyStorage: 'missing',
  envOverrides: [],
  warnings: [],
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
const MOCK_CONVERSATION: ConversationSummary = {
  conversationId: '11111111-1111-4111-8111-111111111111',
  externalId: 'local:default',
  kind: 'private',
}

/**
 * 回复前缀的真源是 `crates/hbot-adapters/src/platforms/local/mod.rs` 的 `REPLY_PREFIX`。
 * UI 侧只按它过滤（`features/tryrun/replies.ts`），mock 也用它拼假回复 —— 两处字符串
 * 必须一致，否则浏览器里能跑通的链路到真机就一条都读不出来。
 */
const REPLY_PREFIX = '[reply] '

/** mock 的运行日志（`logs.tail` 的数据源）；真机是 SQLite 的 run_log 表。 */
const mockRunLogs: Array<RunLog & { botId: string }> = []

/** mock 的运行日志缓冲上界：与真机的 `logs_tail` 语义对齐（只留最近的一段）。 */
const MOCK_RUN_LOG_LIMIT = 5_000

/**
 * 作业与等待面板的演示数据（`bot_jobs` / `bot_waits` 的数据源）。
 *
 * mock 里**没有作业引擎**（没有 isolate、没有 tick、没有 SQLite），所以这些行只能是
 * 演示：形状与真机一致，状态取几条典型值，用来在浏览器里把面板画出来。
 * 别把它接到 `bot.start` 上假装"作业真的会跑" —— 那会让 mock 下的面板骗人。
 */
const mockViewStart = Date.now()
const MOCK_JOBS: JobView[] = [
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

const MOCK_WAITS: WaitView[] = [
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
const MOCK_TICKETS: TicketView[] = [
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
]

/**
 * 把注入的文本变成 bot 的回复行：**每行一条**，前缀 `[reply] `。
 *
 * 末尾换行不算"又多一条空回复"（`a\n` 是一行）；中间的空行保留，因为 `ctx.reply` 真的
 * 会逐行写出来 —— `[reply] ` 后面是空正文这件事 UI 也要能显示（见 `extractReplies` 的测试）。
 */
function injectedReplyLines(text: string): string[] {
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

let searchSeq = 0

function nextSearchId(): string {
  searchSeq += 1
  return `mock-search-${searchSeq}`
}

/** 已取消、但事件还没送出的搜索 ID：送出前丢掉，模拟核心"取消后不再推"。 */
const cancelledSearches = new Set<string>()

/**
 * mock 分发的回放基线时间（固定值，不用 `Date.now()`）。
 *
 * 为什么固定：面板把 `receivedAt` 格式化成时钟，卡在"现在"上会让断言随运行时刻漂移；
 * 三条事件彼此相隔一分钟，也顺手覆盖了"按时间顺序读"这条读法。
 */
const MOCK_REPLAY_BASE_AT = 1_735_689_600_000

/**
 * mock 的回放条目：三种状态（`match` / `diff` / `error`）**各一条**。
 *
 * 为什么必须造出差异：回放面板的全部价值在于「历史 vs 重跑」的对照。若 mock 回一份全一致的
 * 报告，浏览器里永远看不到「多出 / 缺少 / 顺序不同」的标记 —— 这块 UI 在唯一能跑的模式下
 * 就无法验证（真机要跑起来才有数据）。
 */
const MOCK_REPLAY_ENTRIES: readonly ReplayEntry[] = [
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
function mockReplayReport(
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
interface MockFixtureEvent {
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
const mockFixtureFiles = new Map<string, MockFixtureEvent[]>()

/**
 * 夹具路径守卫：项目内 + `.json` 结尾。
 *
 * 与 `assertWritable` 的区别是这里**允许** `.hbot/` —— 夹具的默认位置就是
 * `.hbot/fixtures/`（它是运行数据，不是源码），真机也只对它做"项目内"这一条要求。
 */
function assertFixturePath(path: string): string {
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
function mockFixtureHandler(text: string): string[] {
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
function mockFixtureEvents(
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
function mockSaveFixture(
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
function mockRunFixture(botId: string, path: string): FixtureRunReport {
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
  if (command.profile) mockProfileConfig = command.profile
  mockPersonaSource = 'bots'
  mockBotsHash = `mock-bots-${Date.now()}`
  return mockBotProfile()
}

/** 成功只回 `data: null` 的命令共用同一个 handler，避免 18 条各写一遍。 */
const voidHandler = (): null => null

/**
 * 72 条 UI 命令的 mock 处理器。
 *
 * `satisfies MockHandlers` 是编译期闸门：`CommandType` 新增一条命令时，这里没有
 * 对应 handler 会直接报错，而不是落到运行时的「未实现的命令」。`ipc-mock.ts`
 * 不再是 72 个 `case` 的 switch；行为实现仍留在本文件的内存状态旁边。
 */
export const MOCK_HANDLERS = {
  'workspace.tree': () =>
    // 只有一条演示项目（见 `MockProject` 的注释）：无论 `project_open` 打开的是哪个
    // 路径，树都来自 `TREE`。真机上这里由核心按"当前 project 根"现扫。
    structuredClone(TREE),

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

  'bot.chat': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_chat: 未知 bot（${command.botId}）`)
    const last = command.messages[command.messages.length - 1]
    if (!last || last.role !== 'user' || last.content.trim() === '') {
      throw new Error('bot_chat: 最后一条必须是非空 user 消息')
    }
    const persona = mockProfileConfig.persona
    const reply: BotChatReply = {
      text: `${persona?.name ? `我是${persona.name}。` : ''}（mock）收到：${last.content.trim()}`,
      model: 'mock-chat',
      promptTokens: last.content.length,
      completionTokens: 12,
    }
    return reply
  },

  'bot.profile-set': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_profile_set: 未知 bot（${command.botId}）`)
    if (command.baseHash !== undefined && command.baseHash !== null && command.baseHash !== mockBotsHash) {
      throw new Error('bot_profile_set: bots.json 已被外部改动（baseHash 不匹配）')
    }
    mockProfileConfig = command.profile
    mockPersonaSource = 'bots'
    mockBotsHash = `mock-bots-${Date.now()}`
    return mockBotProfile()
  },

  'bot.create': createOrUpdateBot,
  'bot.update': createOrUpdateBot,

  'bot.delete': (command) => {
    if (command.botId !== BOT_ID) throw new Error('bot_delete: 未知 bot')
    throw new Error('bot_delete: 演示后端只有这一个 bot，不能删除')
  },

  'bot.persona-set': (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_persona_set: 未知 bot（${command.botId}）`)
    if (command.persona.name.trim().length === 0) throw new Error('bot_persona_set: 人设名不能为空')
    if (command.baseHash !== undefined && command.baseHash !== null && command.baseHash !== mockManifestHash) {
      throw new Error('bot_persona_set: hbot.json 已被外部改动（baseHash 不匹配）')
    }
    mockPersona = command.persona
    mockProfileConfig = { ...mockProfileConfig, persona: command.persona }
    mockPersonaSource = 'project'
    mockManifestHash = `mock-manifest-${Date.now()}`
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
    if (mockStatus !== 'running') {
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

  bot_waits: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_waits: 未知 bot（${command.botId}）`)
    return command.limit > 0 ? MOCK_WAITS.slice(0, command.limit) : MOCK_WAITS
  },

  bot_tickets: (command) => {
    if (command.botId !== BOT_ID) throw new Error(`bot_tickets: 未知 bot（${command.botId}）`)
    return command.limit > 0 ? MOCK_TICKETS.slice(0, command.limit) : MOCK_TICKETS
  },

  // 巡检快照：与真机同口径的只读聚合，数据来自同一个 mockStatus / mockRunLogs。
  inspection_snapshot: () => mockInspectionSnapshot(),

  // 工坊项目聚合：mock 的项目只有一套演示文件，所以这里从同一份 FILES / bot 状态拼。
  studio_project: () => mockStudioProject(),

  studio_surface_set: (command) => {
    mockSurface = command.surface
    return { surface: mockSurface, studioHash: `mock-studio-${mockSurface}` }
  },

  platform_catalog: () => mockPlatformCatalog(),

  knowledge_search: (command) => mockKnowledgeSearch(command.botId, command.query, command.limit),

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
    mockProcessMode = command.mode
    return mockBotProcess()
  },

  release_publish: () => mockPublishRelease(),

  release_rollback: (command) => mockRollbackRelease(command.version),

  release_deploy: (command) => {
    if (mockStatus === 'running') throw new Error('release_deploy: 先停止 Bot 再部署')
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
      mockAlertAckedAt = now
      mockAlertSilencedUntil = null
    } else if (command.action === 'silence') {
      const minutes = command.silenceMinutes ?? 0
      if (minutes < 1 || minutes > 1440) throw new Error(`silenceMinutes=${minutes} 超出范围（1–1440）`)
      mockAlertSilencedUntil = now + minutes * 60_000
    } else {
      mockAlertAckedAt = null
      mockAlertSilencedUntil = null
    }
    mockAlertUpdatedAt = now
    return null
  },

  // 宿主设置：mock 只改内存，形状与真机的安全投影一致。校验照核心的写路径来，
  // 免得浏览器里“非法值也能保存”给出一份与真机相反的体验。
  settings_get: () => ({ ...mockHostSettings }),

  settings_set: (command) => {
    const patch = command.settings
    const next = { ...mockHostSettings }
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
    mockHostSettings = next
    return { ...mockHostSettings }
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
    mockDevice = {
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
    mockDevice = null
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
  deviceSettingsGet: () => cloneMockDeviceSettings(mockDeviceSettings),

  deviceSettingsSet: (command) => {
    mockDeviceSettings = checkedMockDeviceSettings(command.settings)
    return cloneMockDeviceSettings(mockDeviceSettings)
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
    if (mockProjects.has(path)) {
      throw new Error(`project_create: 该路径已登记为项目（${path}，-32003）`)
    }
    mockProjects.set(path, { path, name, entry: 'src/main.ts' })
    return { path, name, entry: 'src/main.ts' }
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
