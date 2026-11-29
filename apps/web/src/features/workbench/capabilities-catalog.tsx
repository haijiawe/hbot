/**
 * 能力面的三个目录 tab：运行时插件、平台目录、Agent 工具。
 *
 * 这是 `capabilities-view.tsx` 的按需分包：只有用户点开这三个 tab 之一才加载，
 * 首屏不背这三张表。每一块都只读、都标来源；读不到就报错误原文，不画“空 = 没有”。
 */

import { useCallback, useEffect, useState } from 'react'
import type { AgentToolList, PlatformCatalogEntry, PluginView } from '../../lib/ipc'
import { getPlatformCatalog, listAgentTools, listPlugins } from '../../lib/hub-api'

type CatalogTab = 'plugins' | 'platforms' | 'tools'

type LoadState<T> =
  | { status: 'loading' }
  | { status: 'ready'; value: T }
  | { status: 'error'; message: string }

function ErrorLine({ message }: { message: string }) {
  return (
    <p className="wb-error" role="alert">
      {message}
    </p>
  )
}

function LoadingLine() {
  return (
    <p className="wb-empty" role="status">
      正在读…
    </p>
  )
}

function PluginsTable({ plugins }: { plugins: PluginView[] }) {
  if (plugins.length === 0) {
    return (
      <p className="wb-empty">
        项目里没有已安装的运行时插件（目录 `.hbot/plugins` 为空）。声明式插件不会自动
        出现在这里，必须先从 `.hbot/plugin-catalog` 安装。
      </p>
    )
  }
  return (
    <section className="wb-card" aria-label="运行时插件">
      <div className="wb-card__title">运行时插件（.hbot/plugins）</div>
      <table className="wb-table">
        <thead>
          <tr>
            <th>插件</th>
            <th>状态</th>
            <th>工具</th>
            <th>来源</th>
          </tr>
        </thead>
        <tbody>
          {plugins.map((plugin) => (
            <tr key={plugin.id}>
              <td>
                <strong>{plugin.name}</strong>
                <div className="wb-cap__detail">
                  {plugin.id} · v{plugin.version}
                  {plugin.description ? ` · ${plugin.description}` : ''}
                </div>
              </td>
              <td>
                <span className={plugin.enabled && plugin.valid ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {plugin.valid ? (plugin.enabled ? '已启用' : '已停用') : '清单无效'}
                </span>
                {plugin.error !== null ? (
                  <div className="wb-cap__detail">{plugin.error}</div>
                ) : null}
              </td>
              <td>
                {plugin.tools.length === 0
                  ? '—'
                  : plugin.tools.map((tool) => `${tool.label}（${tool.risk}/${tool.transport}）`).join('、')}
              </td>
              <td className="wb-cap__detail">{plugin.dir}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="wb-note">停用或清单无效的插件不会进 Agent 工具表。</p>
    </section>
  )
}

function PlatformsTable({ entries }: { entries: PlatformCatalogEntry[] }) {
  if (entries.length === 0) {
    return <p className="wb-empty">平台目录为空：核心没有登记任何平台。</p>
  }
  return (
    <section className="wb-card" aria-label="平台目录">
      <div className="wb-card__title">平台目录（platform_catalog）</div>
      <table className="wb-table">
        <thead>
          <tr>
            <th>平台</th>
            <th>状态</th>
            <th>连接字段</th>
            <th>能力</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((entry) => (
            <tr key={entry.id}>
              <td>
                <strong>{entry.name}</strong>
                <div className="wb-cap__detail">{entry.id}</div>
              </td>
              <td>
                <span className={entry.status === 'native' ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {entry.status === 'native' ? '原生可用' : '仅目录'}
                </span>
                {entry.adapter !== null ? <div className="wb-cap__detail">{entry.adapter}</div> : null}
              </td>
              <td>{entry.connectionFields.length === 0 ? '无' : entry.connectionFields.join('、')}</td>
              <td>{entry.capabilities.length === 0 ? '—' : entry.capabilities.join('、')}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {entries.map((entry) => (
        <p className="wb-note" key={`${entry.id}-note`}>
          <strong>{entry.name}</strong>：{entry.note}
        </p>
      ))}
      <p className="wb-note">目录可见不等于能连：`仅目录` 的平台在 bots.json 里会被配置校验拒绝。</p>
    </section>
  )
}

function ToolsTable({ value }: { value: AgentToolList }) {
  if (value.tools.length === 0) {
    return <p className="wb-empty">工具表为空：这通常是核心装配失败，不是“没有工具”。</p>
  }
  return (
    <section className="wb-card" aria-label="Agent 工具">
      <div className="wb-card__title">Agent 工具（agent_tool_list）</div>
      <table className="wb-table">
        <thead>
          <tr>
            <th>工具名</th>
            <th>来源</th>
            <th>风险</th>
            <th>说明</th>
          </tr>
        </thead>
        <tbody>
          {value.tools.map((tool) => (
            <tr key={tool.name}>
              <td>
                <code>{tool.name}</code>
              </td>
              <td>
                <span className={tool.source === 'builtin' ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {tool.source === 'builtin' ? '内置' : '插件'}
                </span>
              </td>
              <td>{tool.risk}</td>
              <td className="wb-cap__detail">{tool.description}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {value.note !== null ? <p className="wb-note">{value.note}</p> : null}
    </section>
  )
}

export function CapabilitiesCatalog({ tab }: { tab: Exclude<CatalogTab, 'declared'> }) {
  const [plugins, setPlugins] = useState<LoadState<PluginView[]>>({ status: 'loading' })
  const [platforms, setPlatforms] = useState<LoadState<PlatformCatalogEntry[]>>({ status: 'loading' })
  const [tools, setTools] = useState<LoadState<AgentToolList>>({ status: 'loading' })

  const load = useCallback(async () => {
    if (tab === 'plugins') {
      setPlugins({ status: 'loading' })
      try {
        setPlugins({ status: 'ready', value: await listPlugins() })
      } catch (error) {
        setPlugins({ status: 'error', message: error instanceof Error ? error.message : String(error) })
      }
      return
    }
    if (tab === 'platforms') {
      setPlatforms({ status: 'loading' })
      try {
        setPlatforms({ status: 'ready', value: await getPlatformCatalog() })
      } catch (error) {
        setPlatforms({ status: 'error', message: error instanceof Error ? error.message : String(error) })
      }
      return
    }
    setTools({ status: 'loading' })
    try {
      setTools({ status: 'ready', value: await listAgentTools() })
    } catch (error) {
      setTools({ status: 'error', message: error instanceof Error ? error.message : String(error) })
    }
  }, [tab])

  useEffect(() => {
    void load()
  }, [load])

  return (
    <div className="wb-catalog">
      <div className="wb-actions">
        <button className="wb-btn" type="button" onClick={() => void load()}>
          刷新
        </button>
      </div>
      {tab === 'plugins' ? (
        plugins.status === 'loading' ? (
          <LoadingLine />
        ) : plugins.status === 'error' ? (
          <ErrorLine message={plugins.message} />
        ) : (
          <PluginsTable plugins={plugins.value} />
        )
      ) : tab === 'platforms' ? (
        platforms.status === 'loading' ? (
          <LoadingLine />
        ) : platforms.status === 'error' ? (
          <ErrorLine message={platforms.message} />
        ) : (
          <PlatformsTable entries={platforms.value} />
        )
      ) : tools.status === 'loading' ? (
        <LoadingLine />
      ) : tools.status === 'error' ? (
        <ErrorLine message={tools.message} />
      ) : (
        <ToolsTable value={tools.value} />
      )}
    </div>
  )
}
