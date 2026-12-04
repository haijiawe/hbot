/**
 * 开发模式：Bot 工坊。
 *
 * 工坊只围绕当前真实项目：`workspaceStore.projectRoot` + `manifest` + `files` + `bots`。
 * 工作面全部保留；没有后端读模型的面显示“未接入”，不拿演示项目/假模板填空。
 */

import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import '../../styles/hub-pages.css'
import '../../styles/studio-project.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, isRunning, primaryAction, statusDotClass } from '../../lib/bot-action'
import type { HealthItem } from '../../lib/bot-health'
import type { ManifestView } from '../../lib/bot-manifest'
import { limitsSummary } from '../../lib/bot-manifest'
import { errorMessage } from '../../lib/format'
import {
  getPlatformCatalog,
  getStudioProject,
  getAgentRunLedger,
  readEvaluationCases,
  runEvaluation,
  saveEvaluationCases,
  setStudioSurface,
} from '../../lib/hub-api'
import type { StudioProjectBotView } from '../../generated'
import type {
  AgentRunLedger,
  EvaluationCaseView,
  EvaluationReport,
  PlatformCatalogEntry,
  StudioProjectView,
} from '../../lib/ipc'
import {
  countFiles,
  flattenFiles,
  platformLabel,
  projectName,
  projectPath,
} from '../../lib/project-facts'
import { capabilityLabel, groupActionLabel, splitPlatformCapabilities } from '../../lib/platform-capabilities'
import { useBotHealth } from '../../lib/use-bot-health'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { CapabilitiesView } from '../workbench/capabilities-view'
import { ChannelsView } from '../workbench/channels-view'
import { ConversationsView } from '../workbench/conversations-view'
import { JobsBoardView } from '../workbench/jobs-board-view'
import { TicketsBoard } from '../workbench/tickets-board'
import { RunLog } from '../run/run-log'
import { ReplayPanel } from '../replay/replay-panel'
import { RoleplayCockpit } from '../roleplay/roleplay-cockpit'
import { RpgPlayersSurface } from '../rpg/rpg-players-surface'
import { ReleaseSurface } from './studio-release'

export { ReleaseSurface } from './studio-release'
import { STUDIO_TEMPLATES } from './studio-catalog'
import { StudioCatalogHead } from './studio-catalog-head'
import { StudioRoleLibrary } from './role-library'
import {
  StudioArtifactEditor,
  StudioAutoSummary,
  StudioBriefEditor,
  StudioCheckEditor,
  StudioPlanEditor,
} from './studio-meta'

// 测试与旧调用点从工坊主文件取角色库；实现已拆到 role-library.tsx。
export { StudioRoleLibrary } from './role-library'

/** 开发模式下的三个入口：工坊总览，以及模板 / 角色两个目录页。 */
export type StudioPage = 'overview' | 'templates' | 'roles'

const BotSettingsView = lazy(() => import('../workbench/bot-settings-view'))

export type StudioSurface =
  | 'blueprint'
  | 'roleplay'
  | 'workbench'
  | 'capability'
  | 'channels'
  | 'conversations'
  | 'players'
  | 'settings'
  | 'orchestration'
  | 'evaluation'
  | 'release'
  | 'observe'
  | 'engineering'

const SURFACES: { key: StudioSurface; label: string; icon: Parameters<typeof BotDeckIcon>[0]['name'] }[] = [
  { key: 'settings', label: 'Bot 本体', icon: 'bot' },
  { key: 'blueprint', label: '蓝图', icon: 'docs' },
  { key: 'roleplay', label: '角色扮演', icon: 'spark' },
  { key: 'workbench', label: '工作窗口', icon: 'grid' },
  { key: 'capability', label: '能力', icon: 'layers' },
  { key: 'channels', label: '渠道', icon: 'plug' },
  { key: 'conversations', label: '会话覆盖', icon: 'users' },
  { key: 'players', label: '玩家数据', icon: 'users' },
  { key: 'orchestration', label: '编排', icon: 'board' },
  { key: 'evaluation', label: '评测', icon: 'check' },
  { key: 'release', label: '发布', icon: 'arrow' },
  { key: 'observe', label: '观测', icon: 'logs' },
  { key: 'engineering', label: '工程', icon: 'code' },
]

// 窄屏只保留四个核心面，其余面进“更多工作面”下拉；宽屏仍全部平铺。
const PINNED_SURFACES: StudioSurface[] = ['settings', 'blueprint', 'roleplay', 'workbench']
const WIDE_SURFACES: StudioSurface[] = ['capability', 'channels', 'conversations', 'players']

const STEPS = ['需求', '蓝图', '生成', '校验', '试跑', '发布'] as const

function StudioEmptyProject() {
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  return (
    <div className="bd-page bd-page--studio">
      <section className="bd-hero bd-hero--empty">
        <span className="bd-eyebrow">
          <BotDeckIcon name="spark" size={13} />
          BOT STUDIO
        </span>
        <h1>从一句话，到一个能跑的 Bot。</h1>
        <p>
          工坊围绕当前项目工作：清单、入口、Bot 登记与代码都在同一个项目根里。
          先打开或创建一个项目，再让 Agent 从蓝图推进。
        </p>
        <div className="bd-hero__actions">
          <button
            type="button"
            className="bd-btn bd-btn--primary bd-btn--lg"
            onClick={() => showProjectDialog('create')}
          >
            <BotDeckIcon name="plus" size={15} />
            新建 Bot 项目
          </button>
          <button type="button" className="bd-btn bd-btn--lg" onClick={() => showProjectDialog('open')}>
            <BotDeckIcon name="folder" size={15} />
            打开已有项目
          </button>
        </div>
      </section>
    </div>
  )
}

function ProjectFacts({ manifest }: { manifest: ManifestView | null }) {
  const facts = [
    { label: '清单', value: manifest === null ? '未读取' : manifest.name },
    { label: '入口', value: manifest === null ? '—' : manifest.entry },
    { label: '平台', value: manifest === null ? '—' : manifest.platform },
    { label: '能力', value: manifest === null ? '—' : `${manifest.declaredCount} 项` },
  ]
  return (
    <dl className="bd-facts">
      {facts.map((fact) => (
        <div key={fact.label}>
          <dt>{fact.label}</dt>
          <dd title={fact.value}>{fact.value}</dd>
        </div>
      ))}
    </dl>
  )
}

