/**
 * Bot 作用域的插件注册表管理器。
 *
 * 每个 Bot 拥有独立目录 runtime/plugins/installed/<botId>/，
 * 独立启用状态、配置和 worker；catalog 与信任密钥仍共享。
 */
import { existsSync, mkdirSync, readdirSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { PluginRegistry } from './registry.mjs'

const BOT_RE = /^[a-z][a-z0-9-]{1,39}$/

export class BotPluginRegistry {
  constructor({
    installedRoot,
    catalogDir,
    runtimeVersion,
    hostFactory,
    log = () => {},
    trustedKeysFile,
    autoEnable = true,
    timeoutMs = 5000,
    canInstall = null,
    knowledgeSearch = null,
  } = {}) {
    this.installedRoot = resolve(installedRoot || '')
    this.catalogDir = resolve(catalogDir || '')
    this.runtimeVersion = runtimeVersion
    this.hostFactory = hostFactory
    this.log = log
    this.trustedKeysFile = trustedKeysFile
    this.autoEnable = autoEnable
    this.timeoutMs = timeoutMs
    this.registries = new Map()
    this.initialized = new Set()
    this.canInstall = typeof canInstall === 'function' ? canInstall : null
    this.knowledgeSearch = typeof knowledgeSearch === 'function' ? knowledgeSearch : null
  }

  validBotId(botId) {
    return BOT_RE.test(String(botId || ''))
  }

  canInstallBot(botId) {
    if (!this.canInstall) return true
    try {
      return this.canInstall(String(botId || '')) !== false
    } catch {
      return false
    }
  }

  registryFor(botId) {
    const id = String(botId || '')
    if (!this.validBotId(id)) return null
    if (!this.registries.has(id)) {
      this.registries.set(id, new PluginRegistry({
        installedDir: join(this.installedRoot, id),
        catalogDir: this.catalogDir,
        botId: id,
        runtimeVersion: this.runtimeVersion,
        hostFactory: this.hostFactory,
        log: (level, text, meta = {}) => this.log(level, text, { ...meta, botId: id }),
        trustedKeysFile: this.trustedKeysFile,
        autoEnable: this.autoEnable,
        timeoutMs: this.timeoutMs,
        knowledgeSearch: this.knowledgeSearch
          ? (plugin, query, options) => this.knowledgeSearch(id, query, options)
          : null,
      }))
    }
    return this.registries.get(id)
  }

  async init(botIds = []) {
    mkdirSync(this.installedRoot, { recursive: true })
    const ids = botIds.length ? [...new Set(botIds.map(String))] : this.#diskBotIds()
    for (const id of ids) await this.#initBot(id)
    return this
  }

  async ensureBot(botId) {
    return this.#initBot(botId)
  }

  async #initBot(botId) {
    if (!this.validBotId(botId)) return null
    const registry = this.registryFor(botId)
    if (!registry) return null
    if (!this.initialized.has(botId)) {
      await registry.init()
      this.initialized.add(botId)
    }
    return registry
  }

  #diskBotIds() {
    if (!existsSync(this.installedRoot)) return []
    return readdirSync(this.installedRoot, { withFileTypes: true })
      .filter((entry) => entry.isDirectory() && !entry.name.startsWith('.') && this.validBotId(entry.name))
      .map((entry) => entry.name)
      .sort()
  }

  list() {
    const items = []
    for (const [botId, registry] of this.registries) {
      if (!this.initialized.has(botId)) continue
      for (const plugin of registry.list()) items.push({ ...plugin, botId })
    }
    return items
  }

  async catalog(botId) {
    const registry = await this.#initBot(botId)
    return registry ? registry.catalog() : []
  }

  async catalogAll() {
    const merged = new Map()
    for (const [botId, registry] of this.registries) {
      if (!this.initialized.has(botId)) continue
      for (const item of registry.catalog()) {
        if (!merged.has(item.id)) merged.set(item.id, { ...item, installedBots: [] })
        const entry = merged.get(item.id)
        if (item.installed) entry.installedBots.push(botId)
        entry.installed = entry.installedBots.length > 0
      }
    }
    return [...merged.values()].sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'))
  }

  async capabilities(botId) {
    const registry = await this.#initBot(botId)
    return registry ? registry.capabilities() : []
  }

  async capabilitiesAll() {
    const items = []
    for (const [botId, registry] of this.registries) {
      if (!this.initialized.has(botId)) continue
      for (const item of registry.capabilities()) items.push({ ...item, botId })
    }
    return items
  }

  async install(botId, id, options = {}) {
    if (!this.canInstallBot(botId)) return { ok: false, status: 'bot_manifest_required', error: 'Bot 尚未声明 manifest，不能安装插件' }
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.install(id, options)
  }

  async upgrade(botId, id, options = {}) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.upgrade(id, options)
  }

  async enable(botId, id) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.enable(id)
  }

  async disable(botId, id) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.disable(id)
  }

  async getConfig(botId, id) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.getConfig(id)
  }

  async setConfig(botId, id, config) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.setConfig(id, config)
  }

  async uninstall(botId, id) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.uninstall(id)
  }

  async health(botId, id) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.health(id)
  }

  async invoke(botId, pluginId, toolId, args = {}, options = {}) {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' }
    return registry.invoke(pluginId, toolId, args, options)
  }

  async callHook(botId, stage, event = {}, options = {}) {
    const registry = await this.#initBot(botId)
    if (!registry) return []
    return registry.callHook(stage, event, options)
  }

  async resolveCapability(botId, capabilityId, provider = '') {
    const registry = await this.#initBot(botId)
    if (!registry) return { ok: false, error: 'invalid_bot', candidates: [] }
    return registry.resolveCapability(capabilityId, provider)
  }

  async stopAll() {
    await Promise.all([...this.registries.values()].map((registry) => registry.stopAll()))
    this.registries.clear()
    this.initialized.clear()
  }
}
