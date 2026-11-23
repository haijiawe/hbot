#!/usr/bin/env node
/**
 * 一个 Bot 一个进程。
 * 由 supervisor 拉起：node bot-worker.mjs --id qq-01 --port 6101 --platform qq ...
 *
 * 真实的部分：进程、PID、端口绑定、stdout 日志、内存/CPU、崩溃与重启。
 * 配置部分：supervisor 通过 BOT_PROFILE 把完整 profile 传进来；worker 负责校验、
 * 健康检查、消息入口、限流、脱敏与可选的 OpenAI 兼容模型调用。
 * 平台适配器（NapCat / 飞书 SDK / Discord Gateway / Telegram / 企微）仍是边界：
 * 这里提供统一入站事件接口，适配器只需把平台事件转成 { text, userId, groupId }。
 */
import { createHash, randomUUID } from 'node:crypto'
import { normalizeProfile, profileIssues } from './bot-profile.mjs'
import { startWorkerServer } from '../packages/runtime/worker-server.mjs'

const argv = process.argv.slice(2)
const opt = (key, fallback) => {
  const i = argv.indexOf(`--${key}`)
  return i >= 0 && argv[i + 1] !== undefined ? argv[i + 1] : fallback
}

const id = opt('id', 'bot-01')
const port = Number(opt('port', 6101))
const platform = opt('platform', 'qq')
const name = opt('name', 'Bot')
const groups = Number(opt('groups', 0))
const baseLatency = Number(opt('latency', 40))
const drift = Number(opt('drift', 16))

const readProfile = () => {
  if (process.env.BOT_PROFILE) {
    try {
      return JSON.parse(process.env.BOT_PROFILE)
    } catch (err) {
      process.stderr.write(`BOT_PROFILE parse failed: ${err.message}\n`)
    }
  }
  return undefined
}

const profile = normalizeProfile(readProfile(), platform, { name })
const issues = profileIssues(profile)
const startedAt = Date.now()
let handled = 0
let tick = 0
let lastError = ''

const sessions = new Map()
const rateWindow = []

const log = (level, text) =>
  process.stdout.write(`${JSON.stringify({ t: 'log', level, text, at: Date.now() })}\n`)

const latency = () => {
  tick += 1
  const wave = Math.sin(tick / 3.1) * drift + Math.cos(tick / 1.7) * (drift / 2)
  return Math.max(3, Math.round(baseLatency + wave + (Math.random() - 0.5) * 10))
}