function HealthList({ health }: { health: ReturnType<typeof useBotHealth> }) {
  return (
    <div className="bd-check-list">
      {health.health.map((item) => (
        <div key={item.id} className="bd-check-row" data-state={item.state}>
          <span className="bd-check-row__icon">
            {item.state === 'ok' ? (
              <BotDeckIcon name="check" size={12} />
            ) : item.state === 'warn' ? (
              <BotDeckIcon name="alert" size={12} />
            ) : (
              <span className="bd-check-idle" />
            )}
          </span>
          <div>
            <b>{item.label}</b>
            <small>{item.detail}</small>
          </div>
        </div>
      ))}
    </div>
  )
}

export function StudioHome({
  page,
  onPage,
}: {
  page: StudioPage
  onPage: (page: StudioPage) => void
}) {
  // overview 已经是 BotDevHome 的职责；这里只保留两个目录页，避免出现第三套“首页”。
  if (page === 'templates') return <StudioTemplateLibrary onBack={() => onPage('overview')} />
  if (page === 'roles') return <StudioRoleLibrary onBack={() => onPage('overview')} />
  return null
}

function StudioTemplateLibrary({ onBack }: { onBack: () => void }) {
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  return (
    <div className="bd-page bd-page--catalog bd-page--templates">
      <StudioCatalogHead
        eyebrow="BOT STUDIO · TEMPLATE LIBRARY"
        icon="template"
        title="模板库"
        detail="按业务原型挑起点；点「从模板创建」会调 Rust 核心的 project_create，生成可运行的 hbot.json + src/main.ts。"
        count={`${STUDIO_TEMPLATES.length} 个模板 · 可创建`}
        onBack={onBack}
      />
      <div className="bd-catalog-note">
        <BotDeckIcon name="shield" size={14} />
        模板只决定起始代码与能力声明，不授予任何额外权限；voice / multi-agent / realtime / node 是文本骨架，宿主暂无对应能力。
      </div>
      <section className="bd-catalog-grid" aria-label="模板列表">
        {STUDIO_TEMPLATES.map((template) => (
          <article key={template.id} className="bd-catalog-card" data-kind="template" style={{ borderTopColor: template.color }}>
            <div className="bd-catalog-card__top">
              <span className="bd-catalog-code" style={{ background: template.color }}>{template.code}</span>
              <span className="bd-chip">{template.tags[0]}</span>
            </div>
            <h2>{template.name}</h2>
            <p>{template.desc}</p>
            <dl className="bd-catalog-meta">
              <div><dt>适用</dt><dd>{template.bestFor}</dd></div>
              <div><dt>标签</dt><dd>{template.tags.join(' · ')}</dd></div>
            </dl>
            <footer className="bd-catalog-card__foot">
              <span>模板 · {template.id}</span>
              <button
                type="button"
                className="bd-btn bd-btn--sm"
                aria-label={`从模板创建：${template.name}`}
                onClick={() => showProjectDialog('create', template.id)}
              >
                从模板创建
              </button>
            </footer>
          </article>
        ))}
      </section>
    </div>
  )
}

function healthActionFor(
  item: HealthItem,
  onSurface: (surface: StudioSurface) => void,
  onOpenCode: (path?: string) => void,
): { label: string; run: () => void } {
  switch (item.id) {
    case 'channels':
      return { label: '去渠道', run: () => onSurface('channels') }
    case 'manifest':
    case 'capabilities':
      return { label: '去能力修清单', run: () => onSurface('capability') }
    case 'bots':
      return { label: '打开 bots.json', run: () => onOpenCode(item.file ?? 'bots.json') }
    case 'entry':
    case 'hooks':
      return {
        label: item.file === null || item.file === undefined ? '打开代码' : `打开 ${item.file}`,
        run: () => onOpenCode(item.file ?? undefined),
      }
    default:
      return item.file === null || item.file === undefined
        ? { label: '去工程', run: () => onSurface('engineering') }
        : { label: `打开 ${item.file}`, run: () => onOpenCode(item.file ?? undefined) }
  }
}

