/**
 * 启动台壳内的二级页面。
 *
 * 启动页本身由 `BotRunHome` 负责；本文件保留日志、平台、能力、设置、作业、
 * 文档、巡检与角色库这些页面，以及 `EmptyProject` 的转发导出。
 */

import { Suspense, lazy, useEffect, useMemo, useState } from 'react'
import '../../styles/hub-pages.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, statusDotClass } from '../../lib/bot-action'
import { listAdapters } from '../../lib/hub-api'
import { downloadText } from '../../lib/download'
import {
  type AdapterView,
  type BotSummary,
  type LogLine,
} from '../../lib/ipc'
import {
  formatDuration,
  platformLabel,
} from '../../lib/project-facts'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { BotRunHome } from '../bot/bot-run-home'
import { EmptyProject } from './empty-project'
import { LoadingRows } from './loading-rows'

export { EmptyProject } from './empty-project'

// 启动台是首屏；日志/角色库/巡检/能力/设置/作业/文档只在点进对应页
// 时出现。全部静态 import 会把它们拖进首屏 chunk（audit C-01：首屏 ≈510 KB）。
const RunLog = lazy(() => import('../run/run-log').then((m) => ({ default: m.RunLog })))
const StudioRoleLibrary = lazy(() =>
  import('../studio/studio-pages').then((m) => ({ default: m.StudioRoleLibrary })),
)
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
  onOpenDev?: () => void
  onOpenSettings?: () => void
  onOpenChannels?: () => void
}

/** 从端点里取端口；取不到时显示 `—`，不猜。 */
function adapterPort(endpoint: string): string {
  try {
    const url = new URL(endpoint)
    if (url.port !== '') return url.port
    return url.protocol === 'https:' || url.protocol === 'wss:' ? '443' : '80'
  } catch {
    return '—'
  }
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

export function HubPageView({ page, onNavigate, onOpenDev, onOpenSettings, onOpenChannels }: HubPageProps) {
  switch (page) {
    case 'overview':
      return (
        <BotRunHome
          onOpenDev={onOpenDev ?? (() => undefined)}
          onOpenSettings={onOpenSettings ?? (() => undefined)}
          onOpenChannels={onOpenChannels ?? (() => undefined)}
          onNavigate={onNavigate}
        />
      )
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
