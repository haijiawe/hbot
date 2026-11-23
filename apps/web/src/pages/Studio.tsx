import { useMemo, useState } from 'react'
import { Icon } from '../components/Icon'
import { useStore } from '../store'
import { STUDIO_STATUS, STUDIO_STEPS, templates } from '../studioData'
import { archetypes } from '../studioSurfaces'
import type { StudioProject, StudioStatus } from '../types'
import { StudioProjectPage } from './StudioProject'

const FILTERS: { key: 'all' | StudioStatus; label: string }[] = [
  { key: 'all', label: '全部' },
  { key: 'draft', label: '草稿' },
  { key: 'generated', label: '已生成' },
  { key: 'ready', label: '可发布' },
  { key: 'published', label: '已发布' },
]

function ProjectCard({ project }: { project: StudioProject }) {
  const openStudioProject = useStore((s) => s.openStudioProject)
  const template = templates.find((t) => t.id === project.template)!
  const passed = project.checks.filter((c) => c.state === 'pass').length

  return (
    <button className="studio-project" onClick={() => openStudioProject(project.id)} data-status={project.status}>
      <div className="studio-project-top">
        <span className="studio-type" style={{ background: `${template.color}18`, color: template.color }}>
          {template.code}
        </span>
        <span className="studio-status" data-status={project.status}>
          <span className="dot" data-status={project.status} />
          {STUDIO_STATUS[project.status]}
        </span>
      </div>
      <div className="studio-project-name">{project.name}</div>
      <div className="studio-project-brief">{project.brief}</div>
      <div className="studio-project-meta">
        <span>{template.name}</span>
        <span className="dot-sep" />
        <span>{project.lang === 'python' ? 'Python' : 'Node'}</span>
        <span className="dot-sep" />
        <span>v{project.version}</span>
      </div>
      <div className="studio-project-foot">
        <div className="studio-checks-mini">
          {project.checks.map((c) => (
            <span key={c.key} className="check-dot" data-state={c.state} title={`${c.label} · ${c.detail}`} />
          ))}
          <b>
            {passed}/{project.checks.length}
          </b>
          <span>校验</span>
        </div>
        <span className="studio-project-time">{project.updatedAt}</span>
        <Icon name="arrow" size={13} />
      </div>
    </button>
  )
}

export function Studio() {
  const projectId = useStore((s) => s.studioProjectId)
  if (projectId) return <StudioProjectPage id={projectId} />
  return <StudioHome />
}

