import { useEffect, useMemo, useState } from 'react'
import { BotManifestModal } from './BotManifestModal'
import { PluginConfigModal } from './PluginConfigModal'
import { PluginToolModal } from './PluginToolModal'
import { Icon } from './Icon'
import { useStore } from '../store'
import { fetchPlugins, installPlugin, setPluginEnabled } from '../studioApi'
import type { Bot, PluginCatalogItem, PluginRecord } from '../types'

const PLUGIN_STATUS: Record<string, { label: string; tone: string }> = {
  active: { label: '运行中', tone: 'pass' },
  disabled: { label: '已停用', tone: 'wait' },
  installed: { label: '未启用', tone: 'wait' },
  error: { label: '异常', tone: 'fail' },
  invalid: { label: '配置错误', tone: 'fail' },
}

const pluginIcon = (kind: string) => (kind === 'tool' ? 'terminal' : kind === 'hook' ? 'key' : 'extensions')

function pluginStatus(plugin: PluginRecord) {
  return PLUGIN_STATUS[plugin.status] || { label: plugin.status || '未知', tone: 'wait' }
}

function signatureText(plugin: PluginRecord) {
  if (plugin.signatureStatus === 'verified') return '已验签'
  if (plugin.signatureStatus === 'invalid') return '签名无效'
  if (plugin.signatureStatus === 'untrusted') return '签名无信任根'
  return plugin.signature ? '已签名，未验签' : '未签名'
}

function integrityText(plugin: PluginRecord) {
  if (plugin.integrityStatus === 'verified') return '代码哈希已校验'
  if (plugin.integrityStatus === 'invalid') return '代码哈希异常'
  return ''
}

