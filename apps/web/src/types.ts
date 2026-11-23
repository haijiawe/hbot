export type Platform = 'qq' | 'feishu' | 'discord' | 'telegram' | 'wechat' | 'slack' | 'dingtalk' | 'minecraft'
export type PlatformGroup = 'domestic' | 'foreign' | 'game'
export type BotStatus = 'online' | 'degraded' | 'offline' | 'starting' | 'stopping'
export type NavKey = 'overview' | 'bots' | 'inspection' | 'studio' | 'roles' | 'platforms' | 'extensions' | 'logs' | 'settings'
export type Theme = 'light' | 'dark'

export type BotConnectionMode =
  | 'napcat-ws'
  | 'qq-official-ws'
  | 'feishu-long-connection'
  | 'feishu-webhook'
  | 'discord-gateway'
  | 'discord-interactions'
  | 'telegram-polling'
  | 'telegram-webhook'
  | 'wecom-webhook'
  | 'wecom-long-connection'
  | 'slack-socket-mode'
  | 'dingtalk-stream'
  | 'minecraft-client'

export interface BotPersona {
  role: string
  tone: string
  language: string
  systemPrompt: string
  welcome: string
  fallback: string
  handoff: string
  forbidden: string[]
  tags: string[]
}

export interface BotModelSettings {
  provider: string
  model: string
  temperature: number
  maxTokens: number
  contextTurns: number
}

export interface BotCapabilitySettings {
  knowledgeBase: string
  tools: string[]
  commands: string[]
  triggers: string[]
  memory: boolean
  autoReply: boolean
}

export interface BotSafetySettings {
  piiMasking: boolean
  contentFilter: '关闭' | '标准' | '严格'
  rateLimitPerMin: number
  allowedGroups: string[]
  adminUsers: string[]
}

export interface BotConnectionSettings {
  mode: BotConnectionMode
  endpoint: string
  appId: string
  secretRef: string
  tokenRef: string
  eventTypes: string[]
  docsUrl: string
  verified: boolean
  /** Minecraft：登录方式 offline / microsoft */
  auth?: string
  /** Minecraft：客户端版本 */
  version?: string
  /** Minecraft：RCON 主机（缺省复用 endpoint） */
  rconHost?: string
  /** Minecraft：RCON 端口 */
  rconPort?: number | null
  /** 反向代理 / 回调用端口 */
  reversePort?: number | null
  callbackPort?: number | null
  sandbox?: boolean
}

export interface BotProfile {
  persona: BotPersona
  model: BotModelSettings
  capability: BotCapabilitySettings
  safety: BotSafetySettings
  connection: BotConnectionSettings
  updatedAt: string
}

export interface BotManifest {
  schemaVersion?: string
  id?: string
  name?: string
  capabilities?: Array<{ id: string; provider: string; config?: Record<string, unknown> }>
  plugins?: Array<{ id: string; version?: string; enabled?: boolean }>
}

export interface Bot {
  id: string
  name: string
  platform: Platform
  account: string
  status: BotStatus
  latency: number
  messages: number
  successRate: number
  uptime: string
  groups: number
  cpu: number
  mem: number
  trend: number[]
  /** 真实子进程 PID，未运行为 null */
  pid: number | null
  /** 该实例独占的监听端口 */
  port: number
  /** Bot manifest：能力与插件绑定；旧 Bot 为 null */
  manifest?: BotManifest | null
  /** 是否期望运行（手动停止后为 false，避免离线误报告警） */
  desiredRunning?: boolean
  /** supervisor 累计拉起次数 */
  restarts: number
  /** 异常退出次数 */
  crashes: number
  /** 是否随 supervisor 启动 */
  autoStart?: boolean
  /** 启动命令预览 */
  command?: string
  /** 父进程（supervisor）PID */
  supervisorPid?: number
  /** 实例角色，例如「社群客服」 */
  role?: string
  description?: string
  tags?: string[]
  /** 绑定的工坊项目与版本 */
  projectId?: string
  projectVersion?: string
  /** 人设、模型、能力、安全与平台连接 */
  profile?: BotProfile
}

export interface CreateBotInput {
  name: string
  platform: Platform
  account: string
  groups: number
  port: number
  autoStart: boolean
  role?: string
  tone?: string
  description?: string
  tags?: string[]
  projectId?: string
  projectVersion?: string
  profile?: BotProfile
}

export interface BotMessageCitation {
  chunk: string
  score: number
  text: string
}

export interface BotMessageResult {
  ok: boolean
  id?: string
  reply?: string
  source?: string
  handoff?: boolean
  citations?: BotMessageCitation[]
  tools?: string[]
  trace?: string[]
  usage?: {
    model: string
    inputChars: number
    outputChars: number
    contextTurns: number
  }
  latencyMs?: number
  handled?: number
  maskedInput?: string
  error?: string
}