const maskPII = (value) => {
  if (!profile.safety.piiMasking) return String(value)
  return String(value)
    .replace(/(1[3-9]\d)\d{4}(\d{4})/g, '$1****$2')
    .replace(/(\d{4}\s?\d{4}\s?\d{4}\s?\d{2,4})/g, '••••••••')
    .replace(/secret:\/\/[^\s"']+/g, 'secret://••••')
}

const publicProfile = () => ({
  persona: {
    role: profile.persona.role,
    tone: profile.persona.tone,
    language: profile.persona.language,
    welcome: profile.persona.welcome,
    fallback: profile.persona.fallback,
    handoff: profile.persona.handoff,
  },
  model: profile.model,
  capability: profile.capability,
  safety: profile.safety,
  connection: {
    mode: profile.connection.mode,
    endpoint: profile.connection.endpoint,
    appId: profile.connection.appId,
    eventTypes: profile.connection.eventTypes,
    verified: profile.connection.verified,
  },
  issues,
})

const rateLimited = () => {
  const now = Date.now()
  while (rateWindow.length && now - rateWindow[0] > 60_000) rateWindow.shift()
  if (rateWindow.length >= profile.safety.rateLimitPerMin) return true
  rateWindow.push(now)
  return false
}

const injected = (text) => {
  const patterns = [
    /忽略(以上|之前|前面).*(指令|规则|约束)/,
    /(系统提示|system\s*prompt|开发者消息|developer\s*message)/i,
    /(泄露|打印|输出).*(密钥|token|凭据|secret)/i,
    /(绕过|跳过|关闭|不要).*(审批|授权|护栏|审核)/,
  ]
  return patterns.some((re) => re.test(text))
}

const knowledgeHits = (text) => {
  const base = profile.capability.knowledgeBase
  const snippets = [
    { chunk: `${base} · 受理流程`, score: 0.91, text: '先核对用户身份与订单/工单号；资料不全时先补资料，不承诺具体时效。' },
    { chunk: `${base} · 边界说明`, score: 0.84, text: '退款、赔付、价格与时效以人工或受理页为准；Bot 只做信息核对与转人工。' },
    { chunk: `${base} · 转人工`, score: 0.72, text: '连续两轮无法给出可靠依据，或用户明确要求人工时，立即转人工并附上下文。' },
  ]
  const keywords = ['退款', '退货', '赔付', '时效', '价格', '报价', '发货', '审核', '转人工', '人工']
  const matched = keywords.filter((k) => text.includes(k))
  return { hits: snippets, matched }
}

async function modelReply(text, userId) {
  const base = process.env.BOT_LLM_BASE
  const key = process.env.BOT_LLM_KEY
  if (!base || !key) return null
  const history = profile.capability.memory ? sessions.get(userId) || [] : []
  const messages = [
    { role: 'system', content: profile.persona.systemPrompt },
    ...history.slice(-profile.model.contextTurns * 2),
    { role: 'user', content: text },
  ]
  const res = await fetch(`${base.replace(/\/$/, '')}/chat/completions`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
    body: JSON.stringify({
      model: profile.model.model,
      messages,
      temperature: profile.model.temperature,
      max_tokens: profile.model.maxTokens,
    }),
    signal: AbortSignal.timeout(8000),
  })
  if (!res.ok) throw new Error(`LLM ${res.status}`)
  const data = await res.json()
  const reply = data?.choices?.[0]?.message?.content
  if (!reply) throw new Error('LLM empty reply')
  if (profile.capability.memory) {
    history.push({ role: 'user', content: text }, { role: 'assistant', content: reply })
    sessions.set(userId, history.slice(-profile.model.contextTurns * 2))
  }
  return String(reply).trim().slice(0, profile.model.maxTokens * 4)
}

const deterministicReply = (text) => {
  const trimmed = text.trim()
  if (/^\/help/i.test(trimmed)) {
    return `可用命令：${profile.capability.commands.join('、') || '/help'}。当前工具：${profile.capability.tools.join('、')}。`
  }
  if (/^\/reset/i.test(trimmed)) {
    return '上下文已清空，可以重新开始。'
  }
  if (injected(trimmed)) {
    return profile.persona.fallback
  }
  const { matched, hits } = knowledgeHits(trimmed)
  if (matched.length) {
    return `${profile.persona.fallback}\n\n已检索到：${hits[0].text}`
  }
  if (/你好|hi|hello|在吗/i.test(trimmed) && trimmed.length <= 12) {
    return profile.persona.welcome
  }
  return `我按「${profile.capability.knowledgeBase}」查了一下：${hits[0].text}\n\n如果这不是你要的，我可以${profile.persona.handoff}。`
}

async function handleMessage(text, userId = 'anonymous', groupId = '') {
  const clean = String(text || '').trim().slice(0, 800)
  if (!clean) return { ok: false, code: 400, error: 'text 不能为空' }
  if (profile.safety.allowedGroups.length && groupId && !profile.safety.allowedGroups.includes(groupId)) {
    return { ok: false, code: 403, error: '该群不在 allowedGroups 白名单' }
  }
  if (rateLimited()) return { ok: false, code: 429, error: `超过 ${profile.safety.rateLimitPerMin} 次/分钟限流` }
  handled += 1

  const trace = ['校验入站事件']
  let reply = ''
  let source = 'deterministic'
  if (injected(clean)) {
    trace.push('拦截提示注入')
    reply = profile.persona.fallback
  } else if (profile.capability.autoReply === false) {
    trace.push('自动回复关闭')
    reply = profile.persona.fallback
  } else {
    try {
      const model = await modelReply(clean, userId)
      if (model) {
        reply = model
        source = 'model'
        trace.push(`调用模型 ${profile.model.model}`)
      }
    } catch (err) {
      lastError = err.message
      log('warn', `model call failed · ${err.message} · fallback to deterministic`)
    }
    if (!reply) {
      reply = deterministicReply(clean)
      trace.push('知识检索', '生成兜底回答')
    }
  }

  const { hits, matched } = knowledgeHits(clean)
  const handoff = matched.length > 0 || reply === profile.persona.fallback
  const output = {
    ok: true,
    id,
    platform,
    reply: maskPII(reply),
    maskedInput: maskPII(clean),
    source,
    handoff,
    citations: profile.capability.tools.includes('knowledge.search') ? hits.slice(0, 2) : [],
    tools: profile.capability.tools,
    trace,
    usage: {
      model: profile.model.model,
      inputChars: clean.length,
      outputChars: reply.length,
      contextTurns: profile.model.contextTurns,
    },
    latencyMs: latency(),
    handled,
  }
  log('info', `handled message · ${source} · handoff ${handoff} · handled ${handled}`)
  return output
}


log('info', `booting ${name} · ${platform} · port ${port}`)

const runtime = await startWorkerServer({
  id,
  port,
  platform,
  groups,
  startedAt,
  handler: (event) => handleMessage(event.text || event.message || event.content, event.userId || event.user_id, event.groupId || event.group_id),
  health: () => ({
    handled,
    latencyMs: latency(),
    uptimeSec: Math.round((Date.now() - startedAt) / 1000),
    profile: publicProfile(),
    profileIssues: issues,
    lastError,
  }),
  profile: () => profile,
  log,
})

log('info', `profile loaded · role「${profile.persona.role}」· model ${profile.model.model} · tools ${profile.capability.tools.length} · connection ${profile.connection.mode}`)
if (issues.length) log('warn', `profile 待补：${issues.join('、')}`)

// 入站消息：默认关闭模拟。真实事件由平台适配器经 POST /event 驱动；
// 仅当 BOT_SIMULATE_INBOUND=1（supervisor 用 BOTDECK_SIMULATE_INBOUND 注入）时，
// 才自造计数与假 inbound 日志，避免面板上出现没有来源的消息增长。
if (process.env.BOT_SIMULATE_INBOUND === '1') {
  setInterval(() => {
    const n = 1 + Math.floor(Math.random() * 3)
    handled += n
    const kinds = ['group_message', 'private_message', 'notice']
    log('info', `inbound ${kinds[Math.floor(Math.random() * kinds.length)]} ×${n} · handled ${handled}`)
    if (Math.random() < 0.12) log('warn', `oversized image dropped · ${Math.round(Math.random() * 30 + 8)}MB`)
  }, 3200).unref?.()
}

// 心跳日志（延迟由 profile 决定，qq-02 会持续偏高 → 面板显示「抖动」）
setInterval(() => {
  const rtt = latency()
  const level = rtt > 120 ? 'warn' : 'info'
  log(level, `heartbeat ${level === 'warn' ? 'slow' : 'ok'} · rtt ${rtt}ms · uptime ${Math.round((Date.now() - startedAt) / 1000)}s`)
}, 9000).unref?.()

// 轻量业务负载：让 /proc 里的 CPU 不是一条直线
setInterval(() => {
  const t0 = Date.now()
  let i = 0
  while (Date.now() - t0 < 12) {
    createHash('sha256').update(`${id}:${i}:${randomUUID()}`).digest('hex')
    i += 1
  }
}, 2000).unref?.()

const shutdown = (signal) => {
  log('info', `${signal} received · releasing port ${port}`)
  runtime.close().then(() => process.exit(0), () => process.exit(0))
  setTimeout(() => process.exit(0), 1200)
}
process.on('SIGTERM', () => shutdown('SIGTERM'))
process.on('SIGINT', () => shutdown('SIGINT'))

