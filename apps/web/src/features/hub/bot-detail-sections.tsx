/**
 * Bot 详情的两个独立数据面：
 *
 * - `BotConversations`：只读 `bot_conversations`，不另开订阅；
 * - `PluginsPanel`：项目级插件目录、启停与显式试跑。
 *
 * 拆出模块是为了让 `bot-detail.tsx` 只负责详情壳与配置表单，插件/会话的异步
 * 状态与错误路径不再和整页状态混在同一个文件里。
 */

import { useCallback, useEffect, useState } from 'react'
import type { ConversationSummary, PluginCatalogEntryView, PluginInvokeResult, PluginView } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { errorMessage } from '../../lib/format'
import {
  installPlugin,
  invokePluginTool,
  listPluginCatalog,
  listPlugins,
  setPluginEnabled,
  uninstallPlugin,
} from '../../lib/hub-api'

export function BotConversations({ botId }: { botId: string }) {
  const [rows, setRows] = useState<ConversationSummary[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const load = useCallback(async () => {
    try {
      const next = await dispatch({ type: 'bot_conversations', botId })
      setRows(next)
      setError(null)
    } catch (cause) {
      setError('读取会话失败：' + errorMessage(cause))
    }
  }, [botId])

  useEffect(() => {
    void load()
  }, [load])

  if (error !== null) {
    return (
      <div className="bd-card bd-card--center">
        <p>{error}</p>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void load()}>
          重试
        </button>
      </div>
    )
  }
  if (rows === null) {
    return <div className="bd-card bd-card--center">正在读取会话…</div>
  }
  if (rows.length === 0) {
    return (
      <div className="bd-card bd-card--center">
        <p>这个 Bot 还没有登记会话。</p>
        <span>
          收到第一条消息后，<code>bot_conversations</code> 才会返回它。
        </span>
      </div>
    )
  }

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div>
          <h2>已登记会话</h2>
          <p>
            来自 <code>bot_conversations</code>；会话 ID 就是试跑注入的目标。
          </p>
        </div>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void load()}>
          刷新
        </button>
      </header>
      <ul className="bd-conversation-list">
        {rows.map((row) => (
          <li key={row.conversationId}>
            <b>{row.kind}</b>
            <code>{row.externalId}</code>
            <small>{row.conversationId}</small>
          </li>
        ))}
      </ul>
    </section>
  )
}