function WorkbenchSurface({
  onOpenCode,
  onSurface,
  snapshotBots,
  snapshot,
  onReload,
}: {
  onOpenCode: (path?: string) => void
  onSurface: (surface: StudioSurface) => void
  snapshotBots: StudioProjectBotView[]
  snapshot: StudioProjectView | null
  onReload: () => Promise<void>
}) {
  const files = useWorkspaceStore((state) => state.files)
  const bots = useRunStore((state) => state.bots)
  const runtimes = useRunStore((state) => state.runtimes)
  const selectedBotId = useRunStore((state) => state.botId)
  const busy = useRunStore((state) => state.busy)
  const start = useRunStore((state) => state.start)
  const health = useBotHealth()
  const [ledger, setLedger] = useState<AgentRunLedger | null>(null)
  const [ledgerError, setLedgerError] = useState<string | null>(null)
  useEffect(() => {
    let active = true
    void getAgentRunLedger(20)
      .then((next) => {
        if (active) setLedger(next)
      })
      .catch((reason: unknown) => {
        if (active) setLedgerError(errorMessage(reason))
      })
    return () => {
      active = false
    }
  }, [])
  const fileCount = countFiles(files)
  const roster = useMemo(() => {
    if (snapshotBots.length === 0) {
      return bots.map((summary) => ({ summary, runtime: runtimes[summary.botId] ?? null }))
    }
    const known = new Set(snapshotBots.map((row) => row.summary.botId))
    return [
      ...snapshotBots.map((row) => ({
        // 快照负责“这个项目有哪些 Bot + 打开时的运行态”；状态仍以实时
        // `bot.list` / `bot.runtime` 为准，避免启动后一直显示旧的 stopped。
        summary: bots.find((bot) => bot.botId === row.summary.botId) ?? row.summary,
        runtime: runtimes[row.summary.botId] ?? row.runtime,
      })),
      ...bots
        .filter((summary) => !known.has(summary.botId))
        .map((summary) => ({ summary, runtime: runtimes[summary.botId] ?? null })),
    ]
  }, [bots, runtimes, snapshotBots])
  const ticketBot = roster.find((row) => row.summary.botId === selectedBotId) ?? roster[0]
  const ticketBotId = ticketBot?.summary.botId ?? ''
  const ticketBotName = ticketBot?.summary.name ?? '未选择 Bot'
  const currentBot = bots.find((bot) => bot.botId === selectedBotId) ?? bots[0] ?? null
  const runningCount = bots.filter((bot) => isRunning(bot.status)).length
  const firstIssue =
    health.health.find((item) => item.state === 'todo') ??
    health.health.find((item) => item.state !== 'ok') ??
    null
  const healthTone = health.worst === 'ok' ? 'ok' : health.worst === 'warn' ? 'warn' : 'danger'
  const healthLabel = health.worst === 'ok' ? '全部通过' : health.worst === 'warn' ? '有警告' : '待修复'

  const jump = (id: string): void => {
    document.getElementById(id)?.scrollIntoView?.({ behavior: 'smooth', block: 'start' })
  }

  const next =
    firstIssue !== null
      ? {
          title: `${firstIssue.state === 'todo' ? '先修' : '先看'}：${firstIssue.label}`,
          detail: firstIssue.detail,
          action: healthActionFor(firstIssue, onSurface, onOpenCode),
        }
      : currentBot !== null && isRunning(currentBot.status)
        ? {
            title: '运行中，下一站看观测',
            detail: '这个 Bot 正在跑；日志、队列与失败计数都在观测面，工作窗口只保留当前这一刻的交接状态。',
            action: { label: '打开观测', run: () => onSurface('observe') },
          }
        : currentBot !== null && (currentBot.status === 'starting' || currentBot.status === 'stopping')
          ? {
              title: '运行态切换中',
              detail: '启动或停止还没落定；等状态回来后，这里会给出下一步。',
              action: { label: '等待状态', run: () => undefined, disabled: true },
            }
          : currentBot !== null
            ? {
                title: '项目已就绪，可以启动',
                detail: '清单、入口、Bot 与渠道都通过；启动后运行态会回到这里。',
                action: {
                  label: busy ? '启动中…' : '启动 Bot',
                  run: () => void start(),
                  disabled: busy,
                },
              }
            : {
                title: '还没有可启动的 Bot',
                detail: '先把项目里的 bots.json 补一条；本地平台可以先试跑。',
                action: { label: '打开 bots.json', run: () => onOpenCode('bots.json') },
              }

  return (
    <div className="bd-workbench bd-workbench--zones">
      <section className="bd-workbench__hero" data-state={health.worst} aria-labelledby="bd-workbench-next">
        <div className="bd-workbench__hero-main">
          <div className="bd-workbench__hero-top">
            <span className="bd-workbench__eyebrow">
              <BotDeckIcon name="grid" size={13} />
              工作窗口 · 运行与交付
            </span>
            <span className={`bd-chip bd-chip--${healthTone}`}>
              {health.counts.ok}/{health.counts.total} · {healthLabel}
            </span>
          </div>
          <h2 id="bd-workbench-next">{next.title}</h2>
          <p>{next.detail}</p>
          <dl className="bd-workbench__hero-facts" aria-label="项目运行摘要">
            <div>
              <dt>Bot</dt>
              <dd>
                {bots.length} 个
                <small>{runningCount > 0 ? `${runningCount} 个在跑` : '未运行'}</small>
              </dd>
            </div>
            <div>
              <dt>清单</dt>
              <dd>{health.manifest?.name ?? '未读取'}</dd>
            </div>
            <div>
              <dt>文件</dt>
              <dd>{fileCount} 个</dd>
            </div>
          </dl>
        </div>
        <div className="bd-workbench__hero-side">
          <div className="bd-workbench__hero-actions">
            <button
              type="button"
              className="bd-btn bd-btn--primary bd-btn--sm"
              onClick={next.action.run}
              disabled={'disabled' in next.action ? next.action.disabled : false}
            >
              {next.action.label}
            </button>
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              onClick={() => jump('bd-workbench-health')}
            >
              看完整 {health.counts.total} 项
            </button>
          </div>
        </div>
      </section>

      <nav className="bd-workbench__nav" aria-label="工作窗口分区">
        <span className="bd-workbench__nav-label">跳到</span>
        <button type="button" onClick={() => jump('bd-workbench-run')} aria-controls="bd-workbench-run">
          运行 <small>4</small>
        </button>
        <button type="button" onClick={() => jump('bd-workbench-delivery')} aria-controls="bd-workbench-delivery">
          交付 <small>4</small>
        </button>
        <button type="button" onClick={() => jump('bd-workbench-engineering')} aria-controls="bd-workbench-engineering">
          工程 <small>1</small>
        </button>
      </nav>

      <section className="bd-workbench__zone" id="bd-workbench-run" aria-labelledby="bd-workbench-run-title">
        <header className="bd-workbench__zone-head">
          <div>
            <h2 id="bd-workbench-run-title">运行</h2>
            <p>先看健康异常，再看 Bot 登记、Agent 账本与工单；四张卡只回答“现在能不能跑”。</p>
          </div>
          <span className="bd-chip">健康 {health.counts.ok}/{health.counts.total} · Bot {bots.length}</span>
        </header>
        <div className="bd-workbench__grid">
          <section className="bd-card" id="bd-workbench-health">
            <header className="bd-card__head">
              <div>
                <h2>健康检查</h2>
                <p>{health.counts.ok}/{health.counts.total} 项通过；判定来自清单、入口与 Bot 列表。</p>
              </div>
              <span className={'bd-chip bd-chip--' + healthTone}>{healthLabel}</span>
            </header>
            <HealthList health={health} />
          </section>

          <section className="bd-card">
            <header className="bd-card__head">
              <div>
                <h2>Bot 登记</h2>
                <p>来自 <code>studio_project</code> 快照与 <code>bot.list</code>；状态实时合并，声明了但没启动也会列出。</p>
              </div>
            </header>
            {roster.length === 0 ? (
              <p className="bd-inline-empty">还没有 Bot。清单与入口就绪后由核心拉起。</p>
            ) : (
              roster.map(({ summary, runtime }) => (
                <div key={summary.botId} className="bd-bot-snapshot">
                  <div className="bd-bot-snapshot__head">
                    <span className={statusDotClass(summary.status)} aria-hidden="true" />
                    <b>{summary.name}</b>
                    <small>{platformLabel(summary.platform)} · {BOT_STATUS_LABEL[summary.status]}</small>
                  </div>
                  {runtime === null ? null : (
                    <dl className="bd-facts">
                      <div><dt>宿主 PID</dt><dd>{runtime.hostPid ?? '—'}</dd></div>
                      <div>
                        <dt>隔离内存</dt>
                        <dd>{runtime.isolateMemoryBytes == null ? '—' : formatBytes(runtime.isolateMemoryBytes)}</dd>
                      </div>
                      <div><dt>isolate</dt><dd>{runtime.isolateCount ?? '—'}</dd></div>
                      <div>
                        <dt>平均 CPU</dt>
                        <dd>{runtime.cpuPercent == null ? '—' : `${runtime.cpuPercent.toFixed(1)}%`}</dd>
                      </div>
                      <div><dt>队列</dt><dd>{runtime.queueDepth ?? '—'}</dd></div>
                    </dl>
                  )}
                </div>
              ))
            )}
          </section>

          <section className="bd-card">
            <header className="bd-card__head">
              <div>
                <h2>Agent 运行账本</h2>
                <p>从 <code>source = agent</code> 的日志按会话短前缀聚合；短前缀不是可恢复的完整会话 ID。</p>
              </div>
              <button
                type="button"
                className="bd-btn bd-btn--sm"
                onClick={() => {
                  setLedgerError(null)
                  void getAgentRunLedger(20)
                    .then(setLedger)
                    .catch((reason: unknown) => setLedgerError(errorMessage(reason)))
                }}
              >
                刷新
              </button>
            </header>
            {ledgerError !== null ? <p className="bd-form-error">{ledgerError}</p> : null}
            {ledger === null || ledger.entries.length === 0 ? (
              <p className="bd-inline-empty">还没有 Agent 日志；跑一轮对话后这里会出现工具成功/失败与 token 计数。</p>
            ) : (
              <ul className="bd-ledger-list">
                {ledger.entries.map((entry) => (
                  <li key={entry.session}>
                    <b>session {entry.session}</b>
                    <small>{entry.lines} 行 · {new Date(entry.lastAt).toLocaleString()}</small>
                    <span>
                      工具 {entry.toolOk}/{entry.toolOk + entry.toolFailed} 成功 · 轮失败 {entry.turnFailures} · 取消 {entry.cancellations} · token {entry.totalTokens}
                    </span>
                    {entry.lastError === null ? null : <code>{entry.lastError}</code>}
                  </li>
                ))}
              </ul>
            )}
          </section>

          <TicketsBoard botId={ticketBotId} botName={ticketBotName} />
        </div>
      </section>

      <section className="bd-workbench__zone" id="bd-workbench-delivery" aria-labelledby="bd-workbench-delivery-title">
        <header className="bd-workbench__zone-head">
          <div>
            <h2 id="bd-workbench-delivery-title">交付</h2>
            <p>计划、产物、自检与自动摘要；这四张卡决定“这次改动能不能交出去”。</p>
          </div>
          <span className="bd-chip">4 张卡 · 写回项目文件</span>
        </header>
        <div className="bd-workbench__grid bd-workbench__grid--even">
          {snapshot === null ? (
            <section className="bd-card">
              <p className="bd-inline-empty">正在读取工坊元数据；读不到时不显示空表单。</p>
            </section>
          ) : (
            <>
              <StudioPlanEditor snapshot={snapshot} onReload={onReload} />
              <StudioArtifactEditor snapshot={snapshot} onReload={onReload} onOpenCode={onOpenCode} />
              <StudioCheckEditor snapshot={snapshot} onReload={onReload} />
              <StudioAutoSummary snapshot={snapshot} onOpenCode={onOpenCode} />
            </>
          )}
        </div>
      </section>

      <section className="bd-workbench__zone" id="bd-workbench-engineering" aria-labelledby="bd-workbench-engineering-title">
        <header className="bd-workbench__zone-head">
          <div>
            <h2 id="bd-workbench-engineering-title">工程</h2>
            <p>文件树里真实的文件数量与入口；要改代码就进单壳编辑器。</p>
          </div>
          <span className="bd-chip">{fileCount} 个文件</span>
        </header>
        <div className="bd-workbench__grid bd-workbench__grid--single">
          <section className="bd-card">
            <header className="bd-card__head">
              <div><h2>工程摘要</h2><p>文件树里真实的文件数量与入口。</p></div>
            </header>
            <div className="bd-summary-row">
              <span><b>{fileCount}</b> 个文件</span>
              <span><b>{health.entryPath || '—'}</b> 入口</span>
              <span><b>{health.manifest ? health.manifest.declaredCount : '—'}</b> 能力</span>
            </div>
            <button type="button" className="bd-btn bd-btn--sm" onClick={() => onOpenCode()}>
              <BotDeckIcon name="code" size={13} />
              进入代码编辑
            </button>
          </section>
        </div>
      </section>
    </div>
  )
}

