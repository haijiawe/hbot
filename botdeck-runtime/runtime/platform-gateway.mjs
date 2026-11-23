/**
 * 官方平台请求网关：把能力目录里的 method/path/auth 变成可预览、可受控执行的请求。
 *
 * 安全边界：
 * - 只允许能力目录内的 baseUrl，拒绝任意 URL；
 * - 凭据只从 profile 的 secret:// 引用或环境变量读取；
 * - 默认 dryRun，只返回请求预览；
 * - 写接口必须显式 confirm，且 Agent 侧还要人工审批。
 */
import { getCapability, secretEnvNames } from './platform-capabilities.mjs'

const TOKEN_CACHE = new Map()
const TOKEN_TTL_MS = 6800 * 1000

const PLATFORM_TOKEN_ENV = {
  qq: ['QQ_ACCESS_TOKEN'],
  feishu: ['FEISHU_TENANT_ACCESS_TOKEN'],
  wechat: ['WECOM_ACCESS_TOKEN'],
}

export const MASK = '••••'

const json = (value, fallback = {}) => {
  if (typeof value === 'string') {
    try {
      return JSON.parse(value)
    } catch {
      return value
    }
  }
  return value ?? fallback
}

export function redact(value) {
  return String(value ?? '')
    .replace(/secret:\/\/[^\s"']+/g, 'secret://••••')
    .replace(/QQBot\s+[A-Za-z0-9._-]{8,}/g, `QQBot ${MASK}`)
    .replace(/Bearer\s+[A-Za-z0-9._-]{8,}/g, `Bearer ${MASK}`)
    .replace(/Bot\s+[A-Za-z0-9._-]{8,}/g, `Bot ${MASK}`)
    .replace(/(access_token|tenant_access_token)=[^&\s]+/g, '$1=••••')
    .slice(0, 4000)
}

export function resolveSecretRef(ref, env = process.env) {
  const names = secretEnvNames(ref)
  for (const name of names) {
    const value = env[name]
    if (value) return { value, envName: name }
  }
  return { value: '', envName: names[0] || '', names }
}

function appIdFor(bot, platform) {
  return String(bot?.profile?.connection?.appId || process.env[`${platform.toUpperCase()}_APP_ID`] || '').trim()
}

function connFor(bot) {
  return bot?.profile?.connection || {}
}

function cacheKey(platform, appId) {
  return `${platform}:${appId}`
}

async function fetchJson(url, init, label) {
  const res = await fetch(url, {
    ...init,
    signal: AbortSignal.timeout(15_000),
  })
  const text = await res.text()
  let data
  try {
    data = JSON.parse(text)
  } catch {
    data = { raw: text.slice(0, 2000) }
  }
  if (!res.ok) throw new Error(`${label} HTTP ${res.status}：${redact(text).slice(0, 300)}`)
  return data
}

async function tokenFor(bot, capability, { force = false } = {}) {
  const platform = bot?.platform
  const conn = connFor(bot)
  const cached = TOKEN_CACHE.get(cacheKey(platform, conn.appId || ''))
  if (!force && cached && cached.expiresAt > Date.now()) return cached

  if (platform === 'qq' && capability.modeIds.includes('qq-official-ws')) {
    const appId = appIdFor(bot, 'qq')
    if (!appId) throw new Error('缺少 QQ AppID；先在接入配置里填 AppID')
    const secret = resolveSecretRef(conn.secretRef)
    if (!secret.value) throw new Error(`缺少 QQ AppSecret；设置环境变量 ${secret.names.join(' / ') || 'QQ_APP_SECRET'}`)
    const data = await fetchJson(
      'https://api.bot.qq.com/app/getAppAccessToken',
      {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ appId, clientSecret: secret.value }),
      },
      'QQ AccessToken',
    )
    if (!data.access_token) throw new Error(`QQ AccessToken 失败：${redact(JSON.stringify(data))}`)
    const record = {
      token: data.access_token,
      expiresAt: Date.now() + (Number(data.expires_in || 7200) - 60) * 1000,
      source: `QQ appId=${appId}`,
    }
    TOKEN_CACHE.set(cacheKey(platform, appId), record)
    return record
  }

  if (platform === 'feishu') {
    const appId = appIdFor(bot, 'feishu')
    if (!appId) throw new Error('缺少飞书 AppID')
    const secret = resolveSecretRef(conn.secretRef)
    if (!secret.value) throw new Error(`缺少飞书 AppSecret；设置环境变量 ${secret.names.join(' / ') || 'FEISHU_APP_SECRET'}`)
    const data = await fetchJson(
      'https://open.feishu.cn/open-apis/auth/v3/tenant_access_token/internal',
      {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ app_id: appId, app_secret: secret.value }),
      },
      '飞书 tenant_access_token',
    )
    if (!data.tenant_access_token) throw new Error(`飞书 token 失败：${redact(JSON.stringify(data))}`)
    const record = {
      token: data.tenant_access_token,
      expiresAt: Date.now() + (Number(data.expire || 7200) - 60) * 1000,
      source: `飞书 appId=${appId}`,
    }
    TOKEN_CACHE.set(cacheKey(platform, appId), record)
    return record
  }

  if (platform === 'wechat') {
    const corpId = appIdFor(bot, 'wechat')
    if (!corpId) throw new Error('缺少企业微信 CorpID')
    const secret = resolveSecretRef(conn.secretRef)
    if (!secret.value) throw new Error(`缺少企业微信 Secret；设置环境变量 ${secret.names.join(' / ') || 'WECOM_APP_SECRET'}`)
    const url = new URL('https://qyapi.weixin.qq.com/cgi-bin/gettoken')
    url.searchParams.set('corpid', corpId)
    url.searchParams.set('corpsecret', secret.value)
    const data = await fetchJson(url.toString(), { method: 'GET' }, '企业微信 access_token')
    if (!data.access_token) throw new Error(`企业微信 token 失败：${redact(JSON.stringify(data))}`)
    const record = {
      token: data.access_token,
      expiresAt: Date.now() + (Number(data.expires_in || 7200) - 60) * 1000,
      source: `企微 corpId=${corpId}`,
    }
    TOKEN_CACHE.set(cacheKey(platform, corpId), record)
    return record
  }

  if (platform === 'discord') {
    const token = resolveSecretRef(conn.tokenRef)
    if (!token.value) throw new Error(`缺少 Discord Bot Token；设置环境变量 ${token.names.join(' / ') || 'DISCORD_BOT_TOKEN'}`)
    return { token: token.value, source: 'Discord Bot Token', expiresAt: 0 }
  }

  if (platform === 'telegram') {
    const token = resolveSecretRef(conn.tokenRef)
    if (!token.value) throw new Error(`缺少 Telegram Bot Token；设置环境变量 ${token.names.join(' / ') || 'TELEGRAM_BOT_TOKEN'}`)
    return { token: token.value, source: 'Telegram Bot Token', expiresAt: 0 }
  }

  const token = resolveSecretRef(conn.tokenRef)
  if (!token.value) throw new Error('缺少平台 Token 引用或环境变量')
  return { token: token.value, source: 'Token 引用', expiresAt: 0 }
}

