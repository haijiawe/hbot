/**
 * 业务插件：转人工工单。
 *
 * 写操作；工具风险为 write，调用方必须显式审批后才会执行。
 * 两种模式：
 * - local：写入插件目录 data/handoffs.json，带幂等键与审计，用于本地闭环；
 * - http：POST {endpoint}，由外部工单系统返回 ticket；请求带 Idempotency-Key。
 */
import { createHash, randomBytes } from 'node:crypto'

const STORE_FILE = 'data/handoffs.json'
const MAX_TICKETS = 500
const MAX_AUDIT = 500
const PRIORITIES = new Set(['low', 'normal', 'high', 'urgent'])

function nowIso() {
  return new Date().toISOString()
}

function readStore(ctx) {
  try {
    const parsed = JSON.parse(ctx.readPluginFile(STORE_FILE))
    return {
      version: 1,
      tickets: Array.isArray(parsed?.tickets) ? parsed.tickets : [],
      audit: Array.isArray(parsed?.audit) ? parsed.audit : [],
    }
  } catch {
    return { version: 1, tickets: [], audit: [] }
  }
}

function saveStore(ctx, store) {
  const output = {
    version: 1,
    tickets: store.tickets.slice(-MAX_TICKETS),
    audit: store.audit.slice(-MAX_AUDIT),
  }
  ctx.writePluginFile(STORE_FILE, `${JSON.stringify(output, null, 2)}\n`)
}

function configOf(ctx) {
  const config = ctx.getConfig()
  return {
    mode: config.mode === 'http' ? 'http' : 'local',
    endpoint: String(config.endpoint || '').trim(),
    token: String(config.token || '').trim(),
    queue: String(config.queue || 'default').trim() || 'default',
    slaMinutes: Number.isInteger(config.slaMinutes) ? config.slaMinutes : 30,
    timeoutMs: Number.isInteger(config.timeoutMs) ? config.timeoutMs : 3000,
  }
}

function cleanText(value, max) {
  return String(value || '').trim().slice(0, max)
}

function normalizeTicket(raw, fallback = {}) {
  if (!raw || typeof raw !== 'object') return null
  const ticketId = cleanText(raw.ticketId || raw.id, 64)
  if (!ticketId) return null
  return {
    ticketId,
    status: cleanText(raw.status || 'open', 32),
    queue: cleanText(raw.queue || fallback.queue || 'default', 80),
    priority: PRIORITIES.has(raw.priority) ? raw.priority : (fallback.priority || 'normal'),
    reason: cleanText(raw.reason || fallback.reason, 300),
    userId: cleanText(raw.userId || fallback.userId, 100),
    conversationId: cleanText(raw.conversationId || fallback.conversationId, 100),
    orderId: cleanText(raw.orderId || fallback.orderId, 64),
    createdAt: cleanText(raw.createdAt || fallback.createdAt, 40),
    updatedAt: cleanText(raw.updatedAt || fallback.updatedAt, 40),
    slaDueAt: cleanText(raw.slaDueAt || fallback.slaDueAt, 40),
  }
}

function idempotencyKeyOf(args) {
  const explicit = cleanText(args.idempotencyKey, 100)
  if (explicit) return explicit
  const seed = [args.userId, args.conversationId, args.reason, args.orderId].map((item) => cleanText(item, 300)).join('|')
  return `auto-${createHash('sha256').update(seed).digest('hex').slice(0, 24)}`
}

function addAudit(store, entry) {
  store.audit.push({ at: nowIso(), ...entry })
}

function ticketSummary(ticket) {
  return {
    ticketId: ticket.ticketId,
    status: ticket.status,
    queue: ticket.queue,
    priority: ticket.priority,
    createdAt: ticket.createdAt,
    slaDueAt: ticket.slaDueAt,
  }
}

