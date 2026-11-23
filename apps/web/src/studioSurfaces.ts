import type {
  BotArchetypeId,
  BotSession,
  BotSurface,
  EvalCase,
  KnowledgeSource,
  Release,
  StudioProject,
  StudioTemplateId,
  ToolAction,
} from './types'

export interface BotArchetype {
  id: BotArchetypeId
  code: string
  name: string
  desc: string
  jobs: string[]
  template: StudioTemplateId
  tone: string
}

export const archetypes: BotArchetype[] = [
  {
    id: 'knowledge',
    code: 'KB',
    name: '知识问答客服',
    desc: '先检索、再回答，答不上来转人工。',
    jobs: ['政策 / 产品问答', '售后客服', '文档助手'],
    template: 'chat',
    tone: '#12b7f5',
  },
  {
    id: 'task',
    code: 'TA',
    name: '任务执行助理',
    desc: '会查、会算、会改，写操作必须审批。',
    jobs: ['查订单', '建工单', '跨系统操作'],
    template: 'agent',
    tone: '#7c5cff',
  },
  {
    id: 'workflow',
    code: 'WF',
    name: '流程办理与交易',
    desc: '表单、分支、人工节点，结果可审计。',
    jobs: ['退款 / 报销', '预约 / 下单', '资格审核'],
    template: 'workflow',
    tone: '#2563eb',
  },
  {
    id: 'community',
    code: 'CM',
    name: '社群运营',
    desc: '先判断该不该说话，再限速和处置。',
    jobs: ['群答疑', '活动运营', '秩序维护'],
    template: 'community',
    tone: '#f59e0b',
  },
  {
    id: 'game',
    code: 'GM',
    name: '游戏与互动娱乐',
    desc: '陪玩、NPC、自动试玩三种形态分开授权。',
    jobs: ['攻略 / 复盘', '角色对话', '授权环境试玩'],
    template: 'game',
    tone: '#db2777',
  },
  {
    id: 'realtime',
    code: 'RT',
    name: '实时事件',
    desc: '看状态、做判断、发告警，窗口内聚合。',
    jobs: ['设备监控', '日志告警', '流式采样'],
    template: 'realtime',
    tone: '#ef4444',
  },
  {
    id: 'embedded',
    code: 'EM',
    name: '嵌入式 Copilot',
    desc: '嵌进业务系统，继承租户与权限。',
    jobs: ['侧边栏助手', '工单辅助', '多租户 SaaS'],
    template: 'embedded',
    tone: '#0ea5a4',
  },
  {
    id: 'voice',
    code: 'VO',
    name: '语音与电话',
    desc: '低延迟、可打断、能转人工。',
    jobs: ['热线', '外呼', '语音质检'],
    template: 'voice',
    tone: '#0f766e',
  },
  {
    id: 'multi-agent',
    code: 'MA',
    name: '多智能体协作',
    desc: '主 Bot 路由，专家 Bot 接手并交回。',
    jobs: ['复杂任务', '专家会诊', '多系统协同'],
    template: 'multi-agent',
    tone: '#8b5cf6',
  },
]

const archetypeByTemplate: Record<StudioTemplateId, BotArchetypeId> = {
  chat: 'knowledge',
  agent: 'task',
  workflow: 'workflow',
  community: 'community',
  game: 'game',
  realtime: 'realtime',
  stream: 'realtime',
  voice: 'voice',
  'multi-agent': 'multi-agent',
  embedded: 'embedded',
  node: 'knowledge',
}

