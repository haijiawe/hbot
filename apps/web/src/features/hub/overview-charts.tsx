/**
 * 启动台的两张真实图表：平台分布（`bot_list.platform` 计数）与消息曲线
 * （`metrics_timeline` 的小时桶，入站/出站都来自真实消息表）。
 *
 * 两条纪律：
 * 1. 没有数据就明说，不画 0 线、不补空点；
 * 2. 读取失败原样显示错误，不把读不到画成“0 条消息”。
 */

import { useEffect, useMemo, useState } from 'react'
import type { BotSummary, MetricsTimeline } from '../../lib/ipc'
import { getMetricsTimeline } from '../../lib/hub-api'
import { platformLabel } from '../../lib/project-facts'

const HOURS = 24

function TimelineChart() {
  const [timeline, setTimeline] = useState<MetricsTimeline | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)

  useEffect(() => {
    let active = true
    setLoading(true)
    void getMetricsTimeline(HOURS)
      .then((view) => {
        if (!active) return
        setTimeline(view)
        setError(null)
      })
      .catch((reason: unknown) => {
        if (!active) return
        setError(reason instanceof Error ? reason.message : String(reason))
      })
      .finally(() => {
        if (active) setLoading(false)
      })
    return () => {
      active = false
    }
  }, [])

  const points = timeline?.points ?? []
  const max = useMemo(
    () => Math.max(1, ...points.map((point) => point.inbound + point.outbound)),
    [points],
  )

  return (
    <div className="bd-chart">
      <header className="bd-chart__head">
        <div>
          <h2>消息曲线 · 最近 {HOURS} 小时</h2>
          <p>入站按 `inbound.received_at`，出站按 `outbound.created_at`；没有消息的小时不补 0。</p>
        </div>
        <span className="bd-chart__legend">
          <i className="bd-chart__dot bd-chart__dot--in" /> 入站
          <i className="bd-chart__dot bd-chart__dot--out" /> 出站
        </span>
      </header>
      {error !== null ? (
        <p className="bd-chart__empty bd-chart__empty--error">消息曲线读取失败：{error}</p>
      ) : loading && timeline === null ? (
        <p className="bd-chart__empty">正在读取消息曲线…</p>
      ) : points.length === 0 ? (
        <p className="bd-chart__empty">这个窗口没有消息记录：不画 0 线。</p>
      ) : (
        <div className="bd-chart__plot" role="img" aria-label="最近 24 小时入站与出站消息柱状图">
          {points.map((point) => {
            const total = point.inbound + point.outbound
            return (
              <div className="bd-chart__column" key={point.at} title={`${new Date(point.at).toLocaleString()} · 入站 ${point.inbound} / 出站 ${point.outbound}`}>
                <div className="bd-chart__bar" style={{ height: `${(total / max) * 100}%` }}>
                  <span
                    className="bd-chart__bar-in"
                    style={{ flexGrow: Math.max(point.inbound, 0.01) }}
                  />
                  <span
                    className="bd-chart__bar-out"
                    style={{ flexGrow: Math.max(point.outbound, 0.01) }}
                  />
                </div>
                <time>{new Date(point.at).getHours().toString().padStart(2, '0')}:00</time>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}

function PlatformChart({ bots }: { bots: BotSummary[] }) {
  const counts = useMemo(() => {
    const map = new Map<string, number>()
    for (const bot of bots) map.set(bot.platform, (map.get(bot.platform) ?? 0) + 1)
    return [...map.entries()].sort((a, b) => b[1] - a[1])
  }, [bots])
  const max = Math.max(1, ...counts.map(([, count]) => count))

  return (
    <div className="bd-chart">
      <header className="bd-chart__head">
        <div>
          <h2>平台分布</h2>
          <p>按 `bot_list.platform` 真实计数；每个 Bot 只算一次。</p>
        </div>
      </header>
      {counts.length === 0 ? (
        <p className="bd-chart__empty">平台分布为空：项目里还没有 Bot。</p>
      ) : (
        <ul className="bd-platform-chart">
          {counts.map(([platform, count]) => (
            <li key={platform}>
              <span className="bd-platform-chart__label">{platformLabel(platform)}</span>
              <span className="bd-platform-chart__track">
                <span
                  className="bd-platform-chart__fill"
                  style={{ width: `${(count / max) * 100}%` }}
                />
              </span>
              <b>{count}</b>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** 图表组：平台分布 + 消息曲线，放在启动台 KPI 后面。 */
export function OverviewCharts({ bots }: { bots: BotSummary[] }) {
  return (
    <div className="bd-charts">
      <PlatformChart bots={bots} />
      <TimelineChart />
    </div>
  )
}
