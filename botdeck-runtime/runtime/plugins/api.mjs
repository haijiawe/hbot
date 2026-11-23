/**
 * 插件 HTTP API。
 *
 * 插件按 Bot 作用域安装：写操作都必须带 botId；
 * 读取不传 botId 时返回所有 Bot 的聚合结果。
 */
export function createPluginApi({ registry, onUninstall = null } = {}) {
  if (!registry) throw new Error('createPluginApi 需要 registry')

  const handleApi = async function handleApi({ url, req, res, send, readJson }) {
    const path = url.pathname
    if (!path.startsWith('/api/plugins')) return false
    const queryBotId = String(url.searchParams.get('botId') || '').trim()
    const requireBotId = (body) => String(body?.botId || queryBotId || '').trim()

    if (path === '/api/plugins' && req.method === 'GET') {
      if (queryBotId) {
        if (!registry.validBotId(queryBotId)) return send(400, { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' })
        const [plugins, catalog, capabilities] = await Promise.all([
          registry.list().filter((plugin) => plugin.botId === queryBotId),
          registry.catalog(queryBotId),
          registry.capabilities(queryBotId),
        ])
        send(200, { ok: true, botId: queryBotId, plugins, catalog, capabilities })
        return true
      }
      const [catalog, capabilities] = await Promise.all([registry.catalogAll(), registry.capabilitiesAll()])
      send(200, { ok: true, plugins: registry.list(), catalog, capabilities })
      return true
    }

    if (path === '/api/plugins/capabilities' && req.method === 'GET') {
      if (queryBotId) {
        if (!registry.validBotId(queryBotId)) return send(400, { ok: false, status: 'invalid_bot', error: 'Bot id 不合法' })
        send(200, { ok: true, botId: queryBotId, capabilities: await registry.capabilities(queryBotId) })
        return true
      }
      send(200, { ok: true, capabilities: await registry.capabilitiesAll() })
      return true
    }

    if (path === '/api/plugins/install' && req.method === 'POST') {
      const body = await readJson(req)
      const botId = requireBotId(body)
      if (!botId) return send(400, { ok: false, status: 'bot_required', error: '安装 Bot 插件必须指定 botId' })
      if (!registry.canInstallBot(botId)) {
        return send(409, { ok: false, status: 'bot_manifest_required', error: 'Bot 尚未声明 manifest，不能安装插件' })
      }
      const result = await registry.install(botId, String(body.id || ''), { enable: body.enable !== false })
      const code = result.ok ? 201 : result.status === 'already_installed' ? 409 : result.status === 'invalid_bot' ? 400 : 400
      send(code, result)
      return true
    }

    const upgrade = path.match(/^\/api\/plugins\/([^/]+)\/upgrade$/)
    if (upgrade && req.method === 'POST') {
      const body = await readJson(req)
      const botId = requireBotId(body)
      if (!botId) return send(400, { ok: false, status: 'bot_required', error: '升级 Bot 插件必须指定 botId' })
      const result = await registry.upgrade(botId, decodeURIComponent(upgrade[1]), { enable: body.enable !== false })
      send(result.ok ? 200 : result.status === 'not_found' ? 404 : 409, result)
      return true
    }

    const control = path.match(/^\/api\/plugins\/([^/]+)\/(enable|disable)$/)
    if (control && req.method === 'POST') {
      const body = await readJson(req)
      const botId = requireBotId(body)
      if (!botId) return send(400, { ok: false, status: 'bot_required', error: '启停 Bot 插件必须指定 botId' })
      const id = decodeURIComponent(control[1])
      const result = control[2] === 'enable' ? await registry.enable(botId, id) : await registry.disable(botId, id)
      send(result.ok ? 200 : result.status === 'not_found' ? 404 : 400, result)
      return true
    }

    const configRoute = path.match(/^\/api\/plugins\/([^/]+)\/config$/)
    if (configRoute && (req.method === 'GET' || req.method === 'PUT')) {
      const id = decodeURIComponent(configRoute[1])
      const body = req.method === 'PUT' ? await readJson(req) : {}
      const botId = requireBotId(body)
      if (!botId) return send(400, { ok: false, status: 'bot_required', error: '读取或保存 Bot 插件配置必须指定 botId' })
      if (req.method === 'GET') {
        const result = await registry.getConfig(botId, id)
        send(result.ok ? 200 : result.status === 'not_found' ? 404 : 400, result)
        return true
      }
      if (!body.config || typeof body.config !== 'object' || Array.isArray(body.config)) {
        return send(400, { ok: false, status: 'invalid_config', error: 'config 必须是 JSON 对象' })
      }
      const result = await registry.setConfig(botId, id, body.config)
      send(result.ok ? 200 : result.status === 'not_found' ? 404 : 400, result)
      return true
    }

    const uninstall = path.match(/^\/api\/plugins\/([^/]+)\/uninstall$/)
    if (uninstall && req.method === 'POST') {
      const body = await readJson(req)
      const botId = requireBotId(body)
      if (!botId) return send(400, { ok: false, status: 'bot_required', error: '卸载 Bot 插件必须指定 botId' })
      const id = decodeURIComponent(uninstall[1])
      const result = await registry.uninstall(botId, id)
      if (result.ok && typeof onUninstall === 'function') {
        try {
          const cleanup = await onUninstall(botId, id)
          if (cleanup && cleanup.ok === false) result.warning = cleanup.error || 'Bot manifest 清理失败'
        } catch (err) {
          result.warning = `Bot manifest 清理失败：${err.message}`
        }
      }
      send(result.ok ? 200 : result.status === 'not_found' ? 404 : 400, result)
      return true
    }

    const health = path.match(/^\/api\/plugins\/([^/]+)\/health$/)
    if (health && req.method === 'GET') {
      if (!queryBotId) return send(400, { ok: false, status: 'bot_required', error: '读取 Bot 插件健康状态必须指定 botId' })
      const result = await registry.health(queryBotId, decodeURIComponent(health[1]))
      send(result.ok ? 200 : 404, result)
      return true
    }

    const invoke = path.match(/^\/api\/plugins\/([^/]+)\/tools\/([^/]+)\/invoke$/)
    if (invoke && req.method === 'POST') {
      const body = await readJson(req)
      const botId = requireBotId(body)
      if (!botId) return send(400, { ok: false, status: 'bot_required', error: '调用 Bot 插件工具必须指定 botId' })
      const pluginId = decodeURIComponent(invoke[1])
      const toolId = decodeURIComponent(invoke[2])
      const result = await registry.invoke(botId, pluginId, toolId, body.args || {}, { approved: body.approved === true })
      const code =
        result.ok ? 200 :
        result.status === 'needs_approval' ? 409 :
        result.status === 'not_active' ? 409 :
        result.status === 'not_found' || result.status === 'tool_not_found' ? 404 :
        400
      send(code, result)
      return true
    }

    const detail = path.match(/^\/api\/plugins\/([^/]+)$/)
    if (detail && req.method === 'GET') {
      const id = decodeURIComponent(detail[1])
      const plugins = queryBotId ? registry.list().filter((item) => item.botId === queryBotId) : registry.list()
      const plugin = plugins.find((item) => item.id === id)
      if (!plugin) {
        send(404, { ok: false, error: `插件 ${id} 不存在` })
        return true
      }
      send(200, { ok: true, plugin })
      return true
    }

    send(404, { ok: false, error: 'not found' })
    return true
  }

  return { handleApi }
}
