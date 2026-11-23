import type { AdapterInstance, AdapterState, BotProfile, Platform } from './types'
import { platformMeta } from './data'
import rawCatalog from '../runtime/platform-capabilities.json'

export type CapabilityKind = 'api' | 'event' | 'adapter' | 'intent'
export type CapabilityRisk = 'read' | 'write' | 'auth' | 'connect'

export interface PlatformDoc {
  label: string
  url: string
}

export interface PlatformCapability {
  id: string
  platform: Platform
  platformLabel?: string
  name: string
  kind: CapabilityKind
  group: string
  method: string
  path: string
  baseUrl: string
  auth: string
  risk: CapabilityRisk
  modeIds: string[]
  credentialFields: string[]
  params: string[]
  summary: string
  docsUrl: string
  adapter: string
  verified: boolean
}

export interface PlatformCapabilityGroup {
  id: Platform
  label: string
  official: boolean
  /** social 社交平台 / game 游戏平台，默认 social */
  kind?: 'social' | 'game' | string
  docs: PlatformDoc[]
  modes: string[]
  capabilities: PlatformCapability[]
}

export interface CapabilityCatalog {
  version: string
  updatedAt: string
  note: string
  platforms: PlatformCapabilityGroup[]
}

/** 适配器驱动的四态 + 运行态（与 runtime/adapters/readiness.mjs 同一套措辞） */
export type AdapterReadinessStatus =
  | 'adapter_not_implemented'
  | 'mode_mismatch'
  | 'not_configured'
  | 'configured'
  | 'connected'
  | 'error'
  | 'stopped'

/** 旧版本地配置状态值，保留兼容 */
export type LegacyReadinessStatus = 'verified' | 'partial' | 'not-configured'

export type ReadinessStatus = AdapterReadinessStatus | LegacyReadinessStatus | 'missing'

export interface CapabilityReadiness {
  ready: boolean
  status: ReadinessStatus
  missing: string[]
  envHints: string[]
  adapter?: AdapterInstance | null
}

export const CAPABILITY_CATALOG = rawCatalog as unknown as CapabilityCatalog

export const CAPABILITY_PLATFORMS: PlatformCapabilityGroup[] = CAPABILITY_CATALOG.platforms.map((platform) => ({
  ...platform,
  capabilities: platform.capabilities.map((cap) => ({ ...cap, platform: platform.id, platformLabel: platform.label })),
}))

export function capabilityPlatform(id: Platform) {
  const hit = CAPABILITY_PLATFORMS.find((p) => p.id === id)
  if (hit) return hit
  // 目录尚未收录的平台（slack / dingtalk / minecraft）返回空分组，避免错挂到 QQ 目录
  return { id, label: platformMeta[id]?.label || id, official: false, kind: 'social', docs: [], modes: [], capabilities: [] }
}

export function capabilitiesFor(platform: Platform, modeId?: string) {
  const list = capabilityPlatform(platform).capabilities
  return modeId ? list.filter((c) => c.modeIds.includes(modeId)) : list
}

export function capabilityStats(platform?: Platform) {
  const list = platform ? capabilityPlatform(platform).capabilities : CAPABILITY_PLATFORMS.flatMap((p) => p.capabilities)
  const stats = { total: list.length, api: 0, event: 0, adapter: 0, intent: 0, write: 0 }
  for (const c of list) {
    stats[c.kind] = (stats[c.kind] || 0) + 1
    if (c.risk === 'write') stats.write += 1
  }
  return stats
}

export function capabilityGroups(platform: Platform, modeId?: string) {
  const groups: { name: string; total: number; api: number; event: number; adapter: number }[] = []
  for (const c of capabilitiesFor(platform, modeId)) {
    let group = groups.find((g) => g.name === c.group)
    if (!group) {
      group = { name: c.group, total: 0, api: 0, event: 0, adapter: 0 }
      groups.push(group)
    }
    group.total += 1
    if (c.kind === 'api') group.api += 1
    else if (c.kind === 'event' || c.kind === 'intent') group.event += 1
    else group.adapter += 1
  }
  return groups
}

