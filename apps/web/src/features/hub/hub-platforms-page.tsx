/**
 * 启动台「平台接入」页。
 *
 * 适配器状态是这一页最重的读取；单独 lazy 后，启动台首屏不再静态带上它。
 */

import { useEffect, useMemo, useState } from 'react'
import '../../styles/hub-pages.css'
import '../../styles/hub-platforms.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, statusDotClass } from '../../lib/bot-action'
import { listAdapters } from '../../lib/hub-api'
import type { AdapterView, BotSummary } from '../../lib/ipc'
import { formatDuration, platformLabel } from '../../lib/project-facts'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { EmptyProject } from './empty-project'

interface HubPlatformsProps {
  onOpenChannels?: () => void
  onOpenDev?: () => void
}

/** 运行态只认 Bot 自己的状态；`runtimes` 里可能留着停止后的旧读模型。 */
function isLiveStatus(status: BotSummary['status']): boolean {
  return status === 'running' || status === 'degraded'
}

/** 连接状态要同时表达“已连接 / 未连接 / 不适用 / 读取中”，不能只靠一个圆点。 */
function connectionBadge(
  adapter: AdapterView | undefined,
  loading: boolean,
): { label: string; tone: 'ok' | 'warn' | 'muted' | 'unknown' } {
  if (loading && adapter === undefined) return { label: '读取中', tone: 'unknown' }
  if (adapter === undefined) return { label: '状态未知', tone: 'unknown' }
  if (adapter.connected === null) return { label: '不适用', tone: 'muted' }
  if (adapter.connected) return { label: '已连接', tone: 'ok' }
  return { label: '未连接', tone: 'warn' }
}

/** 从端点里取端口；取不到时显示 `—`，不猜。 */
function adapterPort(endpoint: string): string {
  try {
    const url = new URL(endpoint)
    if (url.port !== '') return url.port
    if (url.protocol === 'https:' || url.protocol === 'wss:') return '443'
    if (url.protocol === 'http:' || url.protocol === 'ws:') return '80'
    return '—'
  } catch {
    return '—'
  }
}

