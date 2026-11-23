/**
 * Bot manifest 与能力绑定。
 *
 * 约定：
 * - Bot 只声明能力 ID 与 provider，不直接引用插件代码。
 * - provider 为 `plugin:<id>` 时，必须能在当前运行时的插件注册表中解析到。
 * - manifest 里的 `plugins` 是版本锁与启用声明；插件目录本身仍是运行面安装状态。
 * - 没有 manifest 的旧 Bot 按 legacy 处理，不绑定任何插件，现有行为不变。
 */

const BOT_ID_RE = /^[a-z][a-z0-9-]{1,39}$/
const PLUGIN_ID_RE = /^[a-z][a-z0-9-]{1,39}$/
const PROVIDER_RE = /^(builtin|platform|mcp|plugin:[a-z][a-z0-9-]{1,39})$/

const isObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value)

export function validateBotManifest(input) {
  if (input === undefined || input === null) {
    return { ok: true, legacy: true, errors: [], manifest: null }
  }
  if (!isObject(input)) {
    return { ok: false, legacy: false, errors: ['manifest 必须是对象'], manifest: null }
  }

  const errors = []
  const manifest = {
    schemaVersion: input.schemaVersion || '',
    id: String(input.id || '').trim(),
    name: String(input.name || '').trim(),
    capabilities: Array.isArray(input.capabilities) ? input.capabilities : [],
    plugins: Array.isArray(input.plugins) ? input.plugins : [],
  }

  if (manifest.schemaVersion !== 'botdeck/v1') errors.push('schemaVersion 必须是 botdeck/v1')
  if (!BOT_ID_RE.test(manifest.id)) errors.push('manifest.id 不合法')
  if (!Array.isArray(input.capabilities)) errors.push('capabilities 必须是数组')
  if (!Array.isArray(input.plugins)) errors.push('plugins 必须是数组')

  const capabilityIds = new Set()
  manifest.capabilities = manifest.capabilities.map((capability, index) => {
    if (!isObject(capability)) {
      errors.push(`capabilities[${index}] 必须是对象`)
      return { id: '', provider: '', config: {} }
    }
    const id = String(capability.id || '').trim()
    const provider = String(capability.provider || '').trim()
    if (!id) errors.push(`capabilities[${index}].id 不能为空`)
    if (capabilityIds.has(id)) errors.push(`能力 ${id || index} 重复声明`)
    if (id) capabilityIds.add(id)
    if (!PROVIDER_RE.test(provider)) {
      errors.push(`能力 ${id || index} 的 provider 不合法：${provider || '(空)'}`)
    }
    const config = isObject(capability.config) ? capability.config : {}
    return { id, provider, config }
  })

  const pluginIds = new Set()
  manifest.plugins = manifest.plugins.map((plugin, index) => {
    if (!isObject(plugin)) {
      errors.push(`plugins[${index}] 必须是对象`)
      return { id: '', version: '', enabled: true }
    }
    const id = String(plugin.id || '').trim()
    if (!PLUGIN_ID_RE.test(id)) errors.push(`plugins[${index}].id 不合法`)
    if (pluginIds.has(id)) errors.push(`插件 ${id || index} 重复声明`)
    if (id) pluginIds.add(id)
    return {
      id,
      version: String(plugin.version || '').trim(),
      enabled: plugin.enabled !== false,
    }
  })

  return { ok: errors.length === 0, legacy: false, errors, manifest }
}

/**
 * 解析一个 Bot 的能力绑定。
 * @param {{ manifest?: object, registry: import('./plugins/registry.mjs').PluginRegistry }} input
 */
