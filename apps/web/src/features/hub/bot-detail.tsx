/**
 * Bot 详情：从 Bot 卡进入，先看运行摘要，再按真实数据面切能力 / 作业等待 / 会话 / 日志。
 *
 * 没有 `BotProfileView` 之前，这里**不编造**资料、模型、知识库或成功率：
 * - 运行摘要只读 `BotRuntimeView`（没有就显示 `—`）；
 * - 能力面复用项目级 `hbot.json` 清单，并明确写“项目共享”；
 * - 作业与等待复用 `JobsBoardView`，不再开第二个订阅；
 * - 会话走 `bot_conversations`，日志走同一个 `RunLog`。
 */

import { useCallback, useEffect, useState } from 'react'
import type { ConversationSummary } from '../../lib/ipc'
import type { BotSummary } from '../../lib/ipc'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, isRunning, primaryAction, statusDotClass } from '../../lib/bot-action'
import { errorMessage } from '../../lib/format'
import { formatDuration, formatTime, platformLabel, statusTone } from '../../lib/project-facts'
import { dispatch } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { CapabilitiesView } from '../workbench/capabilities-view'
import { JobsBoardView } from '../workbench/jobs-board-view'
import { RunLog } from '../run/run-log'

type DetailTab = 'overview' | 'capabilities' | 'board' | 'conversations' | 'logs'

const TABS: readonly { id: DetailTab; label: string }[] = [
  { id: 'overview', label: '概览' },
  { id: 'capabilities', label: '能力' },
  { id: 'board', label: '作业 / 等待' },
  { id: 'conversations', label: '会话' },
  { id: 'logs', label: '日志' },
]

function metric(value: number | null | undefined): string {
  return value === null || value === undefined ? '—' : String(value)
}

function BotConversations({ botId }: { botId: string }) {
  const [rows, setRows] = useState<ConversationSummary[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const load = useCallback(async () => {
    try {
      const next = await dispatch({ type: 'bot_conversations', botId })
      setRows(next)
      setError(null)
    } catch (cause) {
      setError('读取会话失败：' + errorMessage(cause))
    }
  }, [botId])

  useEffect(() => {
    void load()
  }, [load])

  if (error !== null) {
    return (
      <div className="bd-card bd-card--center">
        <p>{error}</p>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void load()}>
          重试
        </button>
      </div>
    )
  }
  if (rows === null) {
    return <div className="bd-card bd-card--center">正在读取会话…</div>
  }
  if (rows.length === 0) {
    return (
      <div className="bd-card bd-card--center">
        <p>这个 Bot 还没有登记会话。</p>
        <span>收到第一条消息后，`bot_conversations` 才会返回它。</span>
      </div>
    )
  }

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div>
          <h2>已登记会话</h2>
          <p>来自 `bot_conversations`；会话 ID 就是试跑注入的目标。</p>
        </div>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void load()}>
          刷新
        </button>
      </header>
      <ul className="bd-conversation-list">
        {rows.map((row) => (
          <li key={row.conversationId}>
            <b>{row.kind}</b>
            <code>{row.externalId}</code>
            <small>{row.conversationId}</small>
          </li>
        ))}
      </ul>
    </section>
  )
}

