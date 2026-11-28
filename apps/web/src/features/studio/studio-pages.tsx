/**
 * 开发模式：Bot 工坊。
 *
 * 工坊只围绕当前真实项目：`workspaceStore.projectRoot` + `manifest` + `files` + `bots`。
 * 八个工作面全部保留；没有后端读模型的面显示“未接入”，不拿演示项目/假模板填空。
 */

import { useEffect, useMemo, useRef, useState } from 'react'
import '../../styles/hub-pages.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, isRunning, primaryAction, statusDotClass } from '../../lib/bot-action'
import type { ManifestView } from '../../lib/bot-manifest'
import { limitsSummary } from '../../lib/bot-manifest'
import { useFocusTrap } from '../../lib/focus-trap'
import { errorMessage } from '../../lib/format'
import {
  getBotProfile,
  getHostSettings,
  getPlatformCatalog,
  getStudioProject,
  getAgentRunLedger,
  deployRelease,
  listReleases,
  publishRelease,
  rollbackRelease,
  runEvaluation,
  setBotProfile,
  setStudioSurface,
} from '../../lib/hub-api'
import type { BotProfileConfig, StudioProjectBotView } from '../../generated'
import type {
  AgentRunLedger,
  DeployResult,
  EvaluationReport,
  HostSettingsView,
  PlatformCatalogEntry,
  ReleaseView,
  StudioProjectView,
} from '../../lib/ipc'
import {
  countFiles,
  flattenFiles,
  platformLabel,
  projectName,
  projectPath,
} from '../../lib/project-facts'
import { useBotHealth } from '../../lib/use-bot-health'
import { useAgentStore } from '../../stores/agent-store'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { CapabilitiesView } from '../workbench/capabilities-view'
import { JobsBoardView } from '../workbench/jobs-board-view'
import { TicketsBoard } from '../workbench/tickets-board'
import { RunLog } from '../run/run-log'
import { ReplayPanel } from '../replay/replay-panel'
import { STUDIO_ROLES, STUDIO_TEMPLATES } from './studio-catalog'

/** 开发模式下的三个入口：工坊总览，以及模板 / 角色两个目录页。 */
export type StudioPage = 'overview' | 'templates' | 'roles'

export type StudioSurface =
  | 'blueprint'
  | 'workbench'
  | 'capability'
  | 'orchestration'
  | 'evaluation'
  | 'release'
  | 'observe'
  | 'engineering'

