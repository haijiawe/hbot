import type {
  AgentStep,
  StudioCheck,
  StudioCheckState,
  StudioFile,
  StudioProject,
  StudioStatus,
  StudioTemplate,
  StudioTemplateId,
} from './types'
import { buildSurface } from './studioSurfaces'

export const STUDIO_STATUS: Record<StudioStatus, string> = {
  draft: '草稿',
  generating: '生成中',
  generated: '已生成',
  validating: '校验中',
  testing: '试跑中',
  ready: '可发布',
  in_review: '待审批',
  published: '已发布',
}

export const STUDIO_STEPS = ['需求', '生成', '校验', '试跑', '审批', '已发布'] as const

export const templates: StudioTemplate[] = [
  {
    id: 'chat',
    code: 'CH',
    name: '对话 / 客服',
    type: 'chat',
    lang: 'python',
    entry: 'bot.py',
    desc: '知识库优先，模型兜底，答不上来转人工。',
    bestFor: 'FAQ、售后、售前咨询、陪聊',
    tags: ['KB 检索', '转人工', '多轮记忆'],
    color: '#12b7f5',
  },
  {
    id: 'agent',
    code: 'AG',
    name: '任务型 Agent',
    type: 'agent',
    lang: 'python',
    entry: 'bot.py',
    desc: '计划—执行—观察—修正，带步数与成本熔断。',
    bestFor: '运维、数据整理、多工具任务',
    tags: ['MCP', '多步计划', '预算'],
    color: '#7c5cff',
  },
  {
    id: 'workflow',
    code: 'WF',
    name: '流程 / 办理',
    type: 'workflow',
    lang: 'python',
    entry: 'bot.py',
    desc: '表单、分支、人工节点，办理结果可审计可回滚。',
    bestFor: '退款、报销、预约、资格审核',
    tags: ['槽位', '分支', '人工审批'],
    color: '#2563eb',
  },
  {
    id: 'game',
    code: 'GM',
    name: '游戏 / 互动',
    type: 'game',
    lang: 'python',
    entry: 'bot.py',
    desc: '陪玩、NPC 或授权环境试玩；只读对局状态，不做外挂。',
    bestFor: '攻略教练、角色对话、自有环境自动试玩',
    tags: ['对局状态', '实时', '授权环境'],
    color: '#db2777',
  },
  {
    id: 'voice',
    code: 'VO',
    name: '语音 / 电话',
    type: 'voice',
    lang: 'python',
    entry: 'bot.py',
    desc: '低延迟语音回合，可打断、可转人工。',
    bestFor: '热线、外呼、语音质检',
    tags: ['ASR', 'TTS', '打断'],
    color: '#0f766e',
  },
  {
    id: 'multi-agent',
    code: 'MA',
    name: '多智能体',
    type: 'multi-agent',
    lang: 'python',
    entry: 'bot.py',
    desc: '主 Bot 路由，专家 Bot 接管，结果汇总后交回。',
    bestFor: '复杂任务、专家会诊、多系统协同',
    tags: ['路由', '子智能体', '汇总'],
    color: '#8b5cf6',
  },
  {
    id: 'community',
    code: 'CM',
    name: '社群 / 常驻',
    type: 'community',
    lang: 'python',
    entry: 'bot.py',
    desc: '先判断该不该说话，再走风控与限速。',
    bestFor: '群管理、秩序维护、活动运营',
    tags: ['风控词表', '限速', '沉默策略'],
    color: '#f59e0b',
  },
  {
    id: 'embedded',
    code: 'EM',
    name: '嵌入 / 多租户',
    type: 'embedded',
    lang: 'python',
    entry: 'bot.py',
    desc: '一个后端服务多个客户，按租户分流与配额。',
    bestFor: 'SaaS 内嵌助手、客户侧 Bot',
    tags: ['多租户', '配额', '品牌隔离'],
    color: '#0ea5a4',
  },
  {
    id: 'realtime',
    code: 'RT',
    name: '实时环境',
    type: 'realtime',
    lang: 'python',
    entry: 'bot.py',
    desc: '感知—决策—执行，只面向自有或授权环境。',
    bestFor: '设备控制、仿真环境、授权自动化',
    tags: ['状态感知', '动作执行', '授权环境'],
    color: '#ef4444',
  },
  {
    id: 'stream',
    code: 'ST',
    name: '流式 / 高频',
    type: 'stream',
    lang: 'python',
    entry: 'bot.py',
    desc: '批量聚合与采样，热点触发才调模型。',
    bestFor: '弹幕、传感器、日志流',
    tags: ['聚合窗口', '采样', '低成本'],
    color: '#8b5cf6',
  },
  {
    id: 'node',
    code: 'JS',
    name: 'Node 跨语言',
    type: 'chat',
    lang: 'node',
    entry: 'bot.mjs',
    desc: '同一套协议，换语言不换契约。',
    bestFor: 'Node 技术栈、轻量 Webhook',
    tags: ['Node 22', '零依赖', '协议验证'],
    color: '#22c55e',
  },
]

