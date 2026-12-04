/**
 * 作业看板：把 `bot_jobs` 的只读快照按 排队 / 运行中 / 已结束 三列铺开，下面再列会话等待。
 *
 * **这是作业与等待唯一的完整面**（2026-11-21 UI 收敛）：此前底部还有一个「作业」页签，
 * 两处各查一次 `bot_jobs`、各有一套轮询与列表样式，用户要在两处才能拼出同一件事的全貌。
 * 现在侧栏与主区域都只读这一处；运行态面只留数字并跳到这里。
 *
 * 为什么单开一个"面"而不是塞进运行态面板：作业的规模一多，列表读不出"卡在哪一列"；
 * 分列之后"排队堆着不动"和"全在运行"是两种完全不同的故障，一眼能分开。
 * 读的是与运行态面同一条快照命令（`bot_jobs` / `bot_waits`）；人工重试与取消排队
 * 走单独的两条写命令，不混进快照命令。
 *
 * 条数必须三态（docs/pitfalls.md 153）：`jobs`/`waits` 首帧是 `[]`，直接数字就是
 * "0 条 · 0 在途"这句谎；只有读到过当前 bot 的快照（`loadedBotId === botId`）才显示数字，
 * 读失败保留上一批真值并挂一行错。
 */

import { useCallback, useEffect, useState } from 'react'
import type { JobView, WaitView } from '../../generated'
import { errorMessage, formatClock } from '../../lib/format'
import { dispatch } from '../../lib/ipc'
import {
  BOARD_COLUMNS,
  groupJobs,
  inFlightCount,
  jobOutcome,
  jobStateLabel,
  waitOutcome,
  waitScopeLabel,
  waitStateLabel,
} from '../../lib/job-board'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'

/** 看板一次取多少行：够看清最近一轮，又不至于把几百条终态行铺满屏幕。 */
const BOARD_LIMIT = 60
/** 等待一次取多少行：一个 bot 最多 64 条（`MAX_WAITS_PER_BOT`），够全量。 */
const WAIT_LIMIT = 64