function StudioHome() {
  const projects = useStore((s) => s.studioProjects)
  const openNewProject = useStore((s) => s.openNewProject)
  const openStudioProject = useStore((s) => s.openStudioProject)
  const [filter, setFilter] = useState<'all' | StudioStatus>('all')

  const visible = useMemo(
    () => projects.filter((p) => (filter === 'all' ? true : p.status === filter)),
    [projects, filter],
  )

  const stats = useMemo(
    () => ({
      active: projects.filter((p) => !['published', 'draft'].includes(p.status)).length,
      review: projects.filter((p) => p.status === 'in_review').length,
      published: projects.filter((p) => p.status === 'published').length,
    }),
    [projects],
  )

  return (
    <div className="content-inner studio-home">
      <section className="studio-hero card">
        <div className="studio-hero-copy">
          <span className="studio-eyebrow">
            <Icon name="sparkle" size={13} />
            Bot 工坊 · 受约束的 Bot 开发
          </span>
          <h2>从一句话，到一个能跑的 Bot。</h2>
          <p>
            选模板、定边界，Agent 生成清单与业务逻辑，再跑契约、试跑、审批。开发面与运行面隔离，
            产物只落在 <code>bots/&lt;id&gt;/</code>。
          </p>
          <div className="studio-flow">
            {STUDIO_STEPS.slice(0, 5).map((step, i) => (
              <span key={step} className="studio-flow-step" data-active={i === 0}>
                <b>{String(i + 1).padStart(2, '0')}</b>
                {step}
                {i < 4 && <Icon name="chevron" size={10} />}
              </span>
            ))}
          </div>
        </div>
        <div className="studio-hero-side">
          <button className="btn btn--primary btn--lg" onClick={() => openNewProject()}>
            <Icon name="plus" size={14} />
            从零创建一个 Bot
          </button>
          <div className="studio-hero-facts">
            <span><b>{templates.length}</b> 官方模板</span>
            <span><b>3</b> 端点契约</span>
            <span><b>12</b> 通用模块</span>
          </div>
          <div className="studio-hero-note">
            <Icon name="terminal" size={13} />
            模板来自入门套件 · 协议 v1
          </div>
        </div>
      </section>

      <div className="studio-stats">
        <div className="studio-stat card">
          <b>{projects.length}</b>
          <span>开发项目</span>
          <small>全部工作区</small>
        </div>
        <div className="studio-stat card">
          <b>{stats.active}</b>
          <span>进行中</span>
          <small>生成 / 校验 / 试跑</small>
        </div>
        <div className="studio-stat card">
          <b>{stats.review}</b>
          <span>待审批</span>
          <small>需要人工放行</small>
        </div>
        <div className="studio-stat card">
          <b>{stats.published}</b>
          <span>已发布</span>
          <small>进入运行面</small>
        </div>
      </div>

      <section className="studio-section">
        <div className="studio-section-head">
          <div>
            <h3>开发中的 Bot</h3>
            <p>草稿不会接生产流量；校验 4/4 后才允许提交发布。</p>
          </div>
          <div className="studio-filters">
            {FILTERS.map((f) => (
              <button key={f.key} className="filter" data-active={filter === f.key} onClick={() => setFilter(f.key)}>
                {f.label}
              </button>
            ))}
          </div>
        </div>

        {visible.length ? (
          <div className="studio-projects">
            {visible.map((p) => (
              <ProjectCard key={p.id} project={p} />
            ))}
          </div>
        ) : (
          <div className="studio-empty card">
            <Icon name="sparkle" size={18} />
            <b>这个状态下还没有项目</b>
            <span>切回「全部」，或从模板创建一个新的 Bot。</span>
          </div>
        )}
      </section>

      <section className="studio-section" id="bot-types">
        <div className="studio-section-head">
          <div>
            <h3>九类 Bot 业务原型</h3>
            <p>类型决定业务模型，模板只是实现骨架；同一类型可以换语言与渠道。</p>
          </div>
          <span className="chip">9 类 · 从类型开始</span>
        </div>
        <div className="sx-archetype-showcase">
          {archetypes.map((a) => (
            <button key={a.id} className="sx-type-card" onClick={() => openNewProject(a.template)}>
              <span className="sx-type-code" style={{ color: a.tone, background: `${a.tone}14` }}>{a.code}</span>
              <div>
                <b>{a.name}</b>
                <p>{a.desc}</p>
                <div className="sx-type-jobs">{a.jobs.map((job) => <span key={job}>{job}</span>)}</div>
              </div>
              <Icon name="arrow" size={12} />
            </button>
          ))}
        </div>
      </section>

      <section className="studio-section" id="studio-templates">
        <div className="studio-section-head">
          <div>
            <h3>模板库</h3>
            <p>{templates.length} 套官方起点，覆盖九类业务 Bot 与 Node 跨语言骨架。</p>
          </div>
          <span className="chip">契约 v1 · 由 Agent 填充业务逻辑</span>
        </div>

        <div className="studio-templates">
          {templates.map((t, i) => (
            <button key={t.id} className="studio-template" onClick={() => openNewProject(t.id)}>
              <div className="studio-template-top">
                <span className="studio-template-code" style={{ color: t.color }}>
                  {String(i + 1).padStart(2, '0')} / {t.code}
                </span>
                <span className="studio-template-lang">{t.lang === 'python' ? 'Python' : 'Node'}</span>
              </div>
              <b>{t.name}</b>
              <p>{t.desc}</p>
              <div className="studio-template-tags">
                {t.tags.map((tag) => (
                  <span key={tag}>{tag}</span>
                ))}
              </div>
              <div className="studio-template-foot">
                <span>适合：{t.bestFor}</span>
                <Icon name="arrow" size={12} />
              </div>
            </button>
          ))}
        </div>
      </section>

      <div className="studio-bottom-note">
        <Icon name="check" size={13} />
        <span>
          交接说明：工坊是开发面，发布前不写 <code>runtime/bots.json</code>；正式上线需人工审批并冻结版本。
        </span>
        <button className="link-btn" onClick={() => openStudioProject(projects[0]?.id ?? '')} disabled={!projects.length}>
          打开一个示例工作台
          <Icon name="chevron" size={11} />
        </button>
      </div>
    </div>
  )
}