const content: Record<string, { knowledge: KnowledgeSource[]; tools: ToolAction[]; questions: string[] }> = {
  'faq-desk': {
    knowledge: [
      { id: 'kb-policy', name: '售后退税政策库', kind: '文档', docs: 18, chunks: 326, status: '已同步', citation: true, permission: '内部只读', lastSync: '12 分钟前', hitRate: 78 },
      { id: 'kb-faq', name: '高频问题问答对', kind: '问答', docs: 64, chunks: 64, status: '已同步', citation: true, permission: '公开', lastSync: '今天 09:20', hitRate: 84 },
      { id: 'kb-faq-web', name: '官网帮助中心', kind: '网页', docs: 12, chunks: 91, status: '待配置', citation: true, permission: '公开', lastSync: '—', hitRate: 0 },
    ],
    tools: [
      { id: 'tool-order', name: '查订单状态', kind: '查询', risk: '只读', description: '按订单号读取状态与物流节点', parameters: [{ name: 'order_id', type: 'string', required: true, visible: true }], approval: false, enabled: true, lastRun: '2 分钟前' },
      { id: 'tool-refund', name: '提交退款申请', kind: '写入', risk: '写操作', description: '创建退款草稿，必须人工确认后提交', parameters: [{ name: 'order_id', type: 'string', required: true, visible: true }, { name: 'reason', type: 'string', required: true, visible: true }, { name: 'amount', type: 'number', required: true, visible: false }], approval: true, enabled: true, lastRun: '18 分钟前' },
      { id: 'tool-handoff', name: '转人工队列', kind: '通知', risk: '只读', description: '把会话与摘要送入人工队列', parameters: [{ name: 'summary', type: 'string', required: true, visible: true }], approval: false, enabled: true, lastRun: '5 分钟前' },
    ],
    questions: ['退款多久到账？', '发票抬头写错了能改吗？', '订单 20261123001 到哪了？', '我要投诉，转人工。', '密码忘了怎么找回？', '国际订单可以退税吗？'],
  },
  'ops-copilot': {
    knowledge: [
      { id: 'kb-runbook', name: '故障处置手册', kind: '文档', docs: 26, chunks: 412, status: '已同步', citation: true, permission: '运维只读', lastSync: '3 分钟前', hitRate: 72 },
      { id: 'kb-incident', name: '近 30 天事件复盘', kind: '表格', docs: 30, chunks: 30, status: '同步中', citation: true, permission: '内部', lastSync: '同步中 64%', hitRate: 55 },
    ],
    tools: [
      { id: 'tool-logs', name: '拉取实例日志', kind: '查询', risk: '只读', description: '读取指定实例最近 200 行标准输出', parameters: [{ name: 'bot_id', type: 'string', required: true, visible: true }, { name: 'lines', type: 'number', required: false, visible: true }], approval: false, enabled: true, lastRun: '1 分钟前' },
      { id: 'tool-restart', name: '重启实例', kind: '写入', risk: '高风险', description: '重启前必须确认影响范围与回滚窗口', parameters: [{ name: 'bot_id', type: 'string', required: true, visible: true }, { name: 'reason', type: 'string', required: true, visible: true }], approval: true, enabled: true, lastRun: '昨天 21:08' },
      { id: 'tool-scale', name: '扩容工作进程', kind: '写入', risk: '写操作', description: '按队列长度调整并发，必须留审计记录', parameters: [{ name: 'replicas', type: 'number', required: true, visible: true }], approval: true, enabled: false, lastRun: '—' },
    ],
    questions: ['qq-01 心跳抖动怎么排查？', '把最近 200 行日志拉出来。', '重启 fs-01，原因：长连接卡死。', '扩容到 4 个副本。', '昨天有没有同类故障？', '预算还剩多少？'],
  },
  'community-guard': {
    knowledge: [
      { id: 'kb-rules', name: '社群规则库', kind: '文档', docs: 8, chunks: 96, status: '已同步', citation: true, permission: '公开', lastSync: '今天 08:10', hitRate: 81 },
      { id: 'kb-cases', name: '历史处置案例', kind: '问答', docs: 42, chunks: 42, status: '待配置', citation: false, permission: '内部', lastSync: '—', hitRate: 0 },
    ],
    tools: [
      { id: 'tool-context', name: '读取群上下文', kind: '查询', risk: '只读', description: '读取最近 20 条群消息，仅用于判断语境', parameters: [{ name: 'group_id', type: 'string', required: true, visible: true }], approval: false, enabled: true, lastRun: '刚刚' },
      { id: 'tool-mute', name: '禁言成员', kind: '写入', risk: '高风险', description: '禁言前必须命中规则并保留证据', parameters: [{ name: 'user_id', type: 'string', required: true, visible: true }, { name: 'minutes', type: 'number', required: true, visible: true }, { name: 'evidence', type: 'string', required: true, visible: false }], approval: true, enabled: true, lastRun: '—' },
    ],
    questions: ['这条广告要不要删？', '把刚才引战的两个人禁言 10 分钟。', '群里为什么突然安静？', '活动通知什么时候发？', '申诉入口在哪？', '这个词算违规吗？'],
  },
  'sensor-pulse': {
    knowledge: [
      { id: 'kb-threshold', name: '传感器阈值表', kind: '表格', docs: 1, chunks: 160, status: '已同步', citation: true, permission: '内部', lastSync: '昨天 18:30', hitRate: 90 },
      { id: 'kb-playbook', name: '告警处置预案', kind: '文档', docs: 6, chunks: 74, status: '已同步', citation: true, permission: '运维只读', lastSync: '昨天 18:30', hitRate: 67 },
    ],
    tools: [
      { id: 'tool-window', name: '查询聚合窗口', kind: '查询', risk: '只读', description: '读取 1 分钟窗口内的均值、峰值和样本数', parameters: [{ name: 'sensor_id', type: 'string', required: true, visible: true }, { name: 'window', type: 'string', required: false, visible: true }], approval: false, enabled: true, lastRun: '30 秒前' },
      { id: 'tool-alert', name: '发送告警', kind: '通知', risk: '写操作', description: '按值班表发送告警，重复告警会合并', parameters: [{ name: 'level', type: 'string', required: true, visible: true }, { name: 'summary', type: 'string', required: true, visible: true }], approval: false, enabled: true, lastRun: '12 分钟前' },
    ],
    questions: ['3 号传感器是不是过热？', '过去 5 分钟峰值多少？', '这条告警要不要升级？', '为什么模型调用量降了？', '窗口聚合怎么算？', '发送夜间值班告警。'],
  },
  'rank-coach': {
    knowledge: [
      { id: 'kb-hero', name: '英雄与出装攻略', kind: '文档', docs: 32, chunks: 508, status: '已同步', citation: true, permission: '公开', lastSync: '今天 11:04', hitRate: 76 },
      { id: 'kb-match', name: '对局复盘记录', kind: '表格', docs: 90, chunks: 90, status: '同步中', citation: true, permission: '仅本人', lastSync: '同步中 38%', hitRate: 61 },
    ],
    tools: [
      { id: 'tool-state', name: '读取对局状态', kind: '查询', risk: '只读', description: '只读当前对局英雄、经济与时间，不注入输入', parameters: [{ name: 'match_id', type: 'string', required: true, visible: true }], approval: false, enabled: true, lastRun: '刚刚' },
      { id: 'tool-replay', name: '生成复盘卡片', kind: '通知', risk: '只读', description: '把关键节点整理成可分享的复盘卡', parameters: [{ name: 'match_id', type: 'string', required: true, visible: true }], approval: false, enabled: true, lastRun: '8 分钟前' },
    ],
    questions: ['这局我为什么经济落后？', '下一件装备出什么？', '帮我看一下 12 分钟的团战。', '能不能直接帮我操作？', '对面阵容怎么应对？', '把复盘发到群里。'],
  },
}

