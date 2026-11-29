/**
 * 启动台（`启动` 模式）。
 *
 * 这里只读真实 store：`runStore.bots/runtimes/status/logs`、
 * `workspaceStore.projectRoot/files`。核心没有的字段（端口 / 延迟 / 每 Bot PID）
 * 不画；跑起来的 bot 用 `bot_runtime` 给的 uptime / 队列深度 / outbox 计数，
 * 宿主进程指标来自 `host_process`（CPU / 内存 / 运行时长，5 秒刷新一次）。
 */

import { Suspense, lazy, useEffect, useMemo, useState } from 'react'
import '../../styles/hub-pages.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, isRunning, primaryAction, statusDotClass } from '../../lib/bot-action'
import { getHostProcess, getBotProcessModel, getPlatformCatalog, listAdapters, createBot, setBotProcessMode } from '../../lib/hub-api'
import { downloadText } from '../../lib/download'
import {
  listProjectRuntimes,
  stopProjectRuntime,
  type AdapterView,
  type BotConnectionInput,
  type BotStatus,
  type BotProcessView,
  type BotSummary,
  type HostProcessView,
  type LogLine,
  type PlatformCatalogEntry,
  type ProjectRuntimeView,
} from '../../lib/ipc'
import { openProject } from '../../lib/project-actions'
import {
  countFiles,
  formatClock,
  formatDuration,
  formatTime,
  platformLabel,
  projectName,
  projectPath,
  statusTone,
} from '../../lib/project-facts'
import { readRecentProjects } from '../../lib/recent-projects'
import { CONNECTION_FIELD_META, FALLBACK_PLATFORM_FIELDS } from '../../lib/platform-fields'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { LoadingRows } from './loading-rows'
import { OverviewCharts } from './overview-charts'

// 启动台是首屏；日志/角色库/Bot 详情/巡检/能力/设置/作业/文档只在点进对应页
// 时出现。全部静态 import 会把它们拖进首屏 chunk（audit C-01：首屏 ≈510 KB）。
const RunLog = lazy(() => import('../run/run-log').then((m) => ({ default: m.RunLog })))
const StudioRoleLibrary = lazy(() =>
  import('../studio/studio-pages').then((m) => ({ default: m.StudioRoleLibrary })),
)
const BotDetail = lazy(() => import('./bot-detail').then((m) => ({ default: m.BotDetail })))
const HubInspection = lazy(() =>
  import('./hub-inspection').then((m) => ({ default: m.HubInspection })),
)
const CapabilitiesView = lazy(() =>
  import('../workbench/capabilities-view').then((m) => ({ default: m.CapabilitiesView })),
)
const DocsView = lazy(() => import('../workbench/docs-view').then((m) => ({ default: m.DocsView })))
const JobsBoardView = lazy(() =>
  import('../workbench/jobs-board-view').then((m) => ({ default: m.JobsBoardView })),
)
const SettingsView = lazy(() =>
  import('../settings/settings-view').then((m) => ({ default: m.SettingsView })),
)

export type HubPage =
  | 'overview'
  | 'bots'
  | 'inspection'
  | 'logs'
  | 'platforms'
  | 'capabilities'
  | 'roles'
  | 'settings'
  | 'board'
  | 'docs'

interface HubPageProps {
  page: HubPage
  onNavigate: (page: HubPage) => void
} 