export interface LogEntry {
  id: string
  at: string
  level: 'info' | 'warn' | 'error' | 'debug'
  bot: string
  text: string
}

export interface AgentStep {
  label: string
  state: 'done' | 'run' | 'wait' | 'fail'
}

export interface AgentPlanStep {
  id: string
  tool: string
  label: string
  role: 'planner' | 'operator' | 'critic'
  args: Record<string, unknown>
  state: 'wait' | 'run' | 'done' | 'fail'
}

export interface AgentToolDefinition {
  name: string
  label: string
  description: string
  risk: 'read' | 'write' | 'high'
  role: 'planner' | 'operator' | 'critic' | string
  schema: {
    name?: string
    description?: string
    parameters?: {
      type?: string
      properties?: Record<string, { type?: string; description?: string; enum?: string[]; minimum?: number; maximum?: number; default?: unknown }>
      required?: string[]
      additionalProperties?: boolean
    }
  }
}

export interface PluginProvide {
  type: 'tool' | 'hook'
  id: string
  label: string
  description?: string
  risk: 'read' | 'write' | 'high'
}

export interface PluginToolDefinition {
  id: string
  label: string
  description: string
  risk: 'read' | 'write' | 'high'
  schema?: Record<string, unknown>
}

export interface PluginRecord {
  id: string
  name: string
  version: string
  description: string
  kind: 'tool' | 'hook' | 'bundle' | string
  entry: string
  permissions: string[]
  provides: PluginProvide[]
  signature: string
  signatureStatus?: 'verified' | 'invalid' | 'untrusted' | 'unsigned' | string
  integrityStatus?: 'verified' | 'invalid' | 'unverified' | string
  botId?: string
  scope: 'global' | string
  installedAt: string
  enabled: boolean
  status: 'installed' | 'active' | 'disabled' | 'error' | 'invalid' | string
  lastError?: string
  tools: PluginToolDefinition[]
}

export interface PluginCatalogItem extends Omit<PluginRecord, 'enabled' | 'status' | 'lastError' | 'tools'> {
  installed: boolean
  installedBots?: string[]
}

export interface AgentToolCall {
  id: string
  tool: string
  label: string
  risk: 'read' | 'write' | 'high'
  role: 'planner' | 'operator' | 'critic'
  args: Record<string, unknown>
  status: 'running' | 'done' | 'failed' | 'awaiting_approval' | 'skipped'
  output: string
  summary?: string
  durationMs: number
  startedAt: string
  next?: string
  data?: Record<string, unknown>
}

export interface AgentChange {
  id: string
  path: string
  kind: 'create' | 'update' | 'delete' | 'external'
  summary: string
  before: unknown
  after: unknown
  diff: string
  additions: number
  deletions: number
  restorable: boolean
  tool: string
  callId: string
}

export interface AgentCheckEvidence {
  key: string
  label: string
  detail: string
  state: 'wait' | 'running' | 'pass' | 'fail'
  source: 'project' | 'run'
  evidence: string
  durationMs?: number
}

export interface AgentRunMetrics {
  success: boolean
  firstPass: boolean
  durationMs: number
  steps: number
  changedPaths: number
  failedChecks: number
}

export interface AgentRunReview {
  verdict: 'pass' | 'warn' | 'fail'
  summary: string
  findings: string[]
  at: string
}

export interface AgentApprovalPreview {
  kind: 'file' | 'surface' | 'external' | 'command'
  target: string
  note: string
  diff?: string
  before?: string
  after?: string
  files?: { path: string; diff: string }[]
}

export interface AgentApproval {
  id: string
  callId: string
  stepId: string
  tool: string
  label: string
  reason: string
  risk: 'read' | 'write' | 'high'
  status: 'pending' | 'approved' | 'rejected'
  requestedAt: string
  decidedAt?: string
  preview?: AgentApprovalPreview
}

export interface AgentRunTrace {
  at: string
  type: 'plan' | 'tool' | 'approval' | 'guard' | 'done' | 'cancel' | 'change' | 'restore'
  detail: string
  state: 'run' | 'done' | 'wait' | 'fail'
}