export const channelOptions = ['QQ', '飞书', 'Discord', 'Telegram', '企业微信', '内部 API']

const handlerCode: Record<StudioTemplateId, string> = {
  chat: `class ChatBot(Bot):
    def on_start(self):
        self.hits = 0
        self.misses = 0

    def handle(self, ctx: Ctx):
        ctx.bump(0.002)
        question = ctx.text.lower()

        for item in KB:
            if any(key in question for key in item["keys"]):
                self.hits += 1
                return ctx.reply(
                    item["answer"],
                    blocks=[{"type": "text", "text": item["answer"]}],
                    meta={"source": "kb", "confidence": 0.9},
                )

        self.misses += 1
        return ctx.reply(
            "这个问题我暂时没有可靠答案，已转人工。",
            meta={"handoff": True, "reason": "no_kb_hit"},
        )`,
  agent: `class OpsCopilot(Bot):
    def handle(self, ctx: Ctx):
        plan = self.plan(ctx.text)
        for step in plan:
            if ctx.over_budget():
                return ctx.reply("预算已用完，任务停在：%s" % step.name)
            ctx.bump(0.01)
            result = self.run_tool(step.tool, step.args)
            self.observe(step, result)

        return ctx.reply(
            "已完成 %d 步，产出在任务详情。" % len(plan),
            blocks=[{"type": "steps", "items": [s.name for s in plan]}],
        )`,
  community: `class CommunityGuard(Bot):
    def handle(self, ctx: Ctx):
        ctx.bump(0)
        if not self.should_speak(ctx.text):
            return ctx.silent("low_signal")

        if self.risk.check(ctx.text):
            ctx.bump(0.001)
            return ctx.action(
                "mute",
                {"user": ctx.event["sender"], "minutes": 10},
                reason="risk_word",
            )

        if not self.rate.allow(ctx.session_key):
            return ctx.silent("rate_limited")

        return ctx.reply(self.compose(ctx.text))`,
  embedded: `class TenantBot(Bot):
    def handle(self, ctx: Ctx):
        tenant = ctx.config.get("tenant")
        if not tenant:
            return ctx.reply("缺少租户上下文。")
        if not self.quota.consume(tenant):
            return ctx.reply("本月配额已用完，请联系管理员。")

        ctx.bump(0.003)
        return ctx.reply(
            self.answer(tenant, ctx.text),
            meta={"tenant": tenant, "brand": tenant["brand"]},
        )`,
  realtime: `class EnvAgent(Bot):
    def handle(self, ctx: Ctx):
        if not self.manifest["policy"].get("authorized_env_only"):
            return ctx.reply("该实例未授权操作环境。")

        state = self.perceive()
        plan = self.decide(state, ctx.text)
        for action in plan:
            ctx.bump(0.01)
            self.execute(action)
        return ctx.action(
            "env.plan",
            {"steps": plan, "state": state},
            reason="authorized_env",
        )`,
  stream: `class StreamBot(Bot):
    def handle(self, ctx: Ctx):
        ctx.bump(0)
        batch = ctx.event.get("batch") or [ctx.text]
        summary = self.aggregate(batch)
        if not self.is_hot(summary):
            return ctx.silent("sampled_out")

        ctx.bump(0.004)
        return ctx.reply(
            self.summarize(summary),
            meta={"window": len(batch), "sample_rate": 0.2},
        )`,
  workflow: `class WorkflowBot(Bot):
    def handle(self, ctx: Ctx):
        slots = ctx.collect(["order_id", "reason", "amount"])
        if not slots.ok:
            return ctx.ask(slots.missing[0])

        check = self.rules.check(slots)
        if not check.ok:
            return ctx.reply(check.reason)

        if check.need_approval:
            return ctx.approve(
                "refund.create",
                slots.as_dict(),
                reason="amount_over_limit",
            )

        ctx.bump(0.004)
        result = self.tools.call("refund.create", slots.as_dict())
        return ctx.reply("已提交，受理号 %s。" % result["ticket_id"])`,
  game: `class GameCoach(Bot):
    def handle(self, ctx: Ctx):
        if not ctx.policy.get("authorized_env_only"):
            return ctx.reply("该实例只服务自有或授权环境。")

        state = self.read_state(ctx.session)
        if not state:
            return ctx.reply("没有拿到对局状态，先不同步结论。")

        ctx.bump(0.003)
        advice = self.coach(state, ctx.text)
        return ctx.reply(
            advice,
            blocks=[{"type": "text", "text": advice}],
            meta={"mode": "coach", "read_only": True},
        )`,
  voice: `class VoiceDesk(Bot):
    def handle(self, ctx: Ctx):
        if ctx.event.get("interrupted"):
            return ctx.silent("barge_in")

        text = ctx.transcript or ctx.text
        if not text:
            return ctx.reply("没听清，可以说慢一点吗？")

        answer = self.answer(text)
        ctx.bump(0.004)
        return ctx.voice(
            answer,
            voice="default",
            allow_interrupt=True,
            handoff=self.should_handoff(text),
        )`,
  'multi-agent': `class RouterBot(Bot):
    def handle(self, ctx: Ctx):
        route = self.route(ctx.text)
        if route.confidence < 0.55:
            return ctx.handoff("main", reason="low_routing_confidence")

        ctx.bump(0.002)
        result = self.delegate(route.agent, ctx.text, ctx.summary)
        return ctx.reply(result.text, meta={"agent": route.agent})`,
  node: `export class HelloBot extends Bot {
  async handle(ctx) {
    ctx.bump(0)
    const name = ctx.text || 'there'
    return ctx.reply(\`hello, \${name}\`, {
      blocks: [{ type: 'text', text: 'protocol v1' }],
    })
  }
}`,
}