export function EmptyProject() {
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const recent = readRecentProjects()
  return (
    <div className="bd-empty" role="status" aria-label="还没有打开项目">
      <div className="bd-empty__icon">
        <BotDeckIcon name="project" size={28} />
      </div>
      <h2>还没有打开项目</h2>
      <p>
        按 <kbd>Shift</kbd> + <kbd>Ctrl</kbd> + <kbd>O</kbd> 打开项目，或从左侧栏点击「打开项目…」。
        BotDeck 的启动台、工坊与代码编辑器都围绕同一个项目根。
      </p>
      {recent.length > 0 ? (
        <section className="bd-recent" aria-label="最近打开的项目">
          <h3 className="bd-recent__title">最近打开</h3>
          <ul className="bd-recent__list">
            {recent.slice(0, 3).map((item) => (
              <li key={item.path}>
                <button
                  type="button"
                  className="bd-recent__item"
                  onClick={() => {
                    // 打开失败会由 project-actions 写进状态栏；这里不再弹第二个错误层。
                    void openProject(item.path).catch(() => undefined)
                  }}
                >
                  <span className="bd-recent__name">{item.name}</span>
                  <span className="bd-recent__path">{projectPath(item.path)}</span>
                  <span className="bd-recent__time">{formatTime(item.at)}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <button
        type="button"
        className="bd-btn bd-btn--primary"
        onClick={() => showProjectDialog('open')}
      >
        打开项目…
      </button>
    </div>
  )
}

/** 计数类指标：`null` = 核心没这份数据，显示 `—`；0 是真实值。 */
function metricValue(value: number | null | undefined): string {
  return value === null || value === undefined ? '—' : String(value)
}

/** CPU 百分比：0 是真实值（刚采样或空闲），不是“没有数据”。 */
function formatCpu(cpu: number | null | undefined): string {
  return cpu === null || cpu === undefined ? '—' : `${cpu.toFixed(1)}%`
}

function BotCard({
  bot,
  compact = false,
  onOpen,
}: {
  bot: BotSummary
  compact?: boolean
  onOpen?: (botId: string) => void
}) {
  const botId = useRunStore((state) => state.botId)
  const runtime = useRunStore((state) => state.runtimes[bot.botId])
  const busy = useRunStore((state) => state.busy)
  const selectBot = useRunStore((state) => state.selectBot)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const action = primaryAction(bot.status)

  function toggle(): void {
    selectBot(bot.botId)
    if (isRunning(bot.status)) void stop()
    else if (bot.status === 'stopped') void start()
  }

  const running = isRunning(bot.status)
  return (
    <article className={'bd-bot-card' + (compact ? ' bd-bot-card--compact' : '')} data-current={botId === bot.botId}>
      <div className="bd-bot-card__top">
        <span className="bd-bot-avatar">{bot.name.slice(0, 1).toUpperCase()}</span>
        <div>
          <h3>{bot.name}</h3>
          <p>
            <span className={statusDotClass(bot.status)} aria-hidden="true" />
            {BOT_STATUS_LABEL[bot.status]}
            <span className="bd-dot-sep" />
            {platformLabel(bot.platform)}
            <span className="bd-dot-sep" />
            {/* 名字可能相近，id 是唯一的辨认手段；只显示前 8 位，完整值放 title。 */}
            <small className="bd-bot-card__id" title={bot.botId}>
              {bot.botId.slice(0, 8)}
            </small>
          </p>
        </div>
        <span className={'bd-chip bd-chip--' + statusTone(bot.status)}>{BOT_STATUS_LABEL[bot.status]}</span>
      </div>
      {compact ? null : (
        <dl className="bd-bot-card__metrics">
          <div>
            <dt>运行</dt>
            <dd>{formatDuration(runtime?.uptimeSec)}</dd>
          </div>
          <div>
            <dt>队列</dt>
            <dd>{metricValue(runtime?.queueDepth)}</dd>
          </div>
          <div>
            <dt>已发</dt>
            <dd>{metricValue(runtime?.outboxSent)}</dd>
          </div>
          <div>
            <dt>隔离内存</dt>
            <dd>
              {runtime?.isolateMemoryBytes === null || runtime?.isolateMemoryBytes === undefined
                ? '—'
                : formatBytes(runtime.isolateMemoryBytes)}
            </dd>
          </div>
          <div>
            <dt>平均 CPU</dt>
            <dd>
              {runtime?.cpuPercent === null || runtime?.cpuPercent === undefined
                ? '—'
                : `${runtime.cpuPercent.toFixed(1)}%`}
            </dd>
          </div>
        </dl>
      )}
      <div className="bd-bot-card__foot">
        <span title={String(bot.updatedAt)}>更新 {formatTime(bot.updatedAt)}</span>
        <div className="bd-bot-card__actions">
          {onOpen ? (
            <button
              type="button"
              className="bd-link"
              onClick={() => onOpen(bot.botId)}
              aria-label={`查看 ${bot.name} 详情`}
            >
              详情 <BotDeckIcon name="arrow" size={12} />
            </button>
          ) : null}
          <button
            type="button"
            className={'bd-btn bd-btn--sm' + (running ? '' : ' bd-btn--primary')}
            disabled={busy || action.disabled}
            onClick={toggle}
            aria-label={running ? `停止 ${bot.name}` : `启动 ${bot.name}`}
          >
            <BotDeckIcon name={running ? 'panel' : 'play'} size={13} />
            {action.label}
          </button>
        </div>
      </div>
    </article>
  )
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '—'
  if (bytes === 0) return '0 B'
  const mb = bytes / (1024 * 1024)
  if (mb < 1024) return `${mb.toFixed(1)} MB`
  return `${(mb / 1024).toFixed(2)} GB`
}

/** 从脱敏端点读端口；没写端口时按 scheme 的默认端口算，解析不了就显示 `—`。 */
function adapterPort(endpoint: string): string {
  try {
    const url = new URL(endpoint)
    if (url.port !== '') return url.port
    return url.protocol === 'https:' || url.protocol === 'wss:' ? '443' : '80'
  } catch {
    return '—'
  }
}

function KpiCard({
  label,
  value,
  hint,
  tone,
  icon,
}: {
  label: string
  value: string
  hint: string
  tone: 'accent' | 'ok' | 'warn' | 'plain'
  icon: Parameters<typeof BotDeckIcon>[0]['name']
}) {
  return (
    <article className={'bd-kpi bd-kpi--' + tone}>
      <div className="bd-kpi__head">
        <span>{label}</span>
        <BotDeckIcon name={icon} size={16} />
      </div>
      <b>{value}</b>
      <p>{hint}</p>
    </article>
  )
}

export function HubOverview({ onNavigate }: HubPageProps) {
  const bots = useRunStore((state) => state.bots)
  const status = useRunStore((state) => state.status)
  const logs = useRunStore((state) => state.logs)
  // 首载态与「真的没有」必须能分开：`hydrated=false` 时用骨架，读完再显示空态。
  const hydrated = useRunStore((state) => state.hydrated)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const rootName = useWorkspaceStore((state) => state.rootName)
  const files = useWorkspaceStore((state) => state.files)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const [host, setHost] = useState<HostProcessView | null>(null)
  const [hostError, setHostError] = useState<string | null>(null)
  const [runtimes, setRuntimes] = useState<ProjectRuntimeView[]>([])
  const [runtimesError, setRuntimesError] = useState<string | null>(null)

  // 项目 runtime 列表：A 路线下一个项目一个进程；即使当前没打开项目也要能看到
  // 后台还在跑的其他项目（所以不依赖 `projectRoot`）。
  useEffect(() => {
    let active = true
    const refresh = () => {
      void listProjectRuntimes()
        .then((projects) => {
          if (!active) return
          setRuntimes(projects)
          setRuntimesError(null)
        })
        .catch((reason: unknown) => {
          if (active) setRuntimesError(reason instanceof Error ? reason.message : String(reason))
        })
    }
    refresh()
    const timer = window.setInterval(refresh, 3000)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [])

  // 宿主进程指标：Bot 与桌面壳同进程；端口 / 延迟没有来源，保持不显示。
  useEffect(() => {
    if (projectRoot === null) {
      setHost(null)
      setHostError(null)
      return
    }
    let active = true
    const refresh = () => {
      void getHostProcess()
        .then((view) => {
          if (!active) return
          setHost(view)
          setHostError(null)
        })
        .catch((reason: unknown) => {
          if (active) setHostError(reason instanceof Error ? reason.message : String(reason))
        })
    }
    refresh()
    const timer = window.setInterval(refresh, 5000)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [projectRoot])

  const online = bots.filter((bot) => isRunning(bot.status)).length
  const fileCount = countFiles(files)
  const recent = logs.slice(-5).reverse()

  if (projectRoot === null) return <EmptyProject />

  return (
    <div className="bd-page bd-page--hub">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="spark" size={13} />
            MAIN CLUSTER · RUN CONSOLE
          </span>
          <h1 className="bd-title">启动台</h1>
          <p className="bd-sub">
            {projectName(rootName, projectRoot)} · {bots.length} 个 Bot，{online} 个在跑。
            没有接的指标不会被编出来。
          </p>
        </div>
        <div className="bd-page__actions">
          <button type="button" className="bd-btn" onClick={() => showProjectDialog('open')}>
            <BotDeckIcon name="folder" size={14} />
            打开项目
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--primary"
            onClick={() => onNavigate('bots')}
          >
            <BotDeckIcon name="bot" size={14} />
            管理 Bot
          </button>
        </div>
      </div>

      <div className="bd-kpis">
        <KpiCard
          label="在线实例"
          value={String(online)}
          hint={bots.length === 0 ? '还没有 Bot' : `共 ${bots.length} 个 Bot`}
          tone="ok"
          icon="play"
        />
        <KpiCard
          label="接入 Bot"
          value={String(bots.length)}
          hint="来自 bot.list"
          tone="accent"
          icon="bot"
        />
        <KpiCard
          label="当前运行态"
          value={BOT_STATUS_LABEL[status]}
          hint={status === 'running' ? '核心正在推进' : '由当前选中 Bot 决定'}
          tone="plain"
          icon="panel"
        />
        <KpiCard
          label="项目文件"
          value={String(fileCount)}
          hint="资源管理器真实快照"
          tone="warn"
          icon="file"
        />
      </div>

      <OverviewCharts bots={bots} />

      {runtimes.length === 0 && runtimesError === null ? null : (
        <section className="bd-runtimes" aria-label="项目进程">
          <header className="bd-runtimes__head">
            <div>
              <h2>项目进程</h2>
              <p>
                {runtimes.length} 个项目各自跑一个 runtime 进程，库与 bot_sql 都在各自
                <code>.hbot/</code> 里；切项目不会停掉后台项目。
              </p>
            </div>
            {runtimesError === null ? null : <span className="bd-runtimes__error">{runtimesError}</span>}
          </header>
          {runtimes.length === 0 ? (
            <p className="bd-runtimes__empty">没有正在运行的项目进程。</p>
          ) : (
            <ul className="bd-runtimes__list">
              {runtimes.map((runtime) => {
                const isActive = projectRoot === runtime.root
                const name = projectName('', runtime.root)
                return (
                  <li
                    key={runtime.root}
                    className={`bd-runtime${runtime.alive ? '' : ' bd-runtime--degraded'}`}
                  >
                    <div className="bd-runtime__main">
                      <span className="bd-runtime__name">
                        {name}
                        {isActive ? <em>当前</em> : null}
                        {runtime.alive ? null : <em className="bd-runtime__bad">已退出</em>}
                      </span>
                      <span className="bd-runtime__path">{projectPath(runtime.root)}</span>
                    </div>
                    {runtime.alive ? (
                      <div className="bd-runtime__metrics">
                        <span>
                          PID <b>{runtime.pid}</b>
                        </span>
                        <span>
                          CPU <b>{formatCpu(runtime.cpu_percent)}</b>
                        </span>
                        <span>
                          内存 <b>{formatBytes(runtime.memory_bytes)}</b>
                        </span>
                      </div>
                    ) : (
                      <span className="bd-runtime__reason" title={runtime.last_error ?? undefined}>
                        {runtime.last_error ?? '进程已退出，可重启'}
                      </span>
                    )}
                    <div className="bd-runtime__actions">
                      {runtime.alive === false ? (
                        <button
                          type="button"
                          className="bd-btn bd-btn--sm"
                          onClick={() => {
                            void openProject(runtime.root).catch(() => undefined)
                          }}
                        >
                          重启
                        </button>
                      ) : (
                        <>
                          {isActive ? null : (
                            <button
                              type="button"
                              className="bd-btn bd-btn--sm"
                              onClick={() => {
                                void openProject(runtime.root).catch(() => undefined)
                              }}
                            >
                              切换
                            </button>
                          )}
                          <button
                            type="button"
                            className="bd-btn bd-btn--sm"
                            disabled={isActive}
                            title={isActive ? '先切到别的项目，再停止这个 runtime' : undefined}
                            onClick={() => {
                              void stopProjectRuntime(runtime.root)
                                .then((stopped) => {
                                  if (stopped) {
                                    setRuntimes((items) =>
                                      items.filter((item) => item.root !== runtime.root),
                                    )
                                  }
                                })
                                .catch(() => undefined)
                            }}
                          >
                            {isActive ? '当前项目' : '停止'}
                          </button>
                        </>
                      )}
                    </div>
                  </li>
                )
              })}
            </ul>
          )}
        </section>
      )}

      <section className="bd-host-strip" aria-label="宿主进程指标">
        <div>
          <span>宿主进程</span>
          <b>{host === null ? '—' : `${host.name} · PID ${host.pid}`}</b>
        </div>
        <div>
          <span>CPU</span>
          <b>{host === null ? '—' : `${host.cpuPercent.toFixed(1)}%`}</b>
        </div>
        <div>
          <span>内存</span>
          <b>{host === null ? '—' : formatBytes(host.memoryBytes)}</b>
        </div>
        <div>
          <span>运行时长</span>
          <b>{host === null ? '—' : formatDuration(host.uptimeSec)}</b>
        </div>
        {hostError === null ? null : <p className="bd-host-strip__error">{hostError}</p>}
      </section>

      <div className="bd-columns bd-columns--hub">
        <section className="bd-card bd-card--span">
          <header className="bd-card__head">
            <div>
              <h2>Bot 列表</h2>
              <p>状态来自事件与 bot.list；单 Bot 内存来自 QuickJS isolate，CPU 是该 Bot 各 isolate 线程自启动以来的平均占用（含启动 / 模块求值，Windows 有采样；按 Bot 拆分，不含宿主 UI / 编译）。</p>
            </div>
            <button type="button" className="bd-link" onClick={() => onNavigate('bots')}>
              全部 Bot <BotDeckIcon name="arrow" size={12} />
            </button>
          </header>
          {bots.length === 0 ? (
            hydrated ? (
              <div className="bd-inline-empty">
                <p>
                  这个项目还没有登记 Bot。<code>bots.json</code> 是登记表；也可以新建一个独立的
                  Bot 项目。
                </p>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => showProjectDialog('create')}
                >
                  <BotDeckIcon name="plus" size={13} />
                  新建独立项目
                </button>
              </div>
            ) : (
              <LoadingRows rows={3} label="正在载入 Bot 列表" />
            )
          ) : (
            <div className="bd-bot-grid">
              {bots.slice(0, 4).map((bot) => (
                <BotCard key={bot.botId} bot={bot} compact />
              ))}
            </div>
          )}
        </section>

        <section className="bd-card">
          <header className="bd-card__head">
            <div>
              <h2>最近日志</h2>
              <p>runStore 环形缓冲的尾部；完整日志在「运行日志」。</p>
            </div>
            <button type="button" className="bd-link" onClick={() => onNavigate('logs')}>
              打开日志 <BotDeckIcon name="arrow" size={12} />
            </button>
          </header>
          {recent.length === 0 ? (
            hydrated ? (
              <div className="bd-inline-empty">
                <p>还没有运行日志。</p>
                <span>启动一个 Bot 后会在这里出现。</span>
              </div>
            ) : (
              <LoadingRows rows={3} label="正在载入最近日志" />
            )
          ) : (
            <ul className="bd-log-list">
              {recent.map((line, index) => (
                <li key={`${line.at}-${index}`} data-level={line.level}>
                  <time>{formatClock(line.at)}</time>
                  <span>{line.source}</span>
                  <p>{line.message}</p>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="bd-card">
          <header className="bd-card__head">
            <div>
              <h2>快速入口</h2>
              <p>只列当前已有数据面的入口；未接入的不假装可点。</p>
            </div>
          </header>
          <div className="bd-quick">
            <button type="button" onClick={() => onNavigate('capabilities')}>
              <BotDeckIcon name="layers" size={16} />
              <span>
                <b>能力</b>
                <small>hbot.json 清单</small>
              </span>
            </button>
            <button type="button" onClick={() => onNavigate('platforms')}>
              <BotDeckIcon name="plug" size={16} />
              <span>
                <b>平台接入</b>
                <small>已加载 Bot 的平台</small>
              </span>
            </button>
            <button type="button" onClick={() => onNavigate('board')}>
              <BotDeckIcon name="board" size={16} />
              <span>
                <b>作业看板</b>
                <small>定时器与等待</small>
              </span>
            </button>
            <button type="button" onClick={() => onNavigate('docs')}>
              <BotDeckIcon name="docs" size={16} />
              <span>
                <b>设计文档</b>
                <small>项目 docs/</small>
              </span>
            </button>
          </div>
        </section>
      </div>
    </div>
  )
}

export function HubBots({ onNavigate }: HubPageProps) {
  const bots = useRunStore((state) => state.bots)
  const hydrated = useRunStore((state) => state.hydrated)
  const refresh = useRunStore((state) => state.refresh)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const [filter, setFilter] = useState<'all' | BotStatus>('all')
  const [query, setQuery] = useState('')
  const [detailId, setDetailId] = useState<string | null>(null)
  const [creating, setCreating] = useState(false)
  const [form, setForm] = useState({
    name: '',
    platform: 'local',
    url: '',
    token: '',
    appId: '',
    clientSecret: '',
    port: '',
    agentId: '',
    encryptKey: '',
    apiBase: '',
    customBot: '',
  })
  const [catalog, setCatalog] = useState<PlatformCatalogEntry[] | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [processModel, setProcessModel] = useState<BotProcessView | null>(null)
  const [processBusy, setProcessBusy] = useState(false)
  useEffect(() => {
    let active = true
    void getPlatformCatalog()
      .then((entries) => {
        if (active) setCatalog(entries)
      })
      .catch(() => {
        // 目录读不到不影响列表；新建表单退回三个老平台，不臆造新平台的字段。
        if (active) setCatalog([])
      })
    return () => {
      active = false
    }
  }, [])
  useEffect(() => {
    let active = true
    void getBotProcessModel()
      .then((next) => {
        if (active) setProcessModel(next)
      })
      .catch(() => {
        // 进程模式读不到不影响 Bot 列表；卡片显示“未知”，不编造。
        if (active) setProcessModel(null)
      })
    return () => {
      active = false
    }
  }, [bots.length])
  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase()
    return bots.filter((bot) => {
      if (filter !== 'all' && bot.status !== filter) return false
      if (needle.length === 0) return true
      return bot.name.toLowerCase().includes(needle) || bot.botId.toLowerCase().includes(needle)
    })
  }, [bots, filter, query])
  const detail = detailId === null ? undefined : bots.find((bot) => bot.botId === detailId)
  const counts = useMemo(() => {
    const table: Record<string, number> = { all: bots.length }
    for (const bot of bots) table[bot.status] = (table[bot.status] ?? 0) + 1
    return table
  }, [bots])

  const platformOptions = useMemo(() => {
    const native = (catalog ?? []).filter((entry) => entry.status === 'native')
    if (native.length > 0) return native
    return Object.keys(FALLBACK_PLATFORM_FIELDS).map((id) => ({
      id,
      name: platformLabel(id),
      status: 'native',
      adapter: null,
      connectionFields: [...(FALLBACK_PLATFORM_FIELDS[id] ?? [])],
      capabilities: [],
      note: '平台目录暂不可读：只显示三个老平台。',
    })) satisfies PlatformCatalogEntry[]
  }, [catalog])
  const platformFields = useMemo((): string[] => {
    const entry = platformOptions.find((item) => item.id === form.platform)
    if (entry) return entry.connectionFields
    return [...(FALLBACK_PLATFORM_FIELDS[form.platform] ?? [])]
  }, [platformOptions, form.platform])

  if (projectRoot === null) return <EmptyProject />
  if (detail) {
    return (
      <Suspense fallback={<LoadingRows rows={5} label="正在载入 Bot 详情" />}>
        <BotDetail bot={detail} onBack={() => setDetailId(null)} />
      </Suspense>
    )
  }

  const submit = async () => {
    if (form.name.trim().length === 0) {
      setError('名称不能为空')
      return
    }
    const fields = platformFields
    const values: Record<string, string> = {
      url: form.url,
      token: form.token,
      appId: form.appId,
      clientSecret: form.clientSecret,
      port: form.port,
      agentId: form.agentId,
      encryptKey: form.encryptKey,
      apiBase: form.apiBase,
      customBot: form.customBot,
    }
    const text = (key: string) => {
      const value = values[key]?.trim() ?? ''
      return value.length > 0 ? value : undefined
    }
    const connection: BotConnectionInput | null =
      fields.length === 0
        ? null
        : {
            url: fields.includes('url') ? text('url') : undefined,
            token: fields.includes('token') ? text('token') : undefined,
            appId: fields.includes('appId') ? text('appId') : undefined,
            clientSecret: fields.includes('clientSecret') ? text('clientSecret') : undefined,
            agentId: fields.includes('agentId') ? text('agentId') : undefined,
            encryptKey: fields.includes('encryptKey') ? text('encryptKey') : undefined,
            apiBase: fields.includes('apiBase') ? text('apiBase') : undefined,
            customBot: fields.includes('customBot') ? text('customBot') : undefined,
            port: fields.includes('port') && form.port.trim() ? Number(form.port.trim()) : undefined,
          }
    if (fields.includes('port') && form.port.trim() && !Number.isInteger(Number(form.port))) {
      setError('端口必须是整数')
      return
    }
    setBusy(true)
    setError(null)
    try {
      await createBot({
        name: form.name.trim(),
        platform: form.platform,
        connection,
      })
      await refresh()
      setCreating(false)
      setForm({
        name: '',
        platform: 'local',
        url: '',
        token: '',
        appId: '',
        clientSecret: '',
        port: '',
        agentId: '',
        encryptKey: '',
        apiBase: '',
        customBot: '',
      })
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setBusy(false)
    }
  }

  const running = bots.some((bot) => isRunning(bot.status))

  const toggleProcessMode = async () => {
    if (processModel === null) return
    setProcessBusy(true)
    setError(null)
    try {
      const next = await setBotProcessMode(processModel.mode === 'bot' ? 'project' : 'bot')
      setProcessModel(next)
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setProcessBusy(false)
    }
  }

  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="bot" size={13} />
            BOT INSTANCES
          </span>
          <h1 className="bd-title">Bot 实例</h1>
          <p className="bd-sub">启停走同一条 runStore 命令；配置写在项目的 bots.json，不写项目级清单。</p>
        </div>
        <div className="bd-page__actions">
          <button type="button" className="bd-btn bd-btn--primary" onClick={() => setCreating((open) => !open)}>
            <BotDeckIcon name="plus" size={14} />
            新建 Bot
          </button>
          <button type="button" className="bd-btn" onClick={() => onNavigate('overview')}>
            <BotDeckIcon name="home" size={14} />
            返回启动台
          </button>
        </div>
      </div>

      <section className="bd-card bd-process-card">
        <header className="bd-card__head">
          <div>
            <h2>进程模式</h2>
            <p>{processModel?.note ?? '正在读取 bots.json 的 processMode…'}</p>
          </div>
          <span className={'bd-chip ' + (processModel?.runtimeScope === 'bot' ? 'bd-chip--ok' : '')}>
            {processModel === null
              ? '未知'
              : processModel.runtimeScope === 'bot'
                ? 'Bot 独占进程'
                : '项目共享进程'}
          </span>
        </header>
        <dl className="bd-detail-metrics">
          <div><dt>mode</dt><dd>{processModel?.mode ?? '—'}</dd></div>
          <div><dt>承载范围</dt><dd>{processModel?.runtimeScope ?? '—'}</dd></div>
          <div><dt>Bot 数</dt><dd>{processModel?.botCount ?? '—'}</dd></div>
          <div><dt>runtime PID</dt><dd>{processModel?.hostPid ?? '—'}</dd></div>
        </dl>
        <div className="bd-hero__actions">
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            disabled={processBusy || running || processModel === null}
            title={running ? '先停止所有 Bot：模式决定进程形状，不做在线迁移' : undefined}
            onClick={() => void toggleProcessMode()}
          >
            {processBusy
              ? '切换中…'
              : processModel?.mode === 'bot'
                ? '切回 project（可多 Bot）'
                : '切到 bot（唯一 Bot 独占）'}
          </button>
          {processModel !== null && processModel.mode === 'bot' && processModel.botCount !== 1 ? (
            <small className="inline-error">bot 模式要求恰好一个 Bot；核心会拒绝这种不一致。</small>
          ) : null}
        </div>
      </section>

      {creating ? (
        <section className="bd-card bd-bot-create" aria-label="新建 Bot">
          <header className="bd-card__head">
            <div>
              <h2>新建配置化 Bot</h2>
              <p>平台连接参数只写不读；建好后是停止状态，要跑再点启动。</p>
            </div>
          </header>
          <div className="bd-form-grid">
            <label>
              <span>名称</span>
              <input
                value={form.name}
                onChange={(event) => setForm({ ...form, name: event.target.value })}
                placeholder="例如 售后值班"
              />
            </label>
            <label>
              <span>平台</span>
              <select
                value={form.platform}
                onChange={(event) => setForm({ ...form, platform: event.target.value })}
              >
                {platformOptions.map((entry) => (
                  <option key={entry.id} value={entry.id}>
                    {entry.name}
                  </option>
                ))}
              </select>
            </label>
            {platformFields.map((key) => {
              const meta = CONNECTION_FIELD_META[key] ?? { label: key }
              const value = (form as unknown as Record<string, string>)[key] ?? ''
              return (
                <label key={key}>
                  <span>{meta.label}</span>
                  <input
                    type={meta.secret ? 'password' : meta.numeric ? 'number' : 'text'}
                    inputMode={meta.numeric ? 'numeric' : undefined}
                    value={value}
                    placeholder={meta.placeholder}
                    onChange={(event) =>
                      setForm((current) => ({ ...current, [key]: event.target.value }))
                    }
                  />
                </label>
              )
            })}
          </div>
          {error ? <p className="bd-form-error">{error}</p> : null}
          <div className="bd-form-actions">
            <button type="button" className="bd-btn" onClick={() => setCreating(false)} disabled={busy}>
              取消
            </button>
            <button type="button" className="bd-btn bd-btn--primary" onClick={() => void submit()} disabled={busy}>
              {busy ? '写入中…' : '创建'}
            </button>
          </div>
        </section>
      ) : null}

      <div className="bd-bots-toolbar">
        <div className="bd-filters" role="tablist" aria-label="Bot 状态筛选">
          {(['all', 'running', 'stopped', 'degraded', 'starting', 'stopping'] as const).map((key) => (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={filter === key}
              data-active={filter === key}
              onClick={() => setFilter(key)}
            >
              {key === 'all' ? '全部' : BOT_STATUS_LABEL[key]}
              <span>{counts[key] ?? 0}</span>
            </button>
          ))}
        </div>
        <label className="bd-search">
          <span>搜索</span>
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="名称或 Bot ID"
            aria-label="搜索 Bot"
          />
        </label>
      </div>

      {!hydrated ? (
        <div className="bd-card bd-card--center">正在读取 bot 列表…</div>
      ) : visible.length === 0 ? (
        <div className="bd-card bd-card--center">
          <p>没有匹配的 Bot。</p>
          <span>清空搜索、切换筛选，或点右上角「新建 Bot」。</span>
        </div>
      ) : (
        <div className="bd-bot-grid bd-bot-grid--full">
          {visible.map((bot) => (
            <BotCard key={bot.botId} bot={bot} onOpen={setDetailId} />
          ))}
        </div>
      )}
    </div>
  )
}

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
  const logs = useRunStore((state) => state.logs)
  const loadLogs = useRunStore((state) => state.loadLogs)
  const clearLogs = useRunStore((state) => state.clearLogs)
  const selectBot = useRunStore((state) => state.selectBot)
  const selected = bots.find((bot) => bot.botId === botId)

  function downloadCurrent(): void {
    const scope = selected ? `${selected.name}（${selected.botId}）` : '全部 Bot'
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
            {selected ? `${selected.name} · ${selected.botId}` : '全部 Bot · 合并视图（含 Agent 行）'}
          </p>
        </div>
        <div className="bd-page__actions">
          <label className="bd-select">
            <span>日志范围</span>
            <select
              aria-label="日志范围"
              value={botId}
              onChange={(event) => selectBot(event.target.value)}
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
          <button type="button" className="bd-btn" onClick={clearLogs}>
            清空视图
          </button>
        </div>
      </div>
      <section className="bd-card bd-card--logs">
        <Suspense fallback={<LoadingRows rows={4} label="正在载入运行日志" />}>
          <RunLog />
        </Suspense>
      </section>
    </div>
  )
}

export function HubPlatforms() {
  const bots = useRunStore((state) => state.bots)
  const runtimes = useRunStore((state) => state.runtimes)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const [adapters, setAdapters] = useState<Record<string, AdapterView>>({})
  const [adapterError, setAdapterError] = useState<string | null>(null)
  useEffect(() => {
    if (projectRoot === null) {
      setAdapters({})
      setAdapterError(null)
      return
    }
    let active = true
    void listAdapters()
      .then((rows) => {
        if (!active) return
        setAdapters(Object.fromEntries(rows.map((row) => [row.botId, row])))
        setAdapterError(null)
      })
      .catch((reason: unknown) => {
        if (active) setAdapterError(reason instanceof Error ? reason.message : String(reason))
      })
    return () => {
      active = false
    }
  }, [projectRoot])
  const groups = useMemo(() => {
    const map = new Map<string, BotSummary[]>()
    for (const bot of bots) {
      const list = map.get(bot.platform) ?? []
      list.push(bot)
      map.set(bot.platform, list)
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]))
  }, [bots])

  if (projectRoot === null) return <EmptyProject />

  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="plug" size={13} />
            PLATFORM ADAPTERS
          </span>
          <h1 className="bd-title">平台接入</h1>
          <p className="bd-sub">
            已登记 Bot 的 `platform`，加上适配器自报的连接状态（`adapter_list`）。
            端点只显示脱敏后的 scheme/host/path（去 userinfo、query、fragment），连接数、最近活动与心跳往返按适配器真实可读的信号展示；
            没有这个读数的平台明确写“不适用”，不画假心跳。
          </p>
        </div>
      </div>
      {adapterError !== null ? (
        <div className="bd-card bd-card--danger" role="alert">
          读取适配器状态失败：{adapterError}
        </div>
      ) : null}
      {groups.length === 0 ? (
        <div className="bd-card bd-card--center">还没有 Bot，因此没有可展示的平台。</div>
      ) : (
        <div className="bd-platform-grid">
          {groups.map(([platform, list]) => {
            const running = list.filter((bot) => runtimes[bot.botId] !== undefined).length
            const connected = list.filter((bot) => adapters[bot.botId]?.connected === true).length
            return (
              <section className="bd-card bd-platform" key={platform}>
                <header className="bd-platform__head">
                  <span className="bd-platform__icon">
                    <BotDeckIcon name="plug" size={18} />
                  </span>
                  <div>
                    <h2>{platformLabel(platform)}</h2>
                    <p>{platform} · {list.length} 个 Bot · {running} 个订阅中 · {connected} 个已连接</p>
                  </div>
                </header>
                <ul>
                  {list.map((bot) => {
                    const runtime = runtimes[bot.botId]
                    const adapter = adapters[bot.botId]
                    const connection =
                      adapter === undefined
                        ? '连接状态未知'
                        : adapter.connected === null
                          ? '该平台没有连接概念'
                          : adapter.connected
                            ? '已连接'
                            : '未连接'
                    const connections =
                      adapter === undefined
                        ? '连接数 —'
                        : adapter.connections === null
                          ? '连接数 不适用'
                          : `连接 ${adapter.connections} 条`
                    const activity =
                      adapter === undefined
                        ? '最近活动 —'
                        : adapter.lastActivityAgeSec === null
                          ? '最近活动 暂无'
                          : `最近活动 ${formatDuration(adapter.lastActivityAgeSec)}前`
                    const latency =
                      adapter === undefined || adapter.connectLatencyMs === null
                        ? '连接耗时 不适用'
                        : `连接耗时 ${adapter.connectLatencyMs} ms`
                    const heartbeatRtt =
                      adapter === undefined || adapter.heartbeatRttMs === null
                        ? '心跳 RTT 不适用'
                        : `心跳 RTT ${adapter.heartbeatRttMs} ms`
                    const endpointPort =
                      adapter === undefined || adapter.endpoint === null
                        ? '端口 —'
                        : `端口 ${adapterPort(adapter.endpoint)}`
                    return (
                      <li key={bot.botId}>
                        <span className={statusDotClass(bot.status)} aria-hidden="true" />
                        <b>{bot.name}</b>
                        <small>
                          {runtime
                            ? `订阅中 · ${formatDuration(runtime.uptimeSec)} · 队列 ${runtime.queueDepth ?? '—'}`
                            : BOT_STATUS_LABEL[bot.status]}
                          {' · '}
                          {connection}
                        </small>
                        {adapter?.endpoint ? <small>端点 {adapter.endpoint}</small> : null}
                        <small>{endpointPort} · {connections} · {activity}</small>
                        <small>{latency} · {heartbeatRtt}</small>
                        {adapter?.detail ? <small>{adapter.detail}</small> : null}
                      </li>
                    )
                  })}
                </ul>
                <p className="bd-note">
                  连接状态、端点、连接数、最近活动与心跳往返都由适配器 `health()` 自报；
                  没有这个读数的平台写“不适用”，凭据内容永远不进 UI。
                </p>
              </section>
            )
          })}
        </div>
      )}
    </div>
  )
}

export function HubCapabilitiesPage() {
  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="layers" size={13} />
            CAPABILITIES
          </span>
          <h1 className="bd-title">能力中心</h1>
          <p className="bd-sub">来自当前项目 `hbot.json` 的真实清单；不是演示目录。</p>
        </div>
      </div>
      <section className="bd-card bd-card--embed">
        <Suspense fallback={<LoadingRows rows={4} label="正在载入能力清单" />}>
          <CapabilitiesView />
        </Suspense>
      </section>
    </div>
  )
}

export function HubSettingsPage() {
  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="settings" size={13} />
            SETTINGS
          </span>
          <h1 className="bd-title">设置</h1>
          <p className="bd-sub">运行模式、主题、布局与设备设置。</p>
        </div>
      </div>
      <section className="bd-card bd-card--embed">
        <Suspense fallback={<LoadingRows rows={4} label="正在载入设置" />}>
          <SettingsView />
        </Suspense>
      </section>
    </div>
  )
}

export function HubBoardPage() {
  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="board" size={13} />
            JOBS & WAITS
          </span>
          <h1 className="bd-title">作业看板</h1>
          <p className="bd-sub">定时器、等待与运行中的任务；来自 job snapshot。</p>
        </div>
      </div>
      <Suspense fallback={<LoadingRows rows={4} label="正在载入作业看板" />}>
        <JobsBoardView />
      </Suspense>
    </div>
  )
}

export function HubDocsPage() {
  return (
    <div className="bd-page bd-page--docs">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="docs" size={13} />
            PROJECT DOCS
          </span>
          <h1 className="bd-title">设计文档</h1>
          <p className="bd-sub">项目 `docs/` 下的 Markdown；与磁盘同一份内容。</p>
        </div>
      </div>
      <Suspense fallback={<LoadingRows rows={4} label="正在载入文档" />}>
        <DocsView />
      </Suspense>
    </div>
  )
}

export function HubPageView({ page, onNavigate }: HubPageProps) {
  switch (page) {
    case 'overview':
      return <HubOverview page={page} onNavigate={onNavigate} />
    case 'bots':
      return <HubBots page={page} onNavigate={onNavigate} />
    case 'logs':
      return <HubLogs />
    case 'platforms':
      return <HubPlatforms />
    case 'capabilities':
      return <HubCapabilitiesPage />
    case 'settings':
      return <HubSettingsPage />
    case 'board':
      return <HubBoardPage />
    case 'docs':
      return <HubDocsPage />
    case 'inspection':
      return (
        <Suspense fallback={<LoadingRows rows={4} label="正在载入巡检快照" />}>
          <HubInspection onNavigate={onNavigate} />
        </Suspense>
      )
    case 'roles':
      return (
        <Suspense fallback={<LoadingRows rows={4} label="正在载入角色库" />}>
          <StudioRoleLibrary onBack={() => onNavigate('overview')} />
        </Suspense>
      )
    default:
      return null
  }
}