function authHeader(capability, platform, token) {
  if (capability.auth.startsWith('QQBot')) return { authorization: `QQBot ${token}` }
  if (capability.auth.startsWith('Bearer')) return { authorization: `Bearer ${token}` }
  if (capability.auth.startsWith('Bot <token>')) return { authorization: `Bot ${token}` }
  return {}
}

function pathWithParams(capability, params = {}) {
  let path = capability.path
  const missing = []
  path = path.replace(/\{([^}]+)\}/g, (_, key) => {
    const value = params[key]
    if (value === undefined || value === null || String(value).trim() === '') {
      missing.push(key)
      return `{${key}}`
    }
    return key === 'token' ? encodeURI(String(value)) : encodeURIComponent(String(value))
  })
  return { path, missing }
}

export function buildRequest(capability, {
  bot,
  token = '',
  params = {},
  query = {},
  body,
  sample = false,
} = {}) {
  const cap = typeof capability === 'string' ? getCapability(capability) : capability
  if (!cap) throw new Error('能力不存在')
  if (cap.kind !== 'api') throw new Error('只有 kind=api 的能力可以构造 HTTP 请求')
  if (!cap.baseUrl) throw new Error('这个能力没有可调用的 baseUrl')
  if (!['GET', 'POST', 'PUT', 'PATCH', 'DELETE'].includes(cap.method)) {
    throw new Error(`${cap.name} 是 ${cap.method} 类型，暂不自动调用`)
  }

  const replaced = pathWithParams(cap, { ...params, token })
  const url = new URL(cap.baseUrl.replace(/\/$/, '') + replaced.path)
  for (const [key, value] of Object.entries(query || {})) {
    if (value !== undefined && value !== null) url.searchParams.set(key, String(value))
  }
  if (cap.auth === 'access_token' && token) url.searchParams.set('access_token', token)
  if (cap.auth === 'Webhook key' && token) url.searchParams.set('key', token)

  const headers = { 'content-type': 'application/json', ...authHeader(cap, bot?.platform, token || '<access_token>') }
  if (sample && !token) {
    for (const key of Object.keys(headers)) {
      if (key === 'authorization') headers[key] = headers[key].replace('<access_token>', '<access_token>')
    }
  }
  const request = {
    method: cap.method,
    url: url.toString(),
    headers,
    pathParamsMissing: replaced.missing,
    body: body === undefined ? undefined : json(body),
  }
  return request
}