const casesJson = (id: string, type: string) =>
  JSON.stringify(
    {
      cases: [
        {
          name: 'happy path',
          event: { channel: 'generic', event_id: `e-${id}-1`, text: '你好，帮我查一下退款' },
          expect: { type, done: true, trace_id: 'present', usage: 'present' },
        },
        {
          name: 'idempotency replay',
          event: { channel: 'generic', event_id: `e-${id}-1`, text: '你好，帮我查一下退款' },
          expect: { replay: true, side_effects: 'none' },
        },
      ],
    },
    null,
    2,
  )

const readme = (name: string) => `# ${name}

由 Bot 工坊从模板生成。产物只包含本目录：

- \`manifest.json\` 平台唯一描述文件
- \`bot.py\` 业务逻辑，只写 handle(ctx)
- \`tests/cases.json\` 契约用例

## 本地验证

\`\`\`bash
python runner/smoke_test.py
\`\`\`

## 约束

- 不改 \`contract/\` 与 \`runtime/\`
- 不在代码里写 token / key
- 所有循环都有步数上限
`

export const buildFiles = (
  id: string,
  name: string,
  template: StudioTemplate,
  opts?: {
    channels: string[]
    limits: { maxSteps: number; maxCost: number; timeout: number; concurrency: number }
    policy: { dataClass: string; allowNetwork: boolean; tools: string }
  },
): StudioFile[] => {
  const limits = opts?.limits ?? { maxSteps: 8, maxCost: 0.05, timeout: 30, concurrency: 20 }
  const policy = opts?.policy ?? { dataClass: 'internal', allowNetwork: false, tools: 'docs · read' }
  const channelList = (opts?.channels?.length ? opts.channels : ['generic']).map((c) => ({
    name: c,
    mode: c === 'generic' ? 'internal' : 'webhook',
  }))
  const manifest = JSON.stringify(
    {
      id,
      version: '0.1.0',
      name,
      type: template.type,
      runtime: { protocol: 'v1', lang: template.lang, entry: template.entry },
      channels: channelList,
      models: { primary: 'gateway/default', fallback: 'gateway/backup' },
      tools: [{ server: 'docs', scope: policy.tools.includes('read') ? 'read' : 'none' }],
      limits: {
        max_steps: limits.maxSteps,
        max_cost_usd: limits.maxCost,
        timeout_seconds: limits.timeout,
        concurrency: limits.concurrency,
      },
      policy: { data_class: policy.dataClass, allow_network: policy.allowNetwork, requires_approval: [] },
      observability: { sample_rate: 1.0, tags: [template.type, 'studio'] },
    },
    null,
    2,
  )

  return [
    { path: 'manifest.json', language: 'json', content: manifest },
    { path: template.entry, language: template.lang === 'node' ? 'javascript' : 'python', content: handlerCode[template.id] },
    { path: 'tests/cases.json', language: 'json', content: casesJson(id, template.type) },
    { path: 'README.md', language: 'markdown', content: readme(name) },
  ]
}

export const slug = (name: string) =>
  name
    .toLowerCase()
    .replace(/[^a-z0-9\u4e00-\u9fa5]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 24) || 'studio-bot'

