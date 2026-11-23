import { useMemo, useState } from 'react'
import { Icon } from '../components/Icon'
import { platformMeta } from '../data'
import { BOT_STATUS_TEXT } from '../labels'
import { useStore } from '../store'
import type { BotStatus } from '../types'

const filters: { key: 'all' | BotStatus; label: string }[] = [
  { key: 'all', label: '全部' },
  { key: 'online', label: '在线' },
  { key: 'degraded', label: '抖动' },
  { key: 'offline', label: '离线' },
]

export function Bots() {
  const bots = useStore((s) => s.bots)
  const openBot = useStore((s) => s.openBot)
  const toggleBot = useStore((s) => s.toggleBot)
  const restartBot = useStore((s) => s.restartBot)
  const refresh = useStore((s) => s.refresh)
  const syncing = useStore((s) => s.syncing)
  const [filter, setFilter] = useState<'all' | BotStatus>('all')
  const [port, setPort] = useState('all')
  const [query, setQuery] = useState('')

  const ports = useMemo(() => Array.from(new Set(bots.map((b) => b.port))).sort((a, b) => a - b), [bots])
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    return bots.filter((b) => {
      if (filter !== 'all' && b.status !== filter) return false
      if (port !== 'all' && String(b.port) !== port) return false
      if (q && !`${b.name} ${b.id} ${b.account}`.toLowerCase().includes(q)) return false
      return true
    })
  }, [bots, filter, port, query])

  const online = bots.filter((b) => b.status === 'online').length
  const avgLatency = Math.round(
    bots.filter((b) => b.latency > 0).reduce((a, b) => a + b.latency, 0) / Math.max(1, bots.filter((b) => b.latency > 0).length),
  )

  return (
    <div className="content-inner">
      <div className="toolbar toolbar--wrap">
        {filters.map((f) => (
          <button key={f.key} className="filter" data-active={filter === f.key} onClick={() => setFilter(f.key)}>
            {f.label}
            {f.key !== 'all' && <b>{bots.filter((b) => b.status === f.key).length}</b>}
          </button>
        ))}
        <div className="spacer" />
        <label className="table-search">
          <Icon name="search" size={12} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="搜索名称 / 账号 / 实例 id" aria-label="搜索实例" />
        </label>
        <div className="select-wrap">
          <select value={port} onChange={(e) => setPort(e.target.value)} aria-label="按端口筛选">
            <option value="all">全部端口</option>
            {ports.map((p) => (
              <option key={p} value={p}>端口 {p}</option>
            ))}
          </select>
          <Icon name="chevron" size={11} />
        </div>
        <button className="btn btn--sm" onClick={() => void refresh()} disabled={syncing} title="重新拉取运行层状态">
          <Icon name="refresh" size={12} />
          {syncing ? '同步中' : '刷新状态'}
        </button>
      </div>

      <div className="table-meta">
        <span>显示 <b>{visible.length}</b> / {bots.length} 个实例</span>
        <span>在线 <b>{online}</b></span>
        <span>平均延迟 <b>{avgLatency} ms</b></span>
        {(filter !== 'all' || port !== 'all' || query) && (
          <button className="crumb" onClick={() => { setFilter('all'); setPort('all'); setQuery('') }}>清空筛选</button>
        )}
      </div>

      <div className="card table-card">
        <table className="table">
          <thead>
            <tr>
              <th>实例</th>
              <th>状态</th>
              <th>进程 / 端口</th>
              <th className="num">延迟</th>
              <th className="num">已处理</th>
              <th className="num">成功率</th>
              <th style={{ textAlign: 'right' }}>操作</th>
            </tr>
          </thead>
          <tbody>
            {visible.map((b) => {
              const meta = platformMeta[b.platform]
              const busy = b.status === 'starting' || b.status === 'stopping'
              const running = b.status !== 'offline' && b.status !== 'stopping'
              return (
                <tr
                  key={b.id}
                  onClick={() => openBot(b.id)}
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') openBot(b.id)
                  }}
                >
                  <td>
                    <div className="cell-bot">
                      <span className="platform-badge" style={{ background: meta.color }}>
                        {meta.short}
                      </span>
                      <div>
                        <span className="cell-name">{b.name}</span>
                        <span className="cell-sub">{b.account}</span>
                      </div>
                    </div>
                  </td>
                  <td>
                    <span className="bot-status" style={{ marginLeft: 0, color: 'var(--ink-2)' }}>
                      <span className={`dot dot--${b.status}`} />
                      {BOT_STATUS_TEXT[b.status]}
                    </span>
                  </td>
                  <td className="proc-cell">
                    <b className="num">{b.pid ?? '—'}</b>
                    <span>端口 {b.port}</span>
                  </td>
                  <td className="num">{b.latency ? `${b.latency} ms` : '—'}</td>
                  <td className="num">{b.messages.toLocaleString()}</td>
                  <td className="num">{b.successRate ? `${b.successRate}%` : '—'}</td>
                  <td>
                    <div className="row-actions">
                      <button
                        className="icon-btn"
                        title={running ? '停止实例' : '启动实例'}
                        disabled={busy}
                        onClick={(e) => {
                          e.stopPropagation()
                          toggleBot(b.id)
                        }}
                      >
                        <Icon name={running ? 'pause' : 'play'} size={14} />
                      </button>
                      <button
                        className="icon-btn"
                        title="重启实例"
                        disabled={busy}
                        onClick={(e) => {
                          e.stopPropagation()
                          restartBot(b.id)
                        }}
                      >
                        <Icon name="refresh" size={14} />
                      </button>
                      <button
                        className="icon-btn"
                        title="打开实例工作台"
                        onClick={(e) => {
                          e.stopPropagation()
                          openBot(b.id)
                        }}
                      >
                        <Icon name="chevron" size={14} />
                      </button>
                    </div>
                  </td>
                </tr>
              )
            })}
            {!visible.length && (
              <tr className="table-empty-row">
                <td colSpan={7}>
                  <div className="table-empty">
                    <Icon name="search" size={18} />
                    <b>没有匹配的实例</b>
                    <span>尝试换一个关键词、状态或端口。</span>
                    <button className="btn btn--sm" onClick={() => { setFilter('all'); setPort('all'); setQuery('') }}>清空筛选</button>
                  </div>
                </td>
              </tr>
            )}
          </tbody>
        </table>
        <div className="table-foot">
          <span>匹配 {visible.length} 个 · 共 {bots.length} 个实例 · {online} 个在线</span>
          <div className="spacer" />
          <span>端口占用 {ports.length} 个 · 2 秒探活</span>
        </div>
      </div>
    </div>
  )
}