export function previewCapability({ bot, capabilityId, params = {}, query = {}, body } = {}) {
  const cap = getCapability(capabilityId)
  if (!cap) return { ok: false, status: 'failed', error: `能力 ${capabilityId} 不存在` }
  const readiness = readinessFor(bot, cap)
  if (cap.kind !== 'api') {
    return {
      ok: false,
      status: 'catalogued',
      capability: brief(cap),
      readiness,
      error: cap.kind === 'event' ? '这是事件订阅，不是 HTTP 调用；交给适配器订阅后转成统一入站事件。' : '这是适配器动作，不是官方 HTTP 接口。',
      next: '查看能力说明，或让 Agent 生成适配器计划。',
    }
  }
  try {
    const request = buildRequest(cap, { bot, params, query, body, sample: true })
    if (request.pathParamsMissing.length) {
      return {
        ok: false,
        status: 'params_missing',
        capability: brief(cap),
        readiness,
        error: `缺少路径参数：${request.pathParamsMissing.join('、')}`,
        request: { ...request, headers: redactHeaders(request.headers) },
      }
    }
    return {
      ok: true,
      status: readiness.ready ? 'ready' : 'preview',
      capability: brief(cap),
      readiness,
      request: { ...request, headers: Object.fromEntries(Object.entries(request.headers).map(([k, v]) => [k, v.replace(/<access_token>/, '<access_token>')])) },
      warnings: readiness.missing.length ? [`缺少：${readiness.missing.join('、')}`] : ['请求还没有真实发送；确认凭据后再执行。'],
    }
  } catch (err) {
    return { ok: false, status: 'failed', capability: brief(cap), readiness, error: err.message }
  }
}

