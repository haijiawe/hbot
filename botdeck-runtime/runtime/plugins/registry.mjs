/**
 * 插件注册表。
 *
 * 目录约定：
 *   runtime/plugins/catalog/<id>/   随仓库分发的示例插件
 *   runtime/plugins/installed/<botId>/<id>/ Bot 独立安装插件（由 BotPluginRegistry 管理）
 *   runtime/plugins/installed/.enabled.json 启用状态
 *
 * 安装只接受 catalog 里的 id，不接受任意路径，避免通过 HTTP 读服务器文件。
 */
import { cpSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, unlinkSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { randomUUID } from 'node:crypto'
import { PluginHost } from './host.mjs'
import { readPluginManifest, validatePluginManifest, RUNTIME_VERSION, verifyPluginIntegrity } from './manifest.mjs'
import { mergeSecretValues, redactConfig, validateConfig } from './config-schema.mjs'
import { loadTrustedKeys, verifyPluginSignature, TRUSTED_KEYS_FILE } from './signature.mjs'

const ID_RE = /^[a-z][a-z0-9-]{1,39}$/

export class PluginRegistry {
  constructor({
    installedDir,
    catalogDir,
    runtimeVersion = RUNTIME_VERSION,
    hostFactory,
    log = () => {},
    trustedKeysFile,
    autoEnable = true,
    botId = '',
    timeoutMs = 5000,
    knowledgeSearch = null,
  } = {}) {
    this.installedDir = resolve(installedDir || '')
    this.catalogDir = resolve(catalogDir || '')
    this.runtimeVersion = runtimeVersion
    this.botId = String(botId || '')
    this.scope = this.botId ? 'bot' : 'global'
    this.knowledgeSearch = typeof knowledgeSearch === 'function' ? knowledgeSearch : null
    this.hostFactory = hostFactory || ((record) => new PluginHost({
      pluginDir: record.pluginDir,
      manifest: record.manifest,
      config: record.config,
      timeoutMs,
      log,
      knowledgeSearch: this.knowledgeSearch
        ? (query, options) => this.knowledgeSearch(record, query, options)
        : null,
    }))
    this.log = log
    this.autoEnable = autoEnable
    this.records = new Map()
    this.hosts = new Map()
    this.enabledFile = join(this.installedDir, '.enabled.json')
    this.trustedKeys = loadTrustedKeys(trustedKeysFile || join(dirname(this.catalogDir), TRUSTED_KEYS_FILE))
  }

  async init() {
    mkdirSync(this.installedDir, { recursive: true })
    this.#scanInstalled()
    if (!this.autoEnable) return this
    const enabled = this.#readEnabled()
    for (const id of enabled) {
      const record = this.records.get(id)
      if (!record || record.status === 'invalid') continue
      const result = await this.enable(id, { quiet: true })
      if (!result.ok) this.log('warn', `插件自动启用失败 · ${id} · ${result.error}`, { pluginId: id })
    }
    return this
  }

  list() {
    return [...this.records.values()].map((record) => this.#publicRecord(record))
  }

  catalog() {
    const installed = new Set(this.records.keys())
    if (!existsSync(this.catalogDir)) return []
    const items = []
    for (const entry of readdirSync(this.catalogDir, { withFileTypes: true })) {
      if (!entry.isDirectory() || entry.name.startsWith('.')) continue
      const pluginDir = join(this.catalogDir, entry.name)
      const read = readPluginManifest(pluginDir)
      if (!read.ok) continue
      const validation = validatePluginManifest(read.raw, { runtimeVersion: this.runtimeVersion })
      if (!validation.ok) continue
      const signature = verifyPluginSignature(read.raw, this.trustedKeys)
      const integrity = verifyPluginIntegrity(pluginDir, validation.manifest)
      items.push({
        ...this.#publicManifest(validation.manifest, pluginDir),
        signatureStatus: signature.status,
        integrityStatus: integrity.status,
        installed: installed.has(validation.manifest.id),
      })
    }
    return items.sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'))
  }

  async install(id, { enable = true } = {}) {
    const pluginId = String(id || '').trim()
    if (!ID_RE.test(pluginId)) return { ok: false, error: '插件 id 不合法' }
    if (this.records.has(pluginId)) return { ok: false, status: 'already_installed', error: `插件 ${pluginId} 已安装` }
    const source = join(this.catalogDir, pluginId)
    if (!existsSync(source)) return { ok: false, status: 'not_in_catalog', error: `示例目录没有插件 ${pluginId}` }
    const target = join(this.installedDir, pluginId)
    if (existsSync(target)) return { ok: false, status: 'already_installed', error: `目录 ${pluginId} 已存在` }
    const sourceManifest = readPluginManifest(source)
    if (!sourceManifest.ok) return { ok: false, status: 'invalid', error: sourceManifest.error }
    const sourceValidation = validatePluginManifest(sourceManifest.raw, { runtimeVersion: this.runtimeVersion })
    if (!sourceValidation.ok) return { ok: false, status: 'invalid', error: sourceValidation.errors.join('；') }
    const signature = verifyPluginSignature(sourceManifest.raw, this.trustedKeys)
    if (!signature.ok) return { ok: false, status: signature.status, error: signature.error }
    const integrity = verifyPluginIntegrity(source, sourceValidation.manifest)
    if (sourceValidation.manifest.integrity && !integrity.ok) {
      return { ok: false, status: 'integrity_failed', error: `插件代码哈希校验失败：${integrity.errors.join('；')}` }
    }

    cpSync(source, target, { recursive: true })
    try {
      const record = this.#loadRecord(target, pluginId)
      if (!record || record.status === 'invalid') throw new Error(record?.lastError || '插件 manifest 校验失败')
      this.records.set(pluginId, record)
      if (enable) {
        const result = await this.enable(pluginId)
        if (!result.ok) {
          return { ok: true, plugin: this.#publicRecord(record), warning: result.error }
        }
      }
      return { ok: true, plugin: this.#publicRecord(record) }
    } catch (err) {
      rmSync(target, { recursive: true, force: true })
      return { ok: false, error: `安装失败：${err.message}` }
    }
  }

  async upgrade(id, { enable = true } = {}) {
    const pluginId = String(id || '').trim()
    const record = this.records.get(pluginId)
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${pluginId} 不存在` }
    const source = join(this.catalogDir, pluginId)
    if (!existsSync(source)) return { ok: false, status: 'not_in_catalog', error: `示例目录没有插件 ${pluginId}` }
    const sourceManifest = readPluginManifest(source)
    if (!sourceManifest.ok) return { ok: false, status: 'invalid', error: sourceManifest.error }
    const sourceValidation = validatePluginManifest(sourceManifest.raw, { runtimeVersion: this.runtimeVersion })
    if (!sourceValidation.ok) return { ok: false, status: 'invalid', error: sourceValidation.errors.join('；') }
    if (sourceValidation.manifest.id !== pluginId) return { ok: false, status: 'invalid', error: 'catalog 插件 id 不一致' }
    if (sourceValidation.manifest.version === record.version) return { ok: false, status: 'same_version', error: `插件 ${pluginId} 已是 ${record.version}` }
    const signature = verifyPluginSignature(sourceManifest.raw, this.trustedKeys)
    if (!signature.ok) return { ok: false, status: signature.status, error: signature.error }
    const integrity = verifyPluginIntegrity(source, sourceValidation.manifest)
    if (sourceValidation.manifest.integrity && !integrity.ok) {
      return { ok: false, status: 'integrity_failed', error: `插件代码哈希校验失败：${integrity.errors.join('；')}` }
    }

    const staging = join(this.installedDir, `.staging-${pluginId}-${randomUUID()}`)
    const backup = join(this.installedDir, `.backup-${pluginId}-${Date.now()}`)
    const target = record.pluginDir
    const wasEnabled = Boolean(record.enabled)
    try {
      cpSync(source, staging, { recursive: true })
      const configFile = join(target, 'config.json')
      if (existsSync(configFile)) cpSync(configFile, join(staging, 'config.json'))
      const next = this.#loadRecord(staging, pluginId)
      if (!next || next.status === 'invalid') {
        rmSync(staging, { recursive: true, force: true })
        return { ok: false, status: 'invalid', error: next?.lastError || '升级包 manifest 校验失败' }
      }
      next.pluginDir = target

      const oldHost = this.hosts.get(pluginId)
      if (oldHost) await oldHost.stop()
      this.hosts.delete(pluginId)

      renameSync(target, backup)
      renameSync(staging, target)
      this.records.set(pluginId, next)

      if (enable) {
        const started = await this.enable(pluginId)
        if (!started.ok) return await this.#rollbackUpgrade(pluginId, backup, target, wasEnabled, started.error)
      }
      rmSync(backup, { recursive: true, force: true })
      return { ok: true, plugin: this.#publicRecord(this.records.get(pluginId)), previousVersion: record.version }
    } catch (err) {
      if (existsSync(staging)) rmSync(staging, { recursive: true, force: true })
      if (existsSync(backup) && !existsSync(target)) {
        renameSync(backup, target)
        const restored = this.#loadRecord(target, pluginId)
        if (restored) this.records.set(pluginId, restored)
      }
      return { ok: false, status: 'upgrade_failed', error: `升级失败：${err.message}` }
    }
  }

  async #rollbackUpgrade(pluginId, backup, target, wasEnabled, error) {
    const host = this.hosts.get(pluginId)
    if (host) await host.stop()
    this.hosts.delete(pluginId)
    rmSync(target, { recursive: true, force: true })
    renameSync(backup, target)
    const restored = this.#loadRecord(target, pluginId)
    if (restored) {
      this.records.set(pluginId, restored)
      if (wasEnabled) await this.enable(pluginId, { quiet: true })
    }
    return { ok: false, status: 'upgrade_failed', rolledBack: true, error }
  }

  async enable(id, { quiet = false } = {}) {
    const record = this.records.get(String(id || ''))
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${id} 不存在` }
    if (record.status === 'invalid') return { ok: false, status: 'invalid', error: record.lastError || '插件配置无效' }
    if (record.enabled && record.status === 'active') {
      return { ok: true, plugin: this.#publicRecord(record) }
    }

    const host = this.hostFactory(record)
    const started = await host.start()
    if (!started.ok) {
      record.enabled = false
      record.status = 'error'
      record.lastError = started.error || '插件启动失败'
      this.hosts.set(record.id, host)
      return { ok: false, status: 'error', error: record.lastError, plugin: this.#publicRecord(record) }
    }

    record.enabled = true
    record.status = 'active'
    record.lastError = ''
    record.tools = Array.isArray(started.tools) ? started.tools : []
    this.hosts.set(record.id, host)
    this.#saveEnabled()
    if (!quiet) this.log('info', `插件启用 · ${record.id}@${record.version}`, { pluginId: record.id })
    return { ok: true, plugin: this.#publicRecord(record) }
  }

  async disable(id) {
    const record = this.records.get(String(id || ''))
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${id} 不存在` }
    const host = this.hosts.get(record.id)
    if (host) await host.stop()
    this.hosts.delete(record.id)
    record.enabled = false
    record.status = 'disabled'
    record.tools = []
    this.#saveEnabled()
    this.log('info', `插件停用 · ${record.id}`, { pluginId: record.id })
    return { ok: true, plugin: this.#publicRecord(record) }
  }

  getConfig(id) {
    const record = this.records.get(String(id || ''))
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${id} 不存在` }
    const secretKeys = Array.isArray(record.manifest?.configSecretKeys) ? record.manifest.configSecretKeys : []
    return {
      ok: true,
      pluginId: record.id,
      botId: record.botId || this.botId,
      config: redactConfig(record.config || {}, secretKeys),
      secretKeys,
      redacted: secretKeys.length > 0,
    }
  }

  async setConfig(id, config = {}) {
    const record = this.records.get(String(id || ''))
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${id} 不存在` }
    if (!config || typeof config !== 'object' || Array.isArray(config)) {
      return { ok: false, status: 'invalid_config', error: '插件配置必须是 JSON 对象' }
    }

    const secretKeys = Array.isArray(record.manifest?.configSecretKeys) ? record.manifest.configSecretKeys : []
    const oldConfig = structuredClone(record.config || {})
    const next = mergeSecretValues(oldConfig, config, secretKeys)
    const configErrors = validateConfig(next, record.manifest?.configSchema, 'config')
    if (configErrors.length) {
      return { ok: false, status: 'invalid_config', error: '插件配置不符合 configSchema', errors: configErrors }
    }

    const configFile = join(record.pluginDir, 'config.json')
    const backupFile = join(record.pluginDir, `.config-backup-${randomUUID()}`)
    const tempFile = join(record.pluginDir, `.config-tmp-${randomUUID()}`)
    const hadConfig = existsSync(configFile)
    const wasActive = record.enabled && record.status === 'active'

    if (hadConfig) {
      try {
        copyFileSync(configFile, backupFile)
      } catch (err) {
        return { ok: false, status: 'config_write_failed', error: `配置备份失败：${err.message}` }
      }
    }

    try {
      writeFileSync(tempFile, `${JSON.stringify(next, null, 2)}\n`)
      renameSync(tempFile, configFile)
    } catch (err) {
      rmSync(tempFile, { force: true })
      rmSync(backupFile, { force: true })
      return { ok: false, status: 'config_write_failed', error: `配置写入失败：${err.message}` }
    }
    record.config = next

    if (wasActive) {
      await this.disable(record.id)
      const started = await this.enable(record.id, { quiet: true })
      if (!started.ok) {
        await this.disable(record.id)
        if (hadConfig && existsSync(backupFile)) copyFileSync(backupFile, configFile)
        else rmSync(configFile, { force: true })
        record.config = oldConfig
        rmSync(backupFile, { force: true })
        const recovered = await this.enable(record.id, { quiet: true })
        const reason = started.error || '插件启动失败'
        this.log('warn', `插件配置回滚 · ${record.id} · ${reason}`, { pluginId: record.id })
        return {
          ok: false,
          status: 'config_apply_failed',
          error: `新配置无法启动：${reason}`,
          rolledBack: true,
          recovered: recovered.ok,
          plugin: this.#publicRecord(record),
        }
      }
      rmSync(backupFile, { force: true })
      return { ok: true, plugin: this.#publicRecord(record), restarted: true }
    }

    rmSync(backupFile, { force: true })
    return { ok: true, plugin: this.#publicRecord(record), restarted: false }
  }

  async uninstall(id) {
    const record = this.records.get(String(id || ''))
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${id} 不存在` }
    const snapshot = this.#publicRecord(record)
    const host = this.hosts.get(record.id)
    if (host) await host.stop()
    this.hosts.delete(record.id)
    try {
      rmSync(record.pluginDir, { recursive: true, force: true })
    } catch (err) {
      return { ok: false, status: 'remove_failed', error: `插件目录删除失败：${err.message}` }
    }
    this.records.delete(record.id)
    this.#saveEnabled()
    this.log('info', `插件卸载 · ${record.id}`, { pluginId: record.id })
    return { ok: true, status: 'uninstalled', plugin: snapshot }
  }

  async invoke(id, toolId, args = {}, { approved = false } = {}) {
    const record = this.records.get(String(id || ''))
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${id} 不存在` }
    if (!record.enabled || record.status !== 'active') {
      return { ok: false, status: 'not_active', error: `插件 ${id} 未启用` }
    }
    const tool = record.tools.find((item) => item.id === String(toolId || ''))
    if (!tool) return { ok: false, status: 'tool_not_found', error: `插件没有工具 ${toolId}` }
    if (tool.risk !== 'read' && !approved) {
      return {
        ok: false,
        status: 'needs_approval',
        requiresApproval: true,
        tool,
        error: `工具 ${tool.id} 风险为 ${tool.risk}，需要显式审批`,
      }
    }
    const host = this.hosts.get(record.id)
    if (!host) return { ok: false, status: 'not_active', error: `插件 ${id} 没有宿主实例` }
    const result = await host.invoke(tool.id, args)
    if (!result.ok) {
      record.lastError = result.error || '工具调用失败'
      return { ok: false, status: result.status || 'error', error: result.error, pluginId: record.id, tool }
    }
    return { ok: true, status: 'ok', result: result.result, durationMs: result.durationMs || 0, pluginId: record.id, tool }
  }

  async callHook(stage, event = {}, { pluginId = '', pluginIds = null } = {}) {
    const scoped = Array.isArray(pluginIds) ? new Set(pluginIds.map(String)) : null
    const records = [...this.records.values()].filter((record) => {
      if (!record.enabled || record.status !== 'active') return false
      if (pluginId && record.id !== pluginId) return false
      if (scoped && !scoped.has(record.id)) return false
      return record.provides.some((item) => item.type === 'hook' && (item.id === stage || item.id === `message.${stage}`))
    })
    const results = []
    // 钩子按插件顺序串行传递事件：后一个插件必须看到前一个插件的改写结果，
    // 否则多个 afterReply 插件会互相覆盖，最后安装的插件总是赢。
    let currentEvent = event && typeof event === 'object' ? { ...event } : {}
    for (const record of records) {
      const host = this.hosts.get(record.id)
      if (!host) continue
      const result = await host.callHook(stage, currentEvent)
      const nextEvent = result.result?.event && typeof result.result.event === 'object'
        ? result.result.event
        : currentEvent
      currentEvent = nextEvent
      results.push({
        pluginId: record.id,
        ok: result.ok,
        status: result.status,
        blocked: Boolean(result.result?.blocked),
        reason: result.result?.reason || '',
        event: nextEvent,
      })
    }
    return results
  }

  health(id) {
    const record = this.records.get(String(id || ''))
    if (!record) return { ok: false, status: 'not_found', error: `插件 ${id} 不存在` }
    const host = this.hosts.get(record.id)
    return host ? host.health() : { ok: false, pluginId: record.id, status: record.status, tools: [] }
  }

  capabilities() {
    const list = []
    for (const record of this.records.values()) {
      if (!record.enabled || record.status !== 'active') continue
      for (const tool of record.tools) {
        list.push({
          id: tool.id,
          kind: 'tool',
          label: tool.label,
          provider: `plugin:${record.id}`,
          pluginVersion: record.version,
          risk: tool.risk,
          approval: tool.risk !== 'read',
          schema: tool.schema,
        })
      }
    }
    return list
  }

  resolveCapability(capabilityId, provider = '') {
    const id = String(capabilityId || '')
    const providerId = String(provider || '').replace(/^plugin:/, '')
    const candidates = []
    for (const record of this.records.values()) {
      if (record.status === 'invalid') continue
      if (providerId && record.id !== providerId) continue
      for (const tool of record.tools) {
        if (tool.id !== id) continue
        candidates.push({
          capabilityId: id,
          provider: `plugin:${record.id}`,
          pluginVersion: record.version,
          enabled: record.enabled,
          risk: tool.risk,
          tool,
        })
      }
    }
    if (!candidates.length) return { ok: false, error: 'capability_not_found', candidates: [] }
    if (candidates.length > 1) return { ok: false, error: 'ambiguous_provider', candidates }
    const candidate = candidates[0]
    if (!candidate.enabled) return { ok: false, error: 'provider_disabled', candidates }
    return { ok: true, ...candidate }
  }

  async stopAll() {
    await Promise.all([...this.hosts.values()].map((host) => host.stop()))
    this.hosts.clear()
  }

  #scanInstalled() {
    this.records.clear()
    if (!existsSync(this.installedDir)) return
    for (const entry of readdirSync(this.installedDir, { withFileTypes: true })) {
      if (!entry.isDirectory() || entry.name.startsWith('.')) continue
      const record = this.#loadRecord(join(this.installedDir, entry.name), entry.name)
      if (record) this.records.set(record.id, record)
    }
  }

  #loadRecord(pluginDir, fallbackId) {
    const read = readPluginManifest(pluginDir)
    if (!read.ok) {
      this.log('warn', `插件 ${fallbackId} 跳过 · ${read.error}`, { pluginId: fallbackId })
      return null
    }
    const validation = validatePluginManifest(read.raw, { runtimeVersion: this.runtimeVersion })
    if (!validation.ok) {
      this.log('warn', `插件 ${fallbackId} 校验失败 · ${validation.errors.join('；')}`, { pluginId: fallbackId })
      const manifest = validation.manifest || { id: fallbackId, name: fallbackId, version: '', entry: '', permissions: [], provides: [] }
      return {
        ...this.#publicManifest(manifest, pluginDir),
        pluginDir,
        manifest,
        enabled: false,
        status: 'invalid',
        lastError: validation.errors.join('；'),
        tools: [],
        config: {},
      }
    }
    const signature = verifyPluginSignature(read.raw, this.trustedKeys)
    const integrity = verifyPluginIntegrity(pluginDir, validation.manifest)
    const integrityStatus = validation.manifest.integrity ? (integrity.ok ? 'verified' : 'invalid') : 'unverified'
    if (signature.status === 'invalid' || signature.status === 'untrusted') {
      return {
        ...this.#publicManifest(validation.manifest, pluginDir),
        pluginDir,
        manifest: validation.manifest,
        enabled: false,
        status: 'invalid',
        lastError: signature.error,
        signatureStatus: signature.status,
        integrityStatus,
        botId: this.botId,
        tools: [],
        config: {},
      }
    }
    if (validation.manifest.integrity && !integrity.ok) {
      return {
        ...this.#publicManifest(validation.manifest, pluginDir),
        pluginDir,
        manifest: validation.manifest,
        enabled: false,
        status: 'invalid',
        lastError: `插件代码哈希校验失败：${integrity.errors.join('；')}`,
        signatureStatus: signature.status,
        integrityStatus: 'invalid',
        botId: this.botId,
        tools: [],
        config: {},
      }
    }
    const config = this.#loadConfig(pluginDir, validation.manifest.defaultConfig)
    return {
      ...this.#publicManifest(validation.manifest, pluginDir),
      pluginDir,
      manifest: validation.manifest,
      enabled: false,
      status: 'installed',
      lastError: '',
      signatureStatus: signature.status,
      integrityStatus,
      botId: this.botId,
      tools: [],
      config,
    }
  }

  #publicManifest(manifest, pluginDir) {
    let installedAt = ''
    try {
      installedAt = statSync(pluginDir).mtime.toISOString()
    } catch {
      installedAt = ''
    }
    return {
      id: manifest.id,
      name: manifest.name,
      version: manifest.version,
      description: manifest.description || '',
      kind: manifest.kind || 'bundle',
      entry: manifest.entry,
      permissions: manifest.permissions || [],
      provides: manifest.provides || [],
      signature: manifest.signature || '',
      scope: this.scope,
      installedAt,
    }
  }

  #publicRecord(record) {
    return {
      id: record.id,
      name: record.name,
      version: record.version,
      description: record.description,
      kind: record.kind,
      entry: record.entry,
      permissions: record.permissions,
      provides: record.provides,
      signature: record.signature,
      signatureStatus: record.signatureStatus || 'unsigned',
      integrityStatus: record.integrityStatus || 'unverified',
      scope: record.scope,
      botId: record.botId || this.botId,
      installedAt: record.installedAt,
      enabled: record.enabled,
      status: record.status,
      lastError: record.lastError,
      tools: record.tools,
    }
  }

  #loadConfig(pluginDir, defaults = {}) {
    let fileConfig = {}
    const file = join(pluginDir, 'config.json')
    if (existsSync(file)) {
      try {
        const parsed = JSON.parse(readFileSync(file, 'utf8'))
        if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) fileConfig = parsed
      } catch (err) {
        this.log('warn', `插件配置解析失败 · ${pluginDir} · ${err.message}`)
      }
    }
    return { ...(defaults || {}), ...fileConfig }
  }

  #readEnabled() {
    if (!existsSync(this.enabledFile)) return []
    try {
      const parsed = JSON.parse(readFileSync(this.enabledFile, 'utf8'))
      return Array.isArray(parsed) ? parsed.map(String) : []
    } catch {
      return []
    }
  }

  #saveEnabled() {
    const enabled = [...this.records.values()].filter((record) => record.enabled).map((record) => record.id)
    writeFileSync(this.enabledFile, `${JSON.stringify(enabled, null, 2)}\n`)
  }
}