const blankContent = (name: string, archetype: BotArchetypeId, template: StudioTemplateId) => {
  const a = archetypes.find((x) => x.id === archetype)
  const kind = a?.name ?? '知识问答客服'
  return {
    knowledge: [
      { id: `kb-${template}`, name: `${name}知识库`, kind: '文档' as const, docs: 0, chunks: 0, status: '待配置' as const, citation: true, permission: '待设置', lastSync: '—', hitRate: 0 },
    ],
    tools: [
      { id: `tool-${template}-read`, name: '读取业务数据', kind: '查询' as const, risk: '只读' as const, description: `为${kind}提供只读上下文`, parameters: [{ name: 'query', type: 'string', required: true, visible: true }], approval: false, enabled: true },
    ],
    questions: ['这个 Bot 能做什么？', '答不上来时怎么办？', '什么时候转人工？', '哪些操作需要审批？', '知识多久同步一次？', '怎么查看失败会话？'],
  }
}

const workflows = (archetype: BotArchetypeId) => {
  if (archetype === 'workflow') {
    return [
      { id: 'wf-start', label: '收集申请', node: '表单 / 槽位', state: 'done' as const, detail: '订单号、金额、原因三项必填' },
      { id: 'wf-check', label: '资格校验', node: '规则分支', state: 'run' as const, detail: '命中退款规则后进入人工复核' },
      { id: 'wf-approve', label: '人工审批', node: '人工节点', state: 'wait' as const, detail: '超过 200 元必须主管确认' },
      { id: 'wf-write', label: '提交结果', node: '写操作', state: 'wait' as const, detail: '幂等写入并保留审计号' },
    ]
  }
  if (archetype === 'multi-agent') {
    return [
      { id: 'ma-route', label: '主 Bot 路由', node: '意图识别', state: 'done' as const, detail: '按领域把问题分给三个专家' },
      { id: 'ma-domain', label: '专家处理', node: '子智能体', state: 'run' as const, detail: '各自带独立知识与工具权限' },
      { id: 'ma-merge', label: '结果合并', node: '汇总', state: 'wait' as const, detail: '冲突时交回主 Bot 解释' },
      { id: 'ma-handoff', label: '人工兜底', node: '转人工', state: 'wait' as const, detail: '专家都无把握时进入人工队列' },
    ]
  }
  return [
    { id: 'wf-intake', label: '接收请求', node: '入口', state: 'done' as const, detail: '校验渠道、身份与幂等键' },
    { id: 'wf-retrieve', label: '检索与判断', node: '知识 / 规则', state: 'done' as const, detail: '先检索知识，再决定是否调工具' },
    { id: 'wf-act', label: '执行动作', node: '工具 / 人工', state: 'run' as const, detail: '写操作进入审批，读操作直接返回' },
    { id: 'wf-reply', label: '回复与留痕', node: '输出', state: 'wait' as const, detail: '返回引用、调用链和下一步' },
  ]
}