function readinessFor(bot, cap) {
  const conn = connFor(bot)
  const missing = []
  if (!conn.mode || !cap.modeIds.includes(conn.mode)) missing.push(`模式需为 ${cap.modeIds.join(' / ')}`)
  for (const field of cap.credentialFields) {
    if (field === 'appId' && !conn.appId) missing.push('AppID')
    if ((field === 'secretRef' || field === 'tokenRef') && !/^secret:\/\//.test(String(conn[field] || ''))) missing.push(field === 'secretRef' ? 'Secret 引用' : 'Token 引用')
    if (field === 'endpoint' && !conn.endpoint) missing.push('接入地址')
  }
  const envHints = []
  for (const field of ['secretRef', 'tokenRef']) {
    if (conn[field]) envHints.push(...secretEnvNames(conn[field]))
  }
  return { ready: missing.length === 0, missing, envHints: [...new Set(envHints)] }
}

function brief(cap) {
  return {
    id: cap.id,
    platform: cap.platform,
    name: cap.name,
    kind: cap.kind,
    group: cap.group,
    method: cap.method,
    path: cap.path,
    auth: cap.auth,
    risk: cap.risk,
    docsUrl: cap.docsUrl,
    modeIds: cap.modeIds,
    params: cap.params,
  }
}

export async function invokeCapability({
  bot,
  capabilityId,
  params = {},
  query = {},
  body,
  dryRun = true,
  confirm = false,
} = {}) {
  const cap = getCapability(capabilityId)
  if (!cap) return { ok: false, status: 'failed', error: `能力 ${capabilityId} 不存在` }
  if (!bot) return { ok: false, status: 'failed', error: '缺少 botId，无法定位平台与凭据' }
  if (dryRun) return previewCapability({ bot, capabilityId, params, query, body })
  if (cap.kind !== 'api') return { ok: false, status: 'blocked', error: '只有 HTTP API 能力可以执行；事件和适配器动作不能直接调用' }
  if (cap.risk === 'write' && !confirm) return { ok: false, status: 'needs_confirm', error: '写接口需要 confirm=true，并且 Agent 侧需要人工审批' }
  if (!['GET', 'POST', 'PUT', 'PATCH', 'DELETE'].includes(cap.method)) return { ok: false, status: 'blocked', error: `${cap.method} 类型暂不支持自动调用` }
  if (cap.auth === 'Interaction token') return { ok: false, status: 'blocked', error: 'Interaction token 由回调事件携带，当前网关不代为保存' }

  let token = ''
  try {
    if (cap.platform === 'qq' && cap.method === 'POST' && cap.path === '/app/getAppAccessToken') {
      return { ok: false, status: 'blocked', error: 'AccessToken 由网关自动获取，不需要手工调用；先配置 AppID/AppSecret。' }
    }
    if (cap.modeIds.includes('qq-official-ws') || cap.platform !== 'qq') token = (await tokenFor(bot, cap)).token
  } catch (err) {
    return { ok: false, status: 'credentials_missing', error: err.message, readiness: readinessFor(bot, cap) }
  }

  const request = buildRequest(cap, { bot, token, params, query, body })
  if (request.pathParamsMissing.length) return { ok: false, status: 'params_missing', error: `缺少路径参数：${request.pathParamsMissing.join('、')}`, request: { ...request, headers: redactHeaders(request.headers) } }

  const started = Date.now()
  try {
    const res = await fetch(request.url, {
      method: request.method,
      headers: request.headers,
      body: request.body === undefined ? undefined : JSON.stringify(request.body),
      signal: AbortSignal.timeout(15_000),
    })
    const text = await res.text()
    let data
    try {
      data = JSON.parse(text)
    } catch {
      data = { raw: text.slice(0, 3000) }
    }
    return {
      ok: res.ok,
      status: res.ok ? 'ok' : 'failed',
      capability: brief(cap),
      request: { method: request.method, url: redact(request.url), headers: redactHeaders(request.headers) },
      response: { status: res.status, data: json(redact(JSON.stringify(data)), data) },
      latencyMs: Date.now() - started,
      next: res.ok ? '检查返回体里的业务 code；平台可能 HTTP 200 但业务失败。' : '查看错误信息和平台文档，检查权限/参数。',
    }
  } catch (err) {
    return { ok: false, status: 'failed', error: err.message, capability: brief(cap), request: { method: request.method, url: redact(request.url) }, latencyMs: Date.now() - started }
  }
}

function redactHeaders(headers) {
  return Object.fromEntries(
    Object.entries(headers || {}).map(([key, value]) => [
      key,
      key.toLowerCase() === 'authorization' ? redact(value) : value,
    ]),
  )
}

export function clearTokenCache() {
  TOKEN_CACHE.clear()
}
