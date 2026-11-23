import { useMemo, useState } from 'react'
import { Icon } from '../components/Icon'
import { LOG_LEVELS, LOG_LEVEL_TEXT } from '../labels'
import { useStore } from '../store'
import type { LogEntry } from '../types'

export function Logs() {
  const logs = useStore((s) => s.logs)
  const bots = useStore((s) => s.bots)
  const notify = useStore((s) => s.notify)
  const [level, setLevel] = useState<(typeof LOG_LEVELS)[number]>('all')
  const [botFilter, setBotFilter] = useState('all')
  const [query, setQuery] = useState('')
  const [paused, setPaused] = useState(false)
  const [snapshot, setSnapshot] = useState<LogEntry[] | null>(null)

  const rows = paused && snapshot ? snapshot : logs
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    return rows.filter((l) => {
      if (level !== 'all' && l.level !== level) return false
      if (botFilter !== 'all' && l.bot !== botFilter) return false
      if (q && !`${l.text} ${l.bot} ${l.at}`.toLowerCase().includes(q)) return false
      return true
    })
  }, [rows, level, botFilter, query])

  const count = (key: LogEntry['level']) => rows.filter((l) => l.level === key).length
  const exportLogs = () => {
    const body = visible
      .map((l) => `${l.at}\t${LOG_LEVEL_TEXT[l.level]}\t${l.bot}\t${l.text}`)
      .join('\n')
    const blob = new Blob([body], { type: 'text/plain;charset=utf-8' })
    const link = document.createElement('a')
    link.href = URL.createObjectURL(blob)
    link.download = `botdeck-logs-${new Date().toISOString().slice(0, 10)}.log`
    link.click()
    URL.revokeObjectURL(link.href)
    notify(`已导出 ${visible.length} 条日志`)
  }
  const togglePause = () => {
    if (paused) {
      setSnapshot(null)
      setPaused(false)
      notify('已恢复实时日志')
    } else {
      setSnapshot(logs)
      setPaused(true)
      notify('已暂停，当前画面保留')
    }
  }
  const resetFilters = () => {
    setLevel('all')
    setBotFilter('all')
    setQuery('')
  }

  return (
    <div className="content-inner">
      <div className="log-sum">
        <span>共 <b>{rows.length}</b> 条</span>
        <span><i className="log-dot" data-tone="info" />信息 <b>{count('info')}</b></span>
        <span><i className="log-dot" data-tone="warn" />告警 <b>{count('warn')}</b></span>
        <span><i className="log-dot" data-tone="error" />错误 <b>{count('error')}</b></span>
        <div className="spacer" />
        <span className="panel-sub">当前缓存 {rows.length} 条 · 2 秒探活写入</span>
      </div>

      <div className="toolbar toolbar--wrap">
        {LOG_LEVELS.map((l) => (
          <button key={l} className="filter" data-active={level === l} onClick={() => setLevel(l)}>
            {l === 'all' ? '全部' : LOG_LEVEL_TEXT[l]}
            <b>{l === 'all' ? rows.length : count(l)}</b>
          </button>
        ))}
        <div className="spacer" />
        <label className="table-search">
          <Icon name="search" size={12} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="搜索日志内容 / 实例" aria-label="搜索日志" />
        </label>
        <div className="select-wrap">
          <select value={botFilter} onChange={(e) => setBotFilter(e.target.value)} aria-label="按实例筛选">
            <option value="all">全部实例</option>
            {bots.map((b) => (
              <option key={b.id} value={b.id}>{b.name} · {b.id}</option>
            ))}
          </select>
          <Icon name="chevron" size={11} />
        </div>
        <button className="btn btn--sm" onClick={togglePause}>
          <Icon name={paused ? 'play' : 'pause'} size={12} />
          {paused ? '继续' : '暂停'}
        </button>
        <button className="btn btn--sm" onClick={exportLogs} disabled={!visible.length}>
          <Icon name="download" size={12} />
          导出
        </button>
      </div>

      <div className="card log-panel">
        <div className="log-table-head">
          <span>时间</span>
          <span>级别</span>
          <span>实例</span>
          <span>内容</span>
        </div>
        <div className="logs logs--page">
          {visible.map((l) => (
            <div key={l.id} className="log-row">
              <time>{l.at}</time>
              <span className="log-level" data-level={l.level}>{LOG_LEVEL_TEXT[l.level]}</span>
              <span className="log-bot">{l.bot}</span>
              <span className="log-text" title={l.text}>{l.text}</span>
            </div>
          ))}
          {!visible.length && (
            <div className="log-empty">
              <Icon name="search" size={17} />
              <b>没有符合条件的日志</b>
              <span>换个级别或关键词，也可以清空筛选。</span>
              <button className="btn btn--sm" onClick={resetFilters}>清空筛选</button>
            </div>
          )}
        </div>
      </div>

      <div className="panel card">
        <div className="panel-head">
          <div>
            <div className="panel-title">日志出口</div>
            <div className="panel-sub">多实例建议统一收集，不要挨个翻容器日志</div>
          </div>
        </div>
        <div className="form-note" style={{ lineHeight: 1.9 }}>
          标准输出 → 按大小轮转（20MB × 3）；关键事件另写结构化日志到数据库，供面板按实例 / 级别 / 关键词过滤。<br />
          错误级别会自动触发 Agent 排查任务，并把结论写回右侧会话。
        </div>
      </div>
    </div>
  )
}