export function searchCapabilities({
  platform,
  keyword = '',
  group = '',
  kind = '',
  limit = 30,
}: {
  platform?: Platform
  keyword?: string
  group?: string
  kind?: string
  limit?: number
}) {
  const q = keyword.toLowerCase().trim()
  let list = platform ? capabilityPlatform(platform).capabilities : CAPABILITY_PLATFORMS.flatMap((p) => p.capabilities)
  if (group) list = list.filter((c) => c.group === group)
  if (kind) list = list.filter((c) => c.kind === kind)
  if (q) {
    list = list.filter((c) =>
      [c.id, c.name, c.group, c.path, c.summary, c.auth, c.adapter].join(' ').toLowerCase().includes(q),
    )
  }
  return list.slice(0, Math.max(1, Math.min(limit, 200)))
}

const ENV_ALIASES: Record<string, string[]> = {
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
  'slack:app-id': ['SLACK_APP_ID'],
  'slack:app-secret': ['SLACK_SIGNING_SECRET'],
  'slack:token': ['SLACK_BOT_TOKEN', 'SLACK_APP_TOKEN'],
  'dingtalk:app-id': ['DINGTALK_APP_KEY'],
  'dingtalk:app-secret': ['DINGTALK_APP_SECRET'],
  'dingtalk:token': ['DINGTALK_CALLBACK_TOKEN'],
  'minecraft:app-id': ['MINECRAFT_HOST', 'MINECRAFT_PORT'],
  'minecraft:app-secret': ['MINECRAFT_PASSWORD'],
  'minecraft:token': ['RCON_PASSWORD'],
}

/** 各平台开放接口 / 接入端点 baseUrl 提示（目录 JSON 尚未收录新平台时的前端兜底） */
export const PLATFORM_BASE_URL_HINT: Partial<Record<Platform, string>> = {
  qq: 'https://api.bot.qq.com',
  feishu: 'https://open.feishu.cn',
  discord: 'https://discord.com/api',
  telegram: 'https://api.telegram.org',
  wechat: 'https://qyapi.weixin.qq.com',
  slack: 'https://slack.com/api',
  dingtalk: 'https://api.dingtalk.com',
  minecraft: 'minecraft://host:port · RCON 出站',
}

export interface GameActionDef {
  id: string
  label: string
  argsHint: string
  fields: { key: string; label: string; placeholder: string }[]
}

/** Minecraft 游戏动作清单（与契约 12.2 对齐：chat / whisper / command） */
export const MINECRAFT_ACTIONS: GameActionDef[] = [
  {
    id: 'chat',
    label: '发送聊天',
    argsHint: '{message}',
    fields: [{ key: 'message', label: '聊天内容', placeholder: '发到服务器公屏' }],
  },
  {
    id: 'whisper',
    label: '私聊',
    argsHint: '{player,message}',
    fields: [
      { key: 'player', label: '玩家名', placeholder: '目标玩家' },
      { key: 'message', label: '私聊内容', placeholder: '私信内容' },
    ],
  },
  {
    id: 'command',
    label: '执行命令',
    argsHint: '{command}',
    fields: [{ key: 'command', label: 'RCON 命令', placeholder: '例如 /time set day' }],
  },
]

export function secretEnvNames(ref: string) {
  const match = String(ref || '').match(/^secret:\/\/([^/]+)\/(.+)$/)
  if (!match) return []
  const scope = match[1]
  const key = match[2].replace(/[^a-zA-Z0-9]+/g, '-').replace(/-+$/, '')
  const alias = ENV_ALIASES[`${scope}:${key}`] || []
  const derived = `BOTDECK_SECRET_${scope}_${key}`.toUpperCase().replace(/[^A-Z0-9]+/g, '_').replace(/_+$/, '')
  return [...new Set([...alias, derived])]
}

const FIELD_LABEL: Record<string, string> = {
  appId: 'AppID / 应用标识',
  secretRef: 'Secret 引用',
  tokenRef: 'Token 引用',
  endpoint: '接入地址',
}

export function capabilityReadiness(capability: PlatformCapability, profile?: BotProfile | null): CapabilityReadiness {
  if (!profile) return { ready: false, status: 'missing', missing: ['未绑定运行面 Bot'], envHints: [] }
  const conn = profile.connection
  const modeOk = !conn.mode || capability.modeIds.includes(conn.mode)
  const missing: string[] = []
  const envHints: string[] = []
  let filledCount = 0

  for (const field of capability.credentialFields) {
    const raw = field === 'appId' ? conn.appId : field === 'secretRef' ? conn.secretRef : field === 'tokenRef' ? conn.tokenRef : conn.endpoint
    const filled = field === 'secretRef' || field === 'tokenRef' ? /^secret:\/\//.test(String(raw || '')) : Boolean(String(raw || '').trim())
    if (filled) filledCount += 1
    else missing.push(FIELD_LABEL[field] || field)
    if (filled && (field === 'secretRef' || field === 'tokenRef')) envHints.push(...secretEnvNames(String(raw)))
  }
  if (!modeOk) missing.unshift(`接入模式需为 ${capability.modeIds.join(' / ')}`)

  const status: CapabilityReadiness['status'] = modeOk && !missing.length ? (conn.verified ? 'verified' : 'configured') : filledCount || conn.mode ? 'partial' : 'not-configured'
  return { ready: modeOk && !missing.length, status, missing, envHints: [...new Set(envHints)] }
}

