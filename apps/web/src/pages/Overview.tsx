import { useState } from 'react'
import { AreaChart, Sparkline } from '../components/Sparkline'
import { BotCard } from '../components/BotCard'
import { Icon } from '../components/Icon'
import { platformMeta } from '../data'
import { useStore } from '../store'
import type { Platform } from '../types'

const trend24 = Array.from({ length: 24 }, (_, i) => 40 + Math.sin(i / 3) * 22 + Math.cos(i / 1.8) * 10 + i * 2)

type ChartRange = '24h' | '7d' | '30d'

const buildTrend = (count: number) =>
  Array.from({ length: count }, (_, i) => 46 + Math.sin(i / (count / 7)) * 22 + Math.cos(i / (count / 13)) * 10 + i * (120 / count))

export function Overview() {
  const [range, setRange] = useState<ChartRange>('24h')
  const bots = useStore((s) => s.bots)
  const logs = useStore((s) => s.logs)
  const totals = useStore((s) => s.totals)
  const setNav = useStore((s) => s.setNav)

  const online = bots.filter((b) => b.status === 'online').length
  const degraded = bots.filter((b) => b.status === 'degraded').length
  const totalMessages = bots.reduce((acc, b) => acc + b.messages, 0)
  const alive = bots.filter((b) => b.status !== 'offline')
  const success = alive.length ? alive.reduce((a, b) => a + b.successRate, 0) / alive.length : 0

  const platforms = (Object.keys(platformMeta) as Platform[]).map((p) => ({
    key: p,
    ...platformMeta[p],
    count: bots.filter((b) => b.platform === p).length,
    messages: bots.filter((b) => b.platform === p).reduce((a, b) => a + b.messages, 0),
  }))
  const maxMessages = Math.max(...platforms.map((p) => p.messages), 1)
  const chartPoints = range === '24h' ? 24 : range === '7d' ? 7 : 30
  const inbound = buildTrend(chartPoints)
  const outbound = inbound.map((v, i) => v * 0.38 + 12 + Math.cos(i / 1.7) * 6)

  return (
    <div className="content-inner">
      <section className="kpis">
        <div className="kpi card">
          <div className="kpi-label">
            <span className="dot dot--pulse" />
            在线实例
          </div>
          <div className="kpi-value">
            {online}
            <small>/ {bots.length}</small>
          </div>
          <div className="kpi-foot">
            <span className="delta delta--up">{totals.running}</span> 个真实进程在跑
          </div>
          <Sparkline data={bots.map((b) => b.successRate || 1)} id="k1" color="var(--ok)" />
        </div>

        <div className="kpi card">
          <div className="kpi-label">已处理消息</div>
          <div className="kpi-value">
            {totalMessages >= 1000 ? (totalMessages / 1000).toFixed(1) : totalMessages}
            <small>{totalMessages >= 1000 ? 'k' : '条'}</small>
          </div>
          <div className="kpi-foot">
            <span className="delta delta--up">{bots.length}</span> 实例 · {degraded} 抖动
          </div>
          <Sparkline data={trend24} id="k2" />
        </div>

        <div className="kpi card">
          <div className="kpi-label">健康成功率</div>
          <div className="kpi-value">
            {success.toFixed(1)}
            <small>%</small>
          </div>
          <div className="kpi-foot">
            <span className="delta delta--up">2s</span> 探活 · 自动重启
          </div>
          <Sparkline data={[96, 97, 96.2, 98, 97.4, 98.8, 99]} id="k3" color="var(--ok)" />
        </div>

        <div className="kpi card">
          <div className="kpi-label">独立进程</div>
          <div className="kpi-value">
            {totals.running}
            <small>/ {bots.length}</small>
          </div>
          <div className="kpi-foot">
            <span className="delta delta--down">{totals.restarts}</span> 重启 · {totals.crashes} 崩溃
          </div>
          <Sparkline data={bots.map((b) => b.mem || 1)} id="k4" color="var(--warn)" />
        </div>
      </section>

      <section className="grid-main">
        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">消息吞吐 · {range === '24h' ? '24 小时' : range === '7d' ? '7 天' : '30 天'}</div>
              <div className="panel-sub">示意曲线 · 实例页与日志为实时数据</div>
            </div>
            <div className="chart-legend">
              <span>
                <i /> 入站
              </span>
              <span>
                <i className="alt" /> 出站
              </span>
            </div>
          </div>
          <AreaChart series={inbound} secondary={outbound} />
          <div className="chart-foot">
            <span>
              统计周期{' '}
              <select
                className="chart-range"
                value={range}
                onChange={(e) => setRange(e.target.value as ChartRange)}
                aria-label="消息吞吐统计周期"
              >
                <option value="24h">最近 24 小时</option>
                <option value="7d">最近 7 天</option>
                <option value="30d">最近 30 天</option>
              </select>
            </span>
            <span>
              运行进程 <b>{totals.running}</b>
            </span>
            <span>
              端口 <b>6101–6106</b>
            </span>
            <span>
              自动重启 <b>{totals.restarts}</b>
            </span>
          </div>
        </div>

        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">平台分布</div>
              <div className="panel-sub">按实例实时处理量</div>
            </div>
          </div>
          <div className="platform-bars">
            {platforms.map((p) => (
              <div key={p.key} className="platform-row">
                <span style={{ color: 'var(--ink-2)' }}>{p.label}</span>
                <div className="bar-track">
                  <div
                    className="bar-fill"
                    style={{ width: `${Math.max(6, (p.messages / maxMessages) * 100)}%`, background: p.color }}
                  />
                </div>
                <b>{p.count} 个</b>
              </div>
            ))}
          </div>
          <div className="chart-foot">
            <span>
              合计 <b>{(platforms.reduce((a, p) => a + p.messages, 0) / 1000).toFixed(1)}k</b>
            </span>
            <span>
              最多 <b>QQ</b>
            </span>
          </div>
        </div>
      </section>

      <section className="panel card">
        <div className="panel-head">
          <div>
            <div className="panel-title">Bot 集群</div>
            <div className="panel-sub">点击任一实例，右侧 Agent 自动接管上下文</div>
          </div>
          <button className="btn btn--sm" onClick={() => setNav('bots')}>
            查看全部
            <Icon name="arrow" size={12} />
          </button>
        </div>
        <div className="bot-grid">
          {bots.map((b) => (
            <BotCard key={b.id} bot={b} />
          ))}
        </div>
      </section>

      <section className="panel card">
        <div className="panel-head">
          <div>
            <div className="panel-title">最近事件</div>
            <div className="panel-sub">连接、重启与错误摘要</div>
          </div>
          <button className="btn btn--sm" onClick={() => setNav('logs')}>
            全部日志
            <Icon name="chevron" size={12} />
          </button>
        </div>
        <div className="events">
          {logs.slice(0, 6).map((l) => (
            <div key={l.id} className="event">
              <time>{l.at}</time>
              <span className={`dot dot--${l.level === 'error' ? 'offline' : l.level === 'warn' ? 'degraded' : 'online'}`} />
              <p>{l.text}</p>
            </div>
          ))}
        </div>
      </section>
    </div>
  )
}
