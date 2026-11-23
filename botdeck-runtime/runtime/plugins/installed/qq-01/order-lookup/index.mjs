/**
 * 业务插件：订单查询。
 *
 * 两种模式：
 * - mock：读取插件目录里的 orders.json，用于本地验收；
 * - http：GET {endpoint}?orderId=...，由外部订单系统返回结构化结果。
 *
 * 插件不保存订单系统的明文密钥：token 走 configSecretKeys，由宿主掩码。
 */
const ORDER_ID_RE = /\bORD-[A-Z0-9]+(?:-[A-Z0-9]+)*\b/i
const LABEL_RE = /订单号[：:\s]*([A-Za-z0-9-]{6,})/i

function extractOrderId(text) {
  const input = String(text || '')
  const direct = input.match(ORDER_ID_RE)
  if (direct) return direct[0].toUpperCase()
  const labeled = input.match(LABEL_RE)
  return labeled ? labeled[1].toUpperCase() : ''
}

function normalizeOrder(raw) {
  if (!raw || typeof raw !== 'object') return null
  const orderId = String(raw.orderId || raw.id || '').trim()
  if (!orderId) return null
  return {
    orderId,
    status: String(raw.status || 'unknown'),
    statusText: String(raw.statusText || raw.status || '未知状态'),
    amount: typeof raw.amount === 'number' ? raw.amount : null,
    currency: String(raw.currency || 'CNY'),
    createdAt: String(raw.createdAt || ''),
    afterSaleUntil: String(raw.afterSaleUntil || ''),
    ownerMasked: String(raw.ownerMasked || ''),
    items: Array.isArray(raw.items) ? raw.items.map((item) => String(item)).slice(0, 8) : [],
  }
}

function formatAmount(order) {
  if (order.amount === null) return '未返回金额'
  return `${order.currency} ${order.amount.toFixed(2)}`
}

function formatReply(order) {
  const lines = [
    `订单 ${order.orderId}：${order.statusText}`,
    `金额：${formatAmount(order)}`,
  ]
  if (order.afterSaleUntil) lines.push(`售后截止：${order.afterSaleUntil}`)
  if (order.items.length) lines.push(`商品：${order.items.join('、')}`)
  return lines.join('\n')
}

function configOf(ctx) {
  const config = ctx.getConfig()
  return {
    mode: config.mode === 'http' ? 'http' : 'mock',
    endpoint: String(config.endpoint || '').trim(),
    token: String(config.token || '').trim(),
    timeoutMs: Number.isInteger(config.timeoutMs) ? config.timeoutMs : 3000,
    detectOrderId: config.detectOrderId !== false,
  }
}

async function lookupOrder(orderId, ctx, config) {
  const id = String(orderId || '').trim().toUpperCase()
  if (!id) return { ok: false, code: 'invalid_order_id', error: '订单号不能为空' }

  if (config.mode === 'http') {
    if (!config.endpoint) return { ok: false, code: 'not_configured', error: '订单查询未配置 endpoint' }
    if (typeof ctx.fetch !== 'function') return { ok: false, code: 'permission_denied', error: 'HTTP 模式需要 network:outbound 权限' }
    try {
      const url = new URL(config.endpoint)
      url.searchParams.set('orderId', id)
      const headers = { accept: 'application/json' }
      if (config.token) headers.authorization = `Bearer ${config.token}`
      const response = await ctx.fetch(url, { headers, signal: AbortSignal.timeout(config.timeoutMs) })
      const data = await response.json().catch(() => null)
      if (!response.ok) {
        const upstreamCode = String(data?.code || '').trim()
        return { ok: false, code: upstreamCode || `http_${response.status}`, error: data?.error || `订单接口返回 ${response.status}` }
      }
      if (!data || data.ok === false) {
        return { ok: false, code: String(data?.code || 'upstream_error'), error: String(data?.error || '订单接口返回失败') }
      }
      const order = normalizeOrder(data.order || data)
      if (!order) return { ok: false, code: 'invalid_response', error: '订单接口没有返回有效订单' }
      return { ok: true, order, source: 'http' }
    } catch (err) {
      return { ok: false, code: 'upstream_unreachable', error: `订单接口不可达：${err.message}` }
    }
  }

  let orders
  try {
    orders = JSON.parse(ctx.readPluginFile('orders.json'))
  } catch (err) {
    return { ok: false, code: 'mock_data_invalid', error: `本地订单数据读取失败：${err.message}` }
  }
  const order = normalizeOrder(Array.isArray(orders) ? orders.find((item) => String(item?.orderId || '').toUpperCase() === id) : null)
  if (!order) return { ok: false, code: 'order_not_found', error: `没有找到订单 ${id}` }
  return { ok: true, order, source: 'mock' }
}

export function activate(ctx) {
  const config = configOf(ctx)

  ctx.registerTool(
    {
      id: 'order.lookup',
      label: '订单查询',
      description: '按订单号查询订单状态、金额和售后窗口；未知订单明确返回未找到，不编造结果',
      risk: 'read',
      schema: {
        type: 'object',
        properties: {
          orderId: { type: 'string', minLength: 6, maxLength: 64, description: '订单号，例如 ORD-20261123-0001' },
        },
        required: ['orderId'],
      },
    },
    ({ orderId }) => lookupOrder(orderId, ctx, config),
  )

  ctx.onMessage('afterReply', async (event) => {
    if (!config.detectOrderId) return
    const orderId = extractOrderId(event.text)
    if (!orderId) return
    const result = await lookupOrder(orderId, ctx, config)
    if (result.ok) {
      event.reply = formatReply(result.order)
      ctx.log('info', `订单查询命中 · ${orderId} · ${result.source}`)
      return
    }
    if (result.code === 'order_not_found') {
      event.reply = `没有查到订单 ${orderId}。请核对订单号，或转人工处理。`
      ctx.log('warn', `订单未找到 · ${orderId}`)
    }
  })

  ctx.log('info', `订单查询插件已加载 · ${config.mode} 模式`)
}
