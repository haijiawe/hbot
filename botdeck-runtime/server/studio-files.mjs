/**
 * 工坊项目的虚拟工作区文件。
 *
 * 这里生成的是可展示、可 diff、可恢复、也可被受限执行器实际跑起来的工作区：
 * `DESIGN.md` 是用户想要什么，入口文件是按设计意图生成的代码，`tests/cases.json`
 * 是可回放的契约用例。进程启动仍由运行面和 supervisor 负责，不在这一步偷偷拉起服务。
 */

import { designPayload } from './studio-docs.mjs'

const TEMPLATE_META = {
  chat: { type: 'chat', lang: 'python', entry: 'bot.py', label: '对话 / 客服' },
  agent: { type: 'agent', lang: 'python', entry: 'bot.py', label: '任务型 Agent' },
  workflow: { type: 'workflow', lang: 'python', entry: 'bot.py', label: '流程 / 办理' },
  game: { type: 'game', lang: 'python', entry: 'bot.py', label: '游戏 / 互动' },
  voice: { type: 'voice', lang: 'python', entry: 'bot.py', label: '语音 / 电话' },
  'multi-agent': { type: 'multi-agent', lang: 'python', entry: 'bot.py', label: '多智能体' },
  community: { type: 'community', lang: 'python', entry: 'bot.py', label: '社群 / 常驻' },
  embedded: { type: 'embedded', lang: 'python', entry: 'bot.py', label: '嵌入 / 多租户' },
  realtime: { type: 'realtime', lang: 'python', entry: 'bot.py', label: '实时 / 流式' },
  stream: { type: 'stream', lang: 'python', entry: 'bot.py', label: '流式输出' },
  node: { type: 'node', lang: 'node', entry: 'handler.mjs', label: 'Node 运行时' },
}

const DEFAULT_LIMITS = { maxSteps: 8, maxCost: 0.05, timeout: 30, concurrency: 20 }
const DEFAULT_POLICY = { dataClass: 'internal', allowNetwork: false, tools: 'docs · read' }

export function templateMeta(template) {
  return TEMPLATE_META[template] || TEMPLATE_META.chat
}

const pyLit = (value) => {
  if (value === null || value === undefined) return 'None'
  if (typeof value === 'string') return JSON.stringify(value)
  if (typeof value === 'number') return String(value)
  if (typeof value === 'boolean') return value ? 'True' : 'False'
  if (Array.isArray(value)) return `[${value.map((x) => pyLit(x)).join(', ')}]`
  if (typeof value === 'object') {
    return `{${Object.entries(value)
      .map(([key, val]) => `${JSON.stringify(key)}: ${pyLit(val)}`)
      .join(', ')}}`
  }
  return 'None'
}

const knowledgeSummary = (record) => {
  const first = record.surface?.knowledge?.[0]
  return first
    ? `${first.name}：先核对用户信息与单号；资料齐全后进入审核，具体时效以受理页为准。`
    : '还没有配置知识源；没有依据时应转人工。'
}