export const CAPABILITY_STATUS_TEXT: Record<ReadinessStatus, string> = {
  adapter_not_implemented: '适配器未实现',
  mode_mismatch: '模式不匹配',
  not_configured: '未配置凭据',
  configured: '已配置未连接',
  connected: '已连接',
  error: '异常',
  stopped: '已停止',
  verified: '已联调',
  partial: '部分就绪',
  'not-configured': '未配置',
  missing: '未绑定',
}

/** 实例级适配器状态短句，措辞与 runtime/adapters/readiness.mjs 对齐 */
export const ADAPTER_STATE_TEXT: Record<AdapterState, string> = {
  not_implemented: '适配器未实现',
  not_configured: '未配置',
  credentials_missing: '缺凭据',
  ready: '已就绪',
  connecting: '连接中',
  connected: '已连接',
  reconnecting: '重连中',
  error: '异常',
  stopped: '已停止',
}

export function adapterStateText(adapter?: Pick<AdapterInstance, 'state' | 'implemented'> | null): string {
  if (!adapter) return '未登记'
  if (adapter.implemented === false || adapter.state === 'not_implemented') return ADAPTER_STATE_TEXT.not_implemented
  return ADAPTER_STATE_TEXT[adapter.state] || adapter.state
}

export function adapterReadinessStatus(adapter?: AdapterInstance | null): AdapterReadinessStatus | null {
  if (!adapter) return null
  if (adapter.implemented === false || adapter.state === 'not_implemented') return 'adapter_not_implemented'
  if (adapter.state === 'connected') return 'connected'
  if (adapter.state === 'error') return 'error'
  if (adapter.state === 'stopped') return 'stopped'
  if (adapter.state === 'not_configured' || adapter.state === 'credentials_missing') return 'not_configured'
  return 'configured'
}

/** 在本地配置 readiness 基础上，叠加运行层适配器真实状态 */
export function readinessWithAdapter(
  capability: PlatformCapability,
  profile?: BotProfile | null,
  adapter?: AdapterInstance | null,
): CapabilityReadiness {
  const base = capabilityReadiness(capability, profile)
  if (base.status === 'missing') return { ...base, adapter: adapter ?? null }
  if (!adapter) return base
  if (adapter.implemented === false || adapter.state === 'not_implemented') {
    return {
      ...base,
      ready: false,
      status: 'adapter_not_implemented',
      adapter,
      missing: [...base.missing, `适配器 ${adapter.label || adapter.adapterId} 未实现`],
    }
  }
  const modeOk = !profile?.connection?.mode || capability.modeIds.includes(profile.connection.mode)
  if (!modeOk) return { ...base, ready: false, status: 'mode_mismatch', adapter }
  const status = adapterReadinessStatus(adapter) || 'configured'
  return { ...base, ready: status === 'connected' || status === 'configured', status, adapter }
}

export function platformFromChannel(channel: string): Platform | null {
  const c = String(channel || '').toLowerCase()
  if (c.includes('qq')) return 'qq'
  if (c.includes('飞书') || c.includes('lark') || c.includes('feishu')) return 'feishu'
  if (c.includes('discord')) return 'discord'
  if (c.includes('telegram')) return 'telegram'
  if (c.includes('企微') || c.includes('企业微信') || c.includes('wechat') || c.includes('wecom')) return 'wechat'
  if (c.includes('slack')) return 'slack'
  if (c.includes('钉钉') || c.includes('dingtalk')) return 'dingtalk'
  if (c.includes('minecraft') || c.includes('我的世界') || c.includes('mc服')) return 'minecraft'
  return null
}

export function capabilityKindText(kind: CapabilityKind) {
  return kind === 'api' ? 'API' : kind === 'event' ? '事件' : kind === 'intent' ? 'Intent' : '适配器'
}
