import { useEffect, useState } from 'react'
import type { AgentRun, StudioProject } from '../types'
import { STUDIO_STATUS } from '../studioData'
import { Icon } from './Icon'
import { DocMarkdown } from './AgentRunLedger'
import { useStore } from '../store'

type SectionKey = 'artifacts' | 'resources' | 'agents' | 'plan' | 'skills' | 'files'
type DockSize = 'rail' | 'section' | 'preview'
type Preview = {
  title: string
  sub: string
  kind: 'markdown' | 'code'
  content: string
  source: 'design' | 'execution' | 'file'
  filePath?: string
}

const sections: { key: SectionKey; label: string; icon: string }[] = [
  { key: 'artifacts', label: '产物', icon: 'sparkle' },
  { key: 'resources', label: '资源', icon: 'key' },
  { key: 'agents', label: '智能体', icon: 'bot' },
  { key: 'plan', label: '规划', icon: 'check' },
  { key: 'skills', label: '技能', icon: 'extensions' },
  { key: 'files', label: '文件', icon: 'folder' },
]

const sectionTitle: Record<SectionKey, string> = {
  artifacts: '对话产物',
  resources: '对话资源',
  agents: '子智能体',
  plan: '任务规划',
  skills: '技能',
  files: '最近文件',
}

const focusStudio = (detail: { surface?: string; ledger?: 'task' | 'docs' | 'changes' | 'checks' | 'history'; filePath?: string }) => {
  window.dispatchEvent(new CustomEvent('botdeck:studio-focus', { detail }))
}

const humanSize = (content: string) =>
  content.length > 1024 ? `${(content.length / 1024).toFixed(1)} KB` : `${content.length} B`

const badgeOf = (language: string) =>
  language === 'python' ? 'PY' : language === 'json' ? '{}' : language === 'markdown' ? 'MD' : 'JS'

function DockRow({
  badge,
  title,
  sub,
  tone,
  onClick,
}: {
  badge: string
  title: string
  sub?: string
  tone?: string
  onClick?: () => void
}) {
  return (
    <button className="dock-row" type="button" onClick={onClick} disabled={!onClick}>
      <span className="dock-row-badge" data-tone={tone}>{badge}</span>
      <span className="dock-row-text">
        <b>{title}</b>
        {sub && <small>{sub}</small>}
      </span>
      {onClick && <Icon name="chevron" size={10} />}
    </button>
  )
}

function DockPlanRow({ index, label, state, detail }: { index: number; label: string; state: string; detail: string }) {
  return (
    <div className="dock-plan-row" data-state={state}>
      <span>{state === 'done' ? '✓' : state === 'run' ? '›' : String(index + 1).padStart(2, '0')}</span>
      <div><b>{label}</b><small>{detail}</small></div>
    </div>
  )
}