const SURFACES: { key: StudioSurface; label: string; icon: Parameters<typeof BotDeckIcon>[0]['name'] }[] = [
  { key: 'blueprint', label: '蓝图', icon: 'docs' },
  { key: 'workbench', label: '工作窗口', icon: 'grid' },
  { key: 'capability', label: '能力', icon: 'layers' },
  { key: 'orchestration', label: '编排', icon: 'board' },
  { key: 'evaluation', label: '评测', icon: 'check' },
  { key: 'release', label: '发布', icon: 'arrow' },
  { key: 'observe', label: '观测', icon: 'logs' },
  { key: 'engineering', label: '工程', icon: 'code' },
]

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
  page = 'overview',
  onPage,
  onOpenProject,
  onOpenCode,
}: {
  page?: StudioPage
  onPage: (page: StudioPage) => void
  onOpenProject: () => void
  onOpenCode: (path?: string) => void
}) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const rootName = useWorkspaceStore((state) => state.rootName)
  const files = useWorkspaceStore((state) => state.files)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const bots = useRunStore((state) => state.bots)
  const health = useBotHealth()

  if (page === 'templates') return <StudioTemplateLibrary onBack={() => onPage('overview')} />
  if (page === 'roles') return <StudioRoleLibrary onBack={() => onPage('overview')} />
  if (projectRoot === null) return <StudioEmptyProject />

  const name = projectName(rootName, projectRoot)
  const fileCount = countFiles(files)
  const running = bots.filter((bot) => isRunning(bot.status)).length
  const ready = health.counts.total > 0 ? `${health.counts.ok}/${health.counts.total}` : '—'

  return (
    <div className="bd-page bd-page--studio">
      <section className="bd-hero">
        <div className="bd-hero__copy">
          <span className="bd-eyebrow">
            <BotDeckIcon name="spark" size={13} />
            BOT STUDIO · CONSTRAINED DEVELOPMENT
          </span>
          <h1>从一句话，到一个能跑的 Bot。</h1>
          <p>
            当前项目 <b>{name}</b>。清单与入口决定它能做什么，Agent 的每一步都落在项目文件里；
            运行面与开发面共用同一份 Rust 核心。
          </p>
          <div className="bd-flow" aria-label="工坊流程">
            {STEPS.slice(0, 5).map((step, index) => (
              <span key={step} className="bd-flow__step" data-active={index === 0}>
                <b>{String(index + 1).padStart(2, '0')}</b>
                {step}
                {index < 4 ? <BotDeckIcon name="chevron" size={10} /> : null}
              </span>
            ))}
          </div>
        </div>
        <aside className="bd-hero__side">
          <button type="button" className="bd-btn bd-btn--primary bd-btn--lg" onClick={onOpenProject}>
            <BotDeckIcon name="project" size={15} />
            打开工坊项目
          </button>
          <button type="button" className="bd-btn bd-btn--lg" onClick={() => onOpenCode()}>
            <BotDeckIcon name="code" size={15} />
            代码编辑器
          </button>
          <p className="bd-hero__note">
            <BotDeckIcon name="shield" size={13} />
            清单校验通过前不接生产流量
          </p>
        </aside>
      </section>

      <div className="bd-kpis">
        <article className="bd-kpi bd-kpi--accent">
          <div className="bd-kpi__head"><span>开发项目</span><BotDeckIcon name="project" size={16} /></div>
          <b>1</b>
          <p>当前打开的项目根</p>
        </article>
        <article className="bd-kpi bd-kpi--plain">
          <div className="bd-kpi__head"><span>项目文件</span><BotDeckIcon name="file" size={16} /></div>
          <b>{fileCount}</b>
          <p>资源管理器快照</p>
        </article>
        <article className="bd-kpi bd-kpi--ok">
          <div className="bd-kpi__head"><span>Bot</span><BotDeckIcon name="bot" size={16} /></div>
          <b>{bots.length}</b>
          <p>{running} 个在跑</p>
        </article>
        <article className="bd-kpi bd-kpi--warn">
          <div className="bd-kpi__head"><span>健康项</span><BotDeckIcon name="check" size={16} /></div>
          <b>{ready}</b>
          <p>{health.worst === 'ok' ? '全部通过' : health.worst === 'warn' ? '有警告' : '待完成'}</p>
        </article>
      </div>

      <section className="bd-section">
        <div className="bd-section__head">
          <div>
            <h2>当前工坊项目</h2>
            <p>项目卡进入项目页；代码编辑是项目里的子工作区，不是第三个顶层模式。</p>
          </div>
          <span className="bd-chip bd-chip--ok">本地项目</span>
        </div>
        <button type="button" className="bd-project-card" onClick={onOpenProject}>
          <div className="bd-project-card__top">
            <span className="bd-project-code">HB</span>
            <span className="bd-chip bd-chip--ok">
              <span className="status-dot status-dot--running" aria-hidden="true" />
              已打开
            </span>
          </div>
          <h3>{name}</h3>
          <p className="bd-project-card__path" title={projectPath(projectRoot)}>{projectPath(projectRoot)}</p>
          <div className="bd-project-card__meta">
            <span>{health.manifest === null ? '清单待生成' : '清单已读取'}</span>
            <span className="bd-dot-sep" />
            <span>{bots.length} 个 Bot</span>
            <span className="bd-dot-sep" />
            <span>{fileCount} 个文件</span>
          </div>
          <div className="bd-project-card__foot">
            <span>当前项目已打开</span>
            <BotDeckIcon name="arrow" size={13} />
          </div>
        </button>
      </section>

      <section className="bd-section">
        <div className="bd-section__head">
          <div>
            <h2>工坊能力</h2>
            <p>模板可生成真实项目骨架；角色可填入 Agent 草稿，也可带哈希写回当前项目的人设。</p>
          </div>
        </div>
        <div className="bd-studio-tools">
          <button type="button" className="bd-tool-card" onClick={() => showProjectDialog('create')}>
            <span className="bd-tool-icon"><BotDeckIcon name="plus" size={18} /></span>
            <div><b>新建 Bot 项目</b><small>核心脚手架：hbot.json + src/main.ts + bots.json</small></div>
            <BotDeckIcon name="arrow" size={12} />
          </button>
          <button type="button" className="bd-tool-card" onClick={onOpenProject}>
            <span className="bd-tool-icon"><BotDeckIcon name="template" size={18} /></span>
            <div><b>项目工作面</b><small>蓝图 / 能力 / 编排 / 评测 / 发布 / 观测 / 工程</small></div>
            <BotDeckIcon name="arrow" size={12} />
          </button>
          <button type="button" className="bd-tool-card" onClick={() => onOpenCode()}>
            <span className="bd-tool-icon"><BotDeckIcon name="code" size={18} /></span>
            <div><b>代码编辑</b><small>Monaco + Agent Diff + 问题面板</small></div>
            <BotDeckIcon name="arrow" size={12} />
          </button>
          <button type="button" className="bd-tool-card" onClick={() => onPage('templates')}>
            <span className="bd-tool-icon"><BotDeckIcon name="template" size={18} /></span>
            <div><b>模板库</b><small>{STUDIO_TEMPLATES.length} 个业务原型 · 可从模板创建</small></div>
            <BotDeckIcon name="arrow" size={12} />
          </button>
          <button type="button" className="bd-tool-card" onClick={() => onPage('roles')}>
            <span className="bd-tool-icon"><BotDeckIcon name="users" size={18} /></span>
            <div><b>角色库</b><small>{STUDIO_ROLES.length} 个角色卡 · 可写回人设</small></div>
            <BotDeckIcon name="arrow" size={12} />
          </button>
        </div>
      </section>
    </div>
  )
}

