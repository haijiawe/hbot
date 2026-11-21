/**
 * 首页（整页面）：这个 bot 是谁 → 能不能跑 → 现在在做什么 → 下一步点哪里。
 *
 * 为什么首页单独成一面、而且占整页宽度：此前「概览 / Bot / 运行态」三个面各答一半
 * （概览答身份、Bot 答启停、运行态答数字），用户必须先知道该点哪个图标才能拼出全貌。
 * 2026-11-21 收敛后合并成一个面：**同一个问题只在一个地方回答**（见 docs/pitfalls.md 148）。
 *
 * 四段的结构不是排版偏好，是排障顺序：
 * 1. 身份与启停 —— "我要跑的是哪个 bot"；
 * 2. 能不能跑 —— 清单/入口/钩子/渠道四条判据（`lib/bot-health.ts`，与 Agent 建议共用）；
 * 3. 刚发生什么 —— 在途作业、待回应等待、失败数、日志尾部（只读快照，作业全貌在「作业看板」）；
 * 4. 下一步 —— 只在"还没有跑起来"时出现，跑起来之后自动消失，不让首页变成常驻教程。
 *
 * 数据全部来自既有命令与 store，不新增契约：manifest 走 `fs.read`（workspaceStore），
 * bot 列表与日志走 runStore，作业/等待走 `bot_jobs` / `bot_waits` 只读快照。
 */

import { useEffect, useState } from 'react'
import type { JobView, WaitView } from '../../generated'
import type { HealthItem } from '../../lib/bot-health'
import { limitsSummary } from '../../lib/bot-manifest'
import { errorMessage } from '../../lib/format'
import { dispatch } from '../../lib/ipc'
import { LOG_LEVEL_LABELS, logLevelBadge } from '../../lib/log-filter'
import { useBotHealth } from '../../lib/use-bot-health'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { BOT_STATUS_LABEL, isRunning, primaryAction, statusDotClass } from '../../lib/bot-action'

/** 首页一次取多少作业/等待：只是四个数字，不需要一屏看板。 */
const HOME_JOB_LIMIT = 60
const HOME_WAIT_LIMIT = 64
/** 最近日志显示几行：够看出"刚才是成功还是报错"，再多就该去底部面板。 */
const HOME_LOG_TAIL = 6
/**
 * 作业/等待快照的重读间隔。
 *
 * 首页是用户等结果时停着的那一页：只读一次的话，跑完的作业会一直算「在途」，
 * 看起来像卡死。5 秒跟得上人的节奏，又不至于把 `bot_jobs` 打成热路径 ——
 * 它只是只读快照，不是事件流。
 */
const HOME_SNAPSHOT_POLL_MS = 5_000

/**
 * 按钮 title 里显示绝对路径（用户要一眼认出是哪个文件），
 * 但真正交给 `openFile` 的必须是**项目相对路径** —— 核心的路径守卫拒绝对路径。
 */
function absoluteOf(projectRoot: string, file: string): string {
  const trimmed =
    projectRoot.endsWith('/') || projectRoot.endsWith('\\') ? projectRoot.slice(0, -1) : projectRoot
  return trimmed + '/' + file
}

/** 「去修」按钮的 title：有文件才给绝对路径（相对路径看不出是哪个项目下的哪份）。 */
function fixTitle(projectRoot: string, item: HealthItem): string | undefined {
  const file = item.file ?? null
  return file === null ? undefined : '打开 ' + absoluteOf(projectRoot, file)
}

/** 把「现在发生了什么」压成四个数字。作业状态是开放字符串，不认识的不算失败。 */
function summarize(jobs: readonly JobView[], waits: readonly WaitView[]) {
  const inFlight = jobs.filter((job) => job.state === 'pending' || job.state === 'running').length
  const failed = jobs.filter((job) => job.state === 'failed').length
  const pendingWaits = waits.filter((wait) => wait.state === 'pending').length
  return { inFlight, failed, pendingWaits }
}

