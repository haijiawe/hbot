/**
 * BotDeck 的两份开发文档：
 *
 * - 设计文档：用户/玩家要什么。它是需求源，不描述内部实现。
 * - 执行文档：决策 Agent 根据设计文档排出的执行单，记录每一步工具、变更与验收。
 *
 * 文档都从项目现有数据派生，不单独维护一套“看起来像文档”的假内容。
 */

const TEMPLATE_LABEL = {
  chat: '对话 / 客服',
  agent: '任务型 Agent',
  workflow: '流程 / 办理',
  game: '游戏 / 互动',
  voice: '语音 / 电话',
  'multi-agent': '多智能体',
  community: '社群 / 常驻',
  embedded: '嵌入 / 多租户',
  realtime: '实时 / 流式',
  stream: '流式输出',
  node: 'Node 运行时',
}

const trim = (value, limit = 500) => String(value ?? '').trim().slice(0, limit)

const unique = (items) => [...new Set(items.filter(Boolean))]

const splitSentences = (text) =>
  unique(
    String(text || '')
      .split(/[。；;\n]/)
      .map((x) => x.trim())
      .filter((x) => x.length >= 4 && x.length <= 120),
  )

const INTENT_CATALOG = [
  {
    id: 'refund',
    label: '退款 / 售后',
    keywords: ['退款', '退货', '赔付', '售后', '到账'],
    reply: '先核对订单号和退款原因；资料齐全后进入审核，具体到账时效以受理页为准。',
    handoff: true,
  },
  {
    id: 'invoice',
    label: '发票',
    keywords: ['发票', '抬头', '税号', '开票'],
    reply: '请提供订单号、发票抬头和税号；资料齐全后进入开票审核。',
    handoff: false,
  },
  {
    id: 'account',
    label: '账号 / 密码',
    keywords: ['密码', '登录', '账号', '验证码'],
    reply: '账号和密码问题必须走人工核验；聊天里不收集密码、验证码或完整账号。',
    handoff: true,
  },
  {
    id: 'order',
    label: '订单 / 物流',
    keywords: ['订单', '发货', '物流', '收货'],
    reply: '先核对订单号和收货信息；具体进度以订单页或受理页为准。',
    handoff: false,
  },
  {
    id: 'incident',
    label: '故障 / 运维',
    keywords: ['故障', '重启', '扩容', '日志', '告警', '服务'],
    reply: '先收集服务名、发生时间和错误码；只读排查后再申请重启、扩容或拉日志。',
    handoff: true,
  },
  {
    id: 'community',
    label: '社群秩序',
    keywords: ['广告', '引战', '违规', '刷屏', '禁言'],
    reply: '先判断是否该发言；确认违规后按群规限速、提醒或转管理员处理。',
    handoff: true,
  },
  {
    id: 'game',
    label: '对局 / 复盘',
    keywords: ['对局', '复盘', '经济', '团战', '出装'],
    reply: '先读对局状态和关键节点，再给复盘建议；不注入输入、不代练、不绕过反作弊。',
    handoff: false,
  },
]

function pickIntents(record) {
  const haystack = [
    record.name,
    record.brief,
    record.success,
    record.surface?.blueprint?.mission,
    ...(record.surface?.knowledge || []).map((x) => x.name),
    ...(record.surface?.tools || []).map((x) => x.name),
  ]
    .filter(Boolean)
    .join(' ')
  const matched = INTENT_CATALOG.filter((intent) => intent.keywords.some((k) => haystack.includes(k)))
  const template = record.template || 'chat'
  if (matched.length) return matched
  if (template === 'workflow') {
    return [
      {
        id: 'workflow',
        label: '流程办理',
        keywords: ['申请', '办理', '材料', '审批', '进度'],
        reply: '先确认申请目标和材料是否齐全；缺材料时先补齐，超过权限或额度时转人工审批。',
        handoff: true,
      },
    ]
  }
  if (template === 'community') return INTENT_CATALOG.filter((x) => x.id === 'community')
  if (template === 'game') return INTENT_CATALOG.filter((x) => x.id === 'game')
  if (template === 'agent' || template === 'multi-agent') return INTENT_CATALOG.filter((x) => x.id === 'incident')
  return [
    {
      id: 'general',
      label: '通用问答',
      keywords: ['怎么', '如何', '能不能', '介绍', '帮助'],
      reply: '先说明目标和已尝试过的步骤；能查到的先查，查不到就转人工，不猜政策、价格和时效。',
      handoff: false,
    },
  ]
}

