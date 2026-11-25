/**
 * 巡检页（`inspection_snapshot` + `inspection_alert_set`）。
 *
 * 聚合每个 Bot 的运行指标 + 最近 200 条日志的错误/警告计数；告警确认/静默
 * 会落到 `inspection_alert_states`，重启后仍在。没有自动恢复：恢复动作只有
 * 行尾真实的 `bot_start`，以及把告警重新打开。页面每 5s 重读一次；不认识的
 * 字段（PID / 端口 / 延迟 / 适配器心跳）不画。
 */

import { useEffect, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, statusDotClass } from '../../lib/bot-action'
import { getInspectionSnapshot, setInspectionAlert } from '../../lib/hub-api'
import type { InspectionAlertAction, InspectionSnapshot } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { formatDuration, formatTime, platformLabel } from '../../lib/project-facts'

interface HubInspectionProps {
  onNavigate: (page: 'logs' | 'bots') => void
}

/** 轮询间隔：与启动台的 runtime 轮询一致，避免两个面板的“最近活动”对不上。 */
const POLL_MS = 5000

export function HubInspection({ onNavigate }: HubInspectionProps) {
  const [snapshot, setSnapshot] = useState<InspectionSnapshot | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [pendingBot, setPendingBot] = useState<string | null>(null)
  const [pendingAlert, setPendingAlert] = useState<string | null>(null)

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

  const refresh = () => {
    setLoading(true)
    void getInspectionSnapshot()
      .then((next) => {
        setSnapshot(next)
        setError(null)
      })
      .catch((reason: unknown) => setError(reason instanceof Error ? reason.message : String(reason)))
      .finally(() => setLoading(false))
  }

  /**
   * 对“没在跑”的 Bot 发起一次真实 `bot_start`（不是假恢复）。
   *
   * 已经在跑的 Bot 不显示这个按钮：`bot_start` 对运行中的 bot 是冲突（`-32003`），
   * 那会变成用户点了没反应的假按钮。启动后等一拍再读快照，让状态反映到表里。
   */
  const restart = (botId: string) => {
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
            当前项目每个 Bot 的运行指标与最近 {snapshot?.window ?? 200} 条日志的错误/警告计数。
            告警可确认或静默（写入 SQLite，重启后仍在）；新的 error 会让告警重新打开。
          </p>
        </div>
        <button
          type="button"
          className="bd-btn"
          onClick={refresh}
          disabled={loading}
        >
          {loading ? '刷新中…' : '刷新'}
        </button>
      </div>

      {error !== null ? (
        <div className="bd-card bd-card--danger" role="alert">
          读取巡检快照失败：{error}
        </div>
      ) : null}

      {snapshot === null ? (
        error === null ? <div className="bd-card bd-card--center">正在读取巡检快照…</div> : null
      ) : (
        <>
          <div className="bd-kpis">
            <InspectionKpi label="运行中" value={snapshot.running} tone="ok" />
            <InspectionKpi label="降级" value={snapshot.degraded} tone={snapshot.degraded > 0 ? 'warn' : 'plain'} />
            <InspectionKpi label="异常" value={snapshot.failing} tone={snapshot.failing > 0 ? 'bad' : 'plain'} />
            <InspectionKpi label="生成于" value={formatTime(snapshot.generatedAt)} tone="plain" />
          </div>

          {snapshot.bots.length === 0 ? (
            <div className="bd-card bd-card--center">
              这个项目还没有 Bot。{'\u00a0'}
              <button type="button" className="bd-link" onClick={() => onNavigate('bots')}>
                去 Bot 列表
              </button>
            </div>
          ) : (
            <section className="bd-card bd-table-card">
              <table className="bd-table">
                <thead>
                  <tr>
                    <th>Bot</th>
                    <th>状态</th>
                    <th>运行时长</th>
                    <th>队列</th>
                    <th>连续失败</th>
                    <th>最近日志</th>
                    <th>最近活动</th>
                    <th>告警</th>
                    <th>操作</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.bots.map((bot) => {
                    const risky = bot.recentErrors > 0 || (bot.consecutiveFailures ?? 0) > 0
                    return (
                      <tr key={bot.botId} className={risky ? 'bd-table__row--risky' : undefined}>
                        <td data-label="Bot">
                          <b>{bot.name}</b>
                          <small>{platformLabel(bot.platform)}</small>
                        </td>
                        <td data-label="状态">
                          <span className={statusDotClass(bot.status)} aria-hidden="true" />
                          {BOT_STATUS_LABEL[bot.status]}
                          {bot.degraded === true ? <em className="bd-tag bd-tag--warn">降级</em> : null}
                        </td>
                        <td data-label="运行时长">{bot.uptimeSec === null ? '—' : formatDuration(bot.uptimeSec)}</td>
                        <td data-label="队列">{bot.queueDepth ?? '—'}</td>
                        <td data-label="连续失败">{bot.consecutiveFailures ?? '—'}</td>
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
                                <em className="bd-tag">已确认{bot.acknowledgedAt === null ? '' : ` ${formatTime(bot.acknowledgedAt)}`}</em>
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
                          ) : (
                            <button
                              type="button"
                              className="bd-btn bd-btn--sm"
                              onClick={() => restart(bot.botId)}
                              disabled={pendingBot === bot.botId}
                            >
                              {pendingBot === bot.botId ? '启动中…' : '重启'}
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

          <p className="bd-note">
            口径：<code>failing</code> = 连续失败 &gt; 0 或窗口内有 <code>error</code> 行；
            「确认 / 静默」写入 SQLite，不改变 <code>failing</code> 计数；新的 error 会把告警重新打开。
            「重启」只对没在跑的 Bot 出现（运行中的 `bot_start` 是冲突）；没有自动恢复。
            适配器心跳、单 Bot PID / 端口 / 延迟仍没有核心读模型，这页不显示；连接数只在「平台接入」按适配器真实信号展示。
            <button type="button" className="bd-link" onClick={() => onNavigate('logs')}>
              看原始日志
            </button>
          </p>
        </>
      )}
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