/** 侧栏：bot 列表（选中 + 启停）+ 健康计数。启停只在这里与状态栏出现，不再有第二个面。 */
export function HomeSide() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const bots = useRunStore((state) => state.bots)
  const botId = useRunStore((state) => state.botId)
  const refresh = useRunStore((state) => state.refresh)
  const selectBot = useRunStore((state) => state.selectBot)

  useEffect(() => {
    if (projectRoot === null) return
    void refresh()
  }, [projectRoot, refresh])

  // 判据与首页正文共用同一个 hook：两处口径漂移比"侧栏多读一次入口"糟糕得多。
  const { counts } = useBotHealth()

  return (
    <div className="wb-page">
      <header className="wb-head">
        <div className="wb-eyebrow">BOT</div>
        <h2 className="wb-title">这个项目的 bot</h2>
        <span className="wb-pill">
          {counts.ok} / {counts.total} 项就绪
        </span>
      </header>
      {projectRoot === null ? (
        <p className="wb-empty">先打开一个项目。</p>
      ) : bots.length === 0 ? (
        <p className="wb-empty">
          这个项目没有声明 bot。在项目根的 bots.json 里加一条（platform 写 local 就能本地试跑）。
        </p>
      ) : (
        <ul className="wb-list" aria-label="bot 列表">
          {bots.map((bot) => {
            const active = bot.botId === botId
            return (
              <li key={bot.botId} className={active ? 'wb-item wb-item--active' : 'wb-item'}>
                <button
                  className="wb-item__main"
                  type="button"
                  onClick={() => selectBot(bot.botId)}
                  aria-pressed={active}
                >
                  <span className={statusDotClass(bot.status)} aria-hidden="true" />
                  <span className="wb-item__name">{bot.name}</span>
                  <span className="wb-item__meta">
                    {BOT_STATUS_LABEL[bot.status]} · {bot.platform}
                  </span>
                </button>
              </li>
            )
          })}
        </ul>
      )}
      <div className="wb-actions">
        <button className="wb-btn" type="button" onClick={() => setSidebarView('capabilities')}>
          能力清单
        </button>
        <button className="wb-btn" type="button" onClick={() => setSidebarView('conversations')}>
          会话
        </button>
        <button className="wb-btn" type="button" onClick={() => setSidebarView('board')}>
          作业看板
        </button>
      </div>
      <p className="wb-note">
        这一栏只负责「选」哪台 bot。启停只有两个入口 —— 首页的大按钮与状态栏的药丸；
        代码在「资源管理器」，清单在「能力」，作业全貌在「作业看板」。
      </p>
    </div>
  )
}