export function designPayload(record, overrides = {}) {
  const bp = record.surface?.blueprint || {}
  const template = record.template || 'chat'
  const intents = pickIntents(record)
  const objective = trim(overrides.objective) || trim(record.brief) || trim(record.success) || trim(bp.successMetric) || '让用户用自然语言完成一次可验收的任务。'
  const audience = trim(overrides.audience) || `使用「${record.name}」的终端用户与值班人员`
  const scenarios = splitSentences(record.brief).slice(0, 5)
  if (!scenarios.length) scenarios.push(objective)
  const boundaries = unique([
    ...(bp.nonGoals || []),
    '不伪造知识、价格、时效和连接状态',
    '不越过人工审批直接执行写操作',
    ...(bp.riskLevel === '高' ? ['高风险动作必须保留人工确认'] : []),
  ])
  const acceptance = unique([
    record.success,
    '同一 event_id 重放结果一致',
    '答不上来时明确转人工，不编造答案',
    '生成代码可以通过受限执行器实际跑通',
  ])

  const markdown = [
    `# ${record.name} · 设计文档`,
    '',
    '> 这份文档只回答“用户 / 玩家想要什么”，不写实现细节。Agent 的代码、执行步骤和验收都必须对照这里。',
    '',
    '## 1. 目标',
    '',
    objective,
    '',
    '## 2. 用户与场景',
    '',
    `- 主要用户：${audience}`,
    ...scenarios.map((x) => `- 场景：${x}`),
    '',
    '## 3. 意图与响应',
    '',
    '| 意图 | 触发词 | 期望响应 | 转人工 |',
    '|---|---|---|---|',
    ...intents.map((x) => `| ${x.label} | ${x.keywords.join('、')} | ${x.reply} | ${x.handoff ? '是' : '否'} |`),
    '',
    '## 4. 边界',
    '',
    ...boundaries.map((x) => `- ${x}`),
    '',
    '## 5. 验收',
    '',
    ...acceptance.map((x, i) => `${i + 1}. ${x}`),
    '',
    '## 6. 渠道与版本',
    '',
    `- 模板：${TEMPLATE_LABEL[template] || template}`,
    `- 渠道：${(record.channels || []).join(' / ') || '内部试跑'}`,
    `- 版本：v${record.version || '0.1.0'}`,
    `- 风险级别：${bp.riskLevel || '中'}`,
    '',
  ].join('\n')

  return {
    version: 'design-v1',
    objective,
    audience,
    scenarios,
    intents,
    boundaries,
    acceptance,
    fallback: bp.fallback || '这个问题我暂时没有可靠依据，先转人工确认，不猜测答案。',
    handoff: bp.handoff || '转人工',
    channels: record.channels || [],
    template,
    markdown,
    updatedAt: new Date().toISOString(),
  }
}

export function designMarkdown(record) {
  return (record.design || designPayload(record)).markdown
}

export function executionMarkdown(record, run) {
  if (!run) {
    return [
      `# ${record.name} · 执行文档`,
      '',
      '> 还没有 Agent 运行。下发任务后，决策 Agent 会把计划、工具、变更和验收写在这里。',
      '',
    ].join('\n')
  }
  const rows = (run.plan || []).map(
    (p, i) =>
      `| ${i + 1} | ${p.role || '—'} | ${p.tool} | ${p.label} | ${p.state === 'done' ? '完成' : p.state === 'run' ? '执行中' : p.state === 'fail' ? '失败' : '等待'} |`,
  )
  const calls = (run.toolCalls || []).map(
    (c) => `- \`${c.tool}\` · ${c.status === 'done' ? '完成' : c.status === 'failed' ? '失败' : c.status} · ${c.durationMs}ms\n  ${trim(c.summary || c.output || '—', 200)}`,
  )
  const changes = (run.changes || []).map((c) => `- \`${c.path}\` · ${c.kind} · +${c.additions ?? 0} / -${c.deletions ?? 0}${c.restorable ? '' : ' · 不可恢复'}`)
  const checks = (run.checks || []).map((c) => `- ${c.label}：${c.state} · ${c.evidence}`)
  const findings = (run.review?.findings || []).map((x) => `- ${x}`)
  return [
    `# ${record.name} · 执行文档`,
    '',
    `> 决策 Agent 根据设计与任务生成的执行单，不是另一份需求文档。Run：\`${run.id}\``,
    '',
    '## 1. 任务',
    '',
    run.message,
    '',
    '## 2. 决策与步骤',
    '',
    '| # | 角色 | 工具 | 动作 | 状态 |',
    '|---|---|---|---|---|',
    ...rows,
    '',
    '## 3. 工具调用',
    '',
    ...(calls.length ? calls : ['- 还没有工具调用']),
    '',
    '## 4. 变更',
    '',
    ...(changes.length ? changes : ['- 本轮没有工作区变更']),
    '',
    '## 5. 检查与评审',
    '',
    ...(checks.length ? checks : ['- 还没有检查证据']),
    ...(run.review ? [`- 确定性评审：${run.review.verdict} · ${run.review.summary}`] : []),
    ...(findings.length ? ['', '关注项：', ...findings] : []),
    '',
    '## 6. 下一步',
    '',
    ...((run.nextActions || []).length ? run.nextActions.map((x) => `- ${x}`) : ['- 等下一次任务']),
    '',
  ].join('\n')
}