export interface AgentRun {
  id: string
  projectId: string
  message: string
  status: 'running' | 'awaiting_approval' | 'completed' | 'unverified' | 'failed' | 'blocked' | 'budget_exceeded' | 'cancelled'
  reply: string
  plan: AgentPlanStep[]
  toolCalls: AgentToolCall[]
  approvals: AgentApproval[]
  usage: { steps: number; tokens: number; cost_usd: number; durationMs: number }
  trace: AgentRunTrace[]
  nextActions: string[]
  changes: AgentChange[]
  checks: AgentCheckEvidence[]
  metrics: AgentRunMetrics | null
  review: AgentRunReview | null
  restoredAt?: string | null
  executionDoc?: string | null
  designVersion?: string | null
  createdAt: string
  updatedAt: string
  model: string
  guardrail?: { blocked: boolean; reason: string } | null
}

export interface AgentMessage {
  id: string
  role: 'user' | 'agent'
  at: string
  text: string
  steps?: AgentStep[]
  run?: AgentRun
}

/* ---------- Bot 工坊 ---------- */
export type StudioTemplateId =
  | 'chat'
  | 'agent'
  | 'workflow'
  | 'community'
  | 'embedded'
  | 'realtime'
  | 'stream'
  | 'voice'
  | 'multi-agent'
  | 'game'
  | 'node'
export type BotArchetypeId =
  | 'knowledge'
  | 'task'
  | 'workflow'
  | 'community'
  | 'game'
  | 'realtime'
  | 'embedded'
  | 'voice'
  | 'multi-agent'
export type StudioStatus =
  | 'draft'
  | 'generating'
  | 'generated'
  | 'validating'
  | 'testing'
  | 'ready'
  | 'in_review'
  | 'published'
export type StudioCheckState = 'wait' | 'run' | 'pass' | 'fail'
export type StudioWorkPhase = 'idle' | 'working'
export type StudioWorkLogKind = 'cmd' | 'info' | 'ok' | 'warn'

export interface StudioWorkLog {
  id: string
  at: string
  kind: StudioWorkLogKind
  text: string
}

export interface StudioWorkState {
  phase: StudioWorkPhase
  task: string
  logs: StudioWorkLog[]
}

export interface StudioCheck {
  key: string
  label: string
  detail: string
  state: StudioCheckState
}

export interface StudioFile {
  path: string
  language: 'json' | 'python' | 'javascript' | 'markdown'
  content: string
}

export interface StudioTemplate {
  id: StudioTemplateId
  code: string
  name: string
  type: string
  lang: 'python' | 'node'
  entry: string
  desc: string
  bestFor: string
  tags: string[]
  color: string
}

export interface StudioDesignIntent {
  id: string
  label: string
  keywords: string[]
  reply: string
  handoff: boolean
}

export interface StudioDesignDoc {
  version: string
  objective: string
  audience: string
  scenarios: string[]
  intents: StudioDesignIntent[]
  boundaries: string[]
  acceptance: string[]
  fallback: string
  handoff: string
  channels: string[]
  template: string
  markdown: string
  updatedAt: string
}

export interface StudioProject {
  id: string
  name: string
  brief: string
  success: string
  template: StudioTemplateId
  status: StudioStatus
  version: string
  lang: 'python' | 'node'
  channels: string[]
  design?: StudioDesignDoc | null
  checks: StudioCheck[]
  files: StudioFile[]
  plan: AgentStep[]
  limits: {
    maxSteps: number
    maxCost: number
    timeout: number
    concurrency: number
  }
  policy: {
    dataClass: string
    allowNetwork: boolean
    tools: string
  }
  owner: string
  updatedAt: string
  publishedAt?: string
  surface: BotSurface
}

export type StudioSurfaceKey =
  | 'blueprint'
  | 'workbench'
  | 'capability'
  | 'orchestration'
  | 'evaluation'
  | 'release'
  | 'observe'
  | 'engineering'

export interface Blueprint {
  archetype: BotArchetypeId
  mission: string
  nonGoals: string[]
  persona: string
  model: string
  temperature: number
  maxTurns: number
  successMetric: string
  riskLevel: '低' | '中' | '高'
  fallback: string
  handoff: string
  owner: string
}

export interface KnowledgeSource {
  id: string
  name: string
  kind: '文档' | '网页' | '问答' | '表格'
  docs: number
  chunks: number
  status: '已同步' | '同步中' | '待配置'
  citation: boolean
  permission: string
  lastSync: string
  hitRate: number
}

export interface ToolParameter {
  name: string
  type: string
  required: boolean
  visible: boolean
}

export interface ToolAction {
  id: string
  name: string
  kind: '查询' | '写入' | '通知' | 'MCP'
  risk: '只读' | '写操作' | '高风险'
  description: string
  parameters: ToolParameter[]
  approval: boolean
  enabled: boolean
  lastRun?: string
}

export interface WorkflowNode {
  id: string
  label: string
  node: string
  state: 'done' | 'run' | 'wait'
  detail: string
}

