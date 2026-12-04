/**
 * 巡检页（`inspection_snapshot` + `inspection_alert_set` + `inspection_settings_*`）。
 *
 * 聚合每个 Bot 的运行指标 + 最近 200 条日志的错误/警告计数；告警确认/静默
 * 会落到 `inspection_alert_states`，重启后仍在。阈值/通知/自动恢复写
 * `.hbot/inspection.json`；自动恢复由核心常驻 tick 执行，这里只展示真实恢复记录，
 * 不把“按钮”伪装成恢复动作。
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, statusDotClass } from '../../lib/bot-action'
import { getInspectionSnapshot, setInspectionAlert, setInspectionSettings } from '../../lib/hub-api'
import '../../styles/hub-inspection.css'
import type {
  InspectionAlertAction,
  InspectionBotView,
  InspectionSettingsPatch,
  InspectionSettingsView,
  InspectionSnapshot,
} from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { formatDuration, formatTime, platformLabel } from '../../lib/project-facts'
import { useRunStore } from '../../stores/run-store'

interface HubInspectionProps {
  onNavigate: (page: 'logs' | 'overview') => void
}

/** 轮询间隔：与启动台的 runtime 轮询一致，避免两个面板的“最近活动”对不上。 */
const POLL_MS = 5000

export function HubInspection({ onNavigate }: HubInspectionProps) {
  const [snapshot, setSnapshot] = useState<InspectionSnapshot | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [pendingBot, setPendingBot] = useState<string | null>(null)
  const [pendingAlert, setPendingAlert] = useState<string | null>(null)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const inspectionNotice = useRunStore((state) => state.inspectionNotice)
  const lastNoticeId = useRef(inspectionNotice?.id ?? 0)

  useEffect(() => {
    let active = true
    const load = (showSpinner: boolean) => {
      if (showSpinner) setLoading(true)
      void getInspectionSnapshot()
        .then((next) => {
          if (!active) return
          setSnapshot(next)
          setError(null)
        })
        .catch((reason: unknown) => {
          if (!active) return
          setError(reason instanceof Error ? reason.message : String(reason))
        })
        .finally(() => {
          if (active) setLoading(false)
        })
    }
    load(true)
    const timer = window.setInterval(() => load(false), POLL_MS)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [])

  const refresh = useCallback(() => {
    setLoading(true)
    void getInspectionSnapshot()
      .then((next) => {
        setSnapshot(next)
        setError(null)
      })
      .catch((reason: unknown) => setError(reason instanceof Error ? reason.message : String(reason)))
      .finally(() => setLoading(false))
  }, [])

  // 自动恢复通知到达时立刻回读一次，不等 5 秒轮询；投递记录和恢复行一起刷新。
  // 挂载时已经带了旧通知（例如从别的页面切回来）不再重复请求，首屏 load 已经覆盖。
  useEffect(() => {
    if (inspectionNotice === null || inspectionNotice.id === lastNoticeId.current) return
    lastNoticeId.current = inspectionNotice.id
    refresh()
  }, [inspectionNotice, refresh])

  /**
   * 对“没在跑”的 Bot 发起一次真实 `bot_start`（不是假恢复）。
   *
   * 已经在跑的 Bot 不显示这个按钮：`bot_start` 对运行中的 bot 是冲突（`-32003`），
   * 那会变成用户点了没反应的假按钮；启动/停止切换中也不重复点。启动后等一拍再读快照，
   * 让状态反映到表里。
   */
  const startBot = (botId: string) => {
    setPendingBot(botId)
    void dispatch({ type: 'bot.start', botId })
      .then(() => {
        window.setTimeout(refresh, 400)
      })
      .catch((reason: unknown) => setError(reason instanceof Error ? reason.message : String(reason)))
      .finally(() => setPendingBot(null))
  }

  /** 确认 / 静默 / 清除告警；写入后等一拍读回新状态，不在前端自己改快照。 */
  const changeAlert = (botId: string, action: InspectionAlertAction, minutes: number | null = null) => {
    setPendingAlert(`${botId}:${action}`)
    void setInspectionAlert(botId, action, minutes)
      .then(() => {
        window.setTimeout(refresh, 300)
      })
      .catch((reason: unknown) => setError(reason instanceof Error ? reason.message : String(reason)))
      .finally(() => setPendingAlert(null))
  }

  const bots = snapshot?.bots ?? []
  const openAlerts = bots.filter((bot) => bot.alertPhase === 'open').length
  const riskyBots = bots.filter(
    (bot) =>
      bot.degraded === true ||
      bot.recentErrors > 0 ||
      (bot.consecutiveFailures ?? 0) > 0 ||
      bot.alertPhase === 'open' ||
      bot.stale,
  )
  const firstRisky = riskyBots[0] ?? null
  const stopped = Math.max(0, bots.length - (snapshot?.running ?? 0))
  const errorTotal = bots.reduce((sum, bot) => sum + bot.recentErrors, 0)
  const warningTotal = bots.reduce((sum, bot) => sum + bot.recentWarnings, 0)
  const hero =
    snapshot === null
      ? null
      : bots.length === 0
        ? {
            tone: 'plain' as const,
            chip: '没有 Bot',
            title: '还没有可巡检的 Bot',
            detail: '巡检按 Bot 汇总运行指标和最近日志；先到启动页创建一个 Bot。',
            actions: [{ label: '去启动页', run: () => onNavigate('overview') }],
          }
        : firstRisky !== null
          ? {
              tone:
                firstRisky.degraded === true || firstRisky.recentErrors > 0 || (firstRisky.consecutiveFailures ?? 0) > 0
                  ? ('bad' as const)
                  : ('warn' as const),
              chip: `${riskyBots.length} 台待看`,
              title: `先看：${firstRisky.name}`,
              detail: [
                firstRisky.degraded === true ? '已降级' : null,
                (firstRisky.consecutiveFailures ?? 0) > 0 ? `连续失败 ${firstRisky.consecutiveFailures} 次` : null,
                firstRisky.recentErrors > 0
                  ? `最近 ${snapshot.window} 条日志里 ${firstRisky.recentErrors} 条 error`
                  : null,
                firstRisky.alertPhase === 'open' ? '告警未处置' : null,
                firstRisky.stale ? '最近活动超过阈值' : null,
              ]
                .filter((line): line is string => line !== null)
                .join(' · '),
              actions: [
                {
                  label: '定位这台',
                  run: () => {
                    document
                      .getElementById(`inspection-bot-${firstRisky.botId}`)
                      ?.scrollIntoView?.({ behavior: 'smooth', block: 'center' })
                  },
                },
                { label: '看原始日志', run: () => onNavigate('logs') },
              ],
            }
          : stopped > 0
            ? {
                tone: 'warn' as const,
                chip: '运行态',
                title: `没有告警，但有 ${stopped} 台未运行`,
                detail: `巡检只统计日志与运行指标；最近 ${snapshot.window} 条日志里 ${errorTotal} 条 error、${warningTotal} 条 warn。要恢复运行去启动页。`,
                actions: [
                  { label: '去启动页', run: () => onNavigate('overview') },
                  { label: '看原始日志', run: () => onNavigate('logs') },
                ],
              }
            : {
                tone: 'ok' as const,
                chip: '全部通过',
                title: '没有需要处理的告警',
                detail: `${snapshot.running} 台运行中；最近 ${snapshot.window} 条日志里 ${errorTotal} 条 error、${warningTotal} 条 warn。`,
                actions: [{ label: '看原始日志', run: () => onNavigate('logs') }],
              }

  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="alert" size={13} />
            INSPECTION
          </span>
          <h1 className="bd-title">巡检</h1>
          <p className="bd-sub">
            当前项目每个 Bot 的运行指标与最近 {snapshot?.window ?? 200} 条日志。告警可确认或静默；新的 error
            会重新打开。
          </p>
        </div>
        <div className="bd-page__actions">
          <button type="button" className="bd-btn" onClick={refresh} disabled={loading}>
            {loading ? '刷新中…' : '刷新'}
          </button>
        </div>
      </div>

      {error !== null ? (
        <div className="bd-card bd-card--danger" role="alert">
          读取巡检快照失败：{error}
        </div>
      ) : null}

      {inspectionNotice !== null ? (
        <p className="bd-note" role="status">
          最近一条巡检通知：{inspectionNotice.botName} 第 {inspectionNotice.attempt} 次
          {inspectionNotice.outcome === 'started' ? '已拉起' : '恢复失败'}
          {inspectionNotice.error === null ? '。' : `（${inspectionNotice.error}）。`}
          {formatTime(inspectionNotice.at)}
        </p>
      ) : null}

      {snapshot === null ? (
        error === null ? (
          <div className="bd-card bd-card--center">正在读取巡检快照…</div>
        ) : null
      ) : (
        <>
          <div className="bd-kpis">
            <InspectionKpi label="运行中" value={snapshot.running} tone="ok" />
            <InspectionKpi label="降级" value={snapshot.degraded} tone={snapshot.degraded > 0 ? 'warn' : 'plain'} />
            <InspectionKpi label="异常" value={snapshot.failing} tone={snapshot.failing > 0 ? 'bad' : 'plain'} />
            <InspectionKpi label="未处置" value={openAlerts} tone={openAlerts > 0 ? 'bad' : 'plain'} />
          </div>

          {hero !== null ? (
            <section className="bd-inspection-hero" data-tone={hero.tone} aria-labelledby="bd-inspection-next">
              <div className="bd-inspection-hero__main">
                <div className="bd-inspection-hero__top">
                  <span className="bd-inspection-hero__meta">更新于 {formatTime(snapshot.generatedAt)}</span>
                  <span
                    className={
                      hero.tone === 'ok'
                        ? 'bd-chip bd-chip--ok'
                        : hero.tone === 'warn'
                          ? 'bd-chip bd-chip--warn'
                          : hero.tone === 'bad'
                            ? 'bd-chip bd-chip--danger'
                            : 'bd-chip'
                    }
                  >
                    {hero.chip}
                  </span>
                </div>
                <h2 id="bd-inspection-next">{hero.title}</h2>
                <p>{hero.detail}</p>
                <div className="bd-inspection-hero__actions">
                  {hero.actions.map((action, index) => (
                    <button
                      key={action.label}
                      type="button"
                      className={index === 0 ? 'bd-btn bd-btn--primary bd-btn--sm' : 'bd-btn bd-btn--sm'}
                      onClick={action.run}
                    >
                      {action.label}
                    </button>
                  ))}
                </div>
              </div>
            </section>
          ) : null}

          {snapshot.bots.length === 0 ? (
            <div className="bd-card bd-card--center">
              这个项目还没有 Bot。{'\u00a0'}
              <button type="button" className="bd-link" onClick={() => onNavigate('overview')}>
                去启动页
              </button>
            </div>
          ) : (
            <section className="bd-card bd-table-card">
              <table className="bd-table">
                <thead>
                  <tr>
                    <th>Bot</th>
                    <th>状态</th>
                    <th>运行</th>
                    <th>最近日志</th>
                    <th>最近活动</th>
                    <th>告警</th>
                    <th>操作</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.bots.map((bot) => {
                    const risky =
                      bot.degraded === true ||
                      bot.recentErrors > 0 ||
                      (bot.consecutiveFailures ?? 0) > 0 ||
                      bot.alertPhase === 'open' ||
                      bot.stale
                    return (
                      <tr
                        key={bot.botId}
                        id={`inspection-bot-${bot.botId}`}
                        className={risky ? 'bd-table__row--risky' : undefined}
                      >
                        <td data-label="Bot">
                          <b>{bot.name}</b>
                          <small>{platformLabel(bot.platform)}</small>
                        </td>
                        <td data-label="状态">
                          <span className={statusDotClass(bot.status)} aria-hidden="true" />
                          {BOT_STATUS_LABEL[bot.status]}
                          {bot.degraded === true ? <em className="bd-tag bd-tag--warn">降级</em> : null}
                          {bot.stale ? <em className="bd-tag bd-tag--warn">无活动</em> : null}
                        </td>
                        <td data-label="运行">
                          <span>{bot.uptimeSec === null ? '未运行' : formatDuration(bot.uptimeSec)}</span>
                          <small>
                            队列 {bot.queueDepth ?? '—'} · 连续失败 {bot.consecutiveFailures ?? '—'}
                          </small>
                        </td>
                        <td data-label="最近日志">
                          <span className={bot.recentErrors > 0 ? 'bd-num bd-num--bad' : 'bd-num'}>
                            错误 {bot.recentErrors}
                          </span>
                          <small>
                            警告 {bot.recentWarnings} · 共 {bot.recentLogs}
                          </small>
                        </td>
                        <td data-label="最近活动">{bot.lastLogAt === null ? '—' : formatTime(bot.lastLogAt)}</td>
                        <td data-label="告警">
                          {bot.alertPhase === 'clear' ? (
                            <span className="bd-note">—</span>
                          ) : (
                            <div className="bd-alert-cell">
                              {bot.alertPhase === 'open' ? <em className="bd-tag bd-tag--bad">未处置</em> : null}
                              {bot.alertPhase === 'acknowledged' ? (
                                <em className="bd-tag">
                                  已确认{bot.acknowledgedAt === null ? '' : ` ${formatTime(bot.acknowledgedAt)}`}
                                </em>
                              ) : null}
                              {bot.alertPhase === 'silenced' ? (
                                <em className="bd-tag bd-tag--warn">
                                  静默至{bot.silencedUntil === null ? '—' : ` ${formatTime(bot.silencedUntil)}`}
                                </em>
                              ) : null}
                              {bot.alertPhase === 'open' ? (
                                <>
                                  <button
                                    type="button"
                                    className="bd-btn bd-btn--sm"
                                    onClick={() => changeAlert(bot.botId, 'ack')}
                                    disabled={pendingAlert === `${bot.botId}:ack`}
                                  >
                                    确认
                                  </button>
                                  <button
                                    type="button"
                                    className="bd-btn bd-btn--sm"
                                    onClick={() => changeAlert(bot.botId, 'silence', 60)}
                                    disabled={pendingAlert === `${bot.botId}:silence`}
                                  >
                                    静默 1h
                                  </button>
                                </>
                              ) : (
                                <button
                                  type="button"
                                  className="bd-btn bd-btn--sm"
                                  onClick={() => changeAlert(bot.botId, 'clear')}
                                  disabled={pendingAlert === `${bot.botId}:clear`}
                                >
                                  恢复告警
                                </button>
                              )}
                            </div>
                          )}
                        </td>
                        <td data-label="操作">
                          {bot.status === 'running' ? (
                            <span className="bd-note">运行中</span>
                          ) : bot.status === 'starting' || bot.status === 'stopping' ? (
                            <span className="bd-note">切换中</span>
                          ) : (
                            <button
                              type="button"
                              className="bd-btn bd-btn--sm"
                              onClick={() => startBot(bot.botId)}
                              disabled={pendingBot === bot.botId}
                            >
                              {pendingBot === bot.botId ? '启动中…' : '启动'}
                            </button>
                          )}
                        </td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </section>
          )}

          <section className="bd-card bd-table-card bd-inspection-settings" data-open={settingsOpen ? 'true' : 'false'}>
            <button
              type="button"
              className="bd-inspection-settings__summary"
              aria-expanded={settingsOpen}
              aria-controls="bd-inspection-settings-body"
              onClick={() => setSettingsOpen((open) => !open)}
            >
              <span>
                <span className="bd-inspection-settings__title">阈值与自动恢复</span>
                <span className="bd-inspection-settings__meta">
                  错误 ≥ {snapshot.settings.errorThreshold} · 警告 ≥ {snapshot.settings.warningThreshold} · 自动恢复
                  {snapshot.settings.autoRecovery.enabled ? '开' : '关'}
                </span>
              </span>
              <span className="bd-inspection-settings__toggle">{settingsOpen ? '收起' : '展开'}</span>
            </button>
            {settingsOpen ? (
              <div id="bd-inspection-settings-body" className="bd-inspection-settings__body">
                <InspectionSettingsCard
                  key={snapshot.settings.hash}
                  settings={snapshot.settings}
                  bots={snapshot.bots}
                  onSaved={refresh}
                  onError={setError}
                />
              </div>
            ) : null}
          </section>

          <section className="bd-card bd-table-card">
            <div className="bd-section__head">
              <div>
                <h2>自动恢复记录</h2>
                <p>最多 50 条；只记真实尝试，不补“已恢复”行</p>
              </div>
            </div>
            {snapshot.recoveries.length === 0 ? (
              <p className="bd-note" style={{ padding: '0 16px 14px' }}>
                还没有自动恢复尝试。开启上方「自动恢复」后，核心 tick 只在冷却结束、次数未用满时真的调用
                <code>bot_start</code>，并在这里留下结果。
              </p>
            ) : (
              <table className="bd-table">
                <thead>
                  <tr>
                    <th>时间</th>
                    <th>Bot</th>
                    <th>第几次</th>
                    <th>结果</th>
                    <th>站内通知</th>
                    <th>原因</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.recoveries.map((row, index) => (
                    <tr key={`${row.botId}:${row.attemptedAt}:${row.attempt}:${index}`}>
                      <td data-label="时间">{formatTime(row.attemptedAt)}</td>
                      <td data-label="Bot">{row.name}</td>
                      <td data-label="第几次">{row.attempt}</td>
                      <td data-label="结果">
                        {row.outcome === 'started' ? (
                          <span className="bd-num">已拉起</span>
                        ) : (
                          <span className="bd-num bd-num--bad">失败</span>
                        )}
                      </td>
                      <td data-label="站内通知">{row.notified ? '已投递' : '未投递'}</td>
                      <td data-label="原因">{row.error ?? '—'}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>

          <section className="bd-card bd-table-card">
            <div className="bd-section__head">
              <div>
                <h2>通知投递记录</h2>
                <p>最多 50 条；只记开启「站内通知」后的真实发送，送达 = 事件总线当时有订阅者</p>
              </div>
            </div>
            {snapshot.notifications.length === 0 ? (
              <p className="bd-note" style={{ padding: '0 16px 14px' }}>
                还没有通知投递记录。开启上方「站内通知」并触发自动恢复后，这里会分别记录
                <code>delivered</code> 与没有订阅者的 <code>failed</code>，不再用一个布尔混在一起。
              </p>
            ) : (
              <table className="bd-table">
                <thead>
                  <tr>
                    <th>时间</th>
                    <th>Bot</th>
                    <th>第几次</th>
                    <th>恢复结果</th>
                    <th>渠道</th>
                    <th>投递状态</th>
                    <th>原因</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.notifications.map((row, index) => (
                    <tr key={`${row.recoveryId}:${row.attempt}:${index}`}>
                      <td data-label="时间">{formatTime(row.attemptedAt)}</td>
                      <td data-label="Bot">{row.name}</td>
                      <td data-label="第几次">{row.attempt}</td>
                      <td data-label="恢复结果">
                        {row.outcome === 'started' ? (
                          <span className="bd-num">已拉起</span>
                        ) : (
                          <span className="bd-num bd-num--bad">失败</span>
                        )}
                      </td>
                      <td data-label="渠道">{row.channel === 'in_app' ? '站内' : row.channel}</td>
                      <td data-label="投递状态">
                        {row.state === 'delivered' ? (
                          <span className="bd-num">已推送</span>
                        ) : (
                          <span className="bd-num bd-num--bad">未送达</span>
                        )}
                      </td>
                      <td data-label="原因">{row.error ?? '—'}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>

          <details className="bd-inspection-note">
            <summary>统计口径与边界</summary>
            <p className="bd-note">
              口径：<code>failing</code> = 连续失败 &gt; 0 或窗口内有 <code>error</code> 行； 「确认 / 静默」写入
              SQLite，不改变 <code>failing</code> 计数；新的 error 会把告警重新打开。 自动恢复由核心常驻 tick
              执行：开关关闭、Bot 被排除、队列还有活动回合或冷却未到都不动手；
              次数用满后保持停止，不无限重拉。适配器心跳、单 Bot PID / 端口 / 延迟仍没有核心读模型，这页不显示。
              <button type="button" className="bd-link" onClick={() => onNavigate('logs')}>
                看原始日志
              </button>
            </p>
          </details>
        </>
      )}
    </div>
  )
}

/** 阈值 / 通知 / 自动恢复设置；保存后由父组件重读快照，避免本地状态与核心分叉。 */
function InspectionSettingsCard({
  settings,
  bots,
  onSaved,
  onError,
}: {
  settings: InspectionSettingsView
  bots: InspectionBotView[]
  onSaved: () => void
  onError: (message: string) => void
}) {
  const [errorThreshold, setErrorThreshold] = useState(String(settings.errorThreshold))
  const [warningThreshold, setWarningThreshold] = useState(String(settings.warningThreshold))
  const [maxAge, setMaxAge] = useState(
    settings.maxLastActivityAgeSec === null ? '' : String(settings.maxLastActivityAgeSec),
  )
  const [notify, setNotify] = useState(settings.notify)
  const [autoEnabled, setAutoEnabled] = useState(settings.autoRecovery.enabled)
  const [maxAttempts, setMaxAttempts] = useState(String(settings.autoRecovery.maxAttempts))
  const [cooldown, setCooldown] = useState(String(settings.autoRecovery.cooldownSec))
  const [requireIdle, setRequireIdle] = useState(settings.autoRecovery.requireNoActiveTurn)
  const [disabled, setDisabled] = useState<Set<string>>(() => new Set(settings.perBotDisabled))
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)

  const toggleDisabled = (botId: string) => {
    setDisabled((current) => {
      const next = new Set(current)
      if (next.has(botId)) next.delete(botId)
      else next.add(botId)
      return next
    })
  }

  const save = () => {
    const errorThresholdValue = Number(errorThreshold)
    const warningThresholdValue = Number(warningThreshold)
    const maxAgeValue = maxAge.trim() === '' ? 0 : Number(maxAge)
    const maxAttemptsValue = Number(maxAttempts)
    const cooldownValue = Number(cooldown)
    if (!Number.isInteger(errorThresholdValue) || !Number.isInteger(warningThresholdValue)) {
      setMessage('阈值必须是整数')
      return
    }
    if (!Number.isInteger(maxAgeValue) || maxAgeValue < 0) {
      setMessage('无活动阈值必须是非负整数秒；0 = 关闭')
      return
    }
    if (!Number.isInteger(maxAttemptsValue) || !Number.isInteger(cooldownValue)) {
      setMessage('次数和冷却必须是整数')
      return
    }
    const patch: InspectionSettingsPatch = {
      errorThreshold: errorThresholdValue,
      warningThreshold: warningThresholdValue,
      maxLastActivityAgeSec: maxAgeValue,
      notify,
      autoRecovery: {
        enabled: autoEnabled,
        maxAttempts: maxAttemptsValue,
        cooldownSec: cooldownValue,
        requireNoActiveTurn: requireIdle,
      },
      perBotDisabled: [...disabled].sort(),
    }
    setBusy(true)
    setMessage(null)
    void setInspectionSettings(patch, settings.hash === '' ? null : settings.hash)
      .then(() => {
        setMessage('已保存')
        onSaved()
      })
      .catch((reason: unknown) => {
        const text = reason instanceof Error ? reason.message : String(reason)
        setMessage(text)
        onError(text)
      })
      .finally(() => setBusy(false))
  }

  return (
    <div className="bd-inspection-settings__content">
      <p className="bd-note">
        写 <code>.hbot/inspection.json</code>；自动恢复默认关闭。
      </p>
      <div className="bd-form-grid">
        <label>
          错误阈值（窗口内）
          <input
            type="number"
            min={1}
            max={1000}
            value={errorThreshold}
            onChange={(event) => setErrorThreshold(event.target.value)}
          />
        </label>
        <label>
          警告阈值（窗口内）
          <input
            type="number"
            min={1}
            max={1000}
            value={warningThreshold}
            onChange={(event) => setWarningThreshold(event.target.value)}
          />
        </label>
        <label>
          最长无活动（秒，空/0 = 不判）
          <input
            type="number"
            min={0}
            max={2592000}
            value={maxAge}
            onChange={(event) => setMaxAge(event.target.value)}
          />
        </label>
        <div className="bd-check-row">
          <input
            type="checkbox"
            aria-label="投递站内通知"
            checked={notify}
            onChange={(event) => setNotify(event.target.checked)}
          />
          <span>投递站内通知</span>
        </div>
        <div className="bd-check-row">
          <input
            type="checkbox"
            aria-label="自动恢复"
            checked={autoEnabled}
            onChange={(event) => setAutoEnabled(event.target.checked)}
          />
          <span>自动恢复（核心 tick 调用 bot_start）</span>
        </div>
        <label>
          同一事件最多尝试
          <input
            type="number"
            min={1}
            max={20}
            value={maxAttempts}
            onChange={(event) => setMaxAttempts(event.target.value)}
          />
        </label>
        <label>
          冷却（秒）
          <input
            type="number"
            min={5}
            max={3600}
            value={cooldown}
            onChange={(event) => setCooldown(event.target.value)}
          />
        </label>
        <div className="bd-check-row">
          <input
            type="checkbox"
            aria-label="还有活动回合时不拉起"
            checked={requireIdle}
            onChange={(event) => setRequireIdle(event.target.checked)}
          />
          <span>还有活动回合时不拉起</span>
        </div>
      </div>
      {bots.length > 0 ? (
        <div className="bd-form-grid bd-form-grid--wide">
          <div>
            <span>排除在自动恢复之外的 Bot</span>
            <div className="bd-check-list">
              {bots.map((bot) => (
                <label key={bot.botId} className="bd-check-row">
                  <input type="checkbox" checked={disabled.has(bot.botId)} onChange={() => toggleDisabled(bot.botId)} />
                  <span>{bot.name}</span>
                </label>
              ))}
            </div>
          </div>
        </div>
      ) : null}
      {message !== null ? (
        <p
          className={message === '已保存' ? 'bd-note' : 'bd-form-error'}
          role={message === '已保存' ? 'status' : 'alert'}
        >
          {message}
        </p>
      ) : null}
      <div className="bd-form-actions">
        <button type="button" className="bd-btn" onClick={save} disabled={busy}>
          {busy ? '保存中…' : '保存巡检设置'}
        </button>
      </div>
    </div>
  )
}

function InspectionKpi({
  label,
  value,
  tone,
}: {
  label: string
  value: number | string
  tone: 'ok' | 'warn' | 'bad' | 'plain'
}) {
  return (
    <div className={`bd-kpi bd-kpi--${tone}`}>
      <span>{label}</span>
      <b>{value}</b>
    </div>
  )
}
