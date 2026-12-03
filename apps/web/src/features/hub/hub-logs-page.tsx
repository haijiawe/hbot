/**
 * 启动台「运行日志」页。
 *
 * 单独成块：日志页只在用户点进日志页时加载，启动台首屏不再为它付 JS 体积。
 */

import { Suspense, lazy } from 'react'
import '../../styles/hub-logs.css'
import '../../styles/hub-pages.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { downloadText } from '../../lib/download'
import type { LogLine } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { LoadingRows } from './loading-rows'

const RunLog = lazy(() => import('../run/run-log').then((m) => ({ default: m.RunLog })))

/** 当前日志视图的纯文本导出：时间、级别、来源、原文；不带任何隐藏字段。 */
function logsAsText(lines: LogLine[], scope: string): string {
  const header = `# hbot 运行日志\n# 视图：${scope}\n# 行数：${lines.length}（只含当前视图缓冲，不是数据库全量）\n\n`
  return (
    header +
    lines
      .map(
        (line) =>
          `${new Date(line.at).toISOString()} ${line.level.toUpperCase()} [${line.source}] ${line.message}`,
      )
      .join('\n')
  )
}

export function HubLogs() {
  const bots = useRunStore((state) => state.bots)
  const botId = useRunStore((state) => state.botId)
  const logBotId = useRunStore((state) => state.logBotId)
  const status = useRunStore((state) => state.status)
  const busy = useRunStore((state) => state.busy)
  const logs = useRunStore((state) => state.logs)
  const loadLogs = useRunStore((state) => state.loadLogs)
  const clearLogs = useRunStore((state) => state.clearLogs)
  const selectLogBot = useRunStore((state) => state.selectLogBot)
  const start = useRunStore((state) => state.start)
  const current = bots.find((bot) => bot.botId === botId)
  const scoped = bots.find((bot) => bot.botId === logBotId)
  const running = status === 'running' || status === 'degraded'
  // 空视图要能直接产生日志：选中单台时只允许启动当前 Bot；看“全部 Bot”时
  // 也允许启动当前 Bot，避免用户明明有一台停止的 Bot，却只看到“刷新日志”。
  const startTarget =
    scoped !== undefined && scoped.botId === botId && !running
      ? scoped
      : scoped === undefined && current !== undefined && !running
        ? current
        : null

  function downloadCurrent(): void {
    const scope = scoped ? `${scoped.name}（${scoped.botId}）` : '全部 Bot'
    const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-')
    downloadText(`hbot-logs-${stamp}.log`, logsAsText(logs, scope))
  }

  return (
    <div className="bd-page bd-page--logs">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="logs" size={13} />
            RUN LOG
          </span>
          <h1 className="bd-title">运行日志</h1>
          <p className="bd-sub">
            {scoped ? `${scoped.name} · ${scoped.botId}` : '全部 Bot · 合并视图（含 Agent 行）'}
          </p>
        </div>
        <div className="bd-page__actions">
          <label className="bd-select">
            <span>日志范围</span>
            <select
              aria-label="日志范围"
              value={logBotId}
              onChange={(event) => selectLogBot(event.target.value)}
            >
              <option value="">全部 Bot</option>
              {bots.map((bot) => (
                <option key={bot.botId} value={bot.botId}>
                  {bot.name}
                </option>
              ))}
            </select>
          </label>
          <button type="button" className="bd-btn" onClick={() => void loadLogs()}>
            刷新
          </button>
          <button
            type="button"
            className="bd-btn"
            onClick={downloadCurrent}
            disabled={logs.length === 0}
            title="导出当前视图里的日志；不是数据库全量"
          >
            下载当前日志
          </button>
          <button
            type="button"
            className="bd-btn"
            onClick={clearLogs}
            disabled={logs.length === 0}
          >
            清空视图
          </button>
        </div>
      </div>
      <section className="bd-card bd-card--logs">
        {logs.length === 0 ? (
          <div className="bd-empty bd-empty--logs">
            <span className="bd-empty__icon">
              <BotDeckIcon name="logs" size={24} />
            </span>
            <h2>
              {scoped ? `${scoped.name} 还没有日志` : bots.length === 0 ? '项目里还没有 Bot' : '还没有运行日志'}
            </h2>
            <p role="status">
              {scoped
                ? scoped.status === 'running' || scoped.status === 'degraded'
                  ? '它正在运行，但还没有输出。触发一条消息，或稍后刷新。'
                  : '启动后，stdout、适配器与 Agent 行会实时汇总到这里。'
                : bots.length === 0
                  ? '先在「当前 Bot」页登记一个 Bot；启动后，运行输出会按 Bot 汇总到这里。'
                  : running
                    ? '当前 Bot 已运行，但还没有输出。触发一条消息，或稍后刷新。'
                    : '当前项目还没有运行输出。启动 Bot 或触发一次会话后，stdout 与 Agent 行会出现在这里。'}
            </p>
            <div className="bd-empty__actions">
              {startTarget !== null ? (
                <button
                  type="button"
                  className="bd-btn bd-btn--primary"
                  onClick={() => void start()}
                  disabled={busy}
                  title={`启动 ${startTarget.name}，产生运行日志`}
                >
                  {busy ? '正在启动…' : `启动 ${startTarget.name}`}
                </button>
              ) : null}
              <button type="button" className="bd-btn" onClick={() => void loadLogs()}>
                刷新日志
              </button>
            </div>
            {!scoped && current !== undefined && bots.length > 0 ? (
              <span className="bd-empty__hint">只想看一台：把上面的日志范围切到 {current.name}。</span>
            ) : null}
          </div>
        ) : (
          <Suspense fallback={<LoadingRows rows={4} label="正在载入运行日志" />}>
            <RunLog />
          </Suspense>
        )}
      </section>
    </div>
  )
}