export interface SubAgent {
  id: string
  name: string
  role: string
  status: '在线' | '待命' | '停用'
  context: string
}

export interface Orchestration {
  mode: '自主推理' | '流程编排' | '混合'
  autonomy: number
  maxSteps: number
  handoff: boolean
  workflow: WorkflowNode[]
  agents: SubAgent[]
}

export interface EvalCase {
  id: string
  input: string
  expected: string
  category: string
  state: 'pass' | 'fail' | 'wait'
  score: number
  latency: number
  note: string
}

export interface EvalRun {
  id: string
  at: string
  passed: number
  total: number
  score: number
  status: 'running' | 'done'
  failures: string[]
}

export interface Evaluation {
  cases: EvalCase[]
  runs: EvalRun[]
}

export interface Release {
  id: string
  env: '开发' | '预发' | '生产'
  version: string
  status: 'draft' | 'candidate' | 'live' | 'rolled_back'
  channels: string[]
  createdAt: string
  note: string
}

export interface SessionTrace {
  label: string
  detail: string
  state: 'done' | 'fail' | 'wait'
}

export interface BotSession {
  id: string
  at: string
  user: string
  channel: string
  status: '成功' | '转人工' | '失败'
  duration: number
  steps: number
  tokens: number
  cost: number
  satisfaction: number
  question: string
  trace: SessionTrace[]
}

export interface MemoryPolicy {
  session: boolean
  longTerm: boolean
  retentionDays: number
  piiMasking: boolean
  scope: string
}

export interface BotSurface {
  blueprint: Blueprint
  memory: MemoryPolicy
  knowledge: KnowledgeSource[]
  tools: ToolAction[]
  orchestration: Orchestration
  evaluation: Evaluation
  releases: Release[]
  sessions: BotSession[]
}

/* ---------- 平台适配器（运行层真实状态） ---------- */
export type AdapterState =
  | 'not_implemented'
  | 'not_configured'
  | 'credentials_missing'
  | 'ready'
  | 'connecting'
  | 'connected'
  | 'reconnecting'
  | 'error'
  | 'stopped'

export interface AdapterCounters {
  received: number
  delivered: number
  deduped: number
  failed: number
  reconnects: number
}

export interface AdapterSubscribedEvent {
  capabilityId: string
  native: string
}

export interface AdapterLastError {
  kind: string
  message: string
  at: string
}

/** 游戏/出站适配器可执行动作（Minecraft：chat / whisper / command） */
export interface AdapterActionField {
  key: string
  label: string
  type?: 'text' | 'textarea' | 'number' | string
  required?: boolean
  placeholder?: string
}

export interface AdapterAction {
  id: string
  label: string
  risk?: string
  argsHint?: string
  fields?: AdapterActionField[]
}

export interface AdapterInstance {
  botId: string
  platform: Platform
  mode: string
  adapterId: string
  label: string
  state: AdapterState
  reason: string
  since?: string | null
  implemented: boolean
  subscribedEvents: AdapterSubscribedEvent[]
  /** 适配器动作清单；非游戏适配器返回空数组 */
  actions?: AdapterAction[]
  counters: AdapterCounters
  lastEventAt?: string | null
  lastError: AdapterLastError | null
  endpoint?: string
}

/* ---------- 平台版图（候选平台事实清单，不等于本机实例） ---------- */
export type LandscapeStatus = 'implemented' | 'planned' | 'gated' | 'no_api'

export interface LandscapePlatform {
  id: string
  label: string
  platform: Platform | null
  kind: 'social' | 'game' | string
  status: LandscapeStatus
  modes: string[]
  requirement: string
  note: string
  docsUrl: string
  applyUrl?: string
  applyLabel?: string
}

export interface LandscapeGroup {
  id: string
  label: string
  platforms: LandscapePlatform[]
}

export interface LandscapeData {
  version?: string
  updatedAt?: string
  note?: string
  groups: LandscapeGroup[]
}

export interface AdapterEvent {
  id: string
  adapterId: string
  botId: string
  platform: Platform
  mode: string
  kind: string
  type: string
  text: string
  userId: string
  userName: string
  groupId: string
  chatId: string
  messageId: string
  at: string
  nativeType: string
}

export interface AdapterStatusDetail {
  ok: boolean
  adapter: AdapterInstance
  recentEvents: AdapterEvent[]
  recentErrors: AdapterLastError[]
}

export type AdapterControlAction = 'start' | 'stop' | 'restart'

export interface NewStudioProjectInput {
  name: string
  brief: string
  success: string
  template: StudioTemplateId
  channels: string[]
  limits: StudioProject['limits']
  policy: StudioProject['policy']
}