function StudioCatalogHead({
  eyebrow,
  icon,
  title,
  detail,
  count,
  onBack,
}: {
  eyebrow: string
  icon: Parameters<typeof BotDeckIcon>[0]['name']
  title: string
  detail: string
  count: string
  onBack: () => void
}) {
  return (
    <header className="bd-catalog-head">
      <div>
        <span className="bd-eyebrow">
          <BotDeckIcon name={icon} size={13} />
          {eyebrow}
        </span>
        <h1>{title}</h1>
        <p>{detail}</p>
      </div>
      <div className="bd-catalog-head__side">
        <span className="bd-chip bd-chip--ok">{count}</span>
        <button type="button" className="bd-btn" onClick={onBack}>
          <BotDeckIcon name="chevron" size={12} />
          返回工坊总览
        </button>
      </div>
    </header>
  )
}

function StudioTemplateLibrary({ onBack }: { onBack: () => void }) {
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  return (
    <div className="bd-page bd-page--catalog">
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

const EMPTY_BOT_PROFILE: BotProfileConfig = {
  persona: null,
  systemPrompt: '',
  model: { provider: null, model: null, temperature: null },
  knowledge: [],
  tools: [],
  permissions: { allow: [], deny: [] },
}

const CHANNEL_OPTIONS = [
  'QQ',
  '飞书',
  'Telegram',
  '微信',
  '企业微信',
  'Slack',
  'Discord',
  '抖音',
  'Minecraft',
  '网页',
  'CLI',
]

interface PersonaDraft {
  roleId: string
  roleName: string
  name: string
  title: string
  summary: string
  boundaries: string
  channels: string[]
  tags: string
}

function linesOf(value: string): string[] {
  return value
    .split('\n')
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

function listOf(value: string): string[] {
  return value
    .split(/[，,、\n]/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

export function StudioRoleLibrary({ onBack }: { onBack: () => void }) {
  const setDraft = useAgentStore((state) => state.setDraft)
  const bots = useRunStore((state) => state.bots)
  const categories = useMemo(
    () => ['全部', ...Array.from(new Set(STUDIO_ROLES.map((role) => role.category)))],
    [],
  )
  const [category, setCategory] = useState('全部')
  const [filled, setFilled] = useState<string | null>(null)
  const [target, setTarget] = useState('')
  const [applying, setApplying] = useState<string | null>(null)
  const [applied, setApplied] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [editing, setEditing] = useState<PersonaDraft | null>(null)
  const [saving, setSaving] = useState(false)
  const [editError, setEditError] = useState<string | null>(null)
  const dialogRef = useRef<HTMLElement | null>(null)
  useFocusTrap(dialogRef, {
    active: editing !== null,
    onClose: () => {
      if (!saving) setEditing(null)
    },
  })
  const roles = category === '全部' ? STUDIO_ROLES : STUDIO_ROLES.filter((role) => role.category === category)
  const channelOptions = Array.from(new Set([...CHANNEL_OPTIONS, ...(editing?.channels ?? [])]))

  const toggleChannel = (channel: string) => {
    if (editing === null) return
    setEditing({
      ...editing,
      channels: editing.channels.includes(channel)
        ? editing.channels.filter((item) => item !== channel)
        : [...editing.channels, channel],
    })
  }

  // Bot 列表是异步读来的：先给一个默认目标，用户仍可切换。
  useEffect(() => {
    if (bots.length === 0) {
      setTarget('')
      return
    }
    setTarget((current) => (bots.some((bot) => bot.botId === current) ? current : bots[0]?.botId ?? ''))
  }, [bots])

  /** 把角色卡的真实字段写回选中 Bot 的 `bots.json` profile（带 botsHash，外部改动会被拒绝）。 */
  const applyRole = async (role: (typeof STUDIO_ROLES)[number]) => {
    if (target.length === 0) {
      setNotice('当前项目还没有 Bot：先在启动台启动 / 登记一个 Bot，再写回人设。')
      return
    }
    setApplying(role.id)
    setNotice(null)
    try {
      const profile = await getBotProfile(target)
      const current: BotProfileConfig = profile.profile ?? EMPTY_BOT_PROFILE
      await setBotProfile(
        target,
        {
          ...current,
          persona: {
            name: role.name,
            title: role.title,
            summary: role.summary,
            boundaries: role.boundaries,
            channels: role.channels,
            tags: role.tags,
            source: role.id,
          },
        },
        profile.botsHash,
      )
      setApplied(role.id)
      setNotice(`已写回「${role.name}」→ ${profile.name} 的 bots.json。`)
    } catch (error) {
      setNotice(`写回失败：${errorMessage(error)}`)
    } finally {
      setApplying(null)
    }
  }

  /** 以角色卡为起点打开完整人设编辑；真正保存的仍是当前 Bot，不是这份静态目录。 */
  const beginEdit = (role: (typeof STUDIO_ROLES)[number]) => {
    if (target.length === 0) {
      setNotice('当前项目还没有 Bot：先在启动台启动 / 登记一个 Bot，再编辑人设。')
      return
    }
    setEditing({
      roleId: role.id,
      roleName: role.name,
      name: role.name,
      title: role.title,
      summary: role.summary,
      boundaries: role.boundaries.join('\n'),
      channels: role.channels,
      tags: role.tags.join('、'),
    })
    setEditError(null)
    setNotice(null)
  }

  const saveEditing = async () => {
    if (editing === null) return
    if (target.length === 0) {
      setEditError('当前项目还没有 Bot，无法保存人设。')
      return
    }
    if (editing.name.trim().length === 0) {
      setEditError('人设名不能为空。')
      return
    }
    setSaving(true)
    setEditError(null)
    try {
      const profile = await getBotProfile(target)
      const current: BotProfileConfig = profile.profile ?? EMPTY_BOT_PROFILE
      await setBotProfile(
        target,
        {
          ...current,
          persona: {
            name: editing.name.trim(),
            title: editing.title.trim(),
            summary: editing.summary.trim(),
            boundaries: linesOf(editing.boundaries),
            channels: editing.channels,
            tags: listOf(editing.tags),
            source: editing.roleId,
          },
        },
        profile.botsHash,
      )
      setApplied(editing.roleId)
      setNotice(`已保存「${editing.name.trim()}」→ ${profile.name} 的 bots.json。`)
      setEditing(null)
    } catch (error) {
      setEditError(`保存失败：${errorMessage(error)}`)
    } finally {
      setSaving(false)
    }
  }

  /**
   *
   * 这不是“应用角色到 Bot”：能真实做的是把角色卡翻成一段可编辑的 Agent 指令，
   * 让用户自己审阅后再发；不伪造“已应用到 Bot”的状态。真正的写回走「写回 Bot 人设」。
   */
  const fillDraft = (role: (typeof STUDIO_ROLES)[number]) => {
    setDraft(
      [
        `你是「${role.name}」（${role.title} · ${role.category}）。`,
        `职责：${role.summary}`,
        `边界：${role.boundaries.join('；')}`,
        `渠道：${role.channels.join('、')}`,
        '请先阅读当前项目的 hbot.json 与 src/main.ts，再给出符合这些边界的实现方案；不要越过边界，也不要引入 Node 运行时。',
      ].join('\n'),
    )
    setFilled(role.id)
  }

  return (
    <div className="bd-page bd-page--catalog">
      <StudioCatalogHead
        eyebrow="BOT STUDIO · ROLE LIBRARY"
        icon="users"
        title="角色库"
        detail="角色卡是只读模板；点「编辑人设」可改成当前 Bot 的自定义人设，保存写回 bots.json，不修改模板库。"
        count={`${STUDIO_ROLES.length} 个角色 · 可写回人设`}
        onBack={onBack}
      />
      <div className="bd-catalog-toolbar">
        <label className="bd-catalog-target">
          <span>目标 Bot</span>
          <select value={target} onChange={(event) => setTarget(event.target.value)} aria-label="目标 Bot">
            {bots.length === 0 ? <option value="">（当前项目没有 Bot）</option> : null}
            {bots.map((bot) => (
              <option key={bot.botId} value={bot.botId}>
                {bot.name} · {bot.platform}
              </option>
            ))}
          </select>
        </label>
        {notice === null ? null : <p className="bd-catalog-notice" role="status">{notice}</p>}
      </div>
      <div className="bd-catalog-toolbar" role="tablist" aria-label="角色分类">
        {categories.map((item) => (
          <button
            key={item}
            type="button"
            role="tab"
            aria-selected={category === item}
            data-active={category === item}
            className="bd-filter"
            onClick={() => setCategory(item)}
          >
            {item}
          </button>
        ))}
        <span className="bd-catalog-toolbar__count">{roles.length} 个</span>
      </div>
      <section className="bd-catalog-grid" aria-label="角色列表">
        {roles.map((role) => (
          <article key={role.id} className="bd-catalog-card" data-kind="role" style={{ borderTopColor: role.color }}>
            <div className="bd-catalog-card__top">
              <span className="bd-role-avatar" style={{ background: role.color }}>{role.name.slice(0, 1)}</span>
              <span className="bd-chip">{role.category} · {role.title}</span>
            </div>
            <h2>{role.name}</h2>
            <p>{role.summary}</p>
            <dl className="bd-catalog-meta">
              <div><dt>边界</dt><dd>{role.boundaries.slice(0, 2).join('；')}</dd></div>
              <div><dt>渠道</dt><dd>{role.channels.join(' · ')}</dd></div>
            </dl>
            <footer className="bd-catalog-card__foot">
              <span>{role.tags.join(' · ')}</span>
              <div className="bd-catalog-card__actions">
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => beginEdit(role)}
                >
                  编辑人设
                </button>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => fillDraft(role)}
                >
                  {filled === role.id ? '已填入 Agent' : '填入 Agent 草稿'}
                </button>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm bd-btn--primary"
                  disabled={applying !== null}
                  onClick={() => void applyRole(role)}
                >
                  {applying === role.id ? '写入中…' : applied === role.id ? '已写回人设' : '写回 Bot 人设'}
                </button>
              </div>
            </footer>
          </article>
        ))}
      </section>
      {editing === null ? null : (
        <div
          className="bd-persona-backdrop"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !saving) setEditing(null)
          }}
        >
          <section
            ref={dialogRef}
            className="bd-persona-dialog"
            role="dialog"
            aria-modal="true"
            aria-label="编辑 Bot 人设"
            tabIndex={-1}
          >
            <header className="bd-persona-dialog__head">
              <div>
                <h2>编辑「{editing.roleName}」的人设</h2>
                <p>保存到当前 Bot 的 bots.json；角色库本身不会被修改。</p>
              </div>
              <button
                type="button"
                className="bd-persona-dialog__close"
                aria-label="关闭"
                onClick={() => setEditing(null)}
                disabled={saving}
              >
                ×
              </button>
            </header>
            <div className="bd-persona-dialog__body">
              <div className="bd-form-grid">
                <label>
                  人设名
                  <input
                    aria-label="人设名"
                    value={editing.name}
                    onChange={(event) => setEditing({ ...editing, name: event.target.value })}
                  />
                </label>
                <label>
                  职位
                  <input
                    aria-label="人设职位"
                    value={editing.title}
                    onChange={(event) => setEditing({ ...editing, title: event.target.value })}
                  />
                </label>
                <label>
                  简介
                  <textarea
                    aria-label="人设简介"
                    rows={3}
                    value={editing.summary}
                    onChange={(event) => setEditing({ ...editing, summary: event.target.value })}
                  />
                </label>
              </div>
              <div className="bd-form-stack">
                <label>
                  边界（每行一条）
                  <textarea
                    aria-label="人设边界"
                    rows={4}
                    value={editing.boundaries}
                    onChange={(event) => setEditing({ ...editing, boundaries: event.target.value })}
                  />
                </label>
              </div>
              <div className="bd-persona-channels-block">
                <span className="bd-persona-channels-label">渠道（可多选）</span>
                <div className="bd-persona-channels" role="group" aria-label="人设渠道">
                  {channelOptions.map((channel) => {
                    const selected = editing.channels.includes(channel)
                    return (
                      <button
                        key={channel}
                        type="button"
                        className="bd-persona-channel"
                        aria-pressed={selected}
                        onClick={() => toggleChannel(channel)}
                      >
                        <span aria-hidden="true">{selected ? '✓' : '+'}</span>
                        {channel}
                      </button>
                    )
                  })}
                </div>
              </div>
              <div className="bd-form-grid">
                <label>
                  标签（逗号分隔）
                  <input
                    aria-label="人设标签"
                    value={editing.tags}
                    onChange={(event) => setEditing({ ...editing, tags: event.target.value })}
                  />
                </label>
              </div>
              {editError === null ? null : <p className="bd-form-error" role="alert">{editError}</p>}
            </div>
            <footer className="bd-persona-dialog__foot">
              <button type="button" className="bd-btn" onClick={() => setEditing(null)} disabled={saving}>
                取消
              </button>
              <button type="button" className="bd-btn bd-btn--primary" onClick={() => void saveEditing()} disabled={saving}>
                {saving ? '保存中…' : '保存到 Bot'}
              </button>
            </footer>
          </section>
        </div>
      )}
    </div>
  )
}