function EngineeringSurface({ onOpenCode }: { onOpenCode: (path?: string) => void }) {
  const files = useWorkspaceStore((state) => state.files)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const rows = useMemo(() => flattenFiles(files), [files])

  async function open(path: string): Promise<void> {
    await openFile(path)
    onOpenCode(path)
  }

  return (
    <div className="bd-engineering">
      <div className="bd-file-list">
        {rows.length === 0 ? (
          <p className="bd-inline-empty">文件树为空；先刷新资源管理器或打开项目。</p>
        ) : (
          rows.map((file) => (
            <button
              key={file.path}
              type="button"
              className="bd-file-row"
              data-active={file.path === activePath}
              style={{ paddingLeft: 10 + file.depth * 12 }}
              onClick={() => void open(file.path)}
            >
              <BotDeckIcon name="file" size={13} />
              <span>{file.name}</span>
              <small>{file.path}</small>
              <BotDeckIcon name="chevron" size={11} />
            </button>
          ))
        )}
      </div>
      <aside className="bd-engineering__side">
        <b>代码编辑是子工作区</b>
        <p>工程面保留项目文件清单；点文件进入单壳内的代码工作区，顶部仍属于「开发」。</p>
        <button type="button" className="bd-btn bd-btn--primary" onClick={() => onOpenCode()}>
          <BotDeckIcon name="code" size={14} />
          打开代码编辑器
        </button>
      </aside>
    </div>
  )
}