function useBoardData() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const botId = useRunStore((state) => state.botId)
  const [jobs, setJobs] = useState<JobView[]>([])
  const [waits, setWaits] = useState<WaitView[]>([])
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  // 读到的是哪个 bot 的快照：与 `botId` 相等才算「就绪」。
  const [loadedBotId, setLoadedBotId] = useState<string | null>(null)

  const load = useCallback(async () => {
    if (botId.length === 0) {
      setJobs([])
      setWaits([])
      setError(null)
      setLoadedBotId(null)
      return
    }
    setLoading(true)
    try {
      const [nextJobs, nextWaits] = await Promise.all([
        dispatch({ type: 'bot_jobs', botId, limit: BOARD_LIMIT }),
        dispatch({ type: 'bot_waits', botId, limit: WAIT_LIMIT }),
      ])
      setJobs(nextJobs)
      setWaits(nextWaits)
      setError(null)
      setLoadedBotId(botId)
    } catch (cause) {
      // 失败保留上一批真值（那是刚读到的），只额外挂一行错。
      setError('读取作业失败：' + errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }, [botId])

  useEffect(() => {
    if (projectRoot === null) return
    void load()
  }, [projectRoot, load])

  const ready = botId.length > 0 && loadedBotId === botId
  return { projectRoot, botId, jobs, waits, error, loading, ready, load }
}

/** pill 文案：未就绪不显示 0，失败不假装是空。 */
function pillOf(
  projectRoot: string | null,
  botId: string,
  ready: boolean,
  error: string | null,
  text: string,
): string {
  if (projectRoot === null) return '未打开项目'
  if (botId.length === 0) return '未选 bot'
  if (!ready) return error !== null ? '读不出' : '—'
  return text
}

/**
 * 未就绪与读失败：两种都得有话说，也都不能画成「还没有作业」。
 *
 * 读失败给重试而不是自动轮询：这是用户点「刷新」才该重来的动作，反复打核心只会把错误刷屏。
 */
function NotReady({ error, load }: { error: string | null; load: () => Promise<void> }) {
  if (error !== null) {
    return (
      <>
        <p className="wb-error" role="alert">
          {error}
        </p>
        <div className="wb-actions">
          <button className="wb-btn" type="button" onClick={() => void load()}>
            重试
          </button>
        </div>
      </>
    )
  }
  return (
    <p className="wb-empty" role="status">
      正在读取作业与等待…
    </p>
  )
}

/** 侧栏那份紧凑摘要：三列条数、等待条数和一个刷新按钮。 */
export function JobsBoardSide() {
  const { projectRoot, botId, jobs, waits, error, loading, ready, load } = useBoardData()
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const group = groupJobs(jobs)

  return (
    <div className="wb-page">
      <header className="wb-head">
        <div className="wb-eyebrow">JOBS</div>
        <h2 className="wb-title">作业看板</h2>
        <span className="wb-pill">{pillOf(projectRoot, botId, ready, error, inFlightCount(jobs) + ' 在途')}</span>
        <div className="wb-actions">
          <button className="wb-btn" type="button" onClick={() => void load()} disabled={loading || botId.length === 0}>
            {loading ? '刷新中…' : '刷新'}
          </button>
        </div>
      </header>
      {projectRoot === null ? (
        <>
          <p className="wb-empty">先打开一个项目。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => showProjectDialog('open')}>
              打开项目…
            </button>
          </div>
        </>
      ) : botId.length === 0 ? (
        <>
          <p className="wb-empty">还没有选中的 bot：先在「首页」里选一个。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => setSidebarView('home')}>
              去首页选 bot
            </button>
          </div>
        </>
      ) : !ready ? (
        <NotReady error={error} load={load} />
      ) : (
        <>
          {error !== null ? (
            <p className="wb-error" role="alert">
              {error}
            </p>
          ) : null}
          <ul className="wb-list" aria-label="作业列统计">
            {BOARD_COLUMNS.map((column) => (
              <li key={column.id} className="wb-item">
                <div className="wb-item__main">
                  <span className="wb-item__name">{column.label}</span>
                  <span className="wb-item__meta">最新在最上</span>
                </div>
                <span className="wb-tag">{group[column.id].length}</span>
              </li>
            ))}
            <li className="wb-item">
              <div className="wb-item__main">
                <span className="wb-item__name">等待回应</span>
                <span className="wb-item__meta">ctx.session.prompt</span>
              </div>
              <span className="wb-tag">{waits.length}</span>
            </li>
          </ul>
          <p className="wb-note">
            主看板可重试失败/已取消的作业，也可取消还在排队的作业；运行中的作业只能停 Bot
            才会中断。
          </p>
        </>
      )}
    </div>
  )
}

