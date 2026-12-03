/**
 * 启动台「平台接入」页。
 *
 * 适配器状态是这一页最重的读取；单独 lazy 后，启动台首屏不再静态带上它。
 */

import { useEffect, useMemo, useState } from 'react'
import '../../styles/hub-pages.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, statusDotClass } from '../../lib/bot-action'
import { listAdapters } from '../../lib/hub-api'
import type { AdapterView, BotSummary } from '../../lib/ipc'
import { formatDuration, platformLabel } from '../../lib/project-facts'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { EmptyProject } from './empty-project'

/** 从端点里取端口；取不到时显示 `—`，不猜。 */
function adapterPort(endpoint: string): string {
  try {
    const url = new URL(endpoint)
    if (url.port !== '') return url.port
    return url.protocol === 'https:' || url.protocol === 'wss:' ? '443' : '80'
  } catch {
    return '—'
  }
}

export function HubPlatforms() {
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

  if (projectRoot === null) return <EmptyProject />

  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="plug" size={13} />
            PLATFORM ADAPTERS
          </span>
          <h1 className="bd-title">平台接入</h1>
          <p className="bd-sub">
            已登记 Bot 的 <code>platform</code>，加上适配器自报的连接状态（<code>adapter_list</code>）。
            端点只显示脱敏后的 scheme/host/path（去 userinfo、query、fragment），连接数、最近活动与心跳往返按适配器真实可读的信号展示；
            没有这个读数的平台明确写“不适用”，不画假心跳。
          </p>
        </div>
        <div className="bd-page__actions">
          <button
            type="button"
            className="bd-btn"
            disabled={adapterLoading}
            onClick={() => setAdapterSeq((current) => current + 1)}
          >
            {adapterLoading ? '刷新中…' : '刷新状态'}
          </button>
        </div>
      </div>
      {adapterError !== null ? (
        <div className="bd-card bd-card--danger" role="alert">
          读取适配器状态失败：{adapterError}
        </div>
      ) : null}
      {groups.length === 0 ? (
        <div className="bd-card bd-card--center">还没有 Bot，因此没有可展示的平台。</div>
      ) : (
        <div className="bd-platform-grid">
          {groups.map(([platform, list]) => {
            const running = list.filter((bot) => runtimes[bot.botId] !== undefined).length
            const connected = list.filter((bot) => adapters[bot.botId]?.connected === true).length
            return (
              <section className="bd-card bd-platform" key={platform}>
                <header className="bd-platform__head">
                  <span className="bd-platform__icon">
                    <BotDeckIcon name="plug" size={18} />
                  </span>
                  <div>
                    <h2>{platformLabel(platform)}</h2>
                    <p>{platform} · {list.length} 个 Bot · {running} 个订阅中 · {connected} 个已连接</p>
                  </div>
                </header>
                <ul>
                  {list.map((bot) => {
                    const runtime = runtimes[bot.botId]
                    const adapter = adapters[bot.botId]
                    const connection =
                      adapter === undefined
                        ? '连接状态未知'
                        : adapter.connected === null
                          ? '该平台没有连接概念'
                          : adapter.connected
                            ? '已连接'
                            : '未连接'
                    const connections =
                      adapter === undefined
                        ? '连接数 —'
                        : adapter.connections === null
                          ? '连接数 不适用'
                          : `连接 ${adapter.connections} 条`
                    const activity =
                      adapter === undefined
                        ? '最近活动 —'
                        : adapter.lastActivityAgeSec === null
                          ? '最近活动 暂无'
                          : `最近活动 ${formatDuration(adapter.lastActivityAgeSec)}前`
                    const latency =
                      adapter === undefined || adapter.connectLatencyMs === null
                        ? '连接耗时 不适用'
                        : `连接耗时 ${adapter.connectLatencyMs} ms`
                    const heartbeatRtt =
                      adapter === undefined || adapter.heartbeatRttMs === null
                        ? '心跳 RTT 不适用'
                        : `心跳 RTT ${adapter.heartbeatRttMs} ms`
                    const endpointPort =
                      adapter === undefined || adapter.endpoint === null
                        ? '端口 —'
                        : `端口 ${adapterPort(adapter.endpoint)}`
                    return (
                      <li key={bot.botId}>
                        <span className={statusDotClass(bot.status)} aria-hidden="true" />
                        <div className="bd-platform__bot">
                          <b>{bot.name}</b>
                          <small>
                            {runtime
                              ? `订阅中 · ${formatDuration(runtime.uptimeSec)} · 队列 ${runtime.queueDepth ?? '—'}`
                              : BOT_STATUS_LABEL[bot.status]}
                            {' · '}
                            {connection}
                          </small>
                          {adapter?.endpoint ? <small>端点 {adapter.endpoint}</small> : null}
                          <small>{endpointPort} · {connections} · {activity}</small>
                          <small>{latency} · {heartbeatRtt}</small>
                          {adapter?.detail ? <small>{adapter.detail}</small> : null}
                        </div>
                      </li>
                    )
                  })}
                </ul>
                <p className="bd-note">
                  连接状态、端点、连接数、最近活动与心跳往返都由适配器 <code>health()</code> 自报；
                  没有这个读数的平台写“不适用”，凭据内容永远不进 UI。
                </p>
              </section>
            )
          })}
        </div>
      )}
    </div>
  )
}
