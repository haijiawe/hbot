import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import { InspectionSettingsModal } from '../components/InspectionSettingsModal'
import { platformMeta } from '../data'
import { BOT_STATUS_TEXT } from '../labels'
import { useStore } from '../store'
import { fetchInspection, recoverInspection, updateInspectionAlert } from '../inspectionApi'
import type {
  InspectionAlert,
  InspectionAlertAction,
  InspectionBot,
  InspectionData,
  InspectionHealth,
  InspectionRecoveryState,
  InspectionRecoveryTask,
  InspectionSeverity,
} from '../inspectionApi'

type FilterKey = 'active' | 'handled' | 'all' | 'critical' | 'warning' | 'info'
type BusyKey = 'bot' | 'adapter' | 'ack' | 'unack' | 'silence' | 'unsilence' | ''
type Pending = { action: 'bot' | 'adapter'; ids: string[] } | null

const FILTERS: { key: FilterKey; label: string }[] = [
  { key: 'active', label: '待处理' },
  { key: 'handled', label: '已处理' },
  { key: 'all', label: '全部' },
  { key: 'critical', label: '严重' },
  { key: 'warning', label: '警告' },
  { key: 'info', label: '提示' },
]

const SEVERITY_TEXT: Record<InspectionSeverity, string> = {
  critical: '严重',
  warning: '警告',
  info: '提示',
}

const HEALTH_TEXT: Record<InspectionHealth, string> = {
  critical: '严重',
  warning: '警告',
  healthy: '健康',
  stopped: '已停止',
  idle: '未就绪',
}

const ADAPTER_TEXT: Record<string, string> = {
  not_implemented: '未实现',
  not_configured: '未配置',
  credentials_missing: '待配置',
  ready: '已就绪',
  connecting: '连接中',
  connected: '已连接',
  online: '在线',
  reconnecting: '重连中',
  degraded: '降级',
  error: '异常',
  stopped: '未启动',
}

const adapterText = (state: string) => ADAPTER_TEXT[state] || state || '未登记'

const adapterTone = (state: string) => {
  if (state === 'error') return 'critical'
  if (state === 'reconnecting' || state === 'degraded' || state === 'credentials_missing') return 'warning'
  if (state === 'stopped' || state === 'not_implemented' || state === 'not_configured') return 'muted'
  if (state === 'online' || state === 'connected' || state === 'ready') return 'ok'
  return 'muted'
}

const RECOVERY_STATE_TEXT: Record<InspectionRecoveryState, string> = {
  queued: '排队中',
  running: '检查中',
  succeeded: '已恢复',
  failed: '恢复失败',
  timeout: '恢复超时',
}

const RECOVERY_ACTION_TEXT = { bot: '重启实例', adapter: '重连适配器' } as const
const RECOVERY_ACTIVE = new Set<InspectionRecoveryState>(['queued', 'running'])

const recoveryTone = (state: InspectionRecoveryState) => {
  if (state === 'succeeded') return 'ok'
  if (state === 'failed' || state === 'timeout') return 'warn'
  return 'muted'
}

const recoveryAlertText = (state: InspectionRecoveryState) => {
  if (state === 'queued' || state === 'running') return '恢复检查中'
  if (state === 'succeeded') return '恢复后待复核'
  if (state === 'timeout') return '上次恢复超时'
  return '上次恢复失败'
}

const botDot = (status: InspectionBot['status']) => {
  if (status === 'online') return 'online'
  if (status === 'degraded') return 'degraded'
  return 'offline'
}