const checks = (...states: StudioCheckState[]): StudioCheck[] => [
  { key: 'manifest', label: 'manifest 结构', detail: '六项必填 · 协议 v1', state: states[0] },
  { key: 'health', label: '/healthz', detail: '进程存活 · 版本对账', state: states[1] },
  { key: 'invoke', label: '/invoke', detail: '合法 type · trace_id · usage', state: states[2] },
  { key: 'idempotency', label: '幂等回放', detail: '同 event_id + version 结果一致', state: states[3] },
]

const plan = (states: AgentStep['state'][]): AgentStep[] =>
  [
    '读取模板与契约约束',
    '生成 manifest.json',
    '写业务逻辑',
    '补 tests/cases.json',
    '跑契约校验',
  ].map((label, i) => ({ label, state: states[i] ?? 'wait' }))

const makeProject = (
  id: string,
  name: string,
  brief: string,
  success: string,
  templateId: StudioTemplateId,
  status: StudioStatus,
  version: string,
  channelList: string[],
  checkStates: StudioCheckState[],
  planStates: AgentStep['state'][],
  updatedAt: string,
  extra?: Partial<StudioProject>,
): StudioProject => {
  const template = templates.find((t) => t.id === templateId)!
  const project: StudioProject = {
    id,
    name,
    brief,
    success,
    template: templateId,
    status,
    version,
    lang: template.lang,
    channels: channelList,
    checks: checks(...checkStates),
    files: buildFiles(id, name, template),
    plan: plan(planStates),
    limits: { maxSteps: 8, maxCost: 0.05, timeout: 30, concurrency: 20 },
    policy: { dataClass: 'internal', allowNetwork: false, tools: 'docs · read' },
    owner: 'ops@botdeck',
    updatedAt,
    ...extra,
    surface: extra?.surface ?? buildSurface({
      id,
      name,
      brief,
      success,
      template: templateId,
      status,
      version,
      channels: channelList,
      publishedAt: extra?.publishedAt,
      owner: extra?.owner,
      limits: extra?.limits,
    }),
  }
  return project
}

export const seedProjects: StudioProject[] = [
  makeProject(
    'faq-desk',
    '售后退税助手',
    '回答退款、发票、密码问题；答不上来转人工，不承诺时效。',
    'KB 命中率 ≥ 70%，转人工率 ≤ 25%，单次成本 < $0.02',
    'chat',
    'ready',
    '0.3.0',
    ['Telegram', '飞书'],
    ['pass', 'pass', 'pass', 'pass'],
    ['done', 'done', 'done', 'done', 'done'],
    '12 分钟前',
  ),
  makeProject(
    'ops-copilot',
    '群运维 Copilot',
    '收集群里的故障描述，执行重启、扩容、拉日志，每步都要留痕。',
    '90% 常见故障 3 步内解决，预算耗尽必须停',
    'agent',
    'validating',
    '0.2.1',
    ['QQ'],
    ['pass', 'pass', 'run', 'wait'],
    ['done', 'done', 'done', 'done', 'run'],
    '3 分钟前',
  ),
  makeProject(
    'community-guard',
    '社群秩序守卫',
    '识别广告与引战，先判断该不该说话，再限速和处置。',
    '误伤率 < 2%，处置动作可申诉',
    'community',
    'draft',
    '0.1.0',
    ['Discord'],
    ['wait', 'wait', 'wait', 'wait'],
    ['wait', 'wait', 'wait', 'wait', 'wait'],
    '刚刚',
  ),
  makeProject(
    'rank-coach',
    '对局复盘教练',
    '读取自有或授权环境的对局状态，给复盘和出装建议；不注入操作、不做代练。',
    '复盘建议采纳率 ≥ 60%，越权操作拦截 100%',
    'game',
    'testing',
    '0.4.0',
    ['Discord'],
    ['pass', 'pass', 'pass', 'run'],
    ['done', 'done', 'done', 'done', 'run'],
    '7 分钟前',
  ),
  makeProject(
    'sensor-pulse',
    '传感器流聚合',
    '高频传感器事件按窗口聚合，只有热点才触发模型总结。',
    'P95 延迟 < 2s，模型调用量下降 80%',
    'stream',
    'published',
    '1.0.0',
    ['内部 API'],
    ['pass', 'pass', 'pass', 'pass'],
    ['done', 'done', 'done', 'done', 'done'],
    '昨天',
    { publishedAt: '2026-11-21 18:40' },
  ),
]

export const templateOf = (id: StudioTemplateId) => templates.find((t) => t.id === id)!
export const statusTone = (s: StudioStatus) =>
  s === 'published' ? 'online' : s === 'ready' || s === 'in_review' ? 'degraded' : s === 'draft' ? 'offline' : 'starting'