export function resolveBotBindings({ manifest: rawManifest, registry } = {}) {
  const validation = validateBotManifest(rawManifest)
  if (!validation.ok) {
    return {
      ok: false,
      legacy: false,
      errors: validation.errors,
      pluginIds: [],
      plugins: [],
      capabilities: [],
    }
  }
  if (validation.legacy) {
    return { ok: true, legacy: true, errors: [], pluginIds: [], plugins: [], capabilities: [] }
  }

  if (!registry || typeof registry.list !== 'function') {
    return {
      ok: false,
      legacy: false,
      errors: ['插件注册表不可用'],
      pluginIds: [],
      plugins: [],
      capabilities: [],
      manifest: validation.manifest,
    }
  }

  const errors = []
  const installed = new Map(registry.list().map((plugin) => [plugin.id, plugin]))
  const pluginIds = new Set()
  const switchedOff = new Set()
  const plugins = validation.manifest.plugins.map((plugin) => {
    const record = installed.get(plugin.id)
    if (!record) {
      errors.push(`插件 ${plugin.id} 未安装`)
      return { ...plugin, available: false, reason: 'not_installed' }
    }
    if (plugin.version && record.version !== plugin.version) {
      errors.push(`插件 ${plugin.id} 版本不匹配：声明 ${plugin.version}，实际 ${record.version}`)
      return { ...plugin, available: false, reason: 'version_mismatch', actualVersion: record.version }
    }
    if (!plugin.enabled) {
      switchedOff.add(plugin.id)
      return { ...plugin, available: false, reason: 'disabled_in_manifest' }
    }
    if (!record.enabled || record.status !== 'active') {
      // 用户主动停用是软关闭：Bot 继续按已有能力运行，只跳过该插件的钩子与工具。
      if (record.status === 'disabled' || record.enabled === false) {
        switchedOff.add(plugin.id)
        return { ...plugin, available: false, reason: 'disabled' }
      }
      errors.push(`插件 ${plugin.id} 未启用`)
      return { ...plugin, available: false, reason: record.status || 'disabled' }
    }
    pluginIds.add(plugin.id)
    return { ...plugin, available: true, actualVersion: record.version }
  })

  const capabilities = []
  for (const capability of validation.manifest.capabilities) {
    if (!capability.provider.startsWith('plugin:')) {
      capabilities.push({
        id: capability.id,
        provider: capability.provider,
        config: capability.config,
        available: true,
        kind: 'declared',
      })
      continue
    }
    const pluginId = capability.provider.slice('plugin:'.length)
    if (!pluginIds.has(pluginId)) {
      if (switchedOff.has(pluginId)) {
        capabilities.push({
          id: capability.id,
          provider: capability.provider,
          config: capability.config,
          available: false,
          kind: 'tool',
          reason: 'provider_disabled',
        })
        continue
      }
      // 兼容“能力里写了 provider，但 plugins 只写了安装声明”的情况：仍按插件可用性解析。
      const record = installed.get(pluginId)
      if (!record) {
        errors.push(`能力 ${capability.id} 的 provider ${capability.provider} 不可用`)
        capabilities.push({
          id: capability.id,
          provider: capability.provider,
          config: capability.config,
          available: false,
          kind: 'tool',
          reason: 'provider_unavailable',
        })
        continue
      }
      if (!record.enabled || record.status !== 'active') {
        // 与 plugins 声明一致：用户主动停用不阻断 Bot，能力标记为不可用即可。
        if (record.status === 'disabled' || record.enabled === false) {
          capabilities.push({
            id: capability.id,
            provider: capability.provider,
            config: capability.config,
            available: false,
            kind: 'tool',
            reason: 'provider_disabled',
          })
          continue
        }
        errors.push(`能力 ${capability.id} 的 provider ${capability.provider} 不可用`)
        capabilities.push({
          id: capability.id,
          provider: capability.provider,
          config: capability.config,
          available: false,
          kind: 'tool',
          reason: 'provider_unavailable',
        })
        continue
      }
      pluginIds.add(pluginId)
    }
    const resolved = registry.resolveCapability(capability.id, capability.provider)
    if (!resolved.ok) {
      const message = resolved.error === 'ambiguous_provider'
        ? `能力 ${capability.id} 有多个 provider，必须显式指定`
        : resolved.error === 'provider_disabled'
          ? `能力 ${capability.id} 的 provider ${capability.provider} 未启用`
          : `能力 ${capability.id} 未在插件 ${pluginId} 中注册`
      errors.push(message)
      capabilities.push({
        id: capability.id,
        provider: capability.provider,
        config: capability.config,
        available: false,
        kind: 'tool',
        reason: resolved.error || 'capability_not_found',
      })
      continue
    }
    capabilities.push({
      id: capability.id,
      provider: resolved.provider,
      config: capability.config,
      available: true,
      kind: 'tool',
      risk: resolved.risk,
      approval: resolved.risk !== 'read',
      schema: resolved.tool.schema,
    })
  }

  return {
    ok: errors.length === 0,
    legacy: false,
    errors,
    manifest: validation.manifest,
    pluginIds: [...pluginIds],
    plugins,
    capabilities,
  }
}