async function httpJson(ctx, config, method, query, body, idempotencyKey) {
  if (!config.endpoint) return { ok: false, code: 'not_configured', error: '工单接口未配置 endpoint' }
  if (typeof ctx.fetch !== 'function') return { ok: false, code: 'permission_denied', error: 'HTTP 模式需要 network:outbound 权限' }
  const url = new URL(config.endpoint)
  for (const [key, value] of Object.entries(query || {})) {
    if (value !== undefined && value !== '') url.searchParams.set(key, String(value))
  }
  const headers = { accept: 'application/json' }
  if (body !== undefined) headers['content-type'] = 'application/json'
  if (config.token) headers.authorization = `Bearer ${config.token}`
  if (idempotencyKey) headers['idempotency-key'] = idempotencyKey
  const response = await ctx.fetch(url, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(config.timeoutMs),
  })
  const data = await response.json().catch(() => null)
  if (!response.ok) {
    const upstreamCode = String(data?.code || '').trim()
    return { ok: false, code: upstreamCode || `http_${response.status}`, error: data?.error || `工单接口返回 ${response.status}` }
  }
  if (!data || data.ok === false) return { ok: false, code: String(data?.code || 'upstream_error'), error: String(data?.error || '工单接口返回失败') }
  return { ok: true, data }
}

function makeTicket(args, config, key) {
  const at = nowIso()
  const due = new Date(Date.now() + config.slaMinutes * 60_000).toISOString()
  return {
    ticketId: `HD-${Date.now().toString(36).toUpperCase()}-${randomBytes(3).toString('hex').toUpperCase()}`,
    status: 'open',
    queue: config.queue,
    priority: PRIORITIES.has(args.priority) ? args.priority : 'normal',
    reason: cleanText(args.reason, 300),
    userId: cleanText(args.userId, 100),
    conversationId: cleanText(args.conversationId, 100),
    orderId: cleanText(args.orderId, 64),
    createdAt: at,
    updatedAt: at,
    slaDueAt: due,
    idempotencyKey: key,
  }
}

async function createTicket(args, ctx, config) {
  const reason = cleanText(args.reason, 300)
  if (reason.length < 2) return { ok: false, code: 'invalid_reason', error: '转人工原因至少需要 2 个字符' }
  const key = idempotencyKeyOf(args)

  if (config.mode === 'http') {
    try {
      const response = await httpJson(ctx, config, 'POST', {}, {
        reason,
        queue: config.queue,
        priority: PRIORITIES.has(args.priority) ? args.priority : 'normal',
        userId: cleanText(args.userId, 100),
        conversationId: cleanText(args.conversationId, 100),
        orderId: cleanText(args.orderId, 64),
      }, key)
      if (!response.ok) return response
      const ticket = normalizeTicket(response.data.ticket || response.data, {
        reason, queue: config.queue, userId: args.userId, conversationId: args.conversationId, orderId: args.orderId, createdAt: nowIso(), updatedAt: nowIso(),
      })
      if (!ticket) return { ok: false, code: 'invalid_response', error: '工单接口没有返回 ticketId' }
      return { ok: true, ticket, duplicate: Boolean(response.data.duplicate), source: 'http' }
    } catch (err) {
      return { ok: false, code: 'upstream_unreachable', error: `工单接口不可达：${err.message}` }
    }
  }

  const store = readStore(ctx)
  const existing = store.tickets.find((ticket) => ticket.idempotencyKey === key)
  if (existing) {
    addAudit(store, { action: 'duplicate_hit', ticketId: existing.ticketId, actor: cleanText(args.actor, 80) || 'unknown', idempotencyKey: key })
    saveStore(ctx, store)
    ctx.log('info', `工单幂等命中 · ${existing.ticketId}`)
    return { ok: true, ticket: existing, duplicate: true, source: 'local' }
  }

  const ticket = makeTicket({ ...args, reason }, config, key)
  store.tickets.push(ticket)
  addAudit(store, { action: 'created', ticketId: ticket.ticketId, actor: cleanText(args.actor, 80) || 'unknown', idempotencyKey: key })
  saveStore(ctx, store)
  ctx.log('info', `工单已创建 · ${ticket.ticketId} · ${ticket.queue}`)
  return { ok: true, ticket, duplicate: false, source: 'local' }
}