export function BotDetail({ bot, onBack }: { bot: BotSummary; onBack: () => void }) {
  const runtime = useRunStore((state) => state.runtimes[bot.botId])
  const busy = useRunStore((state) => state.busy)
  const selectBot = useRunStore((state) => state.selectBot)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const [tab, setTab] = useState<DetailTab>('overview')
  const action = primaryAction(bot.status)
  const running = isRunning(bot.status)

  // 进详情即切换当前 bot：日志、作业、等待都依赖这一个选中项。
  useEffect(() => {
    selectBot(bot.botId)
  }, [bot.botId, selectBot])

  function toggle(): void {
    selectBot(bot.botId)
    if (running) void stop()
    else if (bot.status === 'stopped') void start()
  }

  return (
    <div className="bd-page bd-page--detail">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="bot" size={13} />
            BOT DETAIL
          </span>
          <h1 className="bd-title">{bot.name}</h1>
          <p className="bd-sub">
            <span className={statusDotClass(bot.status)} aria-hidden="true" />
            {BOT_STATUS_LABEL[bot.status]} · {platformLabel(bot.platform)} · {bot.botId}
          </p>
        </div>
        <div className="bd-page__actions">
          <button type="button" className="bd-btn" onClick={onBack}>
            <BotDeckIcon name="arrow" size={14} />
            返回列表
          </button>
          <button
            type="button"
            className={'bd-btn' + (running ? '' : ' bd-btn--primary')}
            disabled={busy || action.disabled}
            onClick={toggle}
          >
            <BotDeckIcon name={running ? 'panel' : 'play'} size={14} />
            {action.label}
          </button>
        </div>
      </div>

      <div className="bd-filters" role="tablist" aria-label="Bot 详情页签">
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            aria-selected={tab === item.id}
            data-active={tab === item.id}
            onClick={() => setTab(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>

      {tab === 'overview' ? (
        <div className="bd-detail-overview">
          <section className="bd-card">
            <header className="bd-card__head">
              <div>
                <h2>运行摘要</h2>
                <p>来自 `bot_runtime`；未运行时指标为 `—`，不填零。</p>
              </div>
              <span className={'bd-chip bd-chip--' + statusTone(bot.status)}>
                {runtime ? (runtime.degraded ? '已降级' : '正常') : '未运行'}
              </span>
            </header>
            <dl className="bd-detail-metrics">
              <div><dt>运行时长</dt><dd>{formatDuration(runtime?.uptimeSec)}</dd></div>
              <div><dt>队列深度</dt><dd>{metric(runtime?.queueDepth)}</dd></div>
              <div><dt>启动步数</dt><dd>{runtime ? String(runtime.startupSteps.length) : '—'}</dd></div>
              <div><dt>连续失败</dt><dd>{metric(runtime?.consecutiveFailures)}</dd></div>
              <div><dt>恢复待发</dt><dd>{metric(runtime?.restoredOutbound)}</dd></div>
              <div><dt>降级</dt><dd>{runtime ? (runtime.degraded ? '是' : '否') : '—'}</dd></div>
              <div><dt>outbox 已发</dt><dd>{metric(runtime?.outboxSent)}</dd></div>
              <div><dt>outbox 重试</dt><dd>{metric(runtime?.outboxRetried)}</dd></div>
              <div><dt>outbox 失败</dt><dd>{metric(runtime?.outboxFailed)}</dd></div>
            </dl>
            <p className="bd-note">
              启动于 {runtime?.startedAt ? formatTime(runtime.startedAt) : '—'} · 更新于 {formatTime(bot.updatedAt)}
            </p>
          </section>

          <section className="bd-card">
            <header className="bd-card__head">
              <div>
                <h2>启动步骤</h2>
                <p>supervisor 的真实阶段；没有 runtime 时列表为空。</p>
              </div>
            </header>
            {runtime && runtime.startupSteps.length > 0 ? (
              <ol className="bd-startup-steps">
                {runtime.startupSteps.map((step, index) => (
                  <li key={`${step}-${index}`}>{step}</li>
                ))}
              </ol>
            ) : (
              <p className="bd-inline-empty">启动 Bot 后，核心会在这里回报启动阶段。</p>
            )}
          </section>
        </div>
      ) : null}

      {tab === 'capabilities' ? (
        <section className="bd-card bd-card--embed">
          <p className="bd-note">`hbot.json` 是项目级清单，多个 Bot 共享；不是这一台的独立配置。</p>
          <CapabilitiesView />
        </section>
      ) : null}

      {tab === 'board' ? (
        <section className="bd-card bd-card--embed">
          <JobsBoardView />
        </section>
      ) : null}

      {tab === 'conversations' ? <BotConversations botId={bot.botId} /> : null}

      {tab === 'logs' ? (
        <section className="bd-card bd-card--logs">
          <RunLog />
        </section>
      ) : null}
    </div>
  )
}
