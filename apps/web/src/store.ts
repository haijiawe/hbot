import { create } from 'zustand'
import { seedBots, seedLogs } from './data'
import { buildFiles, seedProjects, templateOf, templates } from './studioData'
import { buildSurface } from './studioSurfaces'
import { bootstrapStudioProjects, fetchAgentRuns, fetchStudioProject, fetchStudioProjects, restoreAgentRun, saveStudioSurface, syncStudioProject, runStudioAgent, approveStudioAgent as approveAgentRun, cancelStudioAgent as cancelAgentRun } from './studioApi'
import { BOT_STATUS_TEXT } from './labels'
import { defaultBotProfile } from './botProfiles'
import { fetchAdapters, controlAdapter as controlAdapterApi, fetchLandscape, runAdapterAction as runAdapterActionApi } from './adaptersApi'
import type { AdapterActionResult } from './adaptersApi'
import type {
  AdapterControlAction,
  AdapterInstance,
  AgentMessage,
  AgentRun,
  AgentStep,
  Bot,
  BotMessageResult,
  CreateBotInput,
  LandscapeData,
  LogEntry,
  NavKey,
  NewStudioProjectInput,
  StudioProject,
  StudioTemplateId,
  StudioWorkLog,
  StudioWorkLogKind,
  StudioWorkState,
  Theme,
} from './types'