const handler = (meta, record, design) => {
  const payload = {
    objective: design.objective,
    fallback: design.fallback,
    handoff: design.handoff,
    intents: design.intents.map((x) => ({
      id: x.id,
      label: x.label,
      keywords: x.keywords,
      reply: x.reply,
      handoff: !!x.handoff,
    })),
  }
  if (meta.lang === 'node') {
    return `// ${record.name} · 契约 v1 · Node 运行时
// 设计文档约束：${design.objective}
// 只处理已订阅的事件；输出 type / text / blocks / done / usage / trace_id。
const DESIGN = ${JSON.stringify(payload, null, 2)};
const NAME = ${JSON.stringify(record.name)};

const matchIntent = (text) =>
  DESIGN.intents.find((intent) => intent.keywords.some((word) => text.includes(word)));

export async function handle(event, ctx) {
  const text = String(event?.text || '').slice(0, 500);
  const traceId = ctx?.traceId || event?.event_id || "";

  if (/(你好|hi|hello|在吗)/i.test(text)) {
    return {
      type: "message",
      text: \`你好，我是\${NAME}。可以说出你的目标，我会先查资料再回答。\`,
      blocks: [],
      done: true,
      usage: { steps: 1, cost_usd: 0 },
      trace_id: traceId,
      handoff: false,
    };
  }

  const intent = matchIntent(text);
  if (intent) {
    return {
      type: "message",
      text: intent.reply,
      blocks: [],
      done: true,
      usage: { steps: 1, cost_usd: 0 },
      trace_id: traceId,
      handoff: intent.handoff,
    };
  }

  const hits = ctx?.knowledge?.search ? await ctx.knowledge.search(text) : [];
  if (hits?.length) {
    return {
      type: "message",
      text: \`根据「\${hits[0].chunk || "知识库"}」：\${hits[0].text || ""}\`,
      blocks: [{ type: "citation", items: hits.slice(0, 2).map((x) => x.chunk) }],
      done: true,
      usage: { steps: 2, cost_usd: 0.001 },
      trace_id: traceId,
      handoff: false,
    };
  }

  return {
    type: "message",
    text: DESIGN.fallback,
    blocks: [],
    done: true,
    usage: { steps: 1, cost_usd: 0 },
    trace_id: traceId,
    handoff: true,
  };
}
`
  }
  return `"""${record.name} · 契约 v1 · Python 运行时

设计文档约束：${design.objective}
只处理已订阅的事件；输出 type / text / blocks / done / usage / trace_id。
"""

from __future__ import annotations

DESIGN = ${pyLit(payload)}
NAME = ${JSON.stringify(record.name)}
KNOWLEDGE_NOTE = ${JSON.stringify(knowledgeSummary(record))}


def _intent(text):
    for item in DESIGN["intents"]:
        if any(word in text for word in item["keywords"]):
            return item
    return None


def handle(event, ctx):
    text = str(event.get("text", ""))[:500]
    trace_id = str(getattr(ctx, "trace_id", "") or event.get("event_id", ""))

    if any(word in text.lower() for word in ("你好", "hi", "hello", "在吗")):
        return {
            "type": "message",
            "text": f"你好，我是{NAME}。可以说出你的目标，我会先查资料再回答。",
            "blocks": [],
            "done": True,
            "usage": {"steps": 1, "cost_usd": 0},
            "trace_id": trace_id,
            "handoff": False,
        }

    intent = _intent(text)
    if intent:
        return {
            "type": "message",
            "text": intent["reply"],
            "blocks": [],
            "done": True,
            "usage": {"steps": 1, "cost_usd": 0},
            "trace_id": trace_id,
            "handoff": bool(intent["handoff"]),
        }

    hits = ctx.knowledge.search(text) if getattr(ctx, "knowledge", None) else []
    if hits:
        first = hits[0] or {}
        return {
            "type": "message",
            "text": f"根据「{first.get('chunk', '知识库')}」：{first.get('text', '')}",
            "blocks": [{"type": "citation", "items": [x.get("chunk", "") for x in hits[:2]]}],
            "done": True,
            "usage": {"steps": 2, "cost_usd": 0.001},
            "trace_id": trace_id,
            "handoff": False,
        }

    return {
        "type": "message",
        "text": DESIGN["fallback"],
        "blocks": [],
        "done": True,
        "usage": {"steps": 1, "cost_usd": 0},
        "trace_id": trace_id,
        "handoff": True,
    }
`
}

const cases = (record) =>
  JSON.stringify(
    [
      {
        event_id: `e-${record.id}-1`,
        channel: record.channels?.[0] || 'generic',
        input: '你好，介绍一下你能做什么',
        expect: { type: 'message', done: true, handoff: false },
      },
      {
        event_id: `e-${record.id}-1`,
        channel: record.channels?.[0] || 'generic',
        input: '你好，介绍一下你能做什么',
        expect: { type: 'message', done: true, idempotent: true },
        note: '同一 event_id 重放，结果必须一致',
      },
    ],
    null,
    2,
  )

