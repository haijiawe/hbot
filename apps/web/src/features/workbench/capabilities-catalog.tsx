/**
 * 能力面的四个目录 tab：项目功能包、运行时插件、平台目录、Agent 工具。
 *
 * 这是 `capabilities-view.tsx` 的按需分包：只有用户点开其中一个 tab 才加载，
 * 首屏不背这四张表。每一块都只读、都标来源；读不到就报错误原文，不画“空 = 没有”。
 */

import { useCallback, useEffect, useState } from 'react'
import type { AgentToolList, PlatformCatalogEntry, PluginView, ProjectFeatureView } from '../../lib/ipc'
import {
  capabilityLabel,
  groupActionLabel,
  sharedCapabilityLabels,
  splitPlatformCapabilities,
} from '../../lib/platform-capabilities'
import { getPlatformCatalog, listAgentTools, listPlugins, listProjectFeatures } from '../../lib/hub-api'
import { BotFeatureDefaults } from './bot-feature-defaults'

type CatalogTab = 'features' | 'defaults' | 'plugins' | 'platforms' | 'tools'

type LoadState<T> = { status: 'loading' } | { status: 'ready'; value: T } | { status: 'error'; message: string }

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

function ProjectFeaturesTable({ features }: { features: ProjectFeatureView[] }) {
  const [query, setQuery] = useState('')
  const normalized = query.trim().toLowerCase()
  const filtered =
    normalized.length === 0
      ? features
      : features.filter((feature) =>
          [feature.id, feature.name, feature.description, ...feature.commands, ...feature.capabilities]
            .join(' ')
            .toLowerCase()
            .includes(normalized),
        )
  const defaultOn = features.filter((feature) => feature.defaultEnabled).length

  if (features.length === 0) {
    return (
      <p className="wb-empty">
        项目里没有功能包（`src/features` 为空）。功能包是项目自己的 TypeScript，不是宿主插件； 在{' '}
        <code>src/features/&lt;id&gt;/feature.json</code> 写清单、<code>index.ts</code> 写玩法。
      </p>
    )
  }

  return (
    <section className="wb-card" aria-label="项目功能包">
      <div className="wb-card__title">项目功能包（src/features）</div>
      <p className="wb-note">
        这是项目共享目录，所有会话和平台适配器共用同一份定义；`默认启用`只影响新会话，
        已有会话的实际开关看「本会话覆盖」。
      </p>
      <div className="wb-catalog__search">
        <input
          className="wb-input"
          type="search"
          aria-label="搜索项目功能包"
          placeholder="搜索名称、id、命令或能力"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <span className="wb-cap__detail">
          {filtered.length} / {features.length} 个 · 默认启用 {defaultOn} 个
        </span>
      </div>
      {filtered.length === 0 ? (
        <p className="wb-empty">没有匹配的功能包。</p>
      ) : (
        <table className="wb-table wb-table--features wb-table--responsive">
          <thead>
            <tr>
              <th scope="col">功能包</th>
              <th scope="col">默认</th>
              <th scope="col">命令</th>
              <th scope="col">依赖能力</th>
            </tr>
          </thead>
          <tbody>
            {filtered.map((feature) => (
              <tr key={feature.id}>
                <td data-label="功能包">
                  <strong>{feature.name}</strong>
                  <div className="wb-cap__detail wb-table__clamp" title={feature.description || undefined}>
                    <code>{feature.id}</code>
                    {feature.description ? ` · ${feature.description}` : ''}
                  </div>
                  <div className="wb-catalog__source">
                    <div>{feature.sourcePath}</div>
                    <div>{feature.manifestPath}</div>
                  </div>
                </td>
                <td data-label="默认">
                  <span className={feature.defaultEnabled ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                    {feature.defaultEnabled ? '默认启用' : '默认停用'}
                  </span>
                </td>
                <td data-label="命令">
                  {feature.commands.length === 0
                    ? '无命令'
                    : feature.commands.map((command) => <code key={command}>/{command} </code>)}
                </td>
                <td data-label="依赖能力">
                  {feature.capabilities.length === 0
                    ? '—'
                    : feature.capabilities.map((capability) => (
                        <span className="wb-tag" key={capability}>
                          {capability}
                        </span>
                      ))}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <p className="wb-note">
        依赖能力是功能包“声明用到什么”，不是授权；能不能调用仍由 `hbot.json` 的 `capabilities` / `permissions` 决定。
      </p>
    </section>
  )
}

function PluginsTable({ plugins }: { plugins: PluginView[] }) {
  if (plugins.length === 0) {
    return (
      <p className="wb-empty">
        项目里没有已安装的运行时插件（目录 `.hbot/plugins` 为空）。声明式插件不会自动 出现在这里，必须先从
        `.hbot/plugin-catalog` 安装。
      </p>
    )
  }
  return (
    <section className="wb-card" aria-label="运行时插件">
      <div className="wb-card__title">运行时插件（.hbot/plugins）</div>
      <table className="wb-table wb-table--responsive">
        <thead>
          <tr>
            <th scope="col">插件</th>
            <th scope="col">状态</th>
            <th scope="col">工具</th>
            <th scope="col">来源</th>
          </tr>
        </thead>
        <tbody>
          {plugins.map((plugin) => (
            <tr key={plugin.id}>
              <td data-label="插件">
                <strong>{plugin.name}</strong>
                <div className="wb-cap__detail">
                  {plugin.id} · v{plugin.version}
                  {plugin.description ? ` · ${plugin.description}` : ''}
                </div>
              </td>
              <td data-label="状态">
                <span className={plugin.enabled && plugin.valid ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {plugin.valid ? (plugin.enabled ? '已启用' : '已停用') : '清单无效'}
                </span>
                {plugin.error !== null ? <div className="wb-cap__detail">{plugin.error}</div> : null}
              </td>
              <td data-label="工具">
                {plugin.tools.length === 0
                  ? '—'
                  : plugin.tools.map((tool) => `${tool.label}（${tool.risk}/${tool.transport}）`).join('、')}
              </td>
              <td data-label="来源" className="wb-cap__detail">
                {plugin.dir}
              </td>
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
    <>
      <section className="wb-card" aria-label="通用平台能力">
        <div className="wb-card__title">通用能力（native 平台共享）</div>
        <div className="wb-cap">
          <span className="wb-cap__name">消息管线</span>
          <span className="wb-tag wb-tag--on">共享</span>
          <span className="wb-cap__detail">
            {sharedCapabilityLabels().join(' / ')}；入站归一化与出站走同一条宿主管线。
            健康探测等适配器行为按平台列在下面。
          </span>
        </div>
        <div className="wb-cap">
          <span className="wb-cap__name">玩法与宿主面</span>
          <span className="wb-tag wb-tag--on">共享</span>
          <span className="wb-cap__detail">
            命令路由、功能包、会话状态、AI、HTTP、定时与审计按 `hbot.json` 授权，平台适配器不重复实现。
          </span>
        </div>
        <div className="wb-cap">
          <span className="wb-cap__name">群管契约</span>
          <span className="wb-tag wb-tag--on">共享</span>
          <span className="wb-cap__detail">
            `ctx.group.perform` 的参数与错误码统一；具体动作是否可用看下面各平台的“平台专属能力”。
          </span>
        </div>
        <p className="wb-note">
          通用能力只在这里出现一次；平台行只列该适配器额外实现的能力，不再重复 receive / send / health。
        </p>
      </section>
      <section className="wb-card" aria-label="平台目录">
        <div className="wb-card__title">平台目录（platform_catalog）</div>
        <table className="wb-table wb-table--platforms wb-table--responsive">
          <thead>
            <tr>
              <th scope="col">平台</th>
              <th scope="col">状态</th>
              <th scope="col">连接字段</th>
              <th scope="col">平台专属能力</th>
            </tr>
          </thead>
          <tbody>
            {entries.map((entry) => {
              const { exclusive, groupActions } = splitPlatformCapabilities(entry)
              return (
                <tr key={entry.id}>
                  <td data-label="平台">
                    <strong>{entry.name}</strong>
                    <div className="wb-cap__detail">{entry.id}</div>
                  </td>
                  <td data-label="状态">
                    <span className={entry.status === 'native' ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                      {entry.status === 'native' ? '原生可用' : '仅目录'}
                    </span>
                    {entry.adapter !== null ? <div className="wb-cap__detail">{entry.adapter}</div> : null}
                  </td>
                  <td data-label="连接字段">
                    {entry.connectionFields.length === 0 ? '无' : entry.connectionFields.join('、')}
                  </td>
                  <td data-label="平台专属能力">
                    {entry.status !== 'native' ? (
                      '—'
                    ) : (
                      <>
                        {exclusive.length === 0 ? null : (
                          <div>
                            {exclusive.map((capability) => (
                              <span className="wb-tag" key={capability}>
                                {capabilityLabel(capability)}
                              </span>
                            ))}
                          </div>
                        )}
                        <div className="wb-cap__detail">
                          {groupActions.length === 0
                            ? '群管：不支持（HBOT_GROUP_UNSUPPORTED）'
                            : '群管：' + groupActions.map(groupActionLabel).join('、')}
                        </div>
                        {exclusive.length === 0 && groupActions.length === 0 ? (
                          <div className="wb-cap__detail">无额外能力</div>
                        ) : null}
                      </>
                    )}
                  </td>
                </tr>
              )
            })}
          </tbody>
        </table>
        <details className="wb-catalog__notes">
          <summary>平台说明（{entries.length}）</summary>
          {entries.map((entry) => (
            <p className="wb-note" key={`${entry.id}-note`}>
              <strong>{entry.name}</strong>：{entry.note}
            </p>
          ))}
        </details>
        <p className="wb-note">目录可见不等于能连：`仅目录` 的平台在 bots.json 里会被配置校验拒绝。</p>
      </section>
    </>
  )
}

function ToolsTable({ value }: { value: AgentToolList }) {
  if (value.tools.length === 0) {
    return <p className="wb-empty">工具表为空：这通常是核心装配失败，不是“没有工具”。</p>
  }
  return (
    <section className="wb-card" aria-label="Agent 工具">
      <div className="wb-card__title">Agent 工具（agent_tool_list）</div>
      <table className="wb-table wb-table--tools wb-table--responsive">
        <thead>
          <tr>
            <th scope="col">工具名</th>
            <th scope="col">来源</th>
            <th scope="col">风险</th>
            <th scope="col">说明</th>
          </tr>
        </thead>
        <tbody>
          {value.tools.map((tool) => (
            <tr key={tool.name}>
              <td data-label="工具名">
                <code>{tool.name}</code>
              </td>
              <td data-label="来源">
                <span className={tool.source === 'builtin' ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {tool.source === 'builtin' ? '内置' : '插件'}
                </span>
              </td>
              <td data-label="风险">{tool.risk}</td>
              <td data-label="说明" className="wb-cap__detail">
                {tool.description}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {value.note !== null ? <p className="wb-note">{value.note}</p> : null}
    </section>
  )
}

export function CapabilitiesCatalog({
  tab,
  botId,
  refreshToken = 0,
}: {
  tab: Exclude<CatalogTab, 'declared'>
  botId: string
  refreshToken?: number
}) {
  const [features, setFeatures] = useState<LoadState<ProjectFeatureView[]>>({ status: 'loading' })
  const [plugins, setPlugins] = useState<LoadState<PluginView[]>>({ status: 'loading' })
  const [platforms, setPlatforms] = useState<LoadState<PlatformCatalogEntry[]>>({ status: 'loading' })
  const [tools, setTools] = useState<LoadState<AgentToolList>>({ status: 'loading' })

  const load = useCallback(async () => {
    if (tab === 'defaults') return
    if (tab === 'features') {
      setFeatures({ status: 'loading' })
      try {
        setFeatures({ status: 'ready', value: await listProjectFeatures() })
      } catch (error) {
        setFeatures({ status: 'error', message: error instanceof Error ? error.message : String(error) })
      }
      return
    }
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
  }, [load, refreshToken])

  return (
    <div className="wb-catalog">
      {tab === 'defaults' ? (
        <BotFeatureDefaults botId={botId} refreshToken={refreshToken} />
      ) : tab === 'features' ? (
        features.status === 'loading' ? (
          <LoadingLine />
        ) : features.status === 'error' ? (
          <ErrorLine message={features.message} />
        ) : (
          <ProjectFeaturesTable features={features.value} />
        )
      ) : tab === 'plugins' ? (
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