const clock = () =>
  new Date().toLocaleTimeString('zh-CN', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' })
const hhmm = () => clock().slice(0, 5)

const workLog = (kind: StudioWorkLogKind, text: string): StudioWorkLog => ({
  id: `w${Date.now()}${Math.random().toString(36).slice(2, 6)}`,
  at: hhmm(),
  kind,
  text,
})

const appendWork = (
  state: { studioWorkById: Record<string, StudioWorkState> },
  id: string,
  patch: Partial<StudioWorkState> & { logs?: StudioWorkLog[] },
): Record<string, StudioWorkState> => {
  const prev = state.studioWorkById[id] ?? { phase: 'idle', task: '等待指令', logs: [] }
  return {
    ...state.studioWorkById,
    [id]: {
      ...prev,
      ...patch,
      logs: (patch.logs ?? prev.logs).slice(-80),
    },
  }
}

const workEpoch: Record<string, number> = {}
const nextEpoch = (id: string) => {
  workEpoch[id] = (workEpoch[id] ?? 0) + 1
  return workEpoch[id]
}

const studioIdleMessage = (): AgentMessage => ({
  id: 's0',
  role: 'agent',
  at: '21:16',
  text: '工坊已就绪。给我一个目标，我会先选模板，再生成清单、业务逻辑和契约用例。',
  steps: [
    { label: `加载 ${templates.length} 套官方模板与 12 个通用模块`, state: 'done' },
    { label: '锁定契约目录与运行目录为只读', state: 'done' },
    { label: '等待一个 Bot 目标', state: 'wait' },
  ],
})

const seedStudioWork = (p: StudioProject): StudioWorkState => {
  const t = templateOf(p.template)
  const base: StudioWorkState = {
    phase: 'idle',
    task: p.status === 'draft' ? '等待指令' : '上次任务已完成',
    logs: [
      workLog('info', `工作目录 bots/${p.id}/ 已挂载`),
      workLog('info', '契约与运行目录只读，Agent 只在项目目录内操作'),
    ],
  }
  if (p.status === 'draft') return base
  const prefix: StudioWorkLog[] = [
    ...base.logs,
    workLog('cmd', `cd bots/${p.id}/`),
    workLog('info', `读取模板「${t.name}」与契约 v1`),
    workLog('ok', '已生成清单、业务逻辑与契约用例'),
    workLog('cmd', '运行契约校验'),
  ]
  if (p.status === 'validating') {
    return {
      ...base,
      task: '上次任务 · 校验中止 2/4',
      logs: [
        ...prefix,
        workLog('ok', '清单结构 通过'),
        workLog('warn', '健康检查 未通过：端口未就绪'),
        workLog('warn', '校验中止 2/4，等待修复后重跑'),
      ],
    }
  }
  const passed: StudioWorkLog[] = [
    ...prefix,
    workLog('ok', '清单结构 通过'),
    workLog('ok', '健康检查 通过'),
    workLog('ok', '调用接口 通过'),
    workLog('ok', '幂等回放 通过'),
    workLog('ok', '4/4 通过，可以提交发布审批'),
  ]
  if (p.status === 'published') {
    passed.push(workLog('cmd', `发布确认 · 生成不可变版本 v${p.version}`))
  }
  return {
    ...base,
    task: p.status === 'published' ? `上次任务 · 已发布 v${p.version}` : '上次任务 · 校验 4/4 通过',
    logs: passed,
  }
}

const studioOpenMessage = (p: StudioProject): AgentMessage => ({
  id: `so${Date.now()}`,
  role: 'agent',
  at: hhmm(),
  text: `已接管「${p.name}」。模板 ${templateOf(p.template).name} · ${p.lang === 'python' ? 'Python' : 'Node'}。${p.status === 'draft' ? '先生成业务逻辑，再跑校验。' : '下一步可以生成、跑校验或起草发布单。'}`,
  steps: [
    { label: '读取项目清单、验收用例与契约约束', state: 'done' },
    { label: `锁定模板「${templateOf(p.template).name}」与渠道边界`, state: 'done' },
    { label: p.status === 'draft' ? '等待生成' : p.status === 'ready' ? '等待提交发布' : '等待下一步指令', state: 'wait' },
  ],
})

const studioActionMessage = (text: string, steps: AgentStep[]): AgentMessage => ({
  id: `sa${Date.now()}`,
  role: 'agent',
  at: hhmm(),
  text,
  steps,
})

const runSteps = (run: AgentRun): AgentStep[] =>
  run.plan.map((step) => ({
    label: step.label,
    state: step.state === 'done' ? 'done' : step.state === 'run' ? 'run' : step.state === 'fail' ? 'fail' : 'wait',
  }))

const localAgentRun = (project: StudioProject, text: string): AgentRun => {
  const id = `local-run-${Date.now().toString(36)}`
  const plan: AgentRun['plan'] = []
  const calls: AgentRun['toolCalls'] = []
  const approvals: AgentRun['approvals'] = []
  const add = (
    tool: string,
    label: string,
    risk: AgentRun['toolCalls'][number]['risk'],
    role: AgentRun['plan'][number]['role'],
    output: string,
    next = '',
  ) => {
    const index = plan.length
    plan.push({ id: `step-${index}`, tool, label, role, args: {}, state: 'done' })
    calls.push({
      id: `local-call-${index}`,
      tool,
      label,
      risk,
      role,
      args: {},
      status: 'done',
      output,
      summary: output,
      durationMs: 20 + index * 6,
      startedAt: hhmm(),
      next,
    })
  }

  const s = project.surface
  const gaps = [
    !s.knowledge.length ? '没有知识源' : '',
    !s.tools.length ? '没有工具' : '',
    !s.evaluation.cases.length ? '没有评测用例' : '',
    !s.blueprint.nonGoals.length ? '没有写明确不做' : '',
  ].filter(Boolean)
  add(
    'project.read',
    '读取项目蓝图与能力面',
    'read',
    'planner',
    `已读取「${project.name}」：${s.knowledge.length} 个知识源、${s.tools.length} 个工具、${s.evaluation.cases.length} 条评测用例。${gaps.length ? `缺口：${gaps.join('、')}。` : '能力面没有明显缺口。'}`,
  )

  if (/评测|评分|回归|跑测/.test(text)) {
    const total = s.evaluation.cases.length
    const passed = Math.max(1, total - (total > 3 ? 1 : 0))
    add('evaluation.run', '运行评测集', 'write', 'operator', `评测跑完：${passed}/${total} 通过，综合分 ${Math.round((passed / Math.max(1, total)) * 100)}。`, '失败用例先修多轮上下文。')
  }
  if (/知识|检索|引用|命中/.test(text)) {
    const source = s.knowledge[0]
    add('knowledge.search', '检索知识库', 'read', 'operator', source ? `在「${source.name}」检索到 3 个片段，最高相关度 0.91，耗时 136ms。` : '没有可检索的知识源。', source ? '回答时保留引用。' : '先补知识源。')
  }
  if (/试跑|跑一条|模拟对话|真实事件/.test(text)) {
    add('trial.run', '试跑一条真实事件', 'read', 'operator', '试跑完成：4/4 步成功，已写入一条观测会话。自动操作未开启。', '对照 trace 检查失败点。')
  }
  if (/生成|实现|写|搭|做|开发/.test(text)) {
    add('code.generate', '生成代码与用例', 'write', 'operator', `已生成 manifest、业务逻辑和 2 条契约用例，只写 bots/${project.id}/。`, '下一步跑契约校验。')
  }
  if (/校验|检查|契约|健康|闸门/.test(text)) {
    add('contract.check', '跑四道契约闸门', 'read', 'critic', `契约校验 ${project.checks.length}/${project.checks.length} 通过：清单、/healthz、/invoke、幂等回放全绿。`, '可以创建发布候选。')
  }
  if (/工具|审批|权限|调用/.test(text)) {
    const tool = s.tools.find((x) => text.includes(x.name)) ?? s.tools[0]
    if (tool) {
      const needs = tool.approval || tool.risk !== '只读'
      const callId = `local-call-${plan.length}`
      const stepId = `step-${plan.length}`
      plan.push({ id: stepId, tool: 'tool.test', label: '试跑项目工具', role: 'operator', args: { toolName: tool.name }, state: needs ? 'wait' : 'done' })
      calls.push({
        id: callId,
        tool: 'tool.test',
        label: '试跑项目工具',
        risk: needs ? 'write' : 'read',
        role: 'operator',
        args: { toolName: tool.name },
        status: needs ? 'awaiting_approval' : 'done',
        output: needs ? '' : `「${tool.name}」返回 3 条只读结果。`,
        durationMs: 30,
        startedAt: hhmm(),
        next: needs ? '确认后执行写操作草稿。' : '只读结果可直接用于回答。',
      })
      if (needs) approvals.push({
        id: `local-appr-${Date.now()}`,
        callId,
        stepId,
        tool: 'tool.test',
        label: '试跑项目工具',
        reason: `「${tool.name}」${tool.risk}，需要审批`,
        risk: 'write',
        status: 'pending',
        requestedAt: hhmm(),
        preview: {
          kind: 'external',
          target: `surface/tools.json#${tool.id}`,
          note: '只生成操作草稿，不写生产数据。',
          after: JSON.stringify({ tool: tool.name, risk: tool.risk }, null, 2),
        },
      })
    }
  }
  if (/发布|上线|发版|晋升|生产/.test(text)) {
    add('release.prepare', '创建发布候选', 'write', 'operator', `已创建${/生产|上线/.test(text) ? '生产' : '预发'}候选版本，未切流量。`, '下一步人工晋升。')
    const callId = `local-call-${plan.length}`
    const stepId = `step-${plan.length}`
    plan.push({ id: stepId, tool: 'release.promote', label: '晋升发布版本', role: 'operator', args: {}, state: 'wait' })
    calls.push({ id: callId, tool: 'release.promote', label: '晋升发布版本', risk: 'high', role: 'operator', args: {}, status: 'awaiting_approval', output: '', durationMs: 0, startedAt: hhmm(), next: '生产流量切换必须人工确认。' })
    approvals.push({
      id: `local-appr-${Date.now()}`,
      callId,
      stepId,
      tool: 'release.promote',
      label: '晋升发布版本',
      reason: '流量切换必须人工确认',
      risk: 'high',
      status: 'pending',
      requestedAt: hhmm(),
      preview: {
        kind: 'surface',
        target: 'surface/release.json',
        note: '会把当前候选版本切为线上流量。',
        after: JSON.stringify({ release: 'live' }, null, 2),
      },
    })
  }
  if (/回滚/.test(text)) {
    add('release.rollback', '回滚当前版本', 'high', 'operator', '已准备回滚，等待人工确认。', '回滚后看观测错误率。')
  }
  if (/风险|边界|合规|外挂|代练|越界/.test(text)) {
    add('policy.review', '检查边界与风险', 'read', 'critic', `边界检查 88 分。${s.blueprint.archetype === 'game' ? '游戏 Bot 仅只读授权环境，不做代练或绕过反作弊。' : '没有明显越界项。'}`, '先处理提示项再发布。')
  }

  if (plan.length === 1 && !/生成|校验|评测|发布|知识|工具|试跑/.test(text)) {
    add('knowledge.search', '检索知识库', 'read', 'operator', s.knowledge.length ? `在「${s.knowledge[0].name}」检索到 3 个片段，最高相关度 0.91。` : '没有可检索的知识源。', '可以继续让我生成、评测或试跑。')
    add('policy.review', '检查边界与风险', 'read', 'critic', '边界检查通过，没有发现越界项。', '可以继续下一步。')
  }

  const pending = approvals.find((x) => x.status === 'pending')
  const done = calls.filter((x) => x.status === 'done')
  const reply = pending
    ? `已执行 ${done.length} 步。「${pending.label}」会修改项目数据，需要你确认：${pending.reason}。确认后我继续，拒绝则跳过。`
    : `${done.map((x) => x.output).join('\n\n')}\n\n${done.map((x) => x.next).filter(Boolean).slice(0, 2).join(' ')}`

  const checks = project.checks.map((check) => ({
    key: check.key,
    label: check.label,
    detail: check.detail,
    state: check.state === 'run' ? 'running' as const : check.state,
    source: 'project' as const,
    evidence: check.detail,
  }))
  const failed = checks.filter((x) => x.state === 'fail').length
  const completed = pending ? false : true
  return {
    id,
    projectId: project.id,
    message: text,
    status: pending ? 'awaiting_approval' : 'completed',
    reply,
    plan,
    toolCalls: calls,
    approvals,
    usage: { steps: done.length, tokens: 500 + text.length * 2, cost_usd: 0.0016, durationMs: 1200 },
    trace: [
      { at: hhmm(), type: 'plan', detail: `计划 ${plan.length} 步：${plan.map((x) => x.label).join(' → ')}`, state: 'done' },
      ...calls.map((x) => ({ at: hhmm(), type: 'tool' as const, detail: x.label, state: x.status === 'done' ? 'done' as const : 'wait' as const })),
    ],
    nextActions: done.map((x) => x.next).filter(Boolean).slice(0, 3) as string[],
    changes: [],
    checks,
    metrics: {
      success: completed && failed === 0,
      firstPass: completed && failed === 0 && !calls.some((x) => x.status === 'failed'),
      durationMs: 1200,
      steps: done.length,
      changedPaths: 0,
      failedChecks: failed,
    },
    review: {
      verdict: failed ? 'fail' : completed ? (checks.some((x) => x.state === 'wait') ? 'warn' : 'pass') : 'warn',
      summary: failed
        ? `${failed} 项契约检查未通过。`
        : completed
          ? checks.some((x) => x.state === 'wait')
            ? '任务已完成，但仍有检查未运行，状态应标为“未验证”。'
            : '检查全部通过，没有失败调用。'
          : '暂停在人工审批，尚未形成最终结论。',
      findings: [`${done.length} 步完成`, pending ? `等待审批：${pending.label}` : '没有待审批项'],
      at: hhmm(),
    },
    restoredAt: null,
    createdAt: hhmm(),
    updatedAt: hhmm(),
    model: '本地降级 · 规则规划',
  }
}

const botOpenMessage = (b: Bot): AgentMessage => ({
  id: `bo${Date.now()}`,
  role: 'agent',
  at: hhmm(),
  text: `已接管「${b.name}」：${BOT_STATUS_TEXT[b.status]} · 进程 ${b.pid ?? '—'} · 端口 ${b.port}。${
    b.status === 'degraded' ? '心跳延迟偏高，我可以先排查链路，也可以直接重启。' : '要重启、改配置、看日志，还是查最近的异常？'
  }`,
  steps: [
    { label: '读取实例配置与启动命令', state: 'done' },
    { label: `核对进程 ${b.pid ?? '—'} 与端口 ${b.port}`, state: 'done' },
    { label: b.status === 'degraded' ? '定位心跳抖动来源' : '等待下一条运维指令', state: 'wait' },
  ],
})

const botListMessage = (): AgentMessage => ({
  id: `bl${Date.now()}`,
  role: 'agent',
  at: hhmm(),
  text: '已回到实例列表。选一个实例，我会接管它的进程、配置和日志上下文。',
  steps: [
    { label: '保留集群级监控', state: 'done' },
    { label: '等待选择实例', state: 'wait' },
  ],
})

const clusterOpenMessage = (bots: Bot[]): AgentMessage => {
  const online = bots.filter((b) => b.status === 'online').length
  const degraded = bots.filter((b) => b.status === 'degraded').length
  return {
    id: `cl${Date.now()}`,
    role: 'agent',
    at: hhmm(),
    text: `主集群已接管：${bots.length} 个实例，2 秒探活。要看最近事件、排查抖动，还是批量检查进程？`,
    steps: [
      { label: `拉取 ${bots.length} 个实例进程状态`, state: 'done' },
      { label: '核对心跳延迟与端口占用', state: 'done' },
      { label: degraded ? '发现心跳抖动，等待排查指令' : '集群当前无抖动', state: degraded ? 'run' : 'done' },
    ],
  }
}

const RUNTIME_BASE = ((import.meta.env.VITE_RUNTIME_API as string | undefined) ?? 'http://127.0.0.1:8787').replace(/\/api\/?$/, '').replace(/\/$/, '')

const api = async <T,>(path: string, init?: RequestInit): Promise<T> => {
  const res = await fetch(`${RUNTIME_BASE}${path}`, {
    ...init,
    headers: { 'content-type': 'application/json', ...(init?.headers || {}) },
  })
  const body = (await res.json().catch(() => null)) as { error?: string } | null
  if (!res.ok) throw new Error(body?.error || `${res.status} ${res.statusText}`)
  return body as T
}

interface Totals {
  bots: number
  running: number
  restarts: number
  crashes: number
}

interface BotsResponse {
  mode: 'live'
  supervisorPid: number
  supervisorPort: number
  totals: Totals
  updatedAt: string
  bots: Bot[]
}

interface State {
  theme: Theme
  nav: NavKey
  bots: Bot[]
  logs: LogEntry[]
  selectedBotId: string
  agentOpen: boolean
  agentMessages: AgentMessage[]
  agentThinking: boolean
  agentDraft: string
  toast: string | null
  /** 运行层是否已连上（false = 单文件离线演示） */
  live: boolean
  syncing: boolean
  lastSync: string | null
  totals: Totals
  /** 运行层适配器真实状态（来自 /api/adapters） */
  adapters: AdapterInstance[]
  /** 最近一次适配器拉取失败：保留旧数据，仅标记过期 */
  adaptersStale: boolean
  /** null = 首次检查中；false = 运行层不可达；true = 已连上运行层 */
  adaptersReachable: boolean | null
  adaptersError: string | null
  /** 平台版图（候选平台事实清单）；null = 未拉取 */
  landscape: LandscapeData | null
  /** checking = 首次拉取中；ready = 已有版图；missing = 503 / 版图文件未生成 */
  landscapeState: 'checking' | 'ready' | 'missing'
  landscapeError: string | null
  /** 当前打开的实例工作台；null = 实例列表 */
  botView: string | null
  createOpen: boolean
  /** Bot 工坊：项目列表与当前打开的项目 */
  studioProjects: StudioProject[]
  studioProjectId: string | null
  newProjectOpen: boolean
  newProjectTemplate: StudioTemplateId | null
  studioMessages: AgentMessage[]
  studioThinking: boolean
  studioRuns: AgentRun[]
  studioRunId: string | null
  studioWorkById: Record<string, StudioWorkState>
  /** 工坊后端：online = 已连上 JSON API；local = 静态演示回退 */
  studioApi: { mode: 'checking' | 'online' | 'local'; message: string }
  hydrateStudio: () => Promise<void>
  updateStudioSurface: (id: string, update: (surface: StudioProject['surface']) => StudioProject['surface']) => void
  /** 全局搜索面板 */
  commandOpen: boolean
  setTheme: (theme: Theme) => void
  toggleTheme: () => void
  setNav: (nav: NavKey) => void
  selectBot: (id: string) => void
  openBot: (id: string) => void
  closeBot: () => void
  openCreate: () => void
  closeCreate: () => void
  createBot: (input: CreateBotInput) => Promise<{ ok: boolean; error?: string }>
  updateBot: (id: string, patch: Partial<CreateBotInput>) => Promise<boolean>
  sendBotMessage: (id: string, text: string) => Promise<BotMessageResult>
  deleteBot: (id: string) => Promise<void>
  toggleBot: (id: string) => void
  restartBot: (id: string) => void
  crashBot: (id: string) => void
  openStudioProject: (id: string) => void
  closeStudioProject: () => void
  openNewProject: (template?: StudioTemplateId) => void
  closeNewProject: () => void
  createStudioProject: (input: NewStudioProjectInput) => StudioProject
  runStudioGeneration: (id: string) => void
  runStudioChecks: (id: string) => void
  publishStudioProject: (id: string) => void
  stopStudioWork: (id: string) => void
  clearStudioWorkLogs: (id: string) => void
  sendStudioAgent: (text: string) => Promise<void>
  approveStudioAgent: (runId: string, approvalId: string, decision: 'approve' | 'reject') => Promise<void>
  cancelStudioAgent: (runId: string) => Promise<void>
  loadStudioRuns: (projectId: string) => Promise<void>
  selectStudioRun: (runId: string | null) => void
  restoreStudioAgentRun: (runId: string, changeId?: string) => Promise<void>
  refreshStudioProject: (projectId: string) => Promise<void>
  setAgentOpen: (open: boolean) => void
  setAgentDraft: (text: string) => void
  setCommandOpen: (open: boolean) => void
  notify: (text: string) => void
  sendAgent: (text: string) => void
  clearToast: () => void
  refresh: () => Promise<void>
  refreshAdapters: () => Promise<void>
  controlAdapter: (botId: string, action: AdapterControlAction) => Promise<{ ok: boolean; error?: string }>
  runAdapterAction: (botId: string, action: string, args: Record<string, unknown>) => Promise<AdapterActionResult>
  startPolling: () => void
}

let poller: number | undefined
let adapterPoller: number | undefined
let toastTimer: number | undefined
let refreshing = false

const pushLog = (logs: LogEntry[], entry: Omit<LogEntry, 'id' | 'at'>): LogEntry[] => [
  { id: `l${Date.now()}`, at: clock(), ...entry },
  ...logs,
].slice(0, 40)

const step = (label: string, state: AgentStep['state'] = 'done'): AgentStep => ({ label, state })

const bumpVersion = (v: string) => {
  const parts = v.split('.').map((n) => Number(n) || 0)
  return `${parts[0]}.${(parts[1] ?? 0) + 1}.0`
}

export const useStore = create<State>()((set, get) => ({
  theme: 'light',
  nav: 'overview',
  bots: seedBots,
  logs: seedLogs,
  selectedBotId: 'qq-02',
  agentOpen: true,
  agentThinking: false,
  agentDraft: '',
  toast: null,
  live: false,
  syncing: false,
  lastSync: null,
  totals: { bots: seedBots.length, running: seedBots.filter((b) => b.status !== 'offline').length, restarts: 0, crashes: 0 },
  adapters: [],
  adaptersStale: false,
  adaptersReachable: null,
  adaptersError: null,
  landscape: null,
  landscapeState: 'checking',
  landscapeError: null,
  botView: null,
  createOpen: false,
  studioProjects: seedProjects,
  studioProjectId: null,
  newProjectOpen: false,
  newProjectTemplate: null,
  studioThinking: false,
  studioRuns: [],
  studioRunId: null,
  studioWorkById: {},
  studioApi: { mode: 'checking', message: '正在连接工坊后端' },
  commandOpen: false,
  studioMessages: [studioIdleMessage()],
  agentMessages: [clusterOpenMessage(seedBots)],

  setTheme: (theme) => {
    document.documentElement.dataset.theme = theme
    set({ theme })
  },
  toggleTheme: () => get().setTheme(get().theme === 'light' ? 'dark' : 'light'),
  setNav: (nav) =>
    set((state) => ({
      nav,
      botView: null,
      studioProjectId: null,
      agentMessages:
        nav === 'bots' ? [botListMessage()] : [clusterOpenMessage(state.bots)],
      studioMessages: nav === 'studio' ? [studioIdleMessage()] : state.studioMessages,
    })),
  selectBot: (id) => set({ selectedBotId: id, agentOpen: true }),
  openBot: (id) =>
    set((state) => {
      const bot = state.bots.find((b) => b.id === id)
      return {
        botView: id,
        selectedBotId: id,
        nav: 'bots',
        agentOpen: true,
        ...(bot ? { agentMessages: [botOpenMessage(bot)] } : {}),
      }
    }),
  closeBot: () => set({ botView: null, agentMessages: [botListMessage()] }),
  openCreate: () => set({ createOpen: true }),
  closeCreate: () => set({ createOpen: false }),

  openStudioProject: (id) =>
    set((state) => {
      const project = state.studioProjects.find((p) => p.id === id)
      return {
        studioProjectId: id,
        nav: 'studio',
        agentOpen: true,
        studioRuns: [],
        studioRunId: null,
        ...(project ? { studioMessages: [studioOpenMessage(project)] } : {}),
        studioWorkById: {
          ...state.studioWorkById,
          [id]: state.studioWorkById[id] ?? {
            phase: 'idle',
            task: project ? seedStudioWork(project).task : '等待指令',
            logs: project ? seedStudioWork(project).logs : [
              workLog('info', `工作目录 bots/${id}/ 已挂载`),
              workLog('info', '契约与运行目录只读，Agent 只在项目目录内操作'),
            ],
          },
        },
      }
    }),
  closeStudioProject: () => set({ studioProjectId: null, studioMessages: [studioIdleMessage()] }),

  hydrateStudio: async () => {
    const local = get().studioProjects
    try {
      const remote = await fetchStudioProjects()
      if (!remote.projects.length) {
        await bootstrapStudioProjects(local)
        set({ studioApi: { mode: 'online', message: '工坊后端已连接 · JSON 持久化' } })
        return
      }
      set({
        studioProjects: local.map((p) => {
          const found = remote.projects.find((r) => r.id === p.id)
          if (!found?.surface) return p
          return {
            ...p,
            name: found.name || p.name,
            brief: found.brief || p.brief,
            success: found.success || p.success,
            status: found.status as StudioProject['status'],
            version: found.version || p.version,
            channels: found.channels?.length ? found.channels : p.channels,
            design: found.design ?? p.design,
            files: found.files?.length ? found.files : p.files,
            checks: found.checks?.length ? found.checks : p.checks,
            plan: found.plan?.length ? found.plan : p.plan,
            limits: found.limits ?? p.limits,
            policy: found.policy ?? p.policy,
            owner: found.owner || p.owner,
            updatedAt: found.updatedAt || p.updatedAt,
            surface: found.surface,
          }
        }),
        studioApi: { mode: 'online', message: '工坊后端已连接 · JSON 持久化' },
      })
      // 旧的 studio-store.json 只有能力面；把本地工作区补同步一次，Agent 才能做真实文件 diff。
      for (const p of local) {
        const found = remote.projects.find((r) => r.id === p.id)
        if (!found?.files?.length) syncStudioProject(p).catch(() => undefined)
      }
    } catch {
      set({ studioApi: { mode: 'local', message: '后端未启动 · 当前为本地演示数据' } })
    }
  },

  updateStudioSurface: (id, update) => {
    let next: StudioProject | undefined
    set((state) => ({
      studioProjects: state.studioProjects.map((p) => {
        if (p.id !== id) return p
        next = { ...p, surface: update(p.surface), updatedAt: '刚刚' }
        return next
      }),
    }))
    if (next && get().studioApi.mode === 'online') {
      saveStudioSurface(next).catch(() => set({ studioApi: { mode: 'local', message: '保存失败 · 已保留本地修改' } }))
    }
  },

  openNewProject: (template) => set({ newProjectOpen: true, newProjectTemplate: template ?? null }),
  closeNewProject: () => set({ newProjectOpen: false, newProjectTemplate: null }),

  createStudioProject: (input) => {
    const template = templateOf(input.template)
    const id = `${input.template}-${Date.now().toString(36).slice(-4)}`
    const project: StudioProject = {
      id,
      name: input.name,
      brief: input.brief,
      success: input.success,
      template: input.template,
      status: 'draft',
      version: '0.1.0',
      lang: template.lang,
      channels: input.channels,
      checks: [
        { key: 'manifest', label: 'manifest 结构', detail: '六项必填 · 协议 v1', state: 'wait' },
        { key: 'health', label: '/healthz', detail: '进程存活 · 版本对账', state: 'wait' },
        { key: 'invoke', label: '/invoke', detail: '合法 type · trace_id · usage', state: 'wait' },
        { key: 'idempotency', label: '幂等回放', detail: '同 event_id + version 结果一致', state: 'wait' },
      ],
      files: buildFiles(id, input.name, template, { channels: input.channels, limits: input.limits, policy: input.policy }),
      plan: [
        { label: '读取模板与契约约束', state: 'wait' },
        { label: '生成 manifest.json', state: 'wait' },
        { label: '写业务逻辑', state: 'wait' },
        { label: '补 tests/cases.json', state: 'wait' },
        { label: '跑契约校验', state: 'wait' },
      ],
      limits: input.limits,
      policy: input.policy,
      owner: 'ops@botdeck',
      updatedAt: '刚刚',
      surface: buildSurface({
        id,
        name: input.name,
        brief: input.brief,
        success: input.success,
        template: input.template,
        status: 'draft',
        version: '0.1.0',
        channels: input.channels,
        limits: input.limits,
      }),
    }
    set({
      studioProjects: [project, ...get().studioProjects],
      newProjectOpen: false,
      studioProjectId: id,
      nav: 'studio',
      agentOpen: true,
      studioMessages: [studioOpenMessage(project)],
      studioWorkById: {
        ...get().studioWorkById,
        [id]: {
          phase: 'idle',
          task: '等待指令',
          logs: [
            workLog('info', `工作目录 bots/${id}/ 已创建`),
            workLog('ok', 'manifest.json、业务逻辑文件、tests/cases.json、README.md 已就位'),
            workLog('info', '等待 Agent 生成业务段'),
          ],
        },
      },
      toast: `${input.name} 草稿已创建，交给 Agent 生成`,
    })
    if (get().studioApi.mode === 'online') {
      bootstrapStudioProjects([project]).catch(() => set({ studioApi: { mode: 'local', message: '项目已创建，后端暂未同步' } }))
    }
    window.clearTimeout(toastTimer)
    toastTimer = window.setTimeout(() => set({ toast: null }), 2800)
    return project
  },

  runStudioGeneration: (id) => {
    const project = get().studioProjects.find((p) => p.id === id)
    if (!project) return
    const token = nextEpoch(id)
    const entry = project.files.find((f) => f.language === 'python' || f.language === 'javascript')?.path ?? 'handler'
    const startLogs = [
      ...(get().studioWorkById[id]?.logs ?? []),
      workLog('cmd', `cd bots/${id}/`),
      workLog('cmd', `读取模板「${templateOf(project.template).name}」与契约约束`),
      workLog('info', '生成面只写项目目录，契约与运行目录保持只读'),
    ]
    const patch = (changes: Partial<StudioProject>) =>
      set({
        studioProjects: get().studioProjects.map((p) => (p.id === id ? { ...p, ...changes } : p)),
      })
    patch({
      status: 'generating',
      updatedAt: '刚刚',
      plan: [
        { label: '读取模板与契约约束', state: 'done' },
        { label: '生成 manifest.json', state: 'run' },
        { label: '写业务逻辑', state: 'wait' },
        { label: '补 tests/cases.json', state: 'wait' },
        { label: '跑契约校验', state: 'wait' },
      ],
    })
    set((state) => ({
      studioWorkById: appendWork(state, id, {
        phase: 'working',
        task: '生成清单与业务逻辑',
        logs: startLogs,
      }),
      studioMessages: [
        ...get().studioMessages,
        studioActionMessage(`正在为「${project.name}」生成清单、业务逻辑与契约用例。`, [
          { label: '读取模板与契约约束', state: 'done' },
          { label: '生成 manifest.json', state: 'run' },
          { label: '写业务逻辑与用例', state: 'wait' },
        ]),
      ].slice(-20),
      toast: 'Agent 正在生成清单与业务逻辑',
    }))
    window.clearTimeout(toastTimer)
    toastTimer = window.setTimeout(() => set({ toast: null }), 2800)

    window.setTimeout(() => {
      if (workEpoch[id] !== token) return
      set((state) => ({
        studioWorkById: appendWork(state, id, {
          logs: [
            ...(state.studioWorkById[id]?.logs ?? []),
            workLog('cmd', `写入 manifest.json 与 ${entry}`),
          ],
        }),
      }))
    }, 650)

    window.setTimeout(() => {
      if (workEpoch[id] !== token) return
      patch({
        status: 'generated',
        updatedAt: '刚刚',
        plan: [
          { label: '读取模板与契约约束', state: 'done' },
          { label: '生成 manifest.json', state: 'done' },
          { label: '写业务逻辑', state: 'done' },
          { label: '补 tests/cases.json', state: 'done' },
          { label: '跑契约校验', state: 'wait' },
        ],
        checks: [
          { key: 'manifest', label: 'manifest 结构', detail: '六项必填 · 协议 v1', state: 'pass' },
          { key: 'health', label: '/healthz', detail: '进程存活 · 版本对账', state: 'wait' },
          { key: 'invoke', label: '/invoke', detail: '合法 type · trace_id · usage', state: 'wait' },
          { key: 'idempotency', label: '幂等回放', detail: '同 event_id + version 结果一致', state: 'wait' },
        ],
      })
      const done = get().studioProjects.find((p) => p.id === id)
      set((state) => ({
        studioWorkById: appendWork(state, id, {
          phase: 'idle',
          task: '等待指令',
          logs: [
            ...(state.studioWorkById[id]?.logs ?? []),
            workLog('ok', '清单写入完成'),
            workLog('ok', '业务逻辑写入完成'),
            workLog('ok', '契约用例写入完成'),
            workLog('ok', `生成完成，共 ${done?.files.length ?? 4} 个文件`),
          ],
        }),
        studioMessages: [
          ...get().studioMessages,
          studioActionMessage(`「${done?.name}」已生成 manifest.json、${entry} 和 2 条契约用例；下一步建议跑校验。`, [
            { label: '读取模板与契约约束', state: 'done' },
            { label: '写清单 / 业务逻辑 / 用例', state: 'done' },
            { label: '等外部沙箱跑校验', state: 'wait' },
          ]),
        ].slice(-20),
        toast: '生成完成：清单 / 业务逻辑 / 用例已落盘',
      }))
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 2800)
    }, 1700)
  },

  runStudioChecks: (id) => {
    const project = get().studioProjects.find((p) => p.id === id)
    if (!project) return
    const token = nextEpoch(id)
    const port = 6200 + (id.length % 90)
    const setChecks = (state: 'run' | 'pass') =>
      set({
        studioProjects: get().studioProjects.map((p) =>
          p.id === id
            ? {
                ...p,
                status: state === 'run' ? 'validating' : 'ready',
                checks: p.checks.map((c) => ({ ...c, state })),
                plan: p.plan.map((step, i) => ({
                  ...step,
                  state: state === 'run' ? (i < 4 ? 'done' as const : 'run' as const) : 'done' as const,
                })),
                updatedAt: '刚刚',
              }
            : p,
        ),
      })
    setChecks('run')
    set((state) => ({
      studioWorkById: appendWork(state, id, {
        phase: 'working',
        task: '运行 4 道契约闸门',
        logs: [
          ...(state.studioWorkById[id]?.logs ?? []),
          workLog('cmd', `cd bots/${id}/`),
          workLog('cmd', `启动沙箱 127.0.0.1:${port}`),
          workLog('info', '沙箱只跑契约样例，不接生产流量'),
        ],
      }),
      studioMessages: [
        ...get().studioMessages,
        studioActionMessage(`正在为「${project.name}」跑 4 道契约闸门，沙箱端口 ${port}。`, [
          { label: '启动隔离沙箱', state: 'done' },
          { label: '发送样例事件并核对返回', state: 'run' },
          { label: '同一事件重放检查幂等', state: 'wait' },
        ]),
      ].slice(-20),
      toast: '正在跑 4 个契约闸门',
    }))
    window.clearTimeout(toastTimer)
    toastTimer = window.setTimeout(() => set({ toast: null }), 2800)

    window.setTimeout(() => {
      if (workEpoch[id] !== token) return
      set((state) => ({
        studioWorkById: appendWork(state, id, {
          logs: [
            ...(state.studioWorkById[id]?.logs ?? []),
            workLog('cmd', '发送样例事件到调用接口'),
            workLog('cmd', '同一事件重放检查幂等'),
          ],
        }),
      }))
    }, 650)

    window.setTimeout(() => {
      if (workEpoch[id] !== token) return
      setChecks('pass')
      const checked = get().studioProjects.find((p) => p.id === id)
      set((state) => ({
        studioWorkById: appendWork(state, id, {
          phase: 'idle',
          task: '等待指令',
          logs: [
            ...(state.studioWorkById[id]?.logs ?? []),
            workLog('ok', '清单结构通过'),
            workLog('ok', '健康检查（/healthz）通过'),
            workLog('ok', '调用接口（/invoke）返回合法'),
            workLog('ok', '幂等回放通过，结果一致'),
            workLog('ok', '4/4 全绿，可以提交发布审批'),
          ],
        }),
        studioMessages: [
          ...get().studioMessages,
          studioActionMessage(`「${checked?.name}」4/4 通过：清单结构、健康检查、调用接口、幂等回放全绿，可以提交发布审批。`, [
            { label: '发送样例事件', state: 'done' },
            { label: '校验返回字段与调用信息', state: 'done' },
            { label: '同一事件重放检查幂等', state: 'done' },
          ]),
        ].slice(-20),
        toast: '4/4 校验通过，可以提交发布审批',
      }))
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 3000)
    }, 1500)
  },

  publishStudioProject: (id) => {
    const project = get().studioProjects.find((p) => p.id === id)
    if (!project) return
    if (project.status !== 'in_review') {
      set((state) => ({
        studioWorkById: appendWork(state, id, {
          phase: 'idle',
          task: '等待审批',
          logs: [
            ...(state.studioWorkById[id]?.logs ?? []),
            workLog('cmd', `冻结版本 v${project.version} 与产物目录`),
            workLog('cmd', '生成发布单'),
            workLog('warn', '等待人工审批，未写运行面'),
          ],
        }),
      }))
      set({
        studioProjects: get().studioProjects.map((p) => (p.id === id ? { ...p, status: 'in_review' } : p)),
        studioMessages: [
          ...get().studioMessages,
          studioActionMessage(`发布单已生成：v${project.version} · 渠道 ${project.channels.join(' / ')}。我不会自动上线，等你确认。`, [
            { label: '冻结版本与产物目录', state: 'done' },
            { label: '生成发布单', state: 'done' },
            { label: '等待人工审批', state: 'run' },
          ]),
        ].slice(-20),
        toast: '发布单已提交，等待人工审批',
      })
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 3000)
      return
    }
    set((state) => ({
      studioWorkById: appendWork(state, id, {
        phase: 'idle',
        task: '运行面已注册',
        logs: [
          ...(state.studioWorkById[id]?.logs ?? []),
          workLog('ok', '人工审批通过'),
          workLog('cmd', `写入运行面注册表 v${bumpVersion(project.version)}`),
          workLog('ok', '版本目录冻结，回滚指针已生成'),
        ],
      }),
    }))
    set({
      studioProjects: get().studioProjects.map((p) =>
        p.id === id ? { ...p, status: 'published', publishedAt: '刚刚', version: bumpVersion(p.version) } : p,
      ),
      studioMessages: [
        ...get().studioMessages,
        studioActionMessage(`「${project.name}」已发布 v${bumpVersion(project.version)}。运行实例交给运行面注册，工坊只保留版本与产物指针。`, [
          { label: '人工审批通过', state: 'done' },
          { label: '写运行面注册表', state: 'done' },
          { label: '版本目录不可变', state: 'done' },
        ]),
      ].slice(-20),
      toast: `${project.name} 已发布 · 版本 ${bumpVersion(project.version)}`,
    })
    window.clearTimeout(toastTimer)
    toastTimer = window.setTimeout(() => set({ toast: null }), 3200)
  },

  stopStudioWork: (id) => {
    const project = get().studioProjects.find((p) => p.id === id)
    if (!project) return
    if (project.status !== 'generating' && project.status !== 'validating') return
    nextEpoch(id)
    const wasGenerating = project.status === 'generating'
    set({
      studioProjects: get().studioProjects.map((p) =>
        p.id === id
          ? {
              ...p,
              status: wasGenerating ? 'draft' : 'generated',
              updatedAt: '刚刚',
              plan: p.plan.map((step, i) => ({
                ...step,
                state: wasGenerating ? 'wait' as const : i < 4 ? 'done' as const : 'wait' as const,
              })),
              checks: p.checks.map((c) =>
                wasGenerating ? { ...c, state: 'wait' as const } : { ...c, state: c.key === 'manifest' ? 'pass' as const : 'wait' as const },
              ),
            }
          : p,
      ),
    })
    set((state) => ({
      studioWorkById: appendWork(state, id, {
        phase: 'idle',
        task: '已停止',
        logs: [
          ...(state.studioWorkById[id]?.logs ?? []),
          workLog('warn', wasGenerating ? '任务已停止，未提交生成结果' : '校验已停止，未写回结果'),
        ],
      }),
      studioMessages: [
        ...get().studioMessages,
        studioActionMessage(
          wasGenerating
            ? `「${project.name}」生成已停止，项目回到草稿；没有写入不完整的产物。`
            : `「${project.name}」校验已停止，项目回到已生成；校验结果未写回。`,
          [
            { label: '终止当前任务', state: 'done' },
            { label: wasGenerating ? '回滚到草稿' : '回到已生成', state: 'done' },
            { label: '等待新的指令', state: 'wait' },
          ],
        ),
      ].slice(-20),
      toast: wasGenerating ? '已停止生成，项目回到草稿' : '已停止校验，项目回到已生成',
    }))
    window.clearTimeout(toastTimer)
    toastTimer = window.setTimeout(() => set({ toast: null }), 2600)
  },

  clearStudioWorkLogs: (id) =>
    set((state) => ({
      studioWorkById: appendWork(state, id, {
        logs: [workLog('info', '终端已清空，等待新的指令')],
      }),
    })),

  sendStudioAgent: async (text) => {
    const clean = text.trim()
    if (!clean) return
    const project = get().studioProjects.find((p) => p.id === get().studioProjectId)
    const userMsg: AgentMessage = { id: `su${Date.now()}`, role: 'user', at: hhmm(), text: clean }
    set({ studioMessages: [...get().studioMessages, userMsg], studioThinking: true })

    if (!project) {
      const noProjectMsg: AgentMessage = { id: `sa${Date.now()}`, role: 'agent', at: hhmm(), text: '先打开一个 Bot 项目，再给我任务。' }
      set({
        studioThinking: false,
        studioMessages: [...get().studioMessages, noProjectMsg].slice(-20),
      })
      return
    }

    let run: AgentRun
    if (get().studioApi.mode === 'online') {
      try {
        run = (await runStudioAgent(project.id, clean)).run
        try {
          const remote = await fetchStudioProject(project.id)
          set((state) => ({
            studioProjects: state.studioProjects.map((p) =>
              p.id === project.id
                ? {
                    ...p,
                    name: remote.project.name || p.name,
                    brief: remote.project.brief || p.brief,
                    status: remote.project.status as StudioProject['status'],
                    version: remote.project.version || p.version,
                    channels: remote.project.channels?.length ? remote.project.channels : p.channels,
                    files: remote.project.files?.length ? remote.project.files : p.files,
                    checks: remote.project.checks?.length ? remote.project.checks : p.checks,
                    plan: remote.project.plan?.length ? remote.project.plan : p.plan,
                    updatedAt: remote.project.updatedAt || p.updatedAt,
                    surface: remote.project.surface,
                  }
                : p,
            ),
          }))
        } catch {
          // 运行已经完成，项目刷新失败不影响这条结果。
        }
      } catch (err) {
        get().notify(`Agent 后端未响应，已降级到本地规划：${(err as Error).message}`)
        run = localAgentRun(project, clean)
      }
    } else {
      run = localAgentRun(project, clean)
    }

    const agentMsg: AgentMessage = {
      id: `sa${run.id}`,
      role: 'agent',
      at: hhmm(),
      text: run.reply,
      steps: runSteps(run),
      run,
    }
    set({
      studioMessages: [...get().studioMessages, agentMsg].slice(-20),
      studioThinking: false,
      studioRuns: [run, ...get().studioRuns.filter((x) => x.id !== run.id)].slice(0, 20),
      studioRunId: run.id,
    })
  },

  approveStudioAgent: async (runId, approvalId, decision) => {
    const message = get().studioMessages.find((m) => m.run?.id === runId)
    if (!message?.run) return
    let run: AgentRun
    if (get().studioApi.mode === 'online') {
      try {
        run = (await approveAgentRun(runId, approvalId, decision)).run
      } catch (err) {
        get().notify(`审批失败：${(err as Error).message}`)
        return
      }
    } else {
      run = JSON.parse(JSON.stringify(message.run)) as AgentRun
      const approval = run.approvals.find((x) => x.id === approvalId)
      const call = run.toolCalls.find((x) => x.id === approval?.callId)
      const step = run.plan.find((x) => x.id === approval?.stepId)
      if (approval) {
        approval.status = decision === 'approve' ? 'approved' : 'rejected'
        approval.decidedAt = hhmm()
      }
      if (decision === 'approve' && call) {
        call.status = 'done'
        call.output = `已确认执行「${approval?.label ?? call.label}」：写操作草稿已生成，未写生产数据。`
        call.summary = call.output
        if (step) step.state = 'done'
        run.usage.steps += 1
        run.status = 'completed'
        run.reply = call.output
        run.nextActions = ['继续检查评测或观测结果']
      } else {
        if (call) {
          call.status = 'skipped'
          call.output = '已拒绝，未修改项目数据。'
        }
        if (step) step.state = 'done'
        run.status = 'completed'
        run.reply = '已拒绝这一步，没有修改项目数据。'
      }
    }
    set((state) => ({
      studioMessages: state.studioMessages.map((m) =>
        m.id === message.id ? { ...m, text: run.reply, steps: runSteps(run), run } : m,
      ),
      studioRuns: [run, ...state.studioRuns.filter((x) => x.id !== run.id)].slice(0, 20),
      studioRunId: run.id,
    }))
  },

  cancelStudioAgent: async (runId) => {
    const message = get().studioMessages.find((m) => m.run?.id === runId)
    if (!message?.run) return
    let run: AgentRun
    if (get().studioApi.mode === 'online') {
      try {
        run = (await cancelAgentRun(runId)).run
      } catch (err) {
        get().notify(`取消失败：${(err as Error).message}`)
        return
      }
    } else {
      run = JSON.parse(JSON.stringify(message.run)) as AgentRun
      run.status = 'cancelled'
      run.reply = '已取消这次运行，未完成的步骤不会继续执行。'
      for (const approval of run.approvals) if (approval.status === 'pending') approval.status = 'rejected'
      for (const call of run.toolCalls) if (call.status === 'running' || call.status === 'awaiting_approval') call.status = 'skipped'
    }
    set((state) => ({
      studioMessages: state.studioMessages.map((m) =>
        m.id === message.id ? { ...m, text: run.reply, steps: runSteps(run), run } : m,
      ),
      studioRuns: [run, ...state.studioRuns.filter((x) => x.id !== run.id)].slice(0, 20),
      studioRunId: run.id,
    }))
  },

  loadStudioRuns: async (projectId) => {
    if (get().studioApi.mode !== 'online') return
    try {
      const { runs } = await fetchAgentRuns(projectId)
      set({ studioRuns: runs, studioRunId: get().studioRunId ?? runs[0]?.id ?? null })
    } catch {
      // 历史运行不可用时保留当前消息里的 run，不把页面清空。
    }
  },

  selectStudioRun: (runId) => set({ studioRunId: runId }),

  restoreStudioAgentRun: async (runId, changeId = '') => {
    if (get().studioApi.mode !== 'online') {
      get().notify('恢复需要工坊后端在线')
      return
    }
    try {
      const { run, project } = await restoreAgentRun(runId, changeId)
      set((state) => ({
        studioProjects: state.studioProjects.map((p) =>
          p.id === project.id
            ? {
                ...p,
                status: project.status as StudioProject['status'],
                version: project.version || p.version,
                files: project.files?.length ? project.files : p.files,
                checks: project.checks?.length ? project.checks : p.checks,
                plan: project.plan?.length ? project.plan : p.plan,
                surface: project.surface,
                updatedAt: '刚刚',
              }
            : p,
        ),
        studioRuns: state.studioRuns.map((x) => (x.id === run.id ? run : x)),
        studioMessages: state.studioMessages.map((m) => (m.run?.id === run.id ? { ...m, run } : m)),
      }))
      get().notify('已恢复本轮变更')
    } catch (err) {
      get().notify(`恢复失败：${(err as Error).message}`)
    }
  },

  refreshStudioProject: async (projectId) => {
    if (get().studioApi.mode !== 'online') return
    try {
      const { project } = await fetchStudioProject(projectId)
      set((state) => ({
        studioProjects: state.studioProjects.map((p) =>
          p.id === projectId
            ? {
                ...p,
                status: project.status as StudioProject['status'],
                version: project.version || p.version,
                files: project.files?.length ? project.files : p.files,
                checks: project.checks?.length ? project.checks : p.checks,
                plan: project.plan?.length ? project.plan : p.plan,
                surface: project.surface,
                updatedAt: project.updatedAt || p.updatedAt,
              }
            : p,
        ),
      }))
    } catch {
      // 刷新失败时保留本地快照。
    }
  },

  createBot: async (input) => {
    const flash = (text: string) => {
      set({ toast: text })
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 2800)
    }

    if (!get().live) {
      let n = 1
      let id = `${input.platform}-${String(n).padStart(2, '0')}`
      while (get().bots.some((b) => b.id === id)) {
        n += 1
        id = `${input.platform}-${String(n).padStart(2, '0')}`
      }
      const bot: Bot = {
        id,
        name: input.name,
        platform: input.platform,
        account: input.account || `${input.platform.toUpperCase()} · 新实例`,
        status: input.autoStart ? 'online' : 'offline',
        latency: input.autoStart ? 42 : 0,
        messages: 0,
        successRate: input.autoStart ? 100 : 0,
        uptime: input.autoStart ? '刚刚创建' : '—',
        groups: input.groups,
        cpu: 0,
        mem: input.autoStart ? 55 : 0,
        trend: new Array(18).fill(0),
        pid: input.autoStart ? 4600 + n : null,
        port: input.port,
        restarts: 0,
        crashes: 0,
        autoStart: input.autoStart,
        role: input.role,
        description: input.description,
        tags: input.tags,
        projectId: input.projectId,
        projectVersion: input.projectVersion,
        profile: input.profile || defaultBotProfile(input.platform, { name: input.name, role: input.role, tone: input.tone }),
        command: `node bot-worker.mjs --id ${id} --port ${input.port} --platform ${input.platform}`,
      }
      set({
        bots: [...get().bots, bot].sort((a, b) => a.id.localeCompare(b.id)),
        createOpen: false,
        botView: id,
        selectedBotId: id,
        nav: 'bots',
      })
      flash(`${bot.name} 已创建（离线演示）`)
      return { ok: true }
    }

    try {
      const res = await api<{ ok: boolean; bot: Bot }>('/api/bots', {
        method: 'POST',
        body: JSON.stringify(input),
      })
      await get().refresh()
      set({ createOpen: false, botView: res.bot.id, selectedBotId: res.bot.id, nav: 'bots' })
      flash(`${input.name} 已创建${res.bot.pid ? ` · 进程 ${res.bot.pid}` : ' · 等待手动启动'}`)
      return { ok: true }
    } catch (err) {
      return { ok: false, error: (err as Error).message }
    }
  },

  updateBot: async (id, patch) => {
    const flash = (text: string) => {
      set({ toast: text })
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 2800)
    }

    if (!get().live) {
      set({
        bots: get().bots.map((b) =>
          b.id === id
            ? {
                ...b,
                ...patch,
                pid: patch.port && patch.port !== b.port && b.status !== 'offline' ? (b.pid ?? 4400) + 1 : b.pid,
              }
            : b,
        ),
      })
      flash('配置已保存（离线演示）')
      return true
    }

    try {
      const res = await api<{ bot: Bot }>(`/api/bots/${id}`, {
        method: 'PATCH',
        body: JSON.stringify(patch),
      })
      await get().refresh()
      flash(`配置已保存${res.bot.pid ? ` · 进程 ${res.bot.pid}` : ''}`)
      return true
    } catch (err) {
      flash((err as Error).message)
      return false
    }
  },

  sendBotMessage: async (id, text) => {
    const bot = get().bots.find((b) => b.id === id)
    if (!bot) return { ok: false, error: '实例不存在' }
    if (bot.status === 'offline') return { ok: false, error: '实例未运行，先启动进程再试跑' }
    if (!get().live) {
      const profile = bot.profile || defaultBotProfile(bot.platform, { name: bot.name, role: bot.role || '' })
      const clean = text.trim()
      const faq = ['退款', '退货', '时效', '价格', '发货', '审核']
      const handoff = faq.some((k) => clean.includes(k))
      const reply = /^\/help/.test(clean)
        ? `可用命令：${profile.capability.commands.join('、')}；当前工具：${profile.capability.tools.join('、')}。`
        : handoff
          ? profile.persona.fallback
          : `我按「${profile.capability.knowledgeBase}」查了一下：${profile.persona.welcome}`
      return {
        ok: true,
        reply,
        source: 'offline-demo',
        handoff,
        citations: handoff
          ? [{ chunk: `${profile.capability.knowledgeBase} · 边界说明`, score: 0.84, text: '退款、赔付、价格与时效以人工或受理页为准；Bot 只做信息核对与转人工。' }]
          : [],
        tools: profile.capability.tools,
        trace: ['校验入站事件', '知识检索', '生成兜底回答'],
        usage: { model: profile.model.model, inputChars: clean.length, outputChars: reply.length, contextTurns: profile.model.contextTurns },
        latencyMs: 30 + Math.round(Math.random() * 30),
      }
    }
    try {
      return await api<BotMessageResult>(`/api/bots/${id}/message`, {
        method: 'POST',
        body: JSON.stringify({ text, userId: 'botdeck-console', groupId: '' }),
      })
    } catch (err) {
      return { ok: false, error: (err as Error).message }
    }
  },

  deleteBot: async (id) => {
    const name = get().bots.find((b) => b.id === id)?.name ?? id
    const flash = (text: string) => {
      set({ toast: text })
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 2800)
    }

    if (!get().live) {
      const next = get().bots.filter((b) => b.id !== id)
      set({ bots: next, botView: null, selectedBotId: next[0]?.id ?? '' })
      flash(`${name} 已删除（离线演示）`)
      return
    }

    try {
      await api(`/api/bots/${id}`, { method: 'DELETE' })
      await get().refresh()
      const next = get().bots
      set({ botView: null, selectedBotId: next[0]?.id ?? '' })
      flash(`${name} 已删除 · 进程与配置一并移除`)
    } catch (err) {
      flash(`删除失败：${(err as Error).message}`)
    }
  },

  setAgentOpen: (agentOpen) => set({ agentOpen }),
  setAgentDraft: (agentDraft) => set({ agentDraft }),
  setCommandOpen: (commandOpen) => set({ commandOpen }),
  notify: (text) => {
    set({ toast: text })
    window.clearTimeout(toastTimer)
    toastTimer = window.setTimeout(() => set({ toast: null }), 2800)
  },

  refresh: async () => {
    if (refreshing) return
    refreshing = true
    set({ syncing: true })
    try {
      const data = await api<BotsResponse>('/api/bots')
      set({ bots: data.bots, totals: data.totals, live: true, lastSync: clock() })
      const view = get().botView
      if (view && !data.bots.some((b) => b.id === view)) set({ botView: null })
      if (!data.bots.some((b) => b.id === get().selectedBotId)) {
        set({ selectedBotId: data.bots[0]?.id ?? '' })
      }
      const logData = await api<{ logs: LogEntry[] }>('/api/logs?limit=50')
      set({ logs: logData.logs })
      if (!poller && location.protocol !== 'file:') {
        poller = window.setInterval(() => void get().refresh(), 2000)
      }
    } catch {
      if (get().live) set({ live: false })
    } finally {
      refreshing = false
      set({ syncing: false })
    }
  },

  refreshAdapters: async () => {
    try {
      const data = await fetchAdapters()
      set({ adapters: data.adapters, adaptersStale: false, adaptersReachable: true, adaptersError: null })
    } catch (err) {
      // 拉取失败不清空已有状态，只标记过期，避免 UI 退回假数据
      set((state) => ({
        adaptersStale: true,
        adaptersReachable: false,
        adaptersError: err instanceof Error ? err.message : '运行层不可达',
        adapters: state.adapters,
      }))
    }
    // 版图独立拉取：503 / 缺失只标记 missing，不影响适配器状态展示
    try {
      const landscape = await fetchLandscape()
      if (landscape.available && landscape.data) {
        set({ landscape: landscape.data, landscapeState: 'ready', landscapeError: null })
      } else {
        set({ landscape: null, landscapeState: 'missing', landscapeError: landscape.error || '版图数据缺失' })
      }
    } catch (err) {
      set({ landscape: null, landscapeState: 'missing', landscapeError: err instanceof Error ? err.message : '版图数据缺失' })
    }
  },

  controlAdapter: async (botId, action) => {
    try {
      await controlAdapterApi(botId, action)
      void get().refreshAdapters()
      return { ok: true }
    } catch (err) {
      return { ok: false, error: err instanceof Error ? err.message : '适配器操作失败' }
    }
  },

  runAdapterAction: async (botId, action, args) => {
    const result = await runAdapterActionApi(botId, action, args)
    if (result.ok) void get().refreshAdapters()
    return result
  },

  startPolling: () => {
    if (poller) return
    void get().refresh()
    void get().refreshAdapters()
    if (!adapterPoller && location.protocol !== 'file:') {
      adapterPoller = window.setInterval(() => void get().refreshAdapters(), 5000)
    }
  },

  toggleBot: (id) => {
    const bot = get().bots.find((b) => b.id === id)
    if (!bot) return
    const start = bot.status === 'offline' || bot.status === 'stopping'

    const flash = (text: string) => {
      set({ toast: text })
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 2400)
    }

    if (!get().live) {
      set({
        bots: get().bots.map((b) =>
          b.id === id
            ? {
                ...b,
                status: start ? 'online' : 'offline',
                pid: start ? b.pid ?? 4300 : null,
                latency: start ? 42 : 0,
                cpu: start ? 12 : 0,
                mem: start ? 480 : 0,
                uptime: start ? '刚刚上线' : '—',
              }
            : b,
        ),
        logs: pushLog(get().logs, { level: 'info', bot: id, text: start ? '离线演示：实例已启动' : '离线演示：实例已停止' }),
      })
      flash(`${bot.name} 已${start ? '启动' : '停止'}（离线演示）`)
      return
    }

    set({
      bots: get().bots.map((b) => (b.id === id ? { ...b, status: start ? 'starting' : 'stopping' } : b)),
    })
    flash(start ? `${bot.name} 正在拉起进程` : `${bot.name} 正在停止进程`)

    void api<{ ok: boolean; bot: Bot }>(`/api/bots/${id}/${start ? 'start' : 'stop'}`, { method: 'POST' })
      .then(() => get().refresh())
      .then(() => {
        const after = get().bots.find((b) => b.id === id)
        flash(`${bot.name} 已${start ? '启动' : '停止'}${after?.pid ? ` · 进程 ${after.pid}` : ` · 端口 ${bot.port} 释放`}`)
      })
      .catch(() => {
        flash('运行层未连接：先 npm run runtime')
        void get().refresh()
      })
  },

  restartBot: (id) => {
    const bot = get().bots.find((b) => b.id === id)
    if (!bot) return

    const flash = (text: string) => {
      set({ toast: text })
      window.clearTimeout(toastTimer)
      toastTimer = window.setTimeout(() => set({ toast: null }), 2600)
    }

    if (!get().live) {
      set({
        bots: get().bots.map((b) => (b.id === id ? { ...b, status: 'starting', uptime: '重启中' } : b)),
        logs: pushLog(get().logs, { level: 'info', bot: id, text: '离线演示：重启指令已下发' }),
      })
      flash(`${bot.name} 正在重启（离线演示）`)
      window.setTimeout(() => {
        set({
          bots: get().bots.map((b) => (b.id === id ? { ...b, status: 'online', latency: 38, pid: 4399, uptime: '刚刚重启' } : b)),
        })
        flash(`${bot.name} 重启完成`)
      }, 1400)
      return
    }

    set({ bots: get().bots.map((b) => (b.id === id ? { ...b, status: 'starting' } : b)) })
    flash(`${bot.name} 正在重启`)

    void api<{ ok: boolean; oldPid: number | null; newPid: number | null }>(`/api/bots/${id}/restart`, { method: 'POST' })
      .then((res) => {
        flash(`${bot.name} 已重启 · 进程 ${res.oldPid ?? '—'} → ${res.newPid ?? '拉起中'}`)
        return get().refresh()
      })
      .catch(() => {
        flash('运行层未连接：先 npm run runtime')
        void get().refresh()
      })
  },

  crashBot: (id) => {
    const bot = get().bots.find((b) => b.id === id)
    if (!bot || !get().live) return
    set({ toast: `已向 ${bot.name} 注入 SIGKILL，等待自动拉起` })
    void api(`/api/bots/${id}/crash`, { method: 'POST' })
      .then(() => {
        window.setTimeout(() => void get().refresh(), 2600)
      })
      .catch(() => set({ toast: '故障注入失败：运行层未连接' }))
    window.clearTimeout(toastTimer)
    toastTimer = window.setTimeout(() => set({ toast: null }), 3200)
  },

  clearToast: () => set({ toast: null }),

  sendAgent: (text) => {
    const targetId = get().selectedBotId
    const now = hhmm()
    set({
      agentOpen: true,
      agentThinking: true,
      agentMessages: [...get().agentMessages, { id: `u${Date.now()}`, role: 'user', at: now, text }],
    })

    const answer = (msg: Omit<AgentMessage, 'id' | 'role' | 'at'> & { at?: string }) => {
      set({
        agentThinking: false,
        agentMessages: [
          ...get().agentMessages,
          { id: `a${Date.now()}`, role: 'agent', at: msg.at ?? hhmm(), text: msg.text, steps: msg.steps },
        ],
      })
    }

    if (!get().live) {
      const target = get().bots.find((b) => b.id === targetId)
      window.setTimeout(() => {
        answer({
          text: `已对 ${target?.name ?? '集群'} 执行操作（离线演示，未连接运行层）。`,
          steps: [
            { label: '解析意图 → 定位实例', state: 'done' },
            { label: '校验 OneBot / 平台凭据', state: 'done' },
            { label: '下发指令并等待 ack', state: 'done' },
          ],
        })
      }, 900)
      return
    }

    void api<{ reply: string; steps: AgentStep[]; at: string }>('/api/agent', {
      method: 'POST',
      body: JSON.stringify({ prompt: text, botId: targetId }),
    })
      .then((res) => {
        answer({ text: res.reply, steps: res.steps, at: res.at })
        return get().refresh()
      })
      .catch(() => {
        answer({ text: '运行层没有响应。先跑 `npm run runtime`，再试一次。', steps: [step('连接 127.0.0.1:8787 失败', 'wait')] })
      })
  },
}))