export function HubPlatforms({ onOpenChannels, onOpenDev }: HubPlatformsProps = {}) {
  const bots = useRunStore((state) => state.bots)
  const runtimes = useRunStore((state) => state.runtimes)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const [adapters, setAdapters] = useState<Record<string, AdapterView>>({})
  const [adapterError, setAdapterError] = useState<string | null>(null)
  const [adapterLoading, setAdapterLoading] = useState(false)
  const [adapterSeq, setAdapterSeq] = useState(0)
  useEffect(() => {
    if (projectRoot === null) {
      setAdapters({})
      setAdapterError(null)
      setAdapterLoading(false)
      return
    }
    let active = true
    setAdapterLoading(true)
    void listAdapters()
      .then((rows) => {
        if (!active) return
        setAdapters(Object.fromEntries(rows.map((row) => [row.botId, row])))
        setAdapterError(null)
      })
      .catch((reason: unknown) => {
        if (active) setAdapterError(reason instanceof Error ? reason.message : String(reason))
      })
      .finally(() => {
        if (active) setAdapterLoading(false)
      })
    return () => {
      active = false
    }
  }, [projectRoot, adapterSeq])
  const groups = useMemo(() => {
    const map = new Map<string, BotSummary[]>()
    for (const bot of bots) {
      const list = map.get(bot.platform) ?? []
      list.push(bot)
      map.set(bot.platform, list)
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]))
  }, [bots])
  const totals = useMemo(() => {
    const live = bots.filter((bot) => isLiveStatus(bot.status)).length
    const connected = bots.filter((bot) => adapters[bot.botId]?.connected === true).length
    // 刷新中或读取失败时不把“还没读到”算成异常，避免首帧闪一下虚假的待处理数字。
    const attention =
      adapterLoading || adapterError !== null
        ? 0
        : bots.filter((bot) => {
            const adapter = adapters[bot.botId]
            return adapter === undefined || adapter.connected === false
          }).length
    return { live, connected, attention }
  }, [adapterError, adapters, adapterLoading, bots])

  function refresh(): void {
    setAdapterSeq((current) => current + 1)
  }

  if (projectRoot === null) return <EmptyProject />

  const summary =
    adapterError !== null
      ? `适配器状态读取失败 · ${groups.length} 个平台 / ${bots.length} 个 Bot`
      : adapterLoading
        ? '正在读取适配器状态…'
        : `${groups.length} 个平台 · ${bots.length} 个 Bot · ${totals.live} 个运行中 · ${totals.connected} 个已连接 · ${totals.attention} 个待处理`

  return (
    <div className="bd-page bd-page--platforms" aria-busy={adapterLoading}>
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="plug" size={13} />
            PLATFORM ADAPTERS
          </span>
          <h1 className="bd-title">平台接入</h1>
          <p className="bd-sub">
            看每个平台下 Bot 的适配器连接与健康读数。端点只显示脱敏后的地址；平台没有的读数明确写“不适用”。
          </p>
          {groups.length > 0 ? (
            <p className="bd-platform-summary" role="status" aria-live="polite">
              {summary}
            </p>
          ) : null}
        </div>
        <div className="bd-page__actions">
          <button type="button" className="bd-btn" disabled={adapterLoading} onClick={refresh}>
            {adapterLoading ? '刷新中…' : '刷新状态'}
          </button>
          {onOpenChannels !== undefined ? (
            <button type="button" className="bd-btn bd-btn--primary" onClick={onOpenChannels}>
              去渠道配置
            </button>
          ) : null}
        </div>
      </div>
      {adapterError !== null ? (
        <div className="bd-card bd-card--danger bd-platform-error" role="alert">
          <span>读取适配器状态失败：{adapterError}</span>
          <button type="button" className="bd-btn" onClick={refresh}>
            重试
          </button>
        </div>
      ) : null}
      {groups.length === 0 ? (
        <div className="bd-card bd-card--center bd-platform-empty">
          <p>还没有 Bot，因此没有可展示的平台。</p>
          {onOpenDev !== undefined ? (
            <button type="button" className="bd-btn bd-btn--primary" onClick={onOpenDev}>
              去工坊创建 Bot
            </button>
          ) : null}
        </div>
      ) : (
        <div className="bd-platform-grid">
          {groups.map(([platform, list]) => {
            const liveCount = list.filter((bot) => isLiveStatus(bot.status)).length
            const connectedCount = list.filter((bot) => adapters[bot.botId]?.connected === true).length
            const attention =
              adapterLoading || adapterError !== null
                ? 0
                : list.filter((bot) => {
                    const adapter = adapters[bot.botId]
                    return adapter === undefined || adapter.connected === false
                  }).length
            return (
              <section className="bd-card bd-platform" key={platform}>
                <header className="bd-platform__head">
                  <span className="bd-platform__icon">
                    <BotDeckIcon name="plug" size={18} />
                  </span>
                  <div>
                    <h2>{platformLabel(platform)}</h2>
                    <p>
                      {platform} · {list.length} 个 Bot · {liveCount} 个运行中 · {connectedCount} 个已连接
                    </p>
                  </div>
                  {attention > 0 ? <span className="bd-platform__alert">{attention} 个待处理</span> : null}
                </header>
                <ul>
                  {list.map((bot) => {
                    const runtime = runtimes[bot.botId]
                    const liveRuntime = isLiveStatus(bot.status) ? runtime : undefined
                    const adapter = adapters[bot.botId]
                    const badge = connectionBadge(adapter, adapterLoading)
                    const runtimeLabel = liveRuntime
                      ? `${bot.status === 'degraded' ? '降级运行' : '运行中'} · ${formatDuration(liveRuntime.uptimeSec)} · 队列 ${liveRuntime.queueDepth ?? '—'}`
                      : BOT_STATUS_LABEL[bot.status]
                    const connections =
                      adapter === undefined
                        ? '—'
                        : adapter.connections === null
                          ? '不适用'
                          : `${adapter.connections} 条`
                    const activity =
                      adapter === undefined
                        ? '—'
                        : adapter.lastActivityAgeSec === null
                          ? '暂无'
                          : `${formatDuration(adapter.lastActivityAgeSec)}前`
                    const latency =
                      adapter === undefined
                        ? '—'
                        : adapter.connectLatencyMs === null
                          ? '不适用'
                          : `${adapter.connectLatencyMs} ms`
                    const heartbeat =
                      adapter === undefined
                        ? '—'
                        : adapter.heartbeatRttMs === null
                          ? '不适用'
                          : `${adapter.heartbeatRttMs} ms`
                    const endpoint = adapter === undefined || adapter.endpoint === null ? '—' : adapter.endpoint
                    const port =
                      adapter === undefined ? '—' : adapter.endpoint === null ? '不适用' : adapterPort(adapter.endpoint)
                    return (
                      <li key={bot.botId}>
                        <span className={statusDotClass(bot.status)} aria-hidden="true" />
                        <div className="bd-platform__bot">
                          <div className="bd-platform__title">
                            <b>{bot.name}</b>
                            <span className={`bd-platform__badge bd-platform__badge--${badge.tone}`}>
                              {badge.label}
                            </span>
                          </div>
                          <dl className="bd-platform__metrics">
                            <div>
                              <dt>运行</dt>
                              <dd>{runtimeLabel}</dd>
                            </div>
                            <div>
                              <dt>连接数</dt>
                              <dd>{connections}</dd>
                            </div>
                            <div>
                              <dt>最近活动</dt>
                              <dd>{activity}</dd>
                            </div>
                            <div>
                              <dt>连接耗时</dt>
                              <dd>{latency}</dd>
                            </div>
                            <div>
                              <dt>心跳 RTT</dt>
                              <dd>{heartbeat}</dd>
                            </div>
                          </dl>
                          <small className="bd-platform__endpoint" title={adapter?.endpoint ?? undefined}>
                            端点 {endpoint} · 端口 {port}
                          </small>
                          {adapter?.detail ? (
                            <small className="bd-platform__detail">适配器说明：{adapter.detail}</small>
                          ) : null}
                        </div>
                      </li>
                    )
                  })}
                </ul>
              </section>
            )
          })}
        </div>
      )}
      {groups.length > 0 ? (
        <details className="bd-platform-footnote">
          <summary>读数口径</summary>
          <p>
            连接状态、端点、连接数、最近活动与心跳往返都由适配器 <code>health()</code>{' '}
            自报；没有这个读数的平台写“不适用”， 凭据内容永远不进 UI。连接耗时是最近一次握手/探测，不是实时网络 RTT。
          </p>
        </details>
      ) : null}
    </div>
  )
}