export function BotPluginsPanel({ bot }: { bot: Bot }) {
  const notify = useStore((s) => s.notify)
  const refreshBots = useStore((s) => s.refresh)
  const [plugins, setPlugins] = useState<PluginRecord[]>([])
  const [catalog, setCatalog] = useState<PluginCatalogItem[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  const [query, setQuery] = useState('')
  const [state, setState] = useState<'all' | 'on' | 'off'>('all')
  const [marketOpen, setMarketOpen] = useState(false)
  const [manifestOpen, setManifestOpen] = useState(false)
  const [configPlugin, setConfigPlugin] = useState<PluginRecord | null>(null)
  const [toolPlugin, setToolPlugin] = useState<PluginRecord | null>(null)

  const manifestReady = Boolean(bot.manifest)

  useEffect(() => {
    let alive = true
    if (!manifestReady) {
      setPlugins([])
      setCatalog([])
      setLoading(false)
      setError('')
      return () => { alive = false }
    }
    setLoading(true)
    fetchPlugins(bot.id)
      .then((res) => {
        if (!alive) return
        setPlugins(res.plugins)
        setCatalog(res.catalog)
        setError('')
      })
      .catch((err: Error) => {
        if (!alive) return
        setPlugins([])
        setCatalog([])
        setError(err.message || '插件目录不可达')
      })
      .finally(() => alive && setLoading(false))
    return () => { alive = false }
  }, [bot.id, manifestReady])

  async function refresh() {
    setLoading(true)
    try {
      const res = await fetchPlugins(bot.id)
      setPlugins(res.plugins)
      setCatalog(res.catalog)
      setError('')
    } catch (err) {
      setPlugins([])
      setCatalog([])
      setError(err instanceof Error ? err.message : '插件目录不可达')
    } finally {
      setLoading(false)
    }
  }

  const visible = useMemo(() => plugins.filter((plugin) => {
    if (state === 'on' && !plugin.enabled) return false
    if (state === 'off' && plugin.enabled) return false
    const q = query.trim().toLowerCase()
    if (!q) return true
    return `${plugin.name} ${plugin.description} ${plugin.provides.map((x) => `${x.id} ${x.label}`).join(' ')} ${plugin.permissions.join(' ')}`.toLowerCase().includes(q)
  }), [plugins, query, state])
  const enabled = plugins.filter((plugin) => plugin.enabled).length

  async function togglePlugin(plugin: PluginRecord) {
    try {
      await setPluginEnabled(plugin.id, !plugin.enabled, bot.id)
      await refresh()
      notify(`已${plugin.enabled ? '停用' : '启用'}「${plugin.name}」 · ${bot.id}`)
    } catch (err) {
      notify(err instanceof Error ? err.message : `切换「${plugin.name}」失败`)
    }
  }

  async function installCatalogPlugin(item: PluginCatalogItem) {
    setMarketOpen(false)
    try {
      const res = await installPlugin(item.id, bot.id)
      await refresh()
      notify(res.warning ? `已安装「${item.name}」到 ${bot.id}，但启动失败：${res.warning}` : `已安装并启用「${item.name}」 · ${bot.id}`)
    } catch (err) {
      notify(err instanceof Error ? err.message : `安装「${item.name}」失败`)
    }
  }


  if (!manifestReady) {
    return (
      <>
        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">该 Bot 还没有 Bot manifest</div>
              <div className="panel-sub">Bot 插件必须在 Bot manifest 里声明能力与插件后才能安装；没有 manifest 时先创建，再回到这里安装。</div>
            </div>
            <div className="ext-actions">
              <button className="btn btn--primary btn--sm" onClick={() => setManifestOpen(true)}>
                <Icon name="code" size={12} /> 创建 Bot manifest
              </button>
            </div>
          </div>
          <div className="form-note">
            这避免“插件装上了但没有能力契约”的假绑定。先声明 `capabilities` 与 `plugins`，再回到这里安装插件。
          </div>
        </div>
        {manifestOpen && <BotManifestModal bot={bot} onClose={() => setManifestOpen(false)} />}
      </>
    )
  }

  return (
    <>
      <div className="ext-sum">
        <span>Bot 插件目录：runtime/plugins/installed/{bot.id}</span>
        <span>·</span>
        <span>只影响当前 Bot</span>
        <div className="spacer" />
        <span><span className="dot dot--online" /> {enabled} 个已启用</span>
      </div>

      <div className="toolbar toolbar--wrap">
        <button className="filter" data-active={state === 'all'} onClick={() => setState('all')}>全部 <b>{plugins.length}</b></button>
        <button className="filter" data-active={state === 'on'} onClick={() => setState('on')}>已启用 <b>{enabled}</b></button>
        <button className="filter" data-active={state === 'off'} onClick={() => setState('off')}>未启用 <b>{plugins.length - enabled}</b></button>
        <div className="spacer" />
        <label className="table-search">
          <Icon name="search" size={12} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="搜索当前 Bot 的插件 / 能力" aria-label="搜索当前 Bot 的插件" />
        </label>
        <button className="btn btn--sm" onClick={() => setManifestOpen(true)}>
          <Icon name="code" size={12} />
          Manifest
        </button>
        <button className="btn btn--sm btn--primary" onClick={() => setMarketOpen(true)}>
          <Icon name="extensions" size={12} />
          安装插件
        </button>
      </div>

      {loading && <div className="panel card"><div className="panel-sub">正在读取 /api/plugins?botId={bot.id}…</div></div>}
      {!loading && error && (
        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">插件目录不可达</div>
              <div className="panel-sub">{error}。启动运行层后这里会显示当前 Bot 的真实插件。</div>
            </div>
          </div>
        </div>
      )}

      <div className="ext-list">
        {visible.map((plugin) => {
          const status = pluginStatus(plugin)
          const declared = bot.manifest?.plugins?.find((item) => item.id === plugin.id && item.enabled !== false)
          return (
            <div key={plugin.id} className="ext card">
              <span className="ext-icon"><Icon name={pluginIcon(plugin.kind)} /></span>
              <div className="ext-body">
                <div className="ext-title">
                  {plugin.name}
                  <span className="chip">{plugin.version}</span>
                  <span className="ext-on" data-tone={status.tone}>{status.label}</span>
                </div>
                <div className="ext-desc">{plugin.description || '未填写说明'}</div>
                <div className="ext-meta">
                  <span>{plugin.kind} · {plugin.provides.length} 项能力</span>
                  <span>·</span>
                  <span className="mono">{plugin.permissions.join(' · ') || '无权限声明'}</span>
                </div>
                <div className="ext-meta">
                  <span>{signatureText(plugin)}</span>
                  {integrityText(plugin) && (
                    <>
                      <span>·</span>
                      <span className={plugin.integrityStatus === 'invalid' ? 'ext-error' : ''}>{integrityText(plugin)}</span>
                    </>
                  )}
                  <span>·</span>
                  <span>Bot {plugin.botId || bot.id}</span>
                  {plugin.lastError && <><span>·</span><span className="ext-error">{plugin.lastError}</span></>}
                </div>
                <div className="ext-meta">
                  {declared
                    ? <span className="ext-bound">manifest 已声明{declared.version ? ` ${declared.version}` : ''}</span>
                    : <span className="ext-unbound">manifest 未声明，安装后不会生效</span>}
                </div>
                {plugin.tools.length > 0 && (
                  <div className="ability-tool-params">
                    {plugin.tools.map((tool) => (
                      <span key={tool.id} className="ability-param">
                        {tool.id}<i>{tool.risk}</i>
                      </span>
                    ))}
                  </div>
                )}
              </div>
              <div className="ext-actions">
                <button className="btn btn--sm" onClick={() => setConfigPlugin(plugin)}>
                  <Icon name="settings" size={11} />
                  设置
                </button>
                {plugin.tools.length > 0 && (
                  <button className="btn btn--sm" onClick={() => setToolPlugin(plugin)}>
                    <Icon name="send" size={11} />
                    试运行
                  </button>
                )}
                <button
                  className="switch"
                  type="button"
                  data-on={plugin.enabled}
                  role="switch"
                  aria-checked={plugin.enabled}
                  aria-label={`${plugin.name} 开关`}
                  onClick={() => togglePlugin(plugin)}
                />
              </div>
            </div>
          )
        })}
        {!loading && !error && !visible.length && (
          <div className="card ext-empty">
            <Icon name="extensions" size={18} />
            <b>{plugins.length ? '没有匹配的 Bot 插件' : '还没有安装 Bot 插件'}</b>
            <span>{plugins.length ? '换个关键词，或切换到「全部」。' : `从 catalog 安装一个示例插件到 ${bot.id}，只影响这个 Bot。`}</span>
            <button className="btn btn--sm" onClick={() => { setQuery(''); setState('all'); setMarketOpen(true) }}>
              {plugins.length ? '清空筛选' : '安装插件'}
            </button>
          </div>
        )}
      </div>

      <div className="panel card">
        <div className="panel-head">
          <div>
            <div className="panel-title">安装边界</div>
            <div className="panel-sub">插件是能力提供者，不是第二种能力</div>
          </div>
        </div>
        <div className="form-note" style={{ lineHeight: 1.9 }}>
          目录：插件只复制到 `runtime/plugins/installed/{bot.id}/`，不写其他 Bot。<br />
          生效：安装后仍需当前 Bot 的 manifest 声明对应插件与能力，否则不会进入能力解析。<br />
          隔离：每个 Bot 的插件各自一个 worker；停用、配置与调用互不影响。开关只跳过该插件，Bot 仍按原有能力回复。<br />
          安全：未签名插件只允许本地开发；生产环境要签名、权限审核和版本锁。<br />
          管理：manifest 编辑会重新解析当前 Bot 的绑定；配置保存会重启当前 Bot 的 worker；卸载只删除当前 Bot 的插件目录，并同步清理 manifest 声明。
        </div>
      </div>

      {manifestOpen && <BotManifestModal bot={bot} onClose={() => setManifestOpen(false)} />}
      {toolPlugin && (
        <PluginToolModal
          botId={bot.id}
          plugin={toolPlugin}
          onClose={() => setToolPlugin(null)}
        />
      )}
      {configPlugin && (
        <PluginConfigModal
          botId={bot.id}
          plugin={configPlugin}
          onClose={() => setConfigPlugin(null)}
          onUninstalled={() => { void refresh(); void refreshBots() }}
        />
      )}

      {marketOpen && (
        <div className="modal-mask" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && setMarketOpen(false)}>
          <div className="modal card market-modal" role="dialog" aria-modal="true" aria-label="安装 Bot 插件">
            <div className="modal-head">
              <div>
                <div className="modal-title">安装 Bot 插件 · {bot.id}</div>
                <div className="modal-sub">从 catalog 复制到 installed/{bot.id}；只影响当前 Bot，安装后自动启用并加载独立 worker。</div>
              </div>
              <button className="icon-btn" onClick={() => setMarketOpen(false)} aria-label="关闭">
                <Icon name="x" size={14} />
              </button>
            </div>
            <div className="modal-body">
              {catalog.map((item) => (
                <div key={item.id} className="market-item">
                  <span className="ext-icon"><Icon name={pluginIcon(item.kind)} /></span>
                  <div>
                    <div className="ext-title">
                      {item.name}
                      <span className="chip">{item.version}</span>
                    </div>
                    <div className="ext-desc">{item.description || '未填写说明'}</div>
                    <div className="ext-meta">
                      <span>{item.provides.length} 项能力</span>
                      <span>·</span>
                      <span className="mono">{item.permissions.join(' · ') || '无权限声明'}</span>
                    </div>
                  </div>
                  <button className="btn btn--sm" disabled={item.installed} onClick={() => installCatalogPlugin(item)}>
                    {item.installed ? '已安装' : '安装'}
                  </button>
                </div>
              ))}
              {!catalog.length && <div className="modal-note">catalog 为空；把示例 Bot 插件放进 runtime/plugins/catalog 后刷新。</div>}
            </div>
            <div className="modal-foot">
              <span className="modal-note">只支持 tool / hook；未签名插件只允许本地开发。</span>
              <button className="btn" onClick={() => setMarketOpen(false)}>关闭</button>
            </div>
          </div>
        </div>
      )}
    </>
  )
}