async function getTicket(ticketId, ctx, config) {
  const id = cleanText(ticketId, 64)
  if (!id) return { ok: false, code: 'invalid_ticket_id', error: 'ticketId 不能为空' }
  if (config.mode === 'http') {
    try {
      const response = await httpJson(ctx, config, 'GET', { ticketId: id })
      if (!response.ok) return response
      const ticket = normalizeTicket(response.data.ticket || response.data, { queue: config.queue })
      return ticket ? { ok: true, ticket, source: 'http' } : { ok: false, code: 'invalid_response', error: '工单接口没有返回有效工单' }
    } catch (err) {
      return { ok: false, code: 'upstream_unreachable', error: `工单接口不可达：${err.message}` }
    }
  }
  const store = readStore(ctx)
  const ticket = store.tickets.find((item) => item.ticketId === id)
  if (!ticket) return { ok: false, code: 'ticket_not_found', error: `没有找到工单 ${id}` }
  return { ok: true, ticket, source: 'local' }
}

async function stats(ctx, config) {
  if (config.mode === 'http') {
    try {
      const response = await httpJson(ctx, config, 'GET', { view: 'stats' })
      if (!response.ok) return response
      return { ok: true, ...response.data, source: 'http' }
    } catch (err) {
      return { ok: false, code: 'upstream_unreachable', error: `工单接口不可达：${err.message}` }
    }
  }
  const store = readStore(ctx)
  const open = store.tickets.filter((ticket) => ticket.status === 'open').length
  const byQueue = {}
  for (const ticket of store.tickets) byQueue[ticket.queue] = (byQueue[ticket.queue] || 0) + 1
  return {
    ok: true,
    total: store.tickets.length,
    open,
    byQueue,
    latest: store.tickets.slice(-5).reverse().map(ticketSummary),
    audit: store.audit.slice(-5).reverse(),
    source: 'local',
  }
}

export function activate(ctx) {
  const config = configOf(ctx)

  ctx.registerTool(
    {
      id: 'handoff.stats',
      label: '工单概览',
      description: '查看当前 Bot 的工单数量、队列分布和最近工单',
      risk: 'read',
      schema: { type: 'object', properties: {} },
    },
    () => stats(ctx, config),
  )

  ctx.registerTool(
    {
      id: 'handoff.get',
      label: '查询工单',
      description: '按 ticketId 查询工单状态',
      risk: 'read',
      schema: {
        type: 'object',
        properties: {
          ticketId: { type: 'string', minLength: 4, maxLength: 64, description: '工单号，例如 HD-XXXX' },
        },
        required: ['ticketId'],
      },
    },
    ({ ticketId }) => getTicket(ticketId, ctx, config),
  )

  ctx.registerTool(
    {
      id: 'handoff.create',
      label: '创建转人工工单',
      description: '创建转人工工单；写操作，需要显式审批；支持幂等键和审计',
      risk: 'write',
      schema: {
        type: 'object',
        properties: {
          reason: { type: 'string', minLength: 2, maxLength: 300, description: '转人工原因' },
          userId: { type: 'string', maxLength: 100, description: '用户 ID' },
          conversationId: { type: 'string', maxLength: 100, description: '会话 ID' },
          orderId: { type: 'string', maxLength: 64, description: '关联订单号' },
          priority: { type: 'string', enum: ['low', 'normal', 'high', 'urgent'], description: '优先级' },
          idempotencyKey: { type: 'string', maxLength: 100, description: '幂等键；重复提交返回同一工单' },
          actor: { type: 'string', maxLength: 80, description: '操作人，默认 unknown' },
        },
        required: ['reason'],
      },
    },
    (args) => createTicket(args, ctx, config),
  )

  ctx.log('info', `转人工插件已加载 · ${config.mode} 模式 · queue ${config.queue}`)
}
