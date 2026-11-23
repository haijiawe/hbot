/**
 * 官方平台能力库：只做编目、检索、凭据就绪检查和请求预览。
 *
 * 能力数据来自 runtime/platform-capabilities.json，前端和 Agent 共用同一份，
 * 避免“页面写一套、Agent 又编一套”。真实调用统一走 platform-gateway.mjs。
 */
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const DATA = JSON.parse(
  readFileSync(fileURLToPath(new URL('./platform-capabilities.json', import.meta.url)), 'utf8'),
)

export const PLATFORM_CAPABILITY_DATA = DATA
export const PLATFORM_CAPABILITIES = Object.fromEntries(DATA.platforms.map((p) => [p.id, p]))

export const ALL_CAPABILITIES = DATA.platforms.flatMap((platform) =>
  platform.capabilities.map((cap) => ({ ...cap, platform: platform.id, platformLabel: platform.label })),
)

export const CAPABILITY_INDEX = new Map(ALL_CAPABILITIES.map((cap) => [cap.id, cap]))

export const PLATFORM_KEYS = Object.keys(PLATFORM_CAPABILITIES)

export const CAPABILITY_STATS = Object.fromEntries(
  DATA.platforms.map((platform) => {
    const counts = { total: platform.capabilities.length, api: 0, event: 0, adapter: 0, intent: 0, write: 0, read: 0 }
    for (const cap of platform.capabilities) {
      counts[cap.kind] = (counts[cap.kind] || 0) + 1
      if (cap.risk === 'write') counts.write += 1
      if (cap.risk === 'read') counts.read += 1
    }
    return [platform.id, counts]
  }),
)

const norm = (value) => String(value ?? '').toLowerCase().trim()

export function platformCatalogSummary(platformId) {
  const platform = PLATFORM_CAPABILITIES[platformId]
  if (!platform) return null
  const groups = {}
  for (const cap of platform.capabilities) {
    groups[cap.group] = groups[cap.group] || { total: 0, api: 0, event: 0, adapter: 0 }
    groups[cap.group].total += 1
    groups[cap.group][cap.kind] = (groups[cap.group][cap.kind] || 0) + 1
  }
  return {
    id: platform.id,
    label: platform.label,
    official: platform.official,
    docs: platform.docs,
    modes: platform.modes,
    stats: CAPABILITY_STATS[platform.id],
    groups: Object.entries(groups).map(([name, count]) => ({ name, ...count })),
  }
}

export function catalogSummary() {
  return {
    version: DATA.version,
    updatedAt: DATA.updatedAt,
    note: DATA.note,
    platforms: DATA.platforms.map((p) => platformCatalogSummary(p.id)),
    stats: {
      platforms: DATA.platforms.length,
      total: ALL_CAPABILITIES.length,
      official: ALL_CAPABILITIES.filter((x) => x.kind === 'api' || x.kind === 'event' || x.kind === 'intent').length,
      adapters: ALL_CAPABILITIES.filter((x) => x.kind === 'adapter').length,
    },
  }
}

export function getCapability(id) {
  return CAPABILITY_INDEX.get(String(id || '')) || null
}

export function searchCapabilities({
  platform,
  keyword = '',
  group,
  kind,
  mode,
  risk,
  limit = 30,
} = {}) {
  const q = norm(keyword)
  let list = ALL_CAPABILITIES
  if (platform) list = list.filter((x) => x.platform === platform)
  if (group) list = list.filter((x) => x.group === group)
  if (kind) list = list.filter((x) => x.kind === kind)
  if (mode) list = list.filter((x) => x.modeIds.includes(mode))
  if (risk) list = list.filter((x) => x.risk === risk)
  if (q) {
    list = list.filter((x) =>
      norm([x.id, x.name, x.group, x.path, x.summary, x.auth, x.adapter].join(' ')).includes(q),
    )
  }
  return list.slice(0, Math.max(1, Math.min(Number(limit) || 30, 200)))
}