/** 主区域：首页四段。 */
export function HomeView() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const setBottomPanelTab = useWorkspaceStore((state) => state.setBottomPanelTab)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const bots = useRunStore((state) => state.bots)
  const botId = useRunStore((state) => state.botId)
  const status = useRunStore((state) => state.status)
  const busy = useRunStore((state) => state.busy)
  const logs = useRunStore((state) => state.logs)
  const refresh = useRunStore((state) => state.refresh)
  const selectBot = useRunStore((state) => state.selectBot)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)

  const [jobs, setJobs] = useState<JobView[]>([])
  const [waits, setWaits] = useState<WaitView[]>([])
  const [snapshotError, setSnapshotError] = useState<string | null>(null)
  /**
   * 上一次**成功读到**快照的 bot。
   *
   * 为什么不能只看 `jobs.length === 0`：还没读到与真的没有作业是两件事，前者显示 0 是撒谎。
   * 拿它和当前 `botId` 比，才知道「—」该不该换成真数字。
   */
  const [loadedBotId, setLoadedBotId] = useState<string | null>(null)
  const { health, counts, worst, manifest, manifestError, entryPath } = useBotHealth()

  useEffect(() => {
    if (projectRoot === null) return
    void refresh()
  }, [projectRoot, refresh])

  // 作业/等待是只读快照：失败了只在首页留一行提示，不挡住启停（那是两件事）。
  //
  // 轮询而不是只取一次：用户往往就停在首页等这条作业跑完。`status` 也进依赖，
  // 是为了「状态一变就立刻重读」—— 启动/停止之后看到的数字不该还是上一次的。
  // 依赖变化会先清掉旧定时器（cleanup）再建新的，不会叠出多条轮询。
  useEffect(() => {
    if (projectRoot === null || botId.length === 0) {
      setJobs([])
      setWaits([])
      setLoadedBotId(null)
      return
    }
    let alive = true
    // 上一次还没回来就跳过这一拍：核心慢的时候请求会越堆越多，而且先发后到会把
    // 新数字盖成旧数字。跳过比并发更安全 —— 下一拍还在。
    let busy = false
    const load = async () => {
      if (busy) return
      busy = true
      try {
        const [nextJobs, nextWaits] = await Promise.all([
          dispatch({ type: 'bot_jobs', botId, limit: HOME_JOB_LIMIT }),
          dispatch({ type: 'bot_waits', botId, limit: HOME_WAIT_LIMIT }),
        ])
        if (!alive) return
        setJobs(nextJobs)
        setWaits(nextWaits)
        setSnapshotError(null)
        setLoadedBotId(botId)
      } catch (cause) {
        // 失败保留上一批数字（还是刚才那份真实快照），只在旁边挂一行错。
        if (alive) setSnapshotError('读取作业快照失败：' + errorMessage(cause))
      } finally {
        busy = false
      }
    }
    void load()
    const timer = window.setInterval(() => void load(), HOME_SNAPSHOT_POLL_MS)
    return () => {
      alive = false
      window.clearInterval(timer)
    }
  }, [projectRoot, botId, status])

  const { inFlight, failed, pendingWaits } = summarize(jobs, waits)
  /** 快照读到了没有：没读到就显示「—」，不拿 0 冒充「现在什么都没在跑」。 */
  const snapshotReady = botId.length > 0 && loadedBotId === botId

  /**
   * 「去修」：优先直接打开要改的那个文件，没有文件才退回切面。
   *
   * 为什么先文件后切面：切面只是「这一片都在这个区域」，用户进去还得自己找 ——
   * 而体检已经知道要改哪个文件了。打不开（比如清单根本不存在）时退回切面，
   * 因为那时「去新建」比「打开一个不存在的文件」有用。
   */
  const goFix = async (item: HealthItem) => {
    const file = item.file ?? null
    if (file !== null) {
      await openFile(file)
      // `openFile` 失败只设 error、不动 activePath（workspace-store.ts:421-425），
      // 所以「activePath 变成它」就等于打开成功，否则往下走退路。
      if (useWorkspaceStore.getState().activePath === file) return
    }
    if (item.goto !== null) setSidebarView(item.goto)
  }

  const selected = bots.find((bot) => bot.botId === botId) ?? bots[0] ?? null
  // 启停判据只来自 lib/bot-action.ts（与状态栏同一份）：degraded 算在跑、主动作是停止，
  // 过渡态两处都禁用。页面里不再自己拼 status 条件（坑 149：同一问题只在一个地方回答）。
  const action = primaryAction(status)
  const started = isRunning(status)
  const recent = logs.slice(-HOME_LOG_TAIL).reverse()

  if (projectRoot === null) {
    return (
      <div className="wb-page wb-page--center" role="status" aria-label="还没有打开项目">
        <div className="wb-hero">
          <span className="wb-eyebrow">BOT WORKBENCH</span>
          <h2 className="wb-title">还没有打开项目</h2>
          <p className="wb-sub">
            按 Ctrl / Cmd + Shift + P 打开命令面板，选「打开项目…」，粘贴项目根的绝对路径。
          </p>
          <div className="wb-card">
            <div className="wb-card__title">从这里开始</div>
            <ul className="wb-keys">
              <li>
                <span className="wb-kbd">Ctrl ⇧ P</span>打开命令面板
              </li>
              <li>
                <span className="wb-kbd">打开项目…</span>粘贴项目根的绝对路径
              </li>
              <li>
                <span className="wb-kbd">新建项目…</span>交给核心 scaffold（含 hbot.json / bots.json）
              </li>
            </ul>
          </div>
        </div>
      </div>
    )
  }

  const projectName = manifest !== null ? manifest.name : projectRoot

  return (
    <div className="wb-page wb-home">
      <header className="wb-head">
        <div className="wb-eyebrow">BOT 工作台</div>
        <h2 className="wb-title">{projectName}</h2>
        <span className="wb-pill">
          {selected === null ? '没有可启动的 bot' : BOT_STATUS_LABEL[status]}
          {' · '}
          {counts.ok} / {counts.total} 项就绪
        </span>
      </header>

      {/* 第一段：身份 + 启停。启动按钮永远只在这里和状态栏出现。 */}
      <section className="wb-card wb-home__hero" aria-label="启动与身份">
        <div className="wb-home__identity">
          <div className="wb-card__title">这个 bot</div>
          <div className="wb-home__name">
            <span className={statusDotClass(status)} aria-hidden="true" />
            {selected !== null ? selected.name : '还没有可启动的 bot'}
          </div>
          <div className="wb-home__facts">
          <div className="wb-kv">
            <span className="wb-kv__key">平台</span>
            <span className="wb-kv__value">
              {selected !== null ? selected.platform : '—'}
            </span>
          </div>
          <div className="wb-kv">
            <span className="wb-kv__key">入口</span>
            <span className="wb-kv__value">{entryPath.length > 0 ? entryPath : '—'}</span>
          </div>
          <div className="wb-kv">
            <span className="wb-kv__key">限额</span>
            <span className="wb-kv__value">
              {manifest === null ? '—' : limitsSummary(manifest) || '没有声明限额'}
            </span>
          </div>
          </div>
        </div>
        <div className="wb-home__actions">
          <button
            className="wb-btn wb-btn--primary wb-btn--lg"
            type="button"
            disabled={busy || action.disabled || selected === null}
            onClick={() => {
              if (selected !== null) selectBot(selected.botId)
              if (action.kind === 'stop') void stop()
              else void start()
            }}
          >
            {busy
              ? '处理中…'
              : action.disabled
                ? BOT_STATUS_LABEL[status] + '…'
                : action.label + ' bot'}
          </button>
          <button
            className="wb-btn"
            type="button"
            onClick={() => setBottomPanelTab('tryrun')}
          >
            试跑一条消息
          </button>
          <button
            className="wb-btn"
            type="button"
            onClick={() => setSidebarView('capabilities')}
          >
            打开清单
          </button>
        </div>
      </section>

      {/* 第二段：能不能跑。判据与 Agent 建议共用同一个纯函数。 */}
      <section className="wb-card" aria-label="能不能跑">
        <div className="wb-card__title">
          能不能跑
          <span className={'wb-tag wb-tag--' + (worst === 'ok' ? 'ok' : worst === 'warn' ? 'neutral' : 'bad')}>
            {counts.ok} / {counts.total}
          </span>
        </div>
        <ul className="wb-health" aria-label="启动前检查">
          {health.map((item) => (
            <li key={item.id} className={'wb-health__row wb-health__row--' + item.state}>
              <span className="wb-health__mark" aria-hidden="true">
                {item.state === 'ok' ? '✓' : item.state === 'warn' ? '!' : '○'}
              </span>
              <div className="wb-health__main">
                <span className="wb-health__label">{item.label}</span>
                <span className="wb-health__detail">{item.detail}</span>
              </div>
              {item.state !== 'ok' && ((item.file ?? null) !== null || item.goto !== null) ? (
                <button
                  className="wb-btn"
                  type="button"
                  title={fixTitle(projectRoot, item)}
                  onClick={() => void goFix(item)}
                >
                  去修
                </button>
              ) : null}
            </li>
          ))}
        </ul>
        {manifestError !== null ? <p className="wb-error">{manifestError}</p> : null}
      </section>

      {/* 第三段：现在在做什么。数字只做入口，明细在各面。 */}
      <div className="wb-home__grid">
        <section className="wb-card" aria-label="当前动态">
          <div className="wb-card__title">现在</div>
          <div className="wb-cards">
            <div className="wb-stat">
              {/* degraded 也是"在跑"（进程占着、只是不健康），不能从统计里消失。 */}
              <div className="wb-stat__num">{bots.filter((bot) => isRunning(bot.status)).length}</div>
              <div className="wb-stat__label">在跑的 bot</div>
            </div>
            <div className="wb-stat">
              <div className="wb-stat__num">{snapshotReady ? inFlight : '—'}</div>
              <div className="wb-stat__label">在途作业</div>
            </div>
            <div className="wb-stat">
              <div className="wb-stat__num">{snapshotReady ? pendingWaits : '—'}</div>
              <div className="wb-stat__label">待回应</div>
            </div>
            <div className={snapshotReady && failed > 0 ? 'wb-stat wb-stat--bad' : 'wb-stat'}>
              <div className="wb-stat__num">{snapshotReady ? failed : '—'}</div>
              <div className="wb-stat__label">失败作业</div>
            </div>
          </div>
          {snapshotError !== null ? (
            <p className="wb-error">{snapshotError}</p>
          ) : snapshotReady ? null : (
            // 空的两种情形要分开说：「还没读到」不是「一个都没有」。
            <p className="wb-empty" role="status">
              正在读取作业与等待…
            </p>
          )}
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => setSidebarView('board')}>
              作业看板
            </button>
            <button className="wb-btn" type="button" onClick={() => setSidebarView('conversations')}>
              会话
            </button>
            <button className="wb-btn" type="button" onClick={() => setSidebarView('channels')}>
              渠道
            </button>
          </div>
        </section>

        <section className="wb-card" aria-label="最近日志">
          <div className="wb-card__title">最近日志</div>
          {recent.length === 0 ? (
            <p className="wb-column__empty">还没有日志。启动 bot 或试跑一条消息后，这里会有输出。</p>
          ) : (
            <ul className="wb-home__logs">
              {recent.map((line, index) => (
                <li key={line.at + '-' + index} className={'wb-home__log wb-home__log--' + line.level}>
                  {/* 与底部日志面板同一写法：形状 + 英文级别，中文名进 label。 */}
                  <span
                    className="wb-home__log-level"
                    aria-label={LOG_LEVEL_LABELS[line.level]}
                    title={LOG_LEVEL_LABELS[line.level]}
                  >
                    {logLevelBadge(line.level)}
                  </span>
                  <span className="wb-home__log-text" title={line.message}>
                    {line.message}
                  </span>
                </li>
              ))}
            </ul>
          )}
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => setBottomPanelTab('logs')}>
              打开底部日志
            </button>
          </div>
        </section>
      </div>

      {/* 第四段：只在还没跑起来时出现的下一步。跑起来后自动消失，首页不常驻教程。 */}
      {started ? null : (
        <section className="wb-card" aria-label="下一步">
          <div className="wb-card__title">下一步</div>
          <ol className="wb-list">
            <li className={counts.todo === 0 ? 'wb-check wb-check--done' : 'wb-check'}>
              <span className="wb-check__mark" aria-hidden="true">{counts.todo === 0 ? '✓' : '○'}</span>
              先把「能不能跑」里标 ○ 的项补上（点「去修」直达）
            </li>
            <li className={counts.todo === 0 ? 'wb-check' : 'wb-check wb-check--muted'}>
              <span className="wb-check__mark" aria-hidden="true">○</span>
              点「启动 bot」；本地平台不需要账号
            </li>
            <li className="wb-check wb-check--muted">
              <span className="wb-check__mark" aria-hidden="true">○</span>
              在「试跑」里发一条模拟消息，看回复进日志
            </li>
          </ol>
          <p className="wb-note">
            卡住了就让右边的 Agent 读一下：它会拿到上面这些未通过项和入口路径。
          </p>
        </section>
      )}
    </div>
  )
}