function WorkbenchSurface({
  onOpenCode,
  snapshotBots,
}: {
  onOpenCode: (path?: string) => void
  snapshotBots: StudioProjectBotView[]
}) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const files = useWorkspaceStore((state) => state.files)
  const bots = useRunStore((state) => state.bots)
  const runtimes = useRunStore((state) => state.runtimes)
  const selectedBotId = useRunStore((state) => state.botId)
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

  return (
    <div className="bd-workbench">
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>项目状态</h2>
            <p>当前项目根、清单与入口；不补不存在的字段。</p>
          </div>
          <button type="button" className="bd-link" onClick={() => onOpenCode()}>
            打开代码 <BotDeckIcon name="arrow" size={12} />
          </button>
        </header>
        <ProjectFacts manifest={health.manifest} />
        <p className="bd-note" title={projectRoot === null ? '' : projectPath(projectRoot)}>
          {projectRoot === null ? '—' : projectPath(projectRoot)}
        </p>
      </section>

      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>健康检查</h2>
            <p>{health.counts.ok}/{health.counts.total} 项通过；判定来自清单、入口与 Bot 列表。</p>
          </div>
          <span className={'bd-chip bd-chip--' + (health.worst === 'ok' ? 'ok' : health.worst === 'warn' ? 'warn' : 'danger')}>
            {health.worst === 'ok' ? '通过' : health.worst === 'warn' ? '警告' : '待完成'}
          </span>
        </header>
        <HealthList health={health} />
      </section>

      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>Bot 登记</h2>
            <p>来自 `studio_project` 快照与 `bot.list`；状态实时合并，声明了但没启动也会列出。</p>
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
            <p>从 `source = agent` 的日志按会话短前缀聚合；短前缀不是可恢复的完整会话 ID。</p>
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

export function BlueprintSurface({ onOpenCode }: { onOpenCode: (path?: string) => void }) {
  const health = useBotHealth()
  const files = useWorkspaceStore((state) => state.files)
  const bots = useRunStore((state) => state.bots)
  const paths = useMemo(() => new Set(flattenFiles(files).map((file) => file.path)), [files])
  const manifest = health.manifest

  const openIfPresent = (path: string) => {
    if (paths.has(path)) onOpenCode(path)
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
    <div className="bd-workbench">
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>蓝图摘要</h2>
            <p>全部从当前项目的 `hbot.json`、文件树与 `bot.list` 推导；不是流程图，也不是演示稿。</p>
          </div>
          <span className="bd-chip bd-chip--ok">{declared.length} 项能力</span>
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
          <div><h2>权限与预算</h2><p>来自 `permissions` 与 `limits`；未知键在读取清单时已被拒绝。</p></div>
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
          <div><h2>Bot 映射</h2><p>来自 `bots.json` 与 `bot.list`；声明了但没启动也会列出。</p></div>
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
  )
}

export function OrchestrationSurface() {
  return (
    <section className="bd-card bd-card--embed">
      <header className="bd-card__head">
        <div>
          <h2>作业与等待</h2>
          <p>
            这是 hbot 真实的作业队列与会话等待（`bot_jobs` / `bot_waits`）；它不是节点画布，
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
          <p>`native` 是本项目真有适配器的平台；`catalog` 只登记目标协议，当前运行时不可用。</p>
        </div>
        <span className="bd-chip">{entries.filter((entry) => entry.status === 'native').length} 个可用</span>
      </header>
      {error !== null ? <p className="bd-form-error">{error}</p> : null}
      {entries.length === 0 ? (
        <p className="bd-inline-empty">还没有读到平台目录。</p>
      ) : (
        <ul className="bd-platform-list">
          {entries.map((entry) => (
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
              {entry.capabilities.length === 0 ? null : (
                <small>能力：{entry.capabilities.join(' · ')}</small>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

/** 评测面：知识评测（真跑用例）+ 历史回放/夹具。 */
export function EvaluationSurface() {
  const botId = useRunStore((state) => state.botId)
  const [report, setReport] = useState<EvaluationReport | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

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
            <h2>知识评测</h2>
            <p>
              读 `.hbot/eval/cases.json`，逐条查询当前 Bot 的知识源，命中段落包含 `expect`
              片段才算通过；没有判据的用例记失败，不按序号造结果。
            </p>
          </div>
          <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" onClick={run} disabled={busy}>
            {busy ? '评测中…' : '跑评测'}
          </button>
        </header>
        {error !== null ? <p className="bd-form-error">{error}</p> : null}
        {report === null ? (
          <p className="bd-inline-empty">还没有结果。用例文件默认 `.hbot/eval/cases.json`。</p>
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

export function ReleaseSurface({ onOpenCode }: { onOpenCode: (path?: string) => void }) {
  const health = useBotHealth()
  const bots = useRunStore((state) => state.bots)
  const files = useWorkspaceStore((state) => state.files)
  const loadTree = useWorkspaceStore((state) => state.loadTree)
  const refreshManifest = useWorkspaceStore((state) => state.refreshManifest)
  const paths = useMemo(() => new Set(flattenFiles(files).map((file) => file.path)), [files])
  const [settings, setSettings] = useState<HostSettingsView | null>(null)
  const [settingsError, setSettingsError] = useState<string | null>(null)
  const [releases, setReleases] = useState<ReleaseView[]>([])
  const [releaseError, setReleaseError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [releaseBusy, setReleaseBusy] = useState<'publish' | 'rollback' | 'deploy' | null>(null)
  const [deployTarget, setDeployTarget] = useState('')
  const [deployVersion, setDeployVersion] = useState<string | null>(null)
  const [deployResult, setDeployResult] = useState<DeployResult | null>(null)

  useEffect(() => {
    let active = true
    void getHostSettings()
      .then((next) => {
        if (active) setSettings(next)
      })
      .catch((reason: unknown) => {
        if (active) setSettingsError(reason instanceof Error ? reason.message : String(reason))
      })
    void listReleases()
      .then((next) => {
        if (active) setReleases(next)
      })
      .catch((reason: unknown) => {
        if (active) setReleaseError(errorMessage(reason))
      })
    return () => {
      active = false
    }
  }, [])

  const manifest = health.manifest
  const modelReady =
    settings !== null &&
    (settings.apiKeyPresent || settings.envOverrides.some((name) => name.includes('API_KEY')))
  const ran = bots.some((bot) => bot.updatedAt > 0)
  const running = bots.some((bot) => bot.status === 'running')
  const latest = releases[0] ?? null
  const latestBotConfig =
    latest === null
      ? ''
      : latest.botsHash === ''
        ? 'Bot 配置：旧记录无指纹'
        : `Bot 配置 ${latest.botsCount} 个 · 指纹 ${latest.botsHash.slice(0, 12)}`
  const canPublish =
    manifest !== null &&
    health.entrySource !== null &&
    bots.length > 0 &&
    !running &&
    releaseBusy === null
  const checks = [
    {
      label: '清单可解析',
      state: manifest === null ? 'todo' : 'ok',
      detail: manifest === null ? (health.manifestError ?? '还没有 hbot.json') : `${manifest.name} · ${manifest.entry}`,
    },
    {
      label: '入口文件存在',
      state: health.entrySource === null ? 'warn' : 'ok',
      detail: health.entrySource === null ? '入口还没读到（可以先写清单、后建文件）' : health.entryPath,
    },
    {
      label: 'Bot 已登记',
      state: bots.length > 0 ? 'ok' : 'warn',
      detail: bots.length > 0 ? `${bots.length} 个（发布时只记指纹，不复制凭据）` : 'bots.json 里还没有 Bot',
    },
    {
      label: '至少启动过一次',
      state: ran ? 'ok' : 'warn',
      detail: ran ? '有历史状态时间戳' : '还没启动过，建议先试跑',
    },
    {
      label: '模型可用',
      state: modelReady ? 'ok' : 'warn',
      detail:
        settingsError !== null
          ? `读设置失败：${settingsError}`
          : settings === null
            ? '正在读宿主设置…'
            : modelReady
              ? `provider ${settings.provider} · ${settings.model}`
              : '未发现 apiKey / HBOT_LLM_API_KEY',
    },
    {
      label: '本地版本库',
      state: latest === null ? 'warn' : 'ok',
      detail:
        latest === null
          ? '还没有本地版本（发布只把源码冻结到应用数据区，不推送远端）'
          : `最新 ${latest.version} · ${latest.fileCount} 个文件 · ${formatBytes(latest.sizeBytes)} · ${latestBotConfig}`,
    },
  ] as const

  async function onPublish(): Promise<void> {
    setReleaseBusy('publish')
    setReleaseError(null)
    setNotice(null)
    try {
      const next = await publishRelease()
      setReleases((current) => [next, ...current.filter((item) => item.version !== next.version)])
      setNotice(
        `已发布 ${next.version}（${next.fileCount} 个文件，${formatBytes(next.sizeBytes)}；Bot 配置 ${next.botsCount} 个，指纹 ${next.botsHash.slice(0, 12)}）`,
      )
    } catch (reason) {
      setReleaseError(errorMessage(reason))
    } finally {
      setReleaseBusy(null)
    }
  }

  async function onRollback(version: string): Promise<void> {
    if (
      !window.confirm(
        `回滚到 ${version} 会用该版本覆盖项目源码。当前未提交的改动可能丢失，确定继续？`,
      )
    ) {
      return
    }
    setReleaseBusy('rollback')
    setReleaseError(null)
    setNotice(null)
    try {
      const rolled = await rollbackRelease(version)
      setNotice(`已回滚到 ${rolled.version}；项目文件已从制品写回`)
      await loadTree()
      await refreshManifest()
    } catch (reason) {
      setReleaseError(errorMessage(reason))
    } finally {
      setReleaseBusy(null)
    }
  }

  async function onDeploy(version: string): Promise<void> {
    const target = deployTarget.trim()
    if (target === '') {
      setReleaseError('先填部署目标（HTTPS；本机自测可用 http://127.0.0.1:端口）')
      return
    }
    if (
      !window.confirm(
        `把 ${version} 上传到 ${target}？目标是用户自己配置的服务；本产品只负责送达与哈希核对，不保证远端已启动。`,
      )
    ) {
      return
    }
    setReleaseBusy('deploy')
    setDeployVersion(version)
    setReleaseError(null)
    setNotice(null)
    setDeployResult(null)
    try {
      const result = await deployRelease(version, target)
      setDeployResult(result)
      setNotice(
        `已送达 ${result.version} → ${result.target}（HTTP ${result.status}，${result.fileCount} 个文件，${formatBytes(result.sizeBytes)}）`,
      )
    } catch (reason) {
      setReleaseError('部署失败：' + errorMessage(reason))
    } finally {
      setReleaseBusy(null)
      setDeployVersion(null)
    }
  }

  return (
    <div className="bd-workbench">
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>发布与本地版本</h2>
            <p>
              发布只把当前项目源码冻结到应用数据区的版本目录，不上传、不托管；清单随包，
              <code>bots.json</code> 不复制，只在版本记录里留登记指纹（id / 名称 / 平台，不含
              token / Secret），回滚前会重算源码哈希。
            </p>
          </div>
          <span className={`bd-chip bd-chip--${health.worst === 'ok' ? 'ok' : health.worst === 'warn' ? 'warn' : 'danger'}`}>
            健康 {health.counts.ok}/{health.counts.total}
          </span>
        </header>
        <ul className="bd-release-list">
          {checks.map((check) => (
            <li key={check.label} data-state={check.state}>
              <span className="bd-release-list__dot" aria-hidden="true" />
              <b>{check.label}</b>
              <small>{check.detail}</small>
            </li>
          ))}
        </ul>
        <div className="bd-hero__actions">
          <button
            type="button"
            className="bd-btn bd-btn--primary bd-btn--sm"
            disabled={!canPublish}
            title={
              running
                ? '先停止 Bot：运行中的文件可能在复制途中变化'
                : manifest === null
                  ? '清单不可解析，不能发布'
                  : bots.length === 0
                    ? 'bots.json 里还没有 Bot'
                    : undefined
            }
            onClick={() => void onPublish()}
          >
            {releaseBusy === 'publish' ? '正在发布…' : '发布到本地版本库'}
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            disabled={!paths.has('hbot.json')}
            onClick={() => onOpenCode('hbot.json')}
          >
            检查 hbot.json
          </button>
          <button type="button" className="bd-btn bd-btn--sm" onClick={() => onOpenCode()}>
            打开代码
          </button>
        </div>
        <label className="bd-deploy-field">
          <span>部署目标（HTTPS；本机自测可用 http://127.0.0.1:端口）</span>
          <input
            type="url"
            value={deployTarget}
            placeholder="https://deploy.example.com/hbot"
            onChange={(event) => setDeployTarget(event.target.value)}
          />
          <small>
            协议 <code>hbot.deploy/v1</code>；token 只从环境变量 <code>HBOT_DEPLOY_TOKEN</code> 读，
            不落项目文件。目标端回 2xx 只代表收下，不代表已启动。
          </small>
        </label>
        {releaseError !== null ? <p className="bd-inline-error">{releaseError}</p> : null}
        {notice !== null ? <p className="bd-inline-note">{notice}</p> : null}
        {deployResult !== null ? (
          <p className="bd-inline-note">
            部署结果：HTTP {deployResult.status} · {deployResult.fileCount} 个文件 ·{' '}
            {formatBytes(deployResult.sizeBytes)} · {deployResult.durationMs} ms · hash{' '}
            {deployResult.artifactHash.slice(0, 12)}
          </p>
        ) : null}
      </section>

      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>本地版本</h2>
            <p>从新到旧；回滚只写回制品里的文件，不会删除项目中的其它文件。</p>
          </div>
          <span className="bd-chip">{releases.length} 个</span>
        </header>
        {releases.length === 0 ? (
          <p className="bd-release-empty">还没有本地版本。先停 Bot，再点上面的“发布到本地版本库”。</p>
        ) : (
          <ul className="bd-release-list bd-release-list--versions">
            {releases.map((release) => (
              <li key={release.version} data-state="ok">
                <span className="bd-release-list__dot" aria-hidden="true" />
                <b>{release.version}</b>
                <small>
                  {new Date(release.createdAt).toLocaleString()} · {release.fileCount} 个文件 ·{' '}
                  {formatBytes(release.sizeBytes)} ·{' '}
                  {release.botsHash === '' ? 'Bot 配置 —' : `Bot 配置 ${release.botsCount} 个`} · hash{' '}
                  {release.artifactHash.slice(0, 12)}
                </small>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  disabled={releaseBusy !== null || running}
                  title={running ? '先停止 Bot 再回滚' : undefined}
                  onClick={() => void onRollback(release.version)}
                >
                  {releaseBusy === 'rollback' ? '回滚中…' : '回滚'}
                </button>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  disabled={releaseBusy !== null || running || deployTarget.trim() === ''}
                  title={
                    running
                      ? '先停止 Bot 再部署'
                      : deployTarget.trim() === ''
                        ? '先在上方填部署目标'
                        : undefined
                  }
                  onClick={() => void onDeploy(release.version)}
                >
                  {releaseBusy === 'deploy' && deployVersion === release.version ? '部署中…' : '部署'}
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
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
  const status = useRunStore((state) => state.status)
  const busy = useRunStore((state) => state.busy)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const health = useBotHealth()
  const [surfaceState, setSurfaceState] = useState<StudioSurface>('workbench')
  const [snapshot, setSnapshot] = useState<StudioProjectView | null>(null)
  const activeSurface = surface ?? surfaceState

  useEffect(() => {
    if (projectRoot === null) {
      setSnapshot(null)
      return
    }
    let active = true
    setSnapshot(null)
    void getStudioProject()
      .then((next) => {
        if (!active) return
        setSnapshot(next)
        // 上次停留的工作面来自项目文件；只有合法值才切，避免损坏文件把页面带到未知面。
        const saved = next.surface
        if (SURFACES.some((item) => item.key === saved)) {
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
  const activeStep = health.manifest === null ? 0 : bots.length > 0 ? 4 : 2

  function choose(next: StudioSurface): void {
    setSurfaceState(next)
    onSurface(next)
    // 记录工作面属于 UI 便利，写失败不拦用户切换；下一次打开项目会回到旧位置。
    void setStudioSurface(next, snapshot?.studioHash ?? null).catch(() => undefined)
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

      <div className="bd-stepper" aria-label="工坊步骤">
        {STEPS.map((step, index) => (
          <span key={step} className="bd-stepper__item" data-active={index === activeStep} data-done={index < activeStep}>
            <b>{String(index + 1).padStart(2, '0')}</b>
            {step}
            {index < STEPS.length - 1 ? <BotDeckIcon name="chevron" size={10} /> : null}
          </span>
        ))}
      </div>

      <nav className="bd-surface-tabs" aria-label="工坊工作面">
        {SURFACES.map((item) => (
          <button key={item.key} type="button" data-active={activeSurface === item.key} onClick={() => choose(item.key)}>
            <BotDeckIcon name={item.icon} size={14} />
            <span>{item.label}</span>
            {item.key === 'engineering' ? <i>{fileCount}</i> : null}
            {item.key === 'capability' ? <i>{health.manifest?.declaredCount ?? '—'}</i> : null}
          </button>
        ))}
      </nav>

      <div className="bd-surface">
        {activeSurface === 'workbench' ? (
          <WorkbenchSurface onOpenCode={onOpenCode} snapshotBots={snapshot?.bots ?? []} />
        ) : null}
        {activeSurface === 'capability' ? (
          <>
            <section className="bd-card bd-card--embed">
              <CapabilitiesView />
            </section>
            <PlatformCatalogSection />
          </>
        ) : null}
        {activeSurface === 'observe' ? (
          <section className="bd-card bd-card--logs">
            <RunLog />
          </section>
        ) : null}
        {activeSurface === 'engineering' ? <EngineeringSurface onOpenCode={onOpenCode} /> : null}
        {activeSurface === 'blueprint' ? <BlueprintSurface onOpenCode={onOpenCode} /> : null}
        {activeSurface === 'orchestration' ? <OrchestrationSurface /> : null}
        {activeSurface === 'evaluation' ? <EvaluationSurface /> : null}
        {activeSurface === 'release' ? <ReleaseSurface onOpenCode={onOpenCode} /> : null}
      </div>
    </div>
  )
}