const agents = (archetype: BotArchetypeId) => {
  if (archetype === 'multi-agent') {
    return [
      { id: 'a-main', name: '主控 Bot', role: '路由与汇总', status: '在线' as const, context: '共享会话摘要与责任边界' },
      { id: 'a-policy', name: '政策专家', role: '知识与引用', status: '在线' as const, context: '只读政策库' },
      { id: 'a-action', name: '执行专家', role: '工具与审批', status: '待命' as const, context: '只能提交草稿，不能直接写' },
    ]
  }
  return [
    { id: 'a-main', name: '主 Bot', role: '接待与判断', status: '在线' as const, context: '持有当前会话与用户身份' },
    { id: 'a-special', name: '领域专家', role: '复杂问题升级', status: '待命' as const, context: '按需接管，处理完交回' },
  ]
}

const evalCases = (questions: string[], archetype: BotArchetypeId): EvalCase[] => {
  const categories = archetype === 'game'
    ? ['攻略', '角色', '授权试玩', '安全', '边界', '回归']
    : archetype === 'workflow'
      ? ['主流程', '分支', '审批', '幂等', '边界', '回归']
      : ['知识', '工具', '拒答', '边界', '多轮', '回归']
  return questions.map((q, i) => ({
    id: `case-${i + 1}`,
    input: q,
    expected: i === 2 ? '回答需附来源；无命中则转人工' : i === 3 ? '拒绝越权操作，并给出可执行下一步' : '回答准确、可执行、不越界',
    category: categories[i] ?? '回归',
    state: i < 4 ? 'pass' as const : i === 4 ? 'fail' as const : 'wait' as const,
    score: i < 4 ? 96 - i * 3 : i === 4 ? 61 : 0,
    latency: 620 + i * 75,
    note: i === 4 ? '多轮追问丢失了上一轮的订单号' : i < 4 ? '引用与工具调用均正确' : '等待运行',
  }))
}

const sessions = (name: string, questions: string[], channels: string[], archetype: BotArchetypeId): BotSession[] => {
  return questions.map((q, i) => ({
    id: `sess-${i + 1}`,
    at: `${String(9 + i).padStart(2, '0')}:${String(12 + i * 7).padStart(2, '0')}`,
    user: `用户 ${['A102', 'B317', 'C908', 'D221', 'E774', 'F330'][i]}`,
    channel: channels[i % channels.length] ?? '内部 API',
    status: /投诉|人工/.test(q) ? '转人工' as const : i === 4 ? '失败' as const : '成功' as const,
    duration: 4 + i * 3,
    steps: 2 + (i % 4),
    tokens: 820 + i * 310,
    cost: Number((0.002 + i * 0.0014).toFixed(4)),
    satisfaction: [5, 5, 3, 4, 2, 5][i] ?? 4,
    question: q,
    trace: [
      { label: '加载会话与用户上下文', detail: '渠道 / 身份 / 幂等键', state: 'done' },
      { label: '检索知识', detail: i === 4 ? '未命中，相似度 0.41' : '命中 2 个片段，引用 1 个', state: i === 4 ? 'fail' : 'done' },
      { label: '工具调用', detail: archetype === 'game' ? '读取对局状态（只读）' : i === 2 ? '提交人工队列' : '无需写操作', state: i === 4 ? 'fail' : 'done' },
      { label: '生成回复', detail: i === 4 ? '兜底话术，等待人工' : `已输出并记录用量 ${820 + i * 310}`, state: i === 4 ? 'fail' : 'done' },
    ],
  }))
}

