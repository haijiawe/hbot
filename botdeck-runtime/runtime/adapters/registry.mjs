/**
 * 适配器注册表：把 bots.json 里的实例映射到适配器模块，负责懒加载、生命周期和状态汇总。
 *
 * 关键设计：模块文件不存在时不算错误，统一报 not_implemented，
 * 这样 UI / Agent / 能力目录在适配器尚未落地时也能给出诚实状态。
 */
import { existsSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { ALL_CAPABILITIES } from '../platform-capabilities.mjs'

const here = dirname(fileURLToPath(import.meta.url))

export const ADAPTER_SPECS = [
  { id: 'qq-official', platform: 'qq', file: 'qq-official-adapter.mjs', label: 'QQ 官方 WSS', modes: ['qq-official-ws'] },
  { id: 'napcat', platform: 'qq', file: 'napcat-adapter.mjs', label: 'NapCat OneBot 11', modes: ['napcat-ws'] },
  { id: 'feishu', platform: 'feishu', file: 'feishu-adapter.mjs', label: '飞书事件订阅', modes: ['feishu-long-connection', 'feishu-webhook'] },
  { id: 'discord', platform: 'discord', file: 'discord-adapter.mjs', label: 'Discord Gateway', modes: ['discord-gateway'] },
  { id: 'telegram', platform: 'telegram', file: 'telegram-adapter.mjs', label: 'Telegram Bot API', modes: ['telegram-polling', 'telegram-webhook'] },
  { id: 'wecom', platform: 'wechat', file: 'wecom-adapter.mjs', label: '企业微信回调', modes: ['wecom-webhook', 'wecom-long-connection'] },
  { id: 'slack', platform: 'slack', file: 'slack-adapter.mjs', label: 'Slack Socket Mode', modes: ['slack-socket-mode'] },
  { id: 'dingtalk', platform: 'dingtalk', file: 'dingtalk-adapter.mjs', label: '钉钉 Stream Mode', modes: ['dingtalk-stream'] },
  { id: 'minecraft', platform: 'minecraft', file: 'minecraft-adapter.mjs', label: 'Minecraft Java（Mineflayer）', modes: ['minecraft-client'] },
]

const DEFAULT_MODE = {
  qq: 'napcat-ws',
  feishu: 'feishu-webhook',
  discord: 'discord-gateway',
  telegram: 'telegram-polling',
  wechat: 'wecom-webhook',
  slack: 'slack-socket-mode',
  dingtalk: 'dingtalk-stream',
  minecraft: 'minecraft-client',
}

export function specFor(platform, mode) {
  const normalized = mode || DEFAULT_MODE[platform] || ''
  const byMode = ADAPTER_SPECS.find((s) => s.platform === platform && s.modes.includes(normalized))
  if (byMode) return byMode
  const byPlatform = ADAPTER_SPECS.find((s) => s.platform === platform)
  return byPlatform || null
}

export function moduleExists(spec) {
  return Boolean(spec && existsSync(join(here, spec.file)))
}

const moduleCache = new Map()

export async function loadAdapterModule(spec) {
  if (!spec) return { ok: false, error: '没有匹配的适配器' }
  if (moduleCache.has(spec.id)) return moduleCache.get(spec.id)
  let result
  if (!moduleExists(spec)) {
    result = { ok: false, error: `适配器模块 ${spec.file} 尚未实现` }
  } else {
    try {
      const mod = await import(new URL(`./${spec.file}`, import.meta.url).href)
      if (typeof mod.createAdapter !== 'function') {
        result = { ok: false, error: `${spec.file} 缺少 createAdapter 导出` }
      } else {
        result = { ok: true, mod }
      }
    } catch (err) {
      result = { ok: false, error: `${spec.file} 加载失败：${err.message}` }
    }
  }
  moduleCache.set(spec.id, result)
  return result
}

export function clearAdapterModuleCache() {
  moduleCache.clear()
}

const emptyCounters = () => ({ received: 0, normalized: 0, delivered: 0, deduped: 0, dropped: 0, failed: 0 })

export class AdapterRegistry {
  constructor({ env = process.env, log = () => {}, deliver = async () => {}, bots = [] } = {}) {
    this.env = env
    this.log = log
    this.deliver = deliver
    this.bots = []
    this.entries = new Map()
    this.meta = new Map()
    this.setBots(bots)
  }

  /**
   * 预热：加载全部适配器模块元数据（不建立连接、不校验凭据）。
   * 供 supervisor 启动时调用，让 readiness / 状态能区分“该模式未实现”。
   */
  async prime() {
    for (const spec of ADAPTER_SPECS) {
      const loaded = await loadAdapterModule(spec)
      if (!loaded.ok) continue
      const meta = loaded.mod.ADAPTER_META || {}
      this.meta.set(spec.id, {
        id: meta.id || spec.id,
        label: meta.label || spec.label,
        modes: meta.modes || spec.modes,
        implementedModes: meta.implementedModes || meta.modes || spec.modes,
      })
    }
    return this
  }

  metaFor(spec) {
    return spec ? this.meta.get(spec.id) : null
  }

  implementedFor(spec, mode) {
    if (!moduleExists(spec)) return false
    const meta = this.metaFor(spec)
    if (!meta) return true
    return meta.implementedModes.includes(mode)
  }

  setBots(bots) {
    this.bots = bots.map((bot) => ({
      id: bot.id,
      name: bot.name || bot.id,
      platform: bot.platform,
      profile: bot.profile || {},
      mode: bot.profile?.connection?.mode || DEFAULT_MODE[bot.platform] || '',
    }))
    for (const bot of this.bots) {
      if (this.entries.has(bot.id)) this.entries.get(bot.id).bot = bot
    }
  }

  specForBot(botId) {
    const bot = this.bots.find((b) => b.id === botId)
    if (!bot) return null
    return specFor(bot.platform, bot.mode)
  }

  async ensure(botId) {
    const bot = this.bots.find((b) => b.id === botId)
    if (!bot) return { ok: false, error: `没有实例 ${botId}` }
    if (this.entries.has(botId)) return { ok: true, entry: this.entries.get(botId) }
    const spec = specFor(bot.platform, bot.mode)
    if (!spec) return { ok: false, error: `${bot.platform} 没有适配器规格` }

    const loaded = await loadAdapterModule(spec)
    const declaredModes = loaded.ok ? loaded.mod.ADAPTER_META?.implementedModes : null
    const modeMatches = spec.modes.includes(bot.mode)
    const modeSupported = loaded.ok ? (declaredModes || spec.modes).includes(bot.mode) : modeMatches
    const base = {
      bot,
      spec,
      instance: null,
      implemented: loaded.ok && modeSupported,
      error: loaded.ok
        ? modeSupported
          ? ''
          : `${spec.id} 尚未实现接入模式 ${bot.mode}${declaredModes?.length ? `（已实现：${declaredModes.join(' / ')}）` : ''}`
        : loaded.error,
      modeMatches,
      modeSupported,
    }

    if (!loaded.ok || !modeSupported) {
      this.entries.set(botId, base)
      return { ok: false, entry: base, error: base.error }
    }

    const { mod } = loaded
    try {
      const instance = mod.createAdapter({
        adapterId: mod.ADAPTER_META?.id || spec.id,
        botId: bot.id,
        botName: bot.name,
        platform: bot.platform,
        mode: bot.mode,
        label: mod.ADAPTER_META?.label || spec.label,
        profile: bot.profile,
        env: this.env,
        log: this.log,
        deliver: (event) => this.deliver(event),
        timing: {},
      })
      instance.subscribed = this.subscriptions(mod.ADAPTER_META, bot)
      base.instance = instance
      this.entries.set(botId, base)
      return { ok: true, entry: base }
    } catch (err) {
      base.error = `适配器实例化失败：${err.message}`
      this.entries.set(botId, base)
      return { ok: false, entry: base, error: base.error }
    }
  }

  subscriptions(meta, bot) {
    const map = meta?.eventMap || {}
    const configured = bot.profile?.connection?.eventTypes || []
    return Object.entries(map).map(([capabilityId, value]) => ({
      capabilityId,
      native: value?.native || '',
      enabled: configured.length === 0 || configured.some((x) => x === value?.native || x === capabilityId),
    }))
  }

  async start(botId) {
    const ensured = await this.ensure(botId)
    if (!ensured.ok) {
      const entry = ensured.entry
      const state = entry?.implemented ? 'not_configured' : 'not_implemented'
      return { ok: false, state, reason: ensured.error, implemented: Boolean(entry?.implemented) }
    }
    const entry = ensured.entry
    const result = await entry.instance.start()
    return { ...result, implemented: true }
  }

  async stop(botId) {
    const entry = this.entries.get(botId)
    if (!entry?.instance) return { ok: true, state: 'stopped', reason: '适配器未运行' }
    const result = await entry.instance.stop()
    return { ...result, implemented: true }
  }

  async restart(botId) {
    await this.stop(botId)
    return this.start(botId)
  }

  async stopAll() {
    await Promise.all([...this.entries.values()].map((e) => (e.instance ? e.instance.stop() : Promise.resolve())))
  }

  /**
   * 适配器出站动作（契约 12.2，主要供游戏类适配器使用）。
   * - 实例不存在 / 适配器未实现 / 未暴露 performAction → 501
   * - 适配器返回 ok:false 或抛错 → 400
   * - 成功 → { ok:true, action, result, latencyMs }
   */
  async performAction(botId, action, args) {
    const bot = this.bots.find((b) => b.id === botId)
    if (!bot) return { ok: false, status: 404, error: `没有实例 ${botId}` }
    const ensured = await this.ensure(botId)
    const instance = ensured.entry?.instance
    if (!ensured.ok || !instance || typeof instance.performAction !== 'function') {
      return { ok: false, status: 501, action, error: ensured.entry?.error || '该适配器不支持动作调用' }
    }
    const t0 = performance.now()
    try {
      const result = await instance.performAction({ action, args: args || {} })
      const latencyMs = Math.round(performance.now() - t0)
      if (result && result.ok === false) {
        return { ok: false, status: 400, action, error: result.error || '动作执行失败', latencyMs }
      }
      return { ok: true, action, result: result?.result ?? result, latencyMs }
    } catch (err) {
      const latencyMs = Math.round(performance.now() - t0)
      return { ok: false, status: 400, action, error: err.message, latencyMs }
    }
  }

  statusOf(botId) {
    const bot = this.bots.find((b) => b.id === botId)
    const entry = this.entries.get(botId)
    if (!bot) return null
    const spec = entry?.spec || specFor(bot.platform, bot.mode)
    if (!entry || !entry.instance) {
      const exists = moduleExists(spec)
      const supported = spec ? this.implementedFor(spec, bot.mode) : false
      const state = supported ? 'stopped' : 'not_implemented'
      return {
        botId: bot.id,
        botName: bot.name,
        platform: bot.platform,
        mode: bot.mode,
        adapterId: spec?.id || '',
        label: this.metaFor(spec)?.label || spec?.label || '',
        state,
        reason: entry?.error || (!exists ? `适配器 ${spec?.file || ''} 未实现` : !supported ? `模式 ${bot.mode} 在该适配器中未实现` : '尚未启动（未校验凭据）'),
        since: new Date().toISOString(),
        implemented: supported,
        endpoint: bot.profile?.connection?.endpoint || '',
        subscribedEvents: [],
        counters: emptyCounters(),
        lastEventAt: null,
        lastError: null,
        actions: [],
      }
    }
    const status = entry.instance.status()
    // 实例状态自带 actions（游戏动作清单）时原样透传；未带则补空数组。
    if (status && !Array.isArray(status.actions)) status.actions = status.actions || []
    return status
  }

  list() {
    return this.bots.map((bot) => this.statusOf(bot.id))
  }

  detail(botId) {
    const entry = this.entries.get(botId)
    const status = this.statusOf(botId)
    if (!status) return null
    return {
      adapter: status,
      recentEvents: entry?.instance?.recentEvents || [],
      recentErrors: entry?.instance?.recentErrors || [],
      events: entry?.instance?.recentEvents || [],
    }
  }

  adapterStatusFor(platform, mode) {
    const spec = specFor(platform, mode)
    if (!spec) return { id: '', state: 'not_implemented', label: '', implemented: false, mode: mode || '' }
    const effectiveMode = mode || DEFAULT_MODE[platform] || ''
    const implemented = this.implementedFor(spec, effectiveMode)
    return {
      id: spec.id,
      label: this.metaFor(spec)?.label || spec.label,
      mode: effectiveMode,
      implemented,
      modes: spec.modes,
      implementedModes: this.metaFor(spec)?.implementedModes || spec.modes,
      state: implemented ? 'ready' : 'not_implemented',
    }
  }

  async eventMap(platform) {
    const specs = ADAPTER_SPECS.filter((s) => s.platform === platform)
    const merged = {}
    for (const spec of specs) {
      const loaded = await loadAdapterModule(spec)
      if (!loaded.ok) continue
      Object.assign(merged, loaded.mod.ADAPTER_META?.eventMap || {})
    }
    return merged
  }

  async coverage() {
    const events = ALL_CAPABILITIES.filter((cap) => cap.kind === 'event' || cap.kind === 'intent')
    const missing = []
    const covered = []
    const perPlatform = {}
    for (const platform of Object.keys(DEFAULT_MODE)) {
      const map = await this.eventMap(platform)
      const list = events.filter((cap) => cap.platform === platform)
      const hit = list.filter((cap) => map[cap.id])
      const miss = list.filter((cap) => !map[cap.id])
      perPlatform[platform] = { total: list.length, covered: hit.length, missing: miss.length, adapter: this.adapterStatusFor(platform) }
      covered.push(...hit.map((c) => c.id))
      missing.push(...miss.map((c) => c.id))
    }
    return { total: events.length, covered: covered.length, missing, perPlatform }
  }
}

export function createRegistry(options) {
  return new AdapterRegistry(options)
}