export function BlueprintSurface({
  onOpenCode,
  snapshot,
  onReload,
}: {
  onOpenCode: (path?: string) => void
  snapshot: StudioProjectView | null
  onReload: () => Promise<void>
}) {
  const health = useBotHealth()
  const files = useWorkspaceStore((state) => state.files)
  const bots = useRunStore((state) => state.bots)
  const paths = useMemo(() => new Set(flattenFiles(files).map((file) => file.path)), [files])
  const manifest = health.manifest
  const briefRef = useRef<HTMLElement>(null)

  const openIfPresent = (path: string) => {
    if (paths.has(path)) onOpenCode(path)
  }

  const focusBrief = (): void => {
    briefRef.current?.scrollIntoView?.({ behavior: 'smooth', block: 'start' })
    briefRef.current?.querySelector('textarea')?.focus({ preventScroll: true })
  }

  if (manifest === null) {
    return (
      <section className="bd-card bd-card--center">
        <b>蓝图读不出来</b>
        <p>{health.manifestError ?? '还没有读到 hbot.json；先在工作窗口生成或修复清单。'}</p>
      </section>
    )
  }

  const declared = manifest.capabilities.filter((row) => row.declared)

  return (
    <div className="bd-workbench bd-blueprint">
      <div>
        <section className="bd-card">
          <header className="bd-card__head">
            <div>
              <h2>蓝图摘要</h2>
              <p>全部从当前项目的 <code>hbot.json</code>、文件树与 <code>bot.list</code> 推导；不是流程图，也不是演示稿。</p>
            </div>
            <span className="bd-chip">只读推导 · {declared.length} 项能力</span>
          </header>
          <ProjectFacts manifest={manifest} />
          <div className="bd-summary-row">
            <span><b>{manifest.platform || '—'}</b> 平台</span>
            <span><b>{manifest.httpHosts.length}</b> HTTP 源</span>
            <span><b>{manifest.device?.sub.length ?? 0}</b> 设备子能力</span>
          </div>
          <div className="bd-hero__actions">
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              disabled={!paths.has(manifest.entry)}
              onClick={() => openIfPresent(manifest.entry)}
            >
              打开入口 {manifest.entry}
            </button>
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              disabled={!paths.has('hbot.json')}
              onClick={() => openIfPresent('hbot.json')}
            >
              编辑 hbot.json
            </button>
            <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" onClick={focusBrief}>
              编辑项目说明
            </button>
          </div>
        </section>

        <section className="bd-card">
          <header className="bd-card__head">
            <div><h2>能力声明</h2><p>声明不等于授权：宿主装配与运行时授权仍按三层求交。</p></div>
          </header>
          <dl className="bd-facts">
            {manifest.capabilities.map((row) => (
              <div key={row.id}>
                <dt>{row.label}</dt>
                <dd title={row.source}>
                  {row.declared ? (row.detail.length > 0 ? row.detail : '已声明') : '—'}
                </dd>
              </div>
            ))}
          </dl>
        </section>

        <section className="bd-card">
          <header className="bd-card__head">
            <div><h2>权限与预算</h2><p>来自 <code>permissions</code> 与 <code>limits</code>；未知键在读取清单时已被拒绝。</p></div>
          </header>
          <dl className="bd-facts">
            <div>
              <dt>HTTP 源</dt>
              <dd title={manifest.httpHosts.join('、')}>
                {manifest.httpHosts.length === 0 ? '未声明' : manifest.httpHosts.join('、')}
              </dd>
            </div>
            <div>
              <dt>设备授权</dt>
              <dd>
                {manifest.device === null || manifest.device.sub.length === 0
                  ? '未声明'
                  : manifest.device.sub.join(' / ')}
              </dd>
            </div>
            <div>
              <dt>预算</dt>
              <dd>{limitsSummary(manifest) || '全部使用宿主默认值'}</dd>
            </div>
          </dl>
        </section>

        <section className="bd-card">
          <header className="bd-card__head">
            <div><h2>Bot 映射</h2><p>来自 <code>bots.json</code> 与 <code>bot.list</code>；声明了但没启动也会列出。</p></div>
          </header>
          {bots.length === 0 ? (
            <p className="bd-inline-empty">还没有登记 Bot。</p>
          ) : (
            <ul className="bd-mini-bots">
              {bots.map((bot) => (
                <li key={bot.botId}>
                  <span className={statusDotClass(bot.status)} aria-hidden="true" />
                  <b>{bot.name}</b>
                  <small>{platformLabel(bot.platform)} · {BOT_STATUS_LABEL[bot.status]}</small>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      <aside ref={briefRef} aria-label="项目元数据编辑">
        {snapshot === null ? (
          <section className="bd-card">
            <p className="bd-inline-empty">正在读取工坊元数据；读不到时不显示空表单。</p>
          </section>
        ) : (
          <StudioBriefEditor snapshot={snapshot} onReload={onReload} />
        )}
      </aside>
    </div>
  )
}

export function OrchestrationSurface() {
  return (
    <section className="bd-card bd-card--embed">
      <header className="bd-card__head">
        <div>
          <h2>作业与等待</h2>
          <p>
            这是 hbot 真实的作业队列与会话等待（<code>bot_jobs</code> / <code>bot_waits</code>）；它不是节点画布，
            也没有流程解释器 —— 编排在这套产品里就是「谁在排队、谁在等会话」。
          </p>
        </div>
      </header>
      <JobsBoardView />
    </section>
  )
}

/** 平台目录：native 与 catalog 必须一眼分开，后者不许画成可用。 */
function PlatformCatalogSection() {
  const [entries, setEntries] = useState<PlatformCatalogEntry[]>([])
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    let active = true
    void getPlatformCatalog()
      .then((next) => {
        if (active) setEntries(next)
      })
      .catch((reason: unknown) => {
        if (active) setError(errorMessage(reason))
      })
    return () => {
      active = false
    }
  }, [])
  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div>
          <h2>平台目录</h2>
          <p><code>native</code> 是本项目真有适配器的平台；<code>catalog</code> 只登记目标协议，当前运行时不可用。</p>
        </div>
        <span className="bd-chip">{entries.filter((entry) => entry.status === 'native').length} 个可用</span>
      </header>
      {error !== null ? <p className="bd-form-error">{error}</p> : null}
      {entries.length === 0 ? (
        <p className="bd-inline-empty">还没有读到平台目录。</p>
      ) : (
        <ul className="bd-platform-list">
          {entries.map((entry) => {
            const { exclusive, groupActions } = splitPlatformCapabilities(entry)
            return (
              <li key={entry.id} data-status={entry.status}>
                <div>
                  <b>{entry.name}</b>
                  <code>{entry.id}</code>
                  <span className={'bd-chip bd-chip--' + (entry.status === 'native' ? 'ok' : 'warn')}>
                    {entry.status === 'native' ? '可用' : '不可用'}
                  </span>
                </div>
                <p>{entry.note}</p>
                {entry.connectionFields.length === 0 ? null : (
                  <small>连接字段：{entry.connectionFields.join(' / ')}</small>
                )}
                {entry.status !== 'native' ? null : (
                  <small>
                    平台专属：{exclusive.length === 0 ? '无' : exclusive.map(capabilityLabel).join(' · ')}
                    {'；群管：'}
                    {groupActions.length === 0 ? '不支持' : groupActions.map(groupActionLabel).join('、')}
                  </small>
                )}
              </li>
            )
          })}
        </ul>
      )}
    </section>
  )
}

/** 评测面：用例编辑 + 知识评测（真跑用例）+ 历史回放/夹具。 */
export function EvaluationSurface() {
  const botId = useRunStore((state) => state.botId)
  const [report, setReport] = useState<EvaluationReport | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [cases, setCases] = useState<EvaluationCaseView[]>([])
  const [casesPath, setCasesPath] = useState('.hbot/eval/cases.json')
  const [casesHash, setCasesHash] = useState<string | null>(null)
  const [casesBusy, setCasesBusy] = useState(false)
  const [casesError, setCasesError] = useState<string | null>(null)
  const [casesNotice, setCasesNotice] = useState<string | null>(null)

  const loadCases = useCallback((): void => {
    setCasesBusy(true)
    setCasesError(null)
    setCasesNotice(null)
    void readEvaluationCases()
      .then((next) => {
        if (!next || !Array.isArray(next.cases)) {
          throw new Error('后端没有返回用例列表')
        }
        setCases(next.cases)
        setCasesPath(next.path)
        setCasesHash(next.hash.trim() === '' ? null : next.hash)
      })
      .catch((reason: unknown) => setCasesError(errorMessage(reason)))
      .finally(() => setCasesBusy(false))
  }, [])

  useEffect(() => {
    loadCases()
  }, [loadCases])

  const patchCase = (index: number, patch: Partial<EvaluationCaseView>): void => {
    setCases((current) =>
      current.map((item, itemIndex) => (itemIndex === index ? { ...item, ...patch } : item)),
    )
    setCasesNotice(null)
  }

  const addCase = (): void => {
    setCases((current) => [...current, { name: '', query: '', expect: [] }])
    setCasesNotice(null)
  }

  const removeCase = (index: number): void => {
    setCases((current) => current.filter((_, itemIndex) => itemIndex !== index))
    setCasesNotice(null)
  }

  const saveCases = (): void => {
    setCasesBusy(true)
    setCasesError(null)
    setCasesNotice(null)
    void saveEvaluationCases(cases, casesHash)
      .then((next) => {
        setCases(next.cases)
        setCasesPath(next.path)
        setCasesHash(next.hash.trim() === '' ? null : next.hash)
        setCasesNotice(`已保存 ${next.cases.length} 条用例；下一次评测会读这份文件。`)
        setReport(null)
      })
      .catch((reason: unknown) => setCasesError(errorMessage(reason)))
      .finally(() => setCasesBusy(false))
  }

  const run = (): void => {
    if (botId === null) {
      setError('先选一个 Bot：评测要按它的知识源跑')
      return
    }
    setBusy(true)
    setError(null)
    void runEvaluation(botId)
      .then(setReport)
      .catch((reason: unknown) => setError(errorMessage(reason)))
      .finally(() => setBusy(false))
  }

  return (
    <>
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>评测用例</h2>
            <p>
              直接编辑 <code>{casesPath}</code>；保存会走项目内部原子写，并带版本哈希防止覆盖别处的改动。
              判据一行一个，命中段落包含任意一项才算通过。
            </p>
          </div>
          <div className="bd-eval-cases__actions">
            <button
              type="button"
              className="bd-btn bd-btn--ghost bd-btn--sm"
              onClick={loadCases}
              disabled={casesBusy}
            >
              重新读取
            </button>
            <button
              type="button"
              className="bd-btn bd-btn--primary bd-btn--sm"
              onClick={saveCases}
              disabled={casesBusy || cases.length === 0}
            >
              {casesBusy ? '保存中…' : '保存用例'}
            </button>
          </div>
        </header>
        {casesError !== null ? <p className="bd-form-error">{casesError}</p> : null}
        {casesNotice !== null ? <p className="bd-inline-note">{casesNotice}</p> : null}
        {cases.length === 0 ? (
          <div className="bd-eval-cases__empty">
            <p className="bd-inline-empty">还没有用例。新增一条后保存，就能给当前 Bot 真跑评测。</p>
            <button type="button" className="bd-btn bd-btn--sm" onClick={addCase} disabled={casesBusy}>
              新增用例
            </button>
          </div>
        ) : (
          <>
            <ol className="bd-eval-cases">
              {cases.map((item, index) => (
                <li key={index} className="bd-eval-case">
                  <div className="bd-eval-case__head">
                    <span>用例 {index + 1}</span>
                    <button
                      type="button"
                      className="bd-btn bd-btn--ghost bd-btn--sm"
                      onClick={() => removeCase(index)}
                      disabled={casesBusy}
                    >
                      删除
                    </button>
                  </div>
                  <label className="bd-field">
                    名称（可选）
                    <input
                      className="bd-eval-input"
                      value={item.name}
                      maxLength={80}
                      placeholder="不填就用查询原文"
                      onChange={(event) => patchCase(index, { name: event.target.value })}
                    />
                  </label>
                  <label className="bd-field">
                    查询
                    <textarea
                      className="bd-eval-input"
                      rows={2}
                      value={item.query}
                      placeholder="用户会怎么问？"
                      onChange={(event) => patchCase(index, { query: event.target.value })}
                    />
                  </label>
                  <label className="bd-field">
                    通过判据（一行一个）
                    <textarea
                      className="bd-eval-input"
                      rows={2}
                      value={item.expect.join('\n')}
                      placeholder="例如：3 个工作日"
                      onChange={(event) =>
                        patchCase(index, {
                          expect: event.target.value
                            .split('\n')
                            .map((line) => line.trim())
                            .filter((line) => line.length > 0),
                        })
                      }
                    />
                  </label>
                </li>
              ))}
            </ol>
            <button type="button" className="bd-btn bd-btn--sm" onClick={addCase} disabled={casesBusy}>
              新增用例
            </button>
          </>
        )}
      </section>
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>知识评测</h2>
            <p>
              读 <code>.hbot/eval/cases.json</code>，逐条查询当前 Bot 的知识源，命中段落包含 <code>expect</code>
              片段才算通过；没有判据的用例记失败，不按序号造结果。
            </p>
          </div>
          <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" onClick={run} disabled={busy}>
            {busy ? '评测中…' : '跑评测'}
          </button>
        </header>
        {error !== null ? <p className="bd-form-error">{error}</p> : null}
        {report === null ? (
          <p className="bd-inline-empty">还没有结果。用例文件默认 <code>.hbot/eval/cases.json</code>。</p>
        ) : (
          <>
            <div className="bd-summary-row">
              <span><b>{report.total}</b> 条</span>
              <span><b>{report.passed}</b> 通过</span>
              <span><b>{report.failed}</b> 失败</span>
            </div>
            <ul className="bd-eval-list">
              {report.cases.map((item, index) => (
                <li key={`${index}-${item.name}`} data-passed={item.passed}>
                  <b>{item.passed ? '通过' : '失败'} · {item.name}</b>
                  <small>{item.query}</small>
                  {item.reason === null ? null : <code>{item.reason}</code>}
                  {item.hits.length === 0 ? null : (
                    <ul>
                      {item.hits.map((hit) => (
                        <li key={`${hit.path}-${hit.score}-${hit.snippet.slice(0, 8)}`}>
                          <code>{hit.path}</code>
                          <span>{hit.snippet}</span>
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              ))}
            </ul>
          </>
        )}
      </section>
      <section className="bd-card bd-card--embed">
        <header className="bd-card__head">
          <div>
            <h2>回放与夹具</h2>
            <p>用当前代码重跑历史入站，逐条比对回复；存成夹具后可以脱离数据库回归。</p>
          </div>
        </header>
        <ReplayPanel />
      </section>
    </>
  )
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} kB`
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`
}

export function StudioProjectPage({
  surface,
  onSurface,
  onOpenCode,
  onStudioHome,
}: {
  surface: StudioSurface
  onSurface: (surface: StudioSurface) => void
  onOpenCode: (path?: string) => void
  onStudioHome: () => void
}) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const rootName = useWorkspaceStore((state) => state.rootName)
  const files = useWorkspaceStore((state) => state.files)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const bots = useRunStore((state) => state.bots)
  const selectedBotId = useRunStore((state) => state.botId)
  const status = useRunStore((state) => state.status)
  const busy = useRunStore((state) => state.busy)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const health = useBotHealth()
  const [surfaceState, setSurfaceState] = useState<StudioSurface>('workbench')
  const [snapshot, setSnapshot] = useState<StudioProjectView | null>(null)
  const surfaceChosen = useRef(false)
  const activeSurface = surface ?? surfaceState
  const overflowSurfaces = SURFACES.filter((item) => !PINNED_SURFACES.includes(item.key))
  const activeOverflow = overflowSurfaces.find((item) => item.key === activeSurface) ?? null

  useEffect(() => {
    if (projectRoot === null) {
      setSnapshot(null)
      return
    }
    let active = true
    surfaceChosen.current = false
    setSnapshot(null)
    void getStudioProject()
      .then((next) => {
        if (!active) return
        setSnapshot(next)
        // 上次停留的工作面来自项目文件；只有合法值才切，避免损坏文件把页面带到未知面。
        // 用户已经点过工作面时不再用异步快照覆盖选择（切项目后的首次读也可能晚到）。
        const saved = next.surface
        if (!surfaceChosen.current && surface === 'workbench' && SURFACES.some((item) => item.key === saved)) {
          setSurfaceState(saved as StudioSurface)
          onSurface(saved as StudioSurface)
        }
      })
      .catch(() => {
        // 聚合快照只是加速首屏；失败时回落到 store 的即时数据，不让项目页变红。
        if (active) setSnapshot(null)
      })
    return () => {
      active = false
    }
  }, [projectRoot])

  if (projectRoot === null) return <StudioEmptyProject />

  const name = snapshot?.projectName ?? projectName(rootName, projectRoot)
  const fileCount = snapshot?.fileCount ?? countFiles(files)
  const action = primaryAction(status)
  const running = isRunning(status)
  const noBot = bots.length === 0
  const activeBot = bots.find((bot) => bot.botId === selectedBotId) ?? bots[0] ?? null
  const activeStep = health.manifest === null ? 0 : bots.length > 0 ? 4 : 2

  function choose(next: StudioSurface): void {
    surfaceChosen.current = true
    setSurfaceState(next)
    onSurface(next)
    // 记录工作面属于 UI 便利，写失败不拦用户切换；下一次打开项目会回到旧位置。
    void setStudioSurface(next, snapshot?.studioHash ?? null).catch(() => undefined)
  }

  async function reloadSnapshot(): Promise<void> {
    const next = await getStudioProject()
    setSnapshot(next)
  }

  return (
    <div className="bd-page bd-page--project">
      <nav className="bd-breadcrumb" aria-label="面包屑">
        <button type="button" onClick={onStudioHome}>Bot 工坊</button>
        <BotDeckIcon name="chevron" size={10} />
        <span>{name}</span>
        <span className="bd-breadcrumb__badge">工坊项目</span>
      </nav>

      <header className="bd-project-head">
        <div className="bd-project-head__main">
          <span className="bd-project-avatar">HB</span>
          <div>
            <h1>{name}</h1>
            <p>{projectPath(projectRoot)} · {fileCount} 个文件 · {bots.length} 个 Bot</p>
            <div className="bd-project-tags">
              <span className="bd-chip bd-chip--ok">清单 {health.manifest === null ? '待生成' : '已读取'}</span>
              <span className="bd-chip">入口 {health.entryPath || '未声明'}</span>
              <span className="bd-chip">健康 {health.counts.ok}/{health.counts.total}</span>
            </div>
          </div>
        </div>
        <div className="bd-project-head__actions">
          <button
            type="button"
            className="bd-btn bd-btn--primary"
            disabled={busy || action.disabled || noBot}
            title={noBot ? '项目里还没有 Bot：先在 bots.json 里登记一条' : undefined}
            onClick={() => (running ? void stop() : void start())}
          >
            <BotDeckIcon name="play" size={14} />
            {action.label} Bot
          </button>
          <button type="button" className="bd-btn" onClick={() => showProjectDialog('open')}>
            切换项目
          </button>
          <button type="button" className="bd-btn" onClick={() => onOpenCode()}>
            <BotDeckIcon name="code" size={14} />
            代码编辑
          </button>
        </div>
      </header>

      <div className="bd-stepper bd-stepper--readonly" aria-label="工坊流程进度（只读）">
        {STEPS.map((step, index) => (
          <span key={step} className="bd-stepper__item" data-active={index === activeStep} data-done={index < activeStep}>
            <b>{String(index + 1).padStart(2, '0')}</b>
            {step}
            {index < STEPS.length - 1 ? <BotDeckIcon name="chevron" size={10} /> : null}
          </span>
        ))}
      </div>

      <nav className="bd-surface-tabs" aria-label="工坊工作面">
        {SURFACES.map((item) => {
          const level = PINNED_SURFACES.includes(item.key)
            ? 'always'
            : WIDE_SURFACES.includes(item.key)
              ? 'wide'
              : 'more'
          return (
            <button
              key={item.key}
              type="button"
              data-active={activeSurface === item.key}
              data-primary={level}
              data-surface={item.key}
              aria-current={activeSurface === item.key ? 'page' : undefined}
              onClick={() => choose(item.key)}
            >
              <BotDeckIcon name={item.icon} size={14} />
              <span>{item.label}</span>
              {item.key === 'engineering' ? <i>{fileCount}</i> : null}
              {item.key === 'capability' ? <i>{health.manifest?.declaredCount ?? '—'}</i> : null}
            </button>
          )
        })}
        <label className="bd-surface-tabs__more" data-active={activeOverflow !== null}>
          <select
            value={activeOverflow?.key ?? ''}
            aria-label="更多工坊工作面"
            title="更多工坊工作面"
            onChange={(event) => {
              if (event.target.value === '') return
              choose(event.target.value as StudioSurface)
            }}
          >
            <option value="" disabled>
              更多工作面
            </option>
            {overflowSurfaces.map((item) => (
              <option key={item.key} value={item.key}>
                {item.label}
              </option>
            ))}
          </select>
        </label>
      </nav>

      <div className="bd-surface">
        {activeSurface === 'workbench' ? (
          <WorkbenchSurface
            onOpenCode={onOpenCode}
            onSurface={choose}
            snapshotBots={snapshot?.bots ?? []}
            snapshot={snapshot}
            onReload={reloadSnapshot}
          />
        ) : null}
        {activeSurface === 'capability' ? (
          <>
            <section className="bd-card bd-card--embed">
              <CapabilitiesView />
            </section>
            <PlatformCatalogSection />
          </>
        ) : null}
        {activeSurface === 'channels' ? (
          <section className="bd-card bd-card--embed">
            <ChannelsView />
          </section>
        ) : null}
        {activeSurface === 'conversations' ? (
          <section className="bd-card bd-card--embed">
            <ConversationsView />
          </section>
        ) : null}
        {activeSurface === 'players' ? (
          <RpgPlayersSurface
            botId={activeBot?.botId ?? ''}
            botName={activeBot?.name ?? ''}
            onOpenCode={onOpenCode}
          />
        ) : null}
        {activeSurface === 'settings' ? (
          <Suspense
            fallback={
              <section className="bd-card bd-card--center">
                <p className="bd-note">正在加载 Bot 本体…</p>
              </section>
            }
          >
            <BotSettingsView onOpenCode={onOpenCode} />
          </Suspense>
        ) : null}
        {activeSurface === 'observe' ? (
          <section className="bd-card bd-card--logs">
            <RunLog />
          </section>
        ) : null}
        {activeSurface === 'engineering' ? <EngineeringSurface onOpenCode={onOpenCode} /> : null}
        {activeSurface === 'blueprint' ? (
          <BlueprintSurface onOpenCode={onOpenCode} snapshot={snapshot} onReload={reloadSnapshot} />
        ) : null}
        {activeSurface === 'roleplay' ? (
          <RoleplayCockpit
            botId={bots[0]?.botId ?? ''}
            botName={bots[0]?.name ?? ''}
            onOpenCode={onOpenCode}
          />
        ) : null}
        {activeSurface === 'orchestration' ? <OrchestrationSurface /> : null}
        {activeSurface === 'evaluation' ? <EvaluationSurface /> : null}
        {activeSurface === 'release' ? <ReleaseSurface onOpenCode={onOpenCode} /> : null}
      </div>
    </div>
  )
}