const timeOf = (iso?: string | null) => {
  if (!iso) return '当前快照'
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return date.toLocaleTimeString('zh-CN', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

const unique = (items: string[]) => [...new Set(items)]

export function Inspection() {
  const notify = useStore((s) => s.notify)
  const openBot = useStore((s) => s.openBot)
  const [data, setData] = useState<InspectionData | null>(null)
  const [loading, setLoading] = useState(true)
  const [refreshing, setRefreshing] = useState(false)
  const [error, setError] = useState('')
  const [filter, setFilter] = useState<FilterKey>('active')
  const [pending, setPending] = useState<Pending>(null)
  const [busy, setBusy] = useState<BusyKey>('')
  const [notice, setNotice] = useState<{ tone: 'ok' | 'warn'; text: string } | null>(null)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const requestSeq = useRef(0)

  const load = useCallback(async (signal?: AbortSignal, manual = false) => {
    const seq = ++requestSeq.current
    if (manual) setRefreshing(true)
    try {
      const next = await fetchInspection(undefined, signal)
      if (seq !== requestSeq.current) return
      setData(next)
      setError('')
    } catch (err) {
      if (signal?.aborted || seq !== requestSeq.current) return
      setError(err instanceof Error ? err.message : '巡检接口不可达')
    } finally {
      if (seq === requestSeq.current) {
        setLoading(false)
        setRefreshing(false)
      }
    }
  }, [])

  useEffect(() => {
    const controller = new AbortController()
    void load(controller.signal)
    const timer = window.setInterval(() => void load(controller.signal), 10_000)
    return () => {
      controller.abort()
      window.clearInterval(timer)
    }
  }, [load])

  const alerts = data?.alerts || []
  const summary = data?.summary
  const alertState = summary?.alertState
  const openAlerts = alerts.filter((alert) => (alert.status || 'open') === 'open' && alert.severity !== 'info')
  const activeCount = openAlerts.length
  const handledCount = alerts.filter((alert) => (alert.status || 'open') !== 'open' && alert.severity !== 'info').length
  const recoveryTasks = data?.recovery?.tasks || []
  const recoverySummary = data?.recovery?.summary
  const activeRecoveryTasks = recoveryTasks.filter((task) => RECOVERY_ACTIVE.has(task.state))
  const recoveryBusyFor = (botId: string, action: 'bot' | 'adapter') =>
    activeRecoveryTasks.some((task) => task.botId === botId && task.action === action)

  const filteredAlerts = useMemo(() => {
    if (filter === 'all') return alerts
    if (filter === 'active') return alerts.filter((alert) => (alert.status || 'open') === 'open' && alert.severity !== 'info')
    if (filter === 'handled') return alerts.filter((alert) => (alert.status || 'open') !== 'open' && alert.severity !== 'info')
    return alerts.filter((alert) => alert.severity === filter)
  }, [alerts, filter])

  const botTargets = useMemo(
    () =>
      unique(
        alerts
          .filter((alert) => (alert.status || 'open') === 'open' && alert.action === 'restart_bot')
          .map((alert) => alert.botId)
          .filter((botId) => !activeRecoveryTasks.some((task) => task.botId === botId && task.action === 'bot')),
      ),
    [alerts, activeRecoveryTasks],
  )
  const adapterTargets = useMemo(
    () =>
      unique(
        alerts
          .filter((alert) => (alert.status || 'open') === 'open' && alert.action === 'restart_adapter')
          .map((alert) => alert.botId)
          .filter((botId) => !activeRecoveryTasks.some((task) => task.botId === botId && task.action === 'adapter')),
      ),
    [alerts, activeRecoveryTasks],
  )

  const primaryAlertOf = (botId: string) =>
    alerts.find((alert) => alert.botId === botId && (alert.status || 'open') === 'open') || null

  const beginAlertAction = (alert: InspectionAlert) => {
    if (busy) return
    if (alert.action === 'restart_bot' || alert.action === 'restart_adapter') {
      const action = alert.action === 'restart_bot' ? 'bot' : 'adapter'
      if (recoveryBusyFor(alert.botId, action)) {
        setNotice({ tone: 'warn', text: `${alert.botId} 已有恢复任务在检查中，请等待结果或查看恢复任务` })
        return
      }
      setPending({ action, ids: [alert.botId] })
      setNotice(null)
      return
    }
    openBot(alert.botId)
    notify(alert.action === 'configure' ? '已打开实例；补全凭据后适配器会重新接入' : '已打开实例，可查看进程与日志')
  }

  const beginBulk = (action: 'bot' | 'adapter') => {
    if (busy) return
    const ids = action === 'bot' ? botTargets : adapterTargets
    if (!ids.length) {
      setNotice({ tone: 'warn', text: '目标都已有恢复任务在检查中，请等待结果' })
      return
    }
    setPending({ action, ids })
    setNotice(null)
  }

  const markAlert = async (alert: InspectionAlert, action: InspectionAlertAction) => {
    if (busy) return
    setBusy(action)
    setNotice(null)
    try {
      await updateInspectionAlert(alert.id, action, action === 'silence' ? { minutes: 60 } : {})
      const text =
        action === 'ack'
          ? '已确认告警；确认只表示已知悉，不改变实时故障状态'
          : action === 'unack'
            ? '已撤销确认，告警重新进入待处理'
            : action === 'silence'
              ? '已静默 1 小时；到期后自动回到待处理'
              : '已取消静默'
      setNotice({ tone: 'ok', text })
      await load()
    } catch (err) {
      setNotice({ tone: 'warn', text: err instanceof Error ? err.message : '告警状态更新失败' })
    } finally {
      setBusy('')
    }
  }

  const confirmRecovery = async () => {
    if (!pending || busy) return
    const action = pending.action
    const candidates = pending.ids.filter(
      (id) =>
        alerts.some((alert) => alert.botId === id && alert.action === (action === 'bot' ? 'restart_bot' : 'restart_adapter')) &&
        !recoveryBusyFor(id, action),
    )
    if (!candidates.length) {
      setPending(null)
      setNotice({ tone: 'warn', text: '目标已不在当前告警队列，或已有恢复任务在检查中' })
      return
    }
    setBusy(action)
    try {
      const result = await recoverInspection(action, candidates)
      const failed = result.results.filter((item) => !item.ok)
      const success = result.results.filter((item) => item.ok)
      const inProgress = result.results.filter((item) => item.inProgress).length
      setNotice({
        tone: failed.length ? 'warn' : 'ok',
        text: failed.length
          ? `已创建 ${success.length} 个恢复任务，${failed.length} 个未发起：${failed
              .map((item) => `${item.botId} ${item.inProgress ? '已有任务进行中' : item.reason || item.error || '失败'}`)
              .join('；')}`
          : `已创建 ${success.length} 个${action === 'bot' ? '实例重启' : '适配器重连'}恢复任务，正在做健康检查（最多 30 秒）${inProgress ? `；${inProgress} 个已有任务继续中` : ''}`,
      })
      setPending(null)
      await load()
    } catch (err) {
      setNotice({ tone: 'warn', text: err instanceof Error ? err.message : '恢复请求失败' })
    } finally {
      setBusy('')
    }
  }

  const renderActionButton = (alert: InspectionAlert, compact = false) => (
    <button
      type="button"
      className={`btn ${compact ? 'btn--sm' : ''} ${alert.action === 'configure' ? '' : 'btn--primary'}`}
      onClick={() => beginAlertAction(alert)}
      disabled={
        Boolean(busy) ||
        ((alert.action === 'restart_bot' || alert.action === 'restart_adapter') &&
          recoveryBusyFor(alert.botId, alert.action === 'restart_bot' ? 'bot' : 'adapter'))
      }
    >
      {actionLabel(alert)}
    </button>
  )

  const retryRecoveryTask = (task: InspectionRecoveryTask) => {
    if (busy || recoveryBusyFor(task.botId, task.action)) return
    const hasOpenAlert = alerts.some(
      (alert) =>
        alert.botId === task.botId &&
        (alert.status || 'open') === 'open' &&
        alert.action === (task.action === 'bot' ? 'restart_bot' : 'restart_adapter'),
    )
    if (!hasOpenAlert) {
      setNotice({ tone: 'warn', text: '该目标的告警已消失，不再需要恢复；如再次异常会生成新任务' })
      return
    }
    setPending({ action: task.action, ids: [task.botId] })
    setNotice(null)
  }

  if (loading && !data) {
    return (
      <div className="content-inner">
        <div className="panel card inspection-state">
          <Icon name="refresh" size={22} />
          <b>正在拉取巡检快照</b>
          <span>读取 9 个实例的进程、适配器、心跳与最近错误</span>
        </div>
      </div>
    )
  }

  if (!data && error) {
    return (
      <div className="content-inner">
        <div className="panel card inspection-state inspection-state--error">
          <Icon name="alert" size={22} />
          <b>运行层巡检接口不可达</b>
          <span>{error}</span>
          <button className="btn" onClick={() => void load(undefined, true)}>
            <Icon name="refresh" size={13} /> 重试
          </button>
        </div>
      </div>
    )
  }

  if (!data || !summary) {
    return (
      <div className="content-inner">
        <div className="panel card inspection-state">
          <Icon name="alert" size={22} />
          <b>暂无巡检快照</b>
          <span>运行层已连接，但没有返回可展示的实例状态。</span>
          <button className="btn" onClick={() => void load(undefined, true)}>重新拉取</button>
        </div>
      </div>
    )
  }

  return (
    <div className="content-inner inspection-page">
      <section className="kpis inspection-kpis">
        <div className="kpi card">
          <div className="kpi-label">
            <span className="dot dot--pulse" /> 在线实例
          </div>
          <div className="kpi-value">
            {summary.online}<small>/ {summary.total}</small>
          </div>
          <div className="kpi-foot">
            {summary.healthy} 健康 · {summary.degraded} 抖动 · {summary.offline} 离线
          </div>
        </div>
        <div className="kpi card" data-tone="critical">
          <div className="kpi-label">
            <Icon name="alert" size={13} /> 严重告警
          </div>
          <div className="kpi-value">{summary.critical}</div>
          <div className="kpi-foot">
            {summary.critical
              ? alertState && (alertState.acknowledged > 0 || alertState.silenced > 0)
                ? `${alertState.acknowledged + alertState.silenced} 条已确认/静默，故障仍未恢复`
                : '阻断级故障，优先恢复'
              : '当前无阻断级故障'}
          </div>
        </div>
        <div className="kpi card">
          <div className="kpi-label">
            <Icon name="refresh" size={13} /> 警告
          </div>
          <div className="kpi-value">{summary.warning}</div>
          <div className="kpi-foot">
            近 {summary.windowMinutes} 分钟错误日志 {summary.errorsInWindow} 条
            {alertState?.silenced ? ` · ${alertState.silenced} 条静默中` : ''}
          </div>
        </div>
        <div className="kpi card">
          <div className="kpi-label">
            <Icon name="key" size={13} /> 待配置
          </div>
          <div className="kpi-value">{summary.info}</div>
          <div className="kpi-foot">补全凭据后适配器才接入</div>
        </div>
      </section>

      <div className="inspection-toolbar">
        <span className="inspection-snapshot">
          <Icon name="clock" size={12} />
          巡检快照 {timeOf(summary.updatedAt)} · 每 10 秒刷新
        </span>
        <span className="inspection-supervisor">
          supervisor PID {data.supervisorPid || '—'} · 端口 {data.supervisorPort || '—'}
        </span>
        <div className="spacer" />
        {(botTargets.length > 0 || adapterTargets.length > 0) && (
          <div className="inspection-bulk-actions">
            {botTargets.length > 0 && (
              <button className="btn btn--sm" onClick={() => beginBulk('bot')} disabled={Boolean(busy)}>
                <Icon name="play" size={12} /> 重启异常实例 {botTargets.length}
              </button>
            )}
            {adapterTargets.length > 0 && (
              <button className="btn btn--sm" onClick={() => beginBulk('adapter')} disabled={Boolean(busy)}>
                <Icon name="refresh" size={12} /> 重连异常适配器 {adapterTargets.length}
              </button>
            )}
          </div>
        )}
        <button className="btn btn--sm" onClick={() => setSettingsOpen(true)} disabled={Boolean(busy)}>
          <Icon name="settings" size={12} /> 巡检设置{data.notify?.enabled ? ' · 通知已开' : ''}
        </button>
        <button className="btn btn--sm" onClick={() => void load(undefined, true)} disabled={refreshing}>
          <Icon name="refresh" size={12} /> {refreshing ? '刷新中' : '刷新'}
        </button>
      </div>

      {error && data && (
        <div className="inspection-banner" data-tone="warn">
          <Icon name="alert" size={14} />
          巡检刷新失败，当前保留上一次快照：{error}
        </div>
      )}

      {notice && (
        <div className="inspection-banner" data-tone={notice.tone}>
          <Icon name={notice.tone === 'ok' ? 'check' : 'alert'} size={14} />
          {notice.text}
          <button className="inspection-banner-close" onClick={() => setNotice(null)} aria-label="关闭提示">
            <Icon name="x" size={12} />
          </button>
        </div>
      )}

      {recoveryTasks.length > 0 && (
        <section className="panel card inspection-recovery-panel" aria-label="恢复任务">
          <div className="panel-head">
            <div>
              <div className="panel-title">恢复任务</div>
              <div className="panel-sub">
                重启实例看进程在线与当前 PID 探活；重连适配器还要求适配器已连接，失败不会自动改告警状态
              </div>
            </div>
            <span className="chip">
              {activeRecoveryTasks.length > 0
                ? `${activeRecoveryTasks.length} 个检查中`
                : `最近 ${recoveryTasks.length} 个`}
              {recoverySummary
                ? ` · 成功 ${recoverySummary.succeeded} · 失败 ${recoverySummary.failed} · 超时 ${recoverySummary.timeout}`
                : ''}
            </span>
          </div>
          <div className="inspection-recovery-list">
            {recoveryTasks.slice(0, 8).map((task) => {
              const active = RECOVERY_ACTIVE.has(task.state)
              const retryable = task.state === 'failed' || task.state === 'timeout'
              return (
                <div className="inspection-recovery-row" data-tone={recoveryTone(task.state)} key={task.id}>
                  <span className="inspection-recovery-state" data-tone={recoveryTone(task.state)}>
                    {RECOVERY_STATE_TEXT[task.state]}
                  </span>
                  <div className="inspection-recovery-main">
                    <div className="inspection-recovery-title">
                      <b>{task.botName || task.botId}</b>
                      <span>{task.botId} · {RECOVERY_ACTION_TEXT[task.action]}</span>
                    </div>
                    <div className="inspection-recovery-detail">
                      {active
                        ? `${task.state === 'queued' ? '等待开始' : `已检查 ${task.attempts} 次`}${task.lastError ? ` · ${task.lastError}` : ' · 等待健康条件'}`
                        : task.reason || task.lastError || '—'}
                      {(task.oldPid || task.newPid) ? ` · PID ${task.oldPid ?? '—'} → ${task.newPid ?? '—'}` : ''}
                      {' · '}{timeOf(task.completedAt || task.createdAt)}
                    </div>
                  </div>
                  {active ? (
                    <span className="inspection-recovery-running">
                      <Icon name="refresh" size={12} /> 检查中
                    </span>
                  ) : retryable ? (
                    <button
                      type="button"
                      className="btn btn--sm"
                      onClick={() => retryRecoveryTask(task)}
                      disabled={Boolean(busy) || recoveryBusyFor(task.botId, task.action)}
                    >
                      再次尝试
                    </button>
                  ) : (
                    <span className="inspection-recovery-closed">已闭环</span>
                  )}
                </div>
              )
            })}
          </div>
        </section>
      )}

      <section className="panel card inspection-health-panel">
        <div className="panel-head">
          <div>
            <div className="panel-title">实例健康矩阵</div>
            <div className="panel-sub">进程状态与适配器状态分开判断；缺凭据不升级为严重故障</div>
          </div>
          <span className="chip">{summary.total} 个实例</span>
        </div>
        <div className="table-wrap">
          <table className="table inspection-table">
            <thead>
              <tr>
                <th>实例</th>
                <th>进程</th>
                <th>适配器</th>
                <th>心跳 / 探活</th>
                <th>成功率</th>
                <th>重启 / 崩溃</th>
                <th>告警</th>
                <th>动作</th>
              </tr>
            </thead>
            <tbody>
              {data.bots.map((bot) => {
                const alert = primaryAlertOf(bot.id)
                return (
                  <tr key={bot.id} data-health={bot.health}>
                    <td>
                      <div className="cell-bot">
                        <span className="platform-badge" style={{ background: platformMeta[bot.platform].color }}>
                          {platformMeta[bot.platform].short}
                        </span>
                        <div>
                          <div className="cell-name">{bot.name}</div>
                          <span className="cell-sub">{bot.id} · {bot.port}</span>
                        </div>
                      </div>
                    </td>
                    <td>
                      <span className="inspection-status" data-status={bot.status}>
                        <span className={`dot dot--${botDot(bot.status)}`} />
                        {BOT_STATUS_TEXT[bot.status]}
                      </span>
                      <span className="cell-sub">{bot.pid ? `PID ${bot.pid}` : bot.desiredRunning ? '期望运行' : '手动停止'}</span>
                    </td>
                    <td>
                      <span className="inspection-adapter" data-tone={adapterTone(bot.adapter.state)}>
                        <span className={`dot dot--${adapterTone(bot.adapter.state)}`} />
                        {adapterText(bot.adapter.state)}
                      </span>
                      <span className="cell-sub">{bot.adapter.label || '未登记适配器'}</span>
                    </td>
                    <td>
                      <span className="inspection-num">{bot.latency || '—'}<small> ms</small></span>
                      <span className="cell-sub">{bot.lastProbe?.at ? `探活 ${bot.lastProbe.at}` : '暂无探活'}</span>
                    </td>
                    <td>
                      <span className="inspection-num">{bot.successRate || 0}<small> %</small></span>
                      <span className="cell-sub">{bot.messages} 条已处理</span>
                    </td>
                    <td>
                      <span className="inspection-num">{bot.restarts}<small> / {bot.crashes}</small></span>
                      <span className="cell-sub">累计重启 / 异常退出</span>
                    </td>
                    <td>
                      <span className="inspection-counts">
                        {bot.criticalCount > 0 && <i data-tone="critical">{bot.criticalCount}</i>}
                        {bot.warningCount > 0 && <i data-tone="warning">{bot.warningCount}</i>}
                        {bot.infoCount > 0 && <i data-tone="info">{bot.infoCount}</i>}
                        {!bot.alertCount && !bot.infoCount && <span className="cell-sub">—</span>}
                      </span>
                    </td>
                    <td>
                      {alert ? renderActionButton(alert, true) : (
                        <button className="btn btn--sm btn--ghost" onClick={() => openBot(bot.id)}>查看</button>
                      )}
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      </section>

      <div className="grid-main inspection-lower">
        <section className="panel card inspection-alert-panel">
          <div className="panel-head">
            <div>
              <div className="panel-title">告警队列</div>
              <div className="panel-sub">按严重程度排序 · 恢复动作只对当前告警目标生效</div>
            </div>
            <div className="inspection-filters">
              {FILTERS.map((item) => {
                const count =
                  item.key === 'all'
                    ? alerts.length
                    : item.key === 'active'
                      ? activeCount
                      : item.key === 'handled'
                        ? handledCount
                        : alerts.filter((alert) => alert.severity === item.key).length
                return (
                  <button
                    key={item.key}
                    className="filter"
                    data-active={filter === item.key}
                    onClick={() => setFilter(item.key)}
                  >
                    {item.label}<b>{count}</b>
                  </button>
                )
              })}
            </div>
          </div>

          {pending && (
            <div className="inspection-confirm" data-action={pending.action}>
              <div>
                <b>{pending.action === 'bot' ? `确认重启 ${pending.ids.length} 个实例？` : `确认重连 ${pending.ids.length} 个适配器？`}</b>
                <span>目标：{pending.ids.join('、')}。动作会创建恢复任务，健康检查最多 30 秒；结果在恢复任务面板查看。</span>
              </div>
              <div className="inspection-confirm-actions">
                <button className="btn btn--primary btn--sm" onClick={() => void confirmRecovery()} disabled={Boolean(busy)}>
                  {busy ? '执行中…' : '确认执行'}
                </button>
                <button className="btn btn--ghost btn--sm" onClick={() => setPending(null)} disabled={Boolean(busy)}>
                  取消
                </button>
              </div>
            </div>
          )}

          <div className="inspection-alert-list">
            {filteredAlerts.length === 0 ? (
              <div className="inspection-empty">
                <Icon name="check" size={20} />
                <b>{filter === 'active' ? '当前没有待处理告警' : filter === 'handled' ? '还没有已处理的告警' : '当前筛选下没有告警'}</b>
                <span>
                  {filter === 'active' && summary.info
                    ? `还有 ${summary.info} 条待配置提示，补凭据后即可接入。`
                    : filter === 'active' && handledCount
                      ? `有 ${handledCount} 条已确认或静默，故障仍在持续跟踪。`
                      : '实例状态会随巡检快照自动更新。'}
                </span>
                {filter === 'active' && handledCount > 0 && (
                  <button className="btn btn--sm" onClick={() => setFilter('handled')}>查看 {handledCount} 条已处理</button>
                )}
                {filter === 'active' && handledCount === 0 && summary.info > 0 && (
                  <button className="btn btn--sm" onClick={() => setFilter('info')}>查看 {summary.info} 条提示</button>
                )}
              </div>
            ) : (
              filteredAlerts.map((alert) => (
                <article className="inspection-alert" data-severity={alert.severity} key={alert.id}>
                  <div className="inspection-alert-side">
                    <span className="inspection-severity" data-severity={alert.severity}>{SEVERITY_TEXT[alert.severity]}</span>
                    <span className="inspection-alert-code">{alert.code}</span>
                  </div>
                  <div className="inspection-alert-body">
                    <div className="inspection-alert-title">
                      <b>{alert.title}</b>
                      <span className="inspection-alert-bot">
                        {platformMeta[alert.platform].label} · {alert.botName}
                      </span>
                      <time>{alert.since ? timeOf(alert.since) : '当前快照'}</time>
                      {(alert.status || 'open') !== 'open' && (
                        <span className="inspection-alert-state" data-status={alert.status}>
                          {alert.status === 'silenced'
                            ? `静默至 ${timeOf(alert.silencedUntil)}`
                            : `已确认${alert.acknowledgedBy ? ` · ${alert.acknowledgedBy}` : ''}`}
                        </span>
                      )}
                      {alert.recovery && (
                        <span
                          className="inspection-alert-recovery"
                          data-state={alert.recovery.state}
                          title={alert.recovery.reason || ''}
                        >
                          {recoveryAlertText(alert.recovery.state)}
                        </span>
                      )}
                    </div>
                    <p>{alert.detail || '—'}</p>
                    {alert.evidence.length > 0 && (
                      <div className="inspection-evidence">
                        {alert.evidence.slice(0, 3).map((item, index) => (
                          <span key={`${alert.id}-${index}`} title={item}>{item}</span>
                        ))}
                      </div>
                    )}
                    <div className="inspection-alert-meta">
                      <span>首次发现 {timeOf(alert.firstSeenAt)}</span>
                      <span>第 {alert.occurrences || 1} 次出现</span>
                      {(alert.status || 'open') !== 'open' && <span>确认/静默不改变故障判定</span>}
                    </div>
                    <div className="inspection-alert-actions">
                      {renderActionButton(alert)}
                      <button
                        className="btn btn--sm btn--ghost"
                        onClick={() => void markAlert(alert, (alert.status || 'open') === 'acknowledged' ? 'unack' : 'ack')}
                        disabled={Boolean(busy)}
                      >
                        {(alert.status || 'open') === 'acknowledged' ? '撤销确认' : '确认'}
                      </button>
                      <button
                        className="btn btn--sm btn--ghost"
                        onClick={() => void markAlert(alert, (alert.status || 'open') === 'silenced' ? 'unsilence' : 'silence')}
                        disabled={Boolean(busy)}
                      >
                        {(alert.status || 'open') === 'silenced' ? '取消静默' : '静默 1h'}
                      </button>
                      <button className="btn btn--sm btn--ghost" onClick={() => openBot(alert.botId)}>
                        查看实例 <Icon name="arrow" size={11} />
                      </button>
                    </div>
                  </div>
                </article>
              ))
            )}
          </div>
        </section>

        <section className="panel card inspection-event-panel">
          <div className="panel-head">
            <div>
              <div className="panel-title">事件时间线</div>
              <div className="panel-sub">近 {summary.windowMinutes} 分钟 · 启动、重连与错误</div>
            </div>
            <span className="chip">{data.events.length} 条</span>
          </div>
          {data.events.length === 0 ? (
            <div className="inspection-empty inspection-empty--small">
              <Icon name="logs" size={18} />
              <b>窗口内没有事件</b>
              <span>运行层仍在轮询，事件会实时进入这里。</span>
            </div>
          ) : (
            <div className="events inspection-events">
              {data.events.slice(0, 14).map((event) => (
                <div className="event" key={event.id}>
                  <time>{event.at}</time>
                  <i className={`dot dot--${event.level === 'error' ? 'critical' : event.level === 'warn' ? 'degraded' : 'online'}`} />
                  <p title={`${event.botId} ${event.text}`}>
                    <b>{event.botId}</b> {event.text}
                    {(event.count || 1) > 1 && <span className="inspection-event-repeat">×{event.count}</span>}
                  </p>
                </div>
              ))}
            </div>
          )}
        </section>
      </div>

      <details className="panel card inspection-rules">
        <summary>
          <span>巡检规则与阈值口径</span>
          <span className="panel-sub">
            严重 {summary.critical} · 警告 {summary.warning} · 提示 {summary.info}
            {alertState ? ` · 已确认 ${alertState.acknowledged} · 静默 ${alertState.silenced}` : ''}
          </span>
        </summary>
        <div className="inspection-rule-grid">
          {data.rules.map((rule) => (
            <div className="inspection-rule" key={rule.id}>
              <span className="inspection-severity" data-severity={rule.severity}>{SEVERITY_TEXT[rule.severity]}</span>
              <b>{rule.title}</b>
              <span>{rule.threshold}</span>
            </div>
          ))}
        </div>
      </details>

      {settingsOpen && (
        <InspectionSettingsModal
          onClose={() => setSettingsOpen(false)}
          onSaved={() => void load(undefined, true)}
          bots={data?.bots ?? []}
        />
      )}
    </div>
  )
}

function actionLabel(alert: InspectionAlert) {
  if (alert.action === 'restart_bot') return '重启实例'
  if (alert.action === 'restart_adapter') return '重连适配器'
  if (alert.action === 'configure') return '去补凭据'
  return '查看实例'
}