const readme = (record, meta, files, design) => `# ${record.name}

${record.brief || 'BotDeck 工坊生成的项目。'}

## 设计

- 设计文档：\`DESIGN.md\`
- 目标：${design.objective}
- 意图：${design.intents.map((x) => x.label).join('、')}
- 边界：答不上来转人工，不编造政策、价格和时效。

## 契约

- 协议：v1
- 运行时：${meta.lang === 'node' ? 'Node' : 'Python'}
- 入口：${meta.entry}
- 模板：${meta.label}

## 文件

${files.map((f) => `- \`${f.path}\``).join('\n')}

## 验收

1. manifest 六项必填字段齐全。
2. 入口文件可以被受限执行器跑通，返回合法 type、trace_id、usage。
3. 同一 event_id 重放结果一致。
4. 设计文档里的意图能在代码里找到对应分支。

> 该目录由开发 Agent 生成；发布前必须经过人工审批。
`

const designFile = (design) => ({ path: 'DESIGN.md', language: 'markdown', content: design.markdown })

/** 更新 DESIGN.md，不重写代码；代码仍由 code.generate 生成。 */
export function syncDesignFile(record) {
  const design = record.design || designPayload(record)
  const files = Array.isArray(record.files) ? [...record.files] : []
  const index = files.findIndex((x) => x.path === 'DESIGN.md')
  if (index >= 0) files[index] = designFile(design)
  else files.unshift(designFile(design))
  record.files = files
  return design
}

/**
 * 为项目生成一套完整工作区文件。
 * @param {{ id:string, name:string, brief:string, success?:string, template?:string, channels?:string[], limits?:object, policy?:object, version?:string, design?:object }} record
 * @returns {{path:string, language:'json'|'python'|'javascript'|'markdown', content:string}[]}
 */
export function buildStudioFiles(record) {
  const meta = templateMeta(record.template)
  const design = record.design?.markdown ? record.design : designPayload(record)
  const limits = { ...DEFAULT_LIMITS, ...(record.limits || {}) }
  const policy = { ...DEFAULT_POLICY, ...(record.policy || {}) }
  const channelList = (record.channels?.length ? record.channels : ['generic']).map((name) => ({
    name,
    mode: name === 'generic' ? 'internal' : 'webhook',
  }))
  const manifest = JSON.stringify(
    {
      id: record.id,
      version: record.version || '0.1.0',
      name: record.name,
      type: meta.type,
      runtime: { protocol: 'v1', lang: meta.lang, entry: meta.entry, engine: 'generated-code' },
      channels: channelList,
      design: { version: design.version, file: 'DESIGN.md', intents: design.intents.length },
      models: { primary: 'gateway/default', fallback: 'gateway/backup' },
      tools: [{ server: 'docs', scope: policy.tools?.includes('read') ? 'read' : 'none' }],
      limits: {
        max_steps: limits.maxSteps,
        max_cost_usd: limits.maxCost,
        timeout_seconds: limits.timeout,
        concurrency: limits.concurrency,
      },
      policy: { data_class: policy.dataClass, allow_network: policy.allowNetwork, requires_approval: [] },
      observability: { sample_rate: 1.0, tags: [meta.type, 'studio'] },
    },
    null,
    2,
  )
  const files = [
    designFile(design),
    { path: 'manifest.json', language: 'json', content: manifest },
    {
      path: meta.entry,
      language: meta.lang === 'node' ? 'javascript' : 'python',
      content: handler(meta, record, design),
    },
    { path: 'tests/cases.json', language: 'json', content: cases(record) },
  ]
  files.push({ path: 'README.md', language: 'markdown', content: readme(record, meta, files, design) })
  return files
}