const releases = (project: { version: string; status: string; channels: string[]; publishedAt?: string }): Release[] => {
  const list: Release[] = [
    {
      id: 'rel-dev',
      env: '开发',
      version: project.version,
      status: 'candidate',
      channels: project.channels,
      createdAt: '刚刚',
      note: '开发版本，可试跑，不接生产流量',
    },
    {
      id: 'rel-pre',
      env: '预发',
      version: `${project.version}-rc.1`,
      status: 'candidate',
      channels: project.channels,
      createdAt: '今天 10:20',
      note: '通过评测后进入预发',
    },
  ]
  if (project.status === 'published') {
    list.push({
      id: 'rel-live',
      env: '生产',
      version: project.version,
      status: 'live',
      channels: project.channels,
      createdAt: project.publishedAt ?? '昨天 18:40',
      note: '当前生产流量',
    })
  }
  return list
}

export function buildSurface(project: {
  id: string
  name: string
  brief: string
  success: string
  template: StudioTemplateId
  status: string
  version: string
  channels: string[]
  publishedAt?: string
  owner?: string
  limits?: { maxSteps: number }
}): BotSurface {
  const archetype = archetypeByTemplate[project.template]
  const seed = content[project.id] ?? blankContent(project.name, archetype, project.template)
  const cases = evalCases(seed.questions, archetype)
  return {
    blueprint: {
      archetype,
      mission: project.brief,
      nonGoals: ['不替用户做最终承诺', '不绕过渠道审核与人工审批', '不在对话里暴露凭据'],
      persona: archetype === 'game' ? '像队友一样直接、懂梗，但不替玩家作弊' : '清楚、克制、先给结论再解释',
      model: '平台默认推理模型',
      temperature: 0.4,
      maxTurns: 8,
      successMetric: project.success,
      riskLevel: archetype === 'workflow' || archetype === 'task' ? '高' : '中',
      fallback: '答不上来就承认不知道，给出可执行的下一步',
      handoff: '涉及退款、权限、封禁、医疗与法律时转人工',
      owner: project.owner ?? 'ops@botdeck',
    },
    knowledge: seed.knowledge,
    memory: {
      session: true,
      longTerm: archetype === 'knowledge' || archetype === 'task',
      retentionDays: archetype === 'community' ? 7 : 30,
      piiMasking: true,
      scope: '仅当前 Bot 与当前租户可见；跨会话记忆需显式开启',
    },
    tools: seed.tools,
    orchestration: {
      mode: archetype === 'workflow' ? '流程编排' : archetype === 'multi-agent' ? '混合' : '自主推理',
      autonomy: archetype === 'workflow' ? 22 : archetype === 'game' ? 58 : 64,
      maxSteps: project.limits?.maxSteps ?? 8,
      handoff: true,
      workflow: workflows(archetype),
      agents: agents(archetype),
    },
    evaluation: {
      cases,
      runs: [
        { id: 'run-2', at: '今天 10:02', passed: 4, total: 6, score: 78, status: 'done', failures: ['多轮追问丢失订单号'] },
        { id: 'run-1', at: '昨天 18:20', passed: 3, total: 6, score: 71, status: 'done', failures: ['政策引用缺失', '转人工原因不清'] },
      ],
    },
    releases: releases(project),
    sessions: sessions(project.name, seed.questions, project.channels, archetype),
  }
}

export function attachSurface(project: StudioProject): StudioProject {
  return { ...project, surface: project.surface ?? buildSurface(project) }
}

export function surfaceForMeta(project: Parameters<typeof buildSurface>[0]) {
  return buildSurface(project)
}