export function StudioDock() {
  const projects = useStore((s) => s.studioProjects)
  const projectId = useStore((s) => s.studioProjectId)
  const runs = useStore((s) => s.studioRuns)
  const runId = useStore((s) => s.studioRunId)
  const messages = useStore((s) => s.studioMessages)
  const project = projects.find((p) => p.id === projectId)
  const allRuns = [...runs, ...messages.map((m) => m.run).filter((run): run is AgentRun => !!run)]
  const run = allRuns.find((item) => item.id === runId) ?? allRuns[0] ?? null
  const [active, setActive] = useState<SectionKey | null>(null)
  const [preview, setPreview] = useState<Preview | null>(null)

  useEffect(() => {
    setActive(null)
    setPreview(null)
  }, [projectId])

  if (!project) return null

  const design = project.design
  const plan = run
    ? run.plan.map((step, index) => ({ id: step.id ?? `p-${index}`, label: step.label, state: step.state, role: step.role, tool: step.tool }))
    : project.plan.map((step, index) => ({ id: `p-${index}`, label: step.label, state: step.state, role: '', tool: '' }))
  const done = plan.filter((step) => step.state === 'done').length
  const running = plan.find((step) => step.state === 'run')
  const next = running ?? plan.find((step) => step.state === 'wait')
  const knowledge = project.surface.knowledge
  const tools = project.surface.tools.filter((tool) => tool.enabled)
  const riskyTools = tools.filter((tool) => tool.risk !== '只读').length
  const roles = [
    { key: 'planner', label: '规划 Agent', sub: '读清单、拆步骤' },
    { key: 'operator', label: '执行 Agent', sub: '生成代码、跑工具' },
    { key: 'critic', label: '校验 Agent', sub: '契约闸门与评审' },
  ].map((role) => {
    const steps = plan.filter((step) => step.role === role.key)
    const runningStep = steps.find((step) => step.state === 'run')
    const doneSteps = steps.filter((step) => step.state === 'done').length
    return {
      ...role,
      count: steps.length,
      done: doneSteps,
      state: runningStep ? 'run' : steps.length && doneSteps === steps.length ? 'done' : 'wait',
    }
  })
  const files = project.files.slice().reverse()
  const size: DockSize = preview ? 'preview' : active ? 'section' : 'rail'

  const openDesign = () => {
    if (!design) return
    setPreview({
      title: '设计文档',
      sub: `v${design.version} · ${design.intents.length} 个意图 · ${design.channels.join(' / ')}`,
      kind: 'markdown',
      content: design.markdown,
      source: 'design',
    })
  }

  const openExecution = () => {
    if (!run?.executionDoc) return
    setPreview({
      title: '执行文档',
      sub: `${run.id} · ${run.plan.length} 步 · ${run.status}`,
      kind: 'markdown',
      content: run.executionDoc,
      source: 'execution',
    })
  }

  const openFile = (path: string) => {
    const file = project.files.find((item) => item.path === path)
    if (!file) return
    setPreview({
      title: file.path,
      sub: `${file.language} · ${humanSize(file.content)}`,
      kind: file.language === 'markdown' ? 'markdown' : 'code',
      content: file.content,
      source: 'file',
      filePath: file.path,
    })
  }

  const openInMain = () => {
    if (!preview) return
    const target = preview
    setPreview(null)
    setActive(null)
    if (target.source === 'design' || target.source === 'execution') {
      focusStudio({ surface: 'workbench', ledger: 'docs' })
      return
    }
    focusStudio({ surface: 'engineering', filePath: target.filePath })
  }

  const renderSection = () => {
    if (!active) return null
    if (active === 'artifacts') {
      return (
        <>
          <div className="dock-hint">点任一产物，在 Agent 右侧放大预览。</div>
          {design && <DockRow badge="MD" title="设计文档" sub={`v${design.version} · ${design.intents.length} 个意图`} onClick={openDesign} />}
          {run?.executionDoc && <DockRow badge="EX" tone="run" title="执行文档" sub={`${run.id} · ${run.plan.length} 步`} onClick={openExecution} />}
          {files.slice(0, 2).map((file) => (
            <DockRow key={file.path} badge={badgeOf(file.language)} title={file.path} sub={`${humanSize(file.content)} · 已写入工作区`} onClick={() => openFile(file.path)} />
          ))}
          {!design && !run?.executionDoc && !files.length && <div className="dock-empty">还没有产物。</div>}
        </>
      )
    }
    if (active === 'resources') {
      return (
        <>
          {knowledge.map((item) => (
            <DockRow key={item.id} badge="KB" title={item.name} sub={`${item.kind} · ${item.chunks} 片段 · ${item.status}`} onClick={() => focusStudio({ surface: 'capability' })} />
          ))}
          <DockRow badge="TL" title={`${tools.length} 个工具启用`} sub={tools.slice(0, 2).map((tool) => tool.name).join(' / ') || '还没有启用工具'} onClick={() => focusStudio({ surface: 'capability' })} />
          {project.channels.length > 0 && <DockRow badge="CH" title={project.channels.join(' / ')} sub="渠道绑定 · 凭据走引用" onClick={() => focusStudio({ surface: 'release' })} />}
          {!knowledge.length && !tools.length && <div className="dock-empty">还没有配置知识或工具。</div>}
        </>
      )
    }
    if (active === 'agents') {
      return (
        <>
          {roles.map((role) => (
            <div className="dock-member" key={role.key}>
              <span className="dock-member-dot" data-state={role.state} />
              <div><b>{role.label}</b><small>{role.sub}</small></div>
              <span>{role.state === 'run' ? '执行中' : role.count ? `${role.done}/${role.count}` : '待命'}</span>
            </div>
          ))}
          <button className="dock-more" onClick={() => focusStudio({ surface: 'workbench', ledger: 'task' })}>在工作窗口查看运行</button>
        </>
      )
    }
    if (active === 'plan') {
      return (
        <>
          {plan.map((step, index) => (
            <DockPlanRow key={step.id} index={index} label={step.label} state={step.state} detail={step.state === 'done' ? '已完成' : step.state === 'run' ? '执行中' : '等待'} />
          ))}
          <button className="dock-more" onClick={() => focusStudio({ surface: 'workbench', ledger: 'task' })}>在工作窗口查看完整步骤</button>
        </>
      )
    }
    if (active === 'skills') {
      return (
        <>
          {tools.map((tool) => (
            <DockRow key={tool.id} badge={tool.kind === '写入' ? 'WR' : 'RD'} tone={tool.risk === '只读' ? undefined : 'warn'} title={tool.name} sub={`${tool.kind} · ${tool.risk}${tool.approval ? ' · 需审批' : ''}`} onClick={() => focusStudio({ surface: 'capability' })} />
          ))}
          {!tools.length && <div className="dock-empty">还没有启用工具。</div>}
        </>
      )
    }
    return (
      <>
        {files.map((file) => (
          <DockRow key={file.path} badge={badgeOf(file.language)} title={file.path} sub={humanSize(file.content)} onClick={() => openFile(file.path)} />
        ))}
        <button className="dock-more" onClick={() => focusStudio({ surface: 'engineering' })}>在主工作区打开工程</button>
      </>
    )
  }

  return (
    <aside className="right-dock" data-size={size} data-section={active ?? 'none'}>
      {size === 'rail' ? (
        <>
          <div className="dock-rail-head">
            <Icon name="sparkle" size={13} />
            <span>摘要</span>
          </div>
          {sections.map((section) => (
            <button
              key={section.key}
              className="dock-rail-btn"
              title={sectionTitle[section.key]}
              onClick={() => { setActive(section.key); setPreview(null) }}
            >
              <Icon name={section.icon} size={14} />
              <span>{section.label}</span>
            </button>
          ))}
          <div className="dock-rail-foot" title={`${done}/${plan.length} 步`}>
            <span>{done}/{plan.length}</span>
          </div>
        </>
      ) : (
        <>
          <div className="dock-head">
            <button className="dock-icon-btn" title={preview ? '返回' : '收起'} onClick={() => preview ? setPreview(null) : setActive(null)}>
              <Icon name="chevron" size={11} />
            </button>
            <div className="dock-head-title">
              <b>{preview ? preview.title : sectionTitle[active ?? 'artifacts']}</b>
              {preview ? <small>{preview.sub}</small> : <small>{project.name} · {STUDIO_STATUS[project.status]}</small>}
            </div>
            {preview && <button className="dock-open-main" onClick={openInMain}>主工作区</button>}
            <button className="dock-icon-btn" title="收起" onClick={() => { setActive(null); setPreview(null) }}>
              <Icon name="x" size={11} />
            </button>
          </div>

          {preview ? (
            <div className="dock-preview">
              {preview.kind === 'markdown' ? <DocMarkdown source={preview.content} /> : <pre className="dock-code">{preview.content}</pre>}
            </div>
          ) : (
            <div className="dock-content">
              {renderSection()}
            </div>
          )}

          {!preview && (
            <div className="dock-foot">
              <span>点图标展开 · 点文件放大</span>
              <span>{running ? `执行中 · ${running.label}` : next ? `下一步 · ${next.label}` : '待命'}</span>
            </div>
          )}
        </>
      )}
    </aside>
  )
}