/** 项目级运行时插件：安装目录、启停与显式试跑；不是每 Bot 独立安装。 */
export function PluginsPanel() {
  const [plugins, setPlugins] = useState<PluginView[] | null>(null)
  const [catalog, setCatalog] = useState<PluginCatalogEntryView[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [argsText, setArgsText] = useState('{\n  "question": "怎么退货？"\n}')
  const [result, setResult] = useState<PluginInvokeResult | null>(null)
  const [runningKey, setRunningKey] = useState<string | null>(null)

  const reload = useCallback(async () => {
    try {
      const [nextPlugins, nextCatalog] = await Promise.all([listPlugins(), listPluginCatalog()])
      setPlugins(nextPlugins)
      setCatalog(nextCatalog)
      setError(null)
    } catch (cause) {
      setError('读取插件失败：' + errorMessage(cause))
    }
  }, [])

  useEffect(() => {
    void reload()
  }, [reload])

  const mutate = useCallback(
    async (action: () => Promise<unknown>) => {
      setBusy(true)
      try {
        await action()
        await reload()
        setError(null)
      } catch (cause) {
        setError(errorMessage(cause))
      } finally {
        setBusy(false)
      }
    },
    [reload],
  )

  const invoke = useCallback(
    async (pluginId: string, toolId: string) => {
      let args: Record<string, unknown>
      try {
        const parsed: unknown = JSON.parse(argsText)
        if (parsed === null || typeof parsed !== 'object' || Array.isArray(parsed)) {
          throw new Error('参数必须是 JSON 对象')
        }
        args = parsed as Record<string, unknown>
      } catch (cause) {
        setError('参数不是合法 JSON 对象：' + errorMessage(cause))
        return
      }
      setRunningKey(`${pluginId}.${toolId}`)
      try {
        setResult(await invokePluginTool(pluginId, toolId, args))
        setError(null)
      } catch (cause) {
        setResult(null)
        setError('试跑失败：' + errorMessage(cause))
      } finally {
        setRunningKey(null)
      }
    },
    [argsText],
  )

  if (error !== null && plugins === null) {
    return (
      <div className="bd-card bd-card--center">
        <p>{error}</p>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void reload()}>
          重试
        </button>
      </div>
    )
  }
  if (plugins === null) {
    return <div className="bd-card bd-card--center">正在读取插件…</div>
  }

  return (
    <div className="bd-detail-overview">
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>已安装插件</h2>
            <p>
              项目级 <code>.hbot/plugins</code>；启用后工具会以 <code>plugin__&lt;插件&gt;__&lt;工具&gt;</code> 进 Agent
              工具表，仍走审批与审计。
            </p>
            <p>
              <code>command</code> / <code>http</code> 插件不需要 Node；<code>node</code> 传输是可选兼容层，要求在项目{' '}
              <code>.hbot/agent.json</code> 里设置 <code>pluginNode</code>（例如 <code>"node"</code>）或设置环境变量{' '}
              <code>HBOT_PLUGIN_NODE</code>，且它不是 QuickJS 沙箱。<code>pluginNode</code> 只给插件用，不会让{' '}
              <code>run_command</code> 直接跑 <code>node -e</code>。
            </p>
          </div>
          <button type="button" className="bd-btn bd-btn--sm" disabled={busy} onClick={() => void reload()}>
            刷新
          </button>
        </header>
        {error !== null ? (
          <p className="inline-error" role="alert">
            {error}
          </p>
        ) : null}
        {plugins.length === 0 ? (
          <p className="bd-inline-empty">项目里还没有安装插件。下面的目录可以安装声明式插件。</p>
        ) : (
          <ul className="bd-plugin-list">
            {plugins.map((plugin) => (
              <li key={plugin.id} className="bd-plugin">
                <div className="bd-plugin__head">
                  <div>
                    <b>{plugin.name || plugin.id}</b>
                    <code>
                      {plugin.id} · v{plugin.version || '—'}
                    </code>
                    <p>{plugin.description || '没有填写说明。'}</p>
                  </div>
                  <div className="bd-plugin__actions">
                    <span className={'bd-chip ' + (plugin.valid ? 'bd-chip--ok' : 'bd-chip--bad')}>
                      {plugin.valid ? (plugin.enabled ? '已启用' : '已停用') : '清单无效'}
                    </span>
                    {plugin.valid ? (
                      <button
                        type="button"
                        className="bd-btn bd-btn--sm"
                        disabled={busy}
                        onClick={() => void mutate(() => setPluginEnabled(plugin.id, !plugin.enabled))}
                      >
                        {plugin.enabled ? '停用' : '启用'}
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className="bd-btn bd-btn--sm bd-btn--danger"
                      disabled={busy}
                      onClick={() => void mutate(() => uninstallPlugin(plugin.id))}
                    >
                      卸载
                    </button>
                  </div>
                </div>
                {plugin.error !== null ? <p className="inline-error">{plugin.error}</p> : null}
                {plugin.valid && plugin.tools.length > 0 ? (
                  <table className="bd-plugin-tools">
                    <thead>
                      <tr>
                        <th>工具</th>
                        <th>风险</th>
                        <th>传输</th>
                        <th>超时</th>
                        <th />
                      </tr>
                    </thead>
                    <tbody>
                      {plugin.tools.map((tool) => (
                        <tr key={tool.id}>
                          <td>
                            <b>{tool.label || tool.id}</b>
                            <small>{tool.id}</small>
                          </td>
                          <td>{tool.risk}</td>
                          <td>{tool.transport}</td>
                          <td>{tool.timeoutMs} ms</td>
                          <td>
                            <button
                              type="button"
                              className="bd-btn bd-btn--sm"
                              disabled={runningKey !== null}
                              onClick={() => void invoke(plugin.id, tool.id)}
                            >
                              {runningKey === `${plugin.id}.${tool.id}` ? '试跑中…' : '试跑'}
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                ) : plugin.valid ? (
                  <p className="bd-note">清单没有工具；只声明权限不会做任何事。</p>
                ) : null}
              </li>
            ))}
          </ul>
        )}
        <label className="bd-field">
          <span>试跑参数（JSON 对象）</span>
          <textarea value={argsText} rows={4} onChange={(event) => setArgsText(event.target.value)} />
        </label>
        {result !== null ? (
          <div className="bd-plugin-result">
            <p>
              <b>
                {result.pluginId}.{result.toolId}
              </b>{' '}
              · {result.ok ? '成功' : '失败'} · {result.durationMs} ms
            </p>
            <pre>{result.output}</pre>
          </div>
        ) : null}
      </section>

      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>可安装目录</h2>
            <p>
              来自项目内 <code>.hbot/plugin-catalog</code>；安装只拷常规文件，不跟随符号链接，不加载任意 JS。
            </p>
          </div>
        </header>
        {catalog.length === 0 ? (
          <p className="bd-inline-empty">目录里没有插件。把插件目录放进 `.hbot/plugin-catalog/&lt;id&gt;/` 后刷新。</p>
        ) : (
          <ul className="bd-plugin-list">
            {catalog.map((entry) => (
              <li key={entry.id} className="bd-plugin">
                <div className="bd-plugin__head">
                  <div>
                    <b>{entry.name || entry.id}</b>
                    <code>
                      {entry.id} · v{entry.version || '—'}
                    </code>
                    <p>{entry.description || '没有填写说明。'}</p>
                  </div>
                  {entry.installed ? (
                    <span className="bd-chip bd-chip--ok">已安装</span>
                  ) : (
                    <button
                      type="button"
                      className="bd-btn bd-btn--sm bd-btn--primary"
                      disabled={busy || entry.error !== null}
                      onClick={() => void mutate(() => installPlugin(entry.id))}
                    >
                      安装
                    </button>
                  )}
                </div>
                {entry.error !== null ? <p className="inline-error">{entry.error}</p> : null}
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
}