const ENV_ALIASES = {
  'qq:app-id': ['QQ_APP_ID'],
  'qq:app-secret': ['QQ_APP_SECRET'],
  'qq:token': ['QQ_TOKEN', 'NAPCAT_TOKEN'],
  'feishu:app-id': ['FEISHU_APP_ID'],
  'feishu:app-secret': ['FEISHU_APP_SECRET'],
  'feishu:token': ['FEISHU_VERIFICATION_TOKEN', 'FEISHU_ENCRYPT_KEY'],
  'discord:app-id': ['DISCORD_APPLICATION_ID'],
  'discord:token': ['DISCORD_BOT_TOKEN'],
  'telegram:token': ['TELEGRAM_BOT_TOKEN'],
  'wechat:app-id': ['WECOM_CORP_ID'],
  'wechat:app-secret': ['WECOM_APP_SECRET'],
  'wechat:token': ['WECOM_TOKEN', 'WECOM_ENCODING_AES_KEY'],
  'slack:app-token': ['SLACK_APP_TOKEN'],
  'slack:app-secret': ['SLACK_APP_SECRET', 'SLACK_BOT_TOKEN'],
  'dingtalk:app-id': ['DINGTALK_CLIENT_ID'],
  'dingtalk:app-secret': ['DINGTALK_CLIENT_SECRET', 'DINGTALK_APP_SECRET'],
  'minecraft:password': ['MINECRAFT_PASSWORD'],
  'minecraft:rcon-password': ['RCON_PASSWORD'],
}

export function secretEnvNames(ref) {
  const raw = String(ref || '').trim()
  const match = raw.match(/^secret:\/\/([^/]+)\/(.+)$/)
  if (!match) return []
  const scope = match[1]
  const key = match[2].replace(/[^a-zA-Z0-9]+/g, '-').replace(/-+$/, '')
  const alias = ENV_ALIASES[`${scope}:${key}`] || []
  const derived = `BOTDECK_SECRET_${scope}_${key}`.toUpperCase().replace(/[^A-Z0-9]+/g, '_').replace(/_+$/, '')
  return [...new Set([...alias, derived])]
}

const fieldLabel = {
  appId: 'AppID / 应用标识',
  secretRef: 'Secret 引用',
  tokenRef: 'Token 引用',
  endpoint: '接入地址',
}

export function capabilityReadiness(capability, profile) {
  const cap = typeof capability === 'string' ? getCapability(capability) : capability
  if (!cap) return { ready: false, status: 'missing', missing: ['能力不存在'], envHints: [] }
  const conn = profile?.connection || {}
  const modeOk = !conn.mode || cap.modeIds.includes(conn.mode)
  const missing = []
  const envHints = []
  const checks = []

  const need = (field) => {
    if (!cap.credentialFields.includes(field)) return
    const value = field === 'appId' ? conn.appId : field === 'secretRef' ? conn.secretRef : field === 'tokenRef' ? conn.tokenRef : conn.endpoint
    const filled = field === 'secretRef' || field === 'tokenRef' ? /^secret:\/\//.test(String(value || '')) : Boolean(String(value || '').trim())
    checks.push({ field, label: fieldLabel[field], filled, value: filled && field !== 'appId' ? '已引用' : value || '' })
    if (!filled) missing.push(fieldLabel[field])
    if ((field === 'secretRef' || field === 'tokenRef') && filled) {
      envHints.push(...secretEnvNames(value))
    }
  }
  for (const field of cap.credentialFields) need(field)
  if (!modeOk) missing.unshift(`接入模式需为 ${cap.modeIds.join(' / ')}`)

  let status = 'not-configured'
  if (modeOk && !missing.length) status = conn.verified ? 'verified' : 'configured'
  else if (checks.some((x) => x.filled) || conn.mode) status = 'partial'

  return {
    ready: modeOk && missing.length === 0,
    status,
    missing,
    envHints: [...new Set(envHints)],
    checks,
    modeOk,
  }
}

export function statsForMode(platformId, modeId) {
  const list = ALL_CAPABILITIES.filter((x) => x.platform === platformId && x.modeIds.includes(modeId))
  return {
    total: list.length,
    api: list.filter((x) => x.kind === 'api').length,
    event: list.filter((x) => x.kind === 'event' || x.kind === 'intent').length,
    adapter: list.filter((x) => x.kind === 'adapter').length,
  }
}