/** 主区域那份宽版看板。 */
export function JobsBoardView() {
  const { projectRoot, botId, jobs, waits, error, loading, ready, load } = useBoardData()
  const bots = useRunStore((state) => state.bots)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const [actionId, setActionId] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const group = groupJobs(jobs)
  const bot = bots.find((item) => item.botId === botId)

  const act = (job: JobView, kind: 'retry' | 'cancel'): void => {
    setActionId(job.id)
    setActionError(null)
    setNotice(null)
    const request =
      kind === 'retry'
        ? dispatch({ type: 'bot_job_retry', botId, jobId: job.id })
        : dispatch({ type: 'bot_job_cancel', botId, jobId: job.id })
    void request
      .then((updated) => {
        setNotice(kind === 'retry' ? `已把「${updated.name}」重新排队。` : `已取消「${updated.name}」的排队。`)
        return load()
      })
      .catch((cause: unknown) => setActionError(errorMessage(cause)))
      .finally(() => setActionId(null))
  }

  return (
    <div className="wb-page">
      <header className="wb-head">
        <div className="wb-eyebrow">JOBS BOARD</div>
        <h2 className="wb-title">{bot ? bot.name : '作业看板'}</h2>
        <span className="wb-pill">
          {pillOf(
            projectRoot,
            botId,
            ready,
            error,
            jobs.length +
              ' 个作业 · ' +
              group.queued.length +
              ' 排队 / ' +
              group.running.length +
              ' 运行 / ' +
              group.finished.length +
              ' 结束 · ' +
              waits.length +
              ' 个等待',
          )}
        </span>
        <div className="wb-actions">
          <button className="wb-btn" type="button" onClick={() => void load()} disabled={loading || botId.length === 0}>
            {loading ? '刷新中…' : '刷新'}
          </button>
        </div>
      </header>
      {projectRoot === null ? (
        <>
          <p className="wb-empty">先打开一个项目。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => showProjectDialog('open')}>
              打开项目…
            </button>
          </div>
        </>
      ) : botId.length === 0 ? (
        <>
          <p className="wb-empty">还没有选中的 bot：先在「首页」里选一个。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => setSidebarView('home')}>
              去首页选 bot
            </button>
          </div>
        </>
      ) : !ready ? (
        <NotReady error={error} load={load} />
      ) : (
        <>
          {error !== null ? (
            <p className="wb-error" role="alert">
              {error}
            </p>
          ) : null}
          {actionError !== null ? (
            <p className="wb-error" role="alert">
              {actionError}
            </p>
          ) : null}
          {notice !== null ? <p className="wb-note">{notice}</p> : null}
          {jobs.length === 0 ? (
            <>
              <p className="wb-empty">
                还没有作业。在 hbot.json 里声明 capabilities.jobs，并在 handler 里调 ctx.jobs.enqueue。
              </p>
              <div className="wb-actions">
                <button className="wb-btn" type="button" onClick={() => void openFile('hbot.json')}>
                  打开 hbot.json
                </button>
                <button className="wb-btn" type="button" onClick={() => setSidebarView('home')}>
                  去首页启动 bot
                </button>
              </div>
            </>
          ) : (
            <div className="wb-board">
              {BOARD_COLUMNS.map((column) => (
                <section key={column.id} className="wb-column" aria-label={column.label}>
                  <h3 className="wb-column__title">
                    {column.label}
                    <span className="wb-column__count">{group[column.id].length}</span>
                  </h3>
                  {group[column.id].length === 0 ? (
                    <p className="wb-column__empty">空</p>
                  ) : (
                    group[column.id].map((job) => (
                      <article key={job.id} className="wb-task">
                        <div className="wb-task__title">{job.name}</div>
                        <div className="wb-task__meta">
                          <span className={'wb-tag wb-tag--' + jobOutcome(job.state)}>{jobStateLabel(job.state)}</span>
                          <span>第 {job.attempts} 次</span>
                          <span>{formatClock(job.createdAt)}</span>
                        </div>
                        <div className="wb-task__meta">
                          <span>预算 {Math.round(job.budgetMs / 1000)}s</span>
                          <span>{job.conversation ?? '只记日志'}</span>
                        </div>
                        {job.lastError !== null ? <p className="wb-task__error">{job.lastError}</p> : null}
                        {job.state === 'failed' || job.state === 'cancelled' ? (
                          <div className="wb-task__actions">
                            <button
                              className="wb-btn wb-btn--tiny"
                              type="button"
                              onClick={() => act(job, 'retry')}
                              disabled={actionId !== null}
                            >
                              {actionId === job.id ? '重试中…' : '重试'}
                            </button>
                          </div>
                        ) : job.state === 'pending' ? (
                          <div className="wb-task__actions">
                            <button
                              className="wb-btn wb-btn--tiny"
                              type="button"
                              onClick={() => act(job, 'cancel')}
                              disabled={actionId !== null}
                            >
                              {actionId === job.id ? '取消中…' : '取消排队'}
                            </button>
                          </div>
                        ) : null}
                      </article>
                    ))
                  )}
                </section>
              ))}
            </div>
          )}
          <section className="wb-card" aria-label="等待回应">
            <div className="wb-card__title">等待回应（ctx.session.prompt）</div>
            {waits.length === 0 ? (
              <p className="wb-column__empty">没有挂起的等待。</p>
            ) : (
              <ul className="wb-list">
                {waits.map((wait) => (
                  <li key={wait.id} className="wb-item wb-item--wait">
                    <span className={'wb-tag wb-tag--' + waitOutcome(wait.state)}>{waitStateLabel(wait.state)}</span>
                    <div className="wb-item__main">
                      <span className="wb-item__name">{wait.key}</span>
                      <span className="wb-item__meta">
                        {waitScopeLabel(wait.scope)} · {wait.conversation}
                      </span>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </>
      )}
    </div>
  )
}
