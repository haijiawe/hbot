import { useEffect, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import {
  BlueprintPanel,
  CapabilityMap,
  CapabilityPanel,
  EvaluationPanel,
  ObservePanel,
  OrchestrationPanel,
  ReleaseBoard,
  SurfaceStats,
  surfaceTitle,
} from '../components/StudioSurfaces'
import {
  RunChangesPanel,
  RunChecksPanel,
  RunDocsPanel,
  RunHistoryPanel,
  RunLedgerTabs,
  RunQualityStrip,
  RunTaskSummary,
  type RunLedgerTab,
} from '../components/AgentRunLedger'
import { useStore } from '../store'
import { STUDIO_STATUS, STUDIO_STEPS, templateOf } from '../studioData'
import type { AgentRun, StudioCheckState, StudioProject, StudioSurfaceKey, StudioWorkState } from '../types'

const TYPE_TEXT: Record<string, string> = {
  chat: '对话',
  agent: '任务型',
  workflow: '流程办理',
  community: '社群',
  game: '游戏互动',
  embedded: '嵌入',
  realtime: '实时',
  stream: '流式',
  voice: '语音',
  'multi-agent': '多智能体',
  node: '跨语言',
}

type EngTab = 'requirement' | 'artifacts' | 'checks'

const CHECK_TEXT: Record<StudioCheckState, string> = {
  wait: '待运行',
  run: '运行中',
  pass: '通过',
  fail: '失败',
}

const fileTone = (lang: string) =>
  lang === 'json' ? 'json' : lang === 'python' ? 'py' : lang === 'markdown' ? 'md' : 'js'

const sizeText = (content: string | number) => (typeof content === 'number' ? `${(content / 1024).toFixed(1)} KB` : content.length > 1024 ? `${(content.length / 1024).toFixed(1)} KB` : `${content.length} B`)

const stepIndex = (p: StudioProject) => {
  switch (p.status) {
    case 'draft':
      return 0
    case 'generating':
      return 1
    case 'generated':
    case 'validating':
      return 2
    case 'testing':
      return 3
    case 'ready':
    case 'in_review':
      return 4
    case 'published':
      return 5
    default:
      return 0
  }
}

const SURFACES: { key: StudioSurfaceKey; label: string }[] = [
  { key: 'blueprint', label: '蓝图' },
  { key: 'workbench', label: '工作窗口' },
  { key: 'capability', label: '能力' },
  { key: 'orchestration', label: '编排' },
  { key: 'evaluation', label: '评测' },
  { key: 'release', label: '发布' },
  { key: 'observe', label: '观测' },
  { key: 'engineering', label: '工程' },
]

function SurfaceTabs({
  project,
  active,
  onSelect,
}: {
  project: StudioProject
  active: StudioSurfaceKey
  onSelect: (key: StudioSurfaceKey) => void
}) {
  const live = project.surface.releases.find((r) => r.status === 'live')
  const evalPass = project.surface.evaluation.cases.filter((c) => c.state === 'pass').length
  return (
    <nav className="studio-surface-tabs" aria-label="工作面">
      {SURFACES.map((item) => (
        <button key={item.key} data-active={active === item.key} onClick={() => onSelect(item.key)}>
          <span>{item.label}</span>
          {item.key === 'workbench' && <i className="surface-dot" data-tone={project.status === 'generating' ? 'run' : 'idle'} />}
          {item.key === 'engineering' && <span className="tab-count">{project.files.length}</span>}
          {item.key === 'evaluation' && <span className="tab-count">{evalPass}/{project.surface.evaluation.cases.length}</span>}
          {item.key === 'release' && live && <span className="tab-count" data-tone="pass">v{live.version}</span>}
        </button>
      ))}
    </nav>
  )
}

function CheckIcon({ state }: { state: StudioCheckState }) {
  if (state === 'pass') return <Icon name="check" size={12} />
  if (state === 'run') return <span className="check-spin" />
  if (state === 'fail') return <Icon name="x" size={12} />
  return <span className="check-idle" />
}

export function StudioProjectPage({ id }: { id: string }) {
  const project = useStore((s) => s.studioProjects.find((x) => x.id === id))
  const projects = useStore((s) => s.studioProjects)
  const openStudioProject = useStore((s) => s.openStudioProject)
  const closeStudioProject = useStore((s) => s.closeStudioProject)
  const runStudioGeneration = useStore((s) => s.runStudioGeneration)
  const runStudioChecks = useStore((s) => s.runStudioChecks)
  const publishStudioProject = useStore((s) => s.publishStudioProject)
  const stopStudioWork = useStore((s) => s.stopStudioWork)
  const clearStudioWorkLogs = useStore((s) => s.clearStudioWorkLogs)
  const work = useStore((s) => s.studioWorkById[id])
  const studioRuns = useStore((s) => s.studioRuns)
  const studioRunId = useStore((s) => s.studioRunId)
  const studioMessages = useStore((s) => s.studioMessages)
  const loadStudioRuns = useStore((s) => s.loadStudioRuns)
  const selectStudioRun = useStore((s) => s.selectStudioRun)
  const restoreStudioAgentRun = useStore((s) => s.restoreStudioAgentRun)
  const setAgentDraft = useStore((s) => s.setAgentDraft)

  const [tab, setTab] = useState<StudioSurfaceKey>('workbench')
  const [ledgerTab, setLedgerTab] = useState<RunLedgerTab>('task')
  const [engTab, setEngTab] = useState<EngTab>('requirement')
  const [filePath, setFilePath] = useState('manifest.json')
  const [copied, setCopied] = useState(false)
  const terminalRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    setLedgerTab('task')
    void loadStudioRuns(id)
  }, [id, loadStudioRuns])

  useEffect(() => {
    const onFocus = (event: Event) => {
      const detail = (event as CustomEvent<{ surface?: StudioSurfaceKey; ledger?: RunLedgerTab; filePath?: string }>).detail
      if (detail.surface) setTab(detail.surface)
      if (detail.ledger) setLedgerTab(detail.ledger)
      if (detail.filePath) {
        setFilePath(detail.filePath)
        setTab('engineering')
        setEngTab('artifacts')
      }
    }
    window.addEventListener('botdeck:studio-focus', onFocus)
    return () => window.removeEventListener('botdeck:studio-focus', onFocus)
  }, [])

  useEffect(() => {
    const el = terminalRef.current
    if (el) el.scrollTop = el.scrollHeight
  }, [work?.logs.length, work?.phase])

  useEffect(() => {
    window.scrollTo({ top: 0, behavior: 'instant' as ScrollBehavior })
  }, [id, tab])

  if (!project) {
    return (
      <div className="content-inner studio-home">
        <div className="studio-empty card">
          <b>项目不存在</b>
          <span>它可能已经被归档，返回工坊重新选择。</span>
          <button className="btn" onClick={closeStudioProject}>返回工坊</button>
        </div>
      </div>
    )
  }

  const template = templateOf(project.template)
  const activeStep = stepIndex(project)
  const passed = project.checks.filter((c) => c.state === 'pass').length
  const allPass = passed === project.checks.length
  const file = project.files.find((f) => f.path === filePath) ?? project.files[0]
  const busy = project.status === 'generating' || project.status === 'validating'
  const published = project.status === 'published'
  const reviewing = project.status === 'in_review'
  const workState: StudioWorkState = work ?? {
    phase: 'idle',
    task: '等待指令',
    logs: [
      { id: 'w-init-1', at: '—', kind: 'info', text: `工作目录 bots/${project.id}/ 已挂载` },
      { id: 'w-init-2', at: '—', kind: 'info', text: '点击「生成代码」开始，Agent 的每一步都会写在这里' },
    ],
  }
  const working = workState.phase === 'working' || busy
  const messageRuns = studioMessages.map((m) => m.run).filter((x): x is AgentRun => !!x)
  const mergedRuns = new Map<string, AgentRun>()
  for (const run of studioRuns) mergedRuns.set(run.id, run)
  for (const run of messageRuns) mergedRuns.set(run.id, run)
  const runs = [...mergedRuns.values()].sort((a, b) => String(b.createdAt).localeCompare(String(a.createdAt)))
  const activeRun = runs.find((x) => x.id === studioRunId) ?? runs[0] ?? null
  const workPlan = activeRun?.plan.length ? activeRun.plan : project.plan
  const doneSteps = workPlan.filter((p) => p.state === 'done').length
  const runningStep = workPlan.find((p) => p.state === 'run')
  const nextStep = runningStep || workPlan.find((p) => p.state === 'wait')
  const latestEval = project.surface.evaluation.runs[0]
  const liveRelease = project.surface.releases.find((r) => r.status === 'live')
  const riskyTools = project.surface.tools.filter((t) => t.enabled && t.risk !== '只读').length
  const activeKnowledge = project.surface.knowledge.filter((k) => k.status !== '待配置')
  const artifacts = project.files.slice(-4)

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(file.content)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1600)
    } catch {
      setCopied(false)
    }
  }

  const sampleEvent = JSON.stringify(
    {
      channel: 'generic',
      event_id: `e-${project.id}-1`,
      space: 'studio',
      thread: 'main',
      sender: 'qa',
      text: project.brief,
      bot: project.id,
    },
    null,
    2,
  )
  const sampleResult = JSON.stringify(
    {
      type: 'message',
      text: '已按模板返回第一条回复。',
      blocks: [],
      done: true,
      usage: { steps: 1, cost_usd: 0 },
      trace_id: 'tr_studio_demo',
    },
    null,
    2,
  )

  return (
    <div className="content-inner studio-workbench">
      <div className="studio-bar">
        <button className="crumb" onClick={closeStudioProject}>
          <Icon name="chevron" size={12} />
          <span>Bot 工坊</span>
        </button>
        <span className="crumb-sep">/</span>
        <div className="studio-switch">
          <select value={project.id} onChange={(e) => openStudioProject(e.target.value)}>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} · v{p.version}
              </option>
            ))}
          </select>
          <Icon name="chevron" size={12} />
        </div>
        <span className="chip">{projects.length} 个项目</span>
        <div className="spacer" />
        <button
          className="btn btn--sm btn--primary"
          disabled={published}
          title={published ? '已发布 · 更新请走新版本' : undefined}
          onClick={() => {
            setTab('release')
            if (project.status === 'ready') publishStudioProject(project.id)
          }}
        >
          {reviewing ? '去审批' : published ? '已发布' : '提交发布'}
        </button>
      </div>

      <section className="studio-head card">
        <div className="studio-head-main">
          <span className="studio-head-tile" style={{ background: `${template.color}18`, color: template.color }}>
            {template.code}
          </span>
          <div className="studio-head-text">
            <div className="studio-head-title-row">
              <h2>{project.name}</h2>
              <span className="studio-status" data-status={project.status}>
                <span className="dot" data-status={project.status} />
                {STUDIO_STATUS[project.status]}
              </span>
            </div>
            <p>{project.brief}</p>
            <div className="studio-head-chips">
              <span className="chip mono">{project.id}</span>
              <span className="chip">v{project.version}</span>
              <span className="chip">{project.lang === 'python' ? 'Python' : 'Node'}</span>
              {project.channels.map((c) => (
                <span key={c} className="chip chip--soft">{c}</span>
              ))}
            </div>
          </div>
        </div>
        <SurfaceStats project={project} />
        <div className="studio-head-side">
          <span className="studio-head-label">模板</span>
          <b>{template.name}</b>
          <span>{TYPE_TEXT[template.type] ?? template.type} · 协议 v1</span>
          <span className="studio-head-owner">负责人 · {project.owner}</span>
        </div>
      </section>

      <div className="studio-stepper card">
        {STUDIO_STEPS.map((label, i) => (
          <div key={label} className="studio-step" data-state={i < activeStep ? 'done' : i === activeStep ? 'current' : 'todo'}>
            <span className="studio-step-num">{i < activeStep ? '✓' : String(i + 1).padStart(2, '0')}</span>
            <span>{label}</span>
          </div>
        ))}
        <div className="studio-stepper-meta">
          <span>更新于 {project.updatedAt}</span>
        </div>
      </div>

      <SurfaceTabs project={project} active={tab} onSelect={setTab} />

      <div className="studio-body">
        <section className="studio-main">
          {tab !== 'workbench' && (
            <div className="sx-surface-head">
              <div className="sx-surface-title">
                <span className="sx-surface-code">{surfaceTitle(tab).code}</span>
                <div>
                  <h3>{surfaceTitle(tab).label}</h3>
                  <p>{surfaceTitle(tab).sub}</p>
                </div>
              </div>
              <div className="sx-surface-badges">
                {tab === 'engineering' && <span className="chip">{project.checks.filter((c) => c.state === 'pass').length}/{project.checks.length} 契约闸门</span>}
                <button className="btn btn--sm" onClick={() => setTab('workbench')}>
                  <Icon name="sparkle" size={12} /> 工作窗口
                </button>
              </div>
            </div>
          )}

          {tab === 'blueprint' && <BlueprintPanel project={project} />}

          {tab === 'capability' && <CapabilityPanel project={project} />}

          {tab === 'orchestration' && (
            <OrchestrationPanel project={project} onOpenWorkbench={() => setTab('workbench')} />
          )}

          {tab === 'evaluation' && <EvaluationPanel project={project} />}

          {tab === 'observe' && <ObservePanel project={project} />}

          {tab === 'release' && <ReleaseBoard project={project} />}

          {tab === 'engineering' && (
            <div className="sx-eng-tabs">
              {([
                ['requirement', '需求简报'],
                ['artifacts', '生成物'],
                ['checks', '契约验证'],
              ] as const).map(([key, label]) => (
                <button key={key} data-active={engTab === key} onClick={() => setEngTab(key)}>
                  {label}
                  {key === 'artifacts' && <span>{project.files.length}</span>}
                  {key === 'checks' && <span>{passed}/{project.checks.length}</span>}
                </button>
              ))}
            </div>
          )}

          {tab === 'workbench' && (
            <div className="studio-panel card studio-work">
              <div className="work-head">
                <span className="work-avatar"><Icon name="sparkle" size={14} /></span>
                <div className="work-title">
                  <div className="panel-title">Agent 工作窗口</div>
                  <div className="panel-sub">
                    {working ? `正在执行：${workState.task}` : `当前${STUDIO_STATUS[project.status]} · 等待你的下一条指令`}
                  </div>
                </div>
                <span className="work-phase" data-working={working}>
                  <span className={'dot ' + (working ? 'dot--pulse' : 'dot--online')} />
                  {working ? '执行中' : '待命'}
                </span>
                <div className="work-actions">
                  <button
                    className="btn btn--sm btn--primary"
                    disabled={busy || published}
                    onClick={() => runStudioGeneration(project.id)}
                  >
                    {busy ? '执行中…' : '生成代码'}
                  </button>
                  <button
                    className="btn btn--sm"
                    disabled={busy || published || project.status === 'draft'}
                    onClick={() => runStudioChecks(project.id)}
                  >
                    运行校验
                  </button>
                  <button className="btn btn--sm" disabled={!busy} onClick={() => stopStudioWork(project.id)}>
                    停止任务
                  </button>
                </div>
              </div>

              <RunLedgerTabs
                tab={ledgerTab}
                onChange={setLedgerTab}
                run={activeRun}
                runs={runs}
                project={project}
              />
              <RunQualityStrip runs={runs} />

              <div className="work-body work-body--expanded">
                <div className="work-main">
                  {ledgerTab === 'task' && (
                    <>
                  <RunTaskSummary run={activeRun} project={project} />
                  <div className="work-stats">
                    <div className="work-stat">
                      <b>{passed}/{project.checks.length}</b>
                      <span>契约验收</span>
                      <small>{allPass ? '全部通过' : '还有未运行项'}</small>
                    </div>
                    <div className="work-stat">
                      <b>{latestEval ? latestEval.score : '—'}</b>
                      <span>最近评测</span>
                      <small>{latestEval ? `${latestEval.passed}/${latestEval.total} 通过` : '还没跑评测'}</small>
                    </div>
                    <div className="work-stat">
                      <b>{project.files.length}</b>
                      <span>生成物</span>
                      <small>{liveRelease ? `线上 v${liveRelease.version}` : '未发布'}</small>
                    </div>
                    <div className="work-stat">
                      <b>{activeKnowledge.length}</b>
                      <span>知识源</span>
                      <small>{project.surface.tools.filter((t) => t.enabled).length} 个工具启用</small>
                    </div>
                  </div>

                  <div className="work-artifacts">
                    <div className="work-block-head">
                      <span>产物变更 · 最近生成</span>
                      <button className="work-clear" onClick={() => { setTab('engineering'); setEngTab('artifacts') }}>
                        查看全部
                      </button>
                    </div>
                    <div className="work-artifact-list">
                      {artifacts.map((f) => (
                        <div key={f.path} className="work-artifact-row">
                          <span className="file-tone" data-tone={fileTone(f.language)}>{f.language === 'json' ? '{}' : f.language === 'python' ? 'py' : f.language === 'markdown' ? 'md' : 'js'}</span>
                          <b>{f.path}</b>
                          <small>{sizeText(f.content)}</small>
                        </div>
                      ))}
                      {!artifacts.length && <div className="form-note">还没有产物，先让 Agent 生成代码。</div>}
                    </div>
                  </div>

                  <div className="work-console">
                    <div className="work-block-head">
                      <span>终端 · 工具调用轨迹</span>
                      <button className="work-clear" onClick={() => clearStudioWorkLogs(project.id)}>清空</button>
                    </div>
                    <div className="work-terminal">
                      <div className="term-head">
                        <i /><i /><i />
                        <span>工作区 · {project.id}</span>
                        <span className="term-live" data-working={working}>{working ? '实时' : '已连接'}</span>
                      </div>
                      <div className="term-body" ref={terminalRef}>
                        {workState.logs.map((l) => (
                          <div key={l.id} className="term-line" data-kind={l.kind}>
                            <span className="term-at">{l.at}</span>
                            <span className="term-mark">{l.kind === 'cmd' ? '›' : l.kind === 'ok' ? '✓' : l.kind === 'warn' ? '!' : '·'}</span>
                            <span className="term-text">{l.text}</span>
                          </div>
                        ))}
                        {working && <div className="term-cursor">▍ 执行中</div>}
                      </div>
                    </div>
                  </div>
                    </>
                  )}
                  {ledgerTab === 'docs' && (
                    <RunDocsPanel
                      project={project}
                      run={activeRun}
                      onAskDesign={() => setAgentDraft(`重写「${project.name}」的设计文档：先说用户/玩家想要什么，再列意图、边界和验收。`)}
                    />
                  )}
                  {ledgerTab === 'changes' && (
                    <RunChangesPanel run={activeRun} onRestore={(runId) => void restoreStudioAgentRun(runId)} />
                  )}
                  {ledgerTab === 'checks' && <RunChecksPanel run={activeRun} project={project} />}
                  {ledgerTab === 'history' && (
                    <RunHistoryPanel
                      runs={runs}
                      activeId={activeRun?.id ?? null}
                      onSelect={selectStudioRun}
                      onRestore={(runId) => void restoreStudioAgentRun(runId)}
                    />
                  )}
                </div>
              </div>

              <div className="work-foot">
                <span><Icon name="check" size={12} />步骤变化会同步到右侧 Agent 和状态条</span>
                <div className="spacer" />
                <button className="btn btn--sm" onClick={() => { setTab('engineering'); setEngTab('artifacts') }}>查看生成物</button>
              </div>
            </div>
          )}

          {tab === 'engineering' && engTab === 'requirement' && (
            <div className="studio-panel card">
              <div className="studio-panel-head">
                <div>
                  <div className="panel-title">需求简报</div>
                  <div className="panel-sub">Agent 只按这份简报生成业务段；平台契约与运行时不在改动范围。</div>
                </div>
                <span className="chip">需求 v1 · 已确认</span>
              </div>

              <div className="req-grid">
                <div className="req-main">
                  <div className="req-block">
                    <span className="req-label">目标</span>
                    <p className="req-goal">{project.brief}</p>
                  </div>
                  <div className="req-block">
                    <span className="req-label">成功标准</span>
                    <p className="req-success">{project.success}</p>
                  </div>
                  <div className="req-block">
                    <span className="req-label">验收用例</span>
                    <div className="req-cases">
                      <div className="req-case">
                        <span className="case-id">e-{project.id}-1</span>
                        <span>发送「{project.brief.slice(0, 14)}…」</span>
                        <b>{TYPE_TEXT[template.type] ?? template.type} · 完成</b>
                      </div>
                      <div className="req-case">
                        <span className="case-id">e-{project.id}-1 · 重放</span>
                        <span>同一事件再发一次</span>
                        <b>幂等 · 无副作用</b>
                      </div>
                    </div>
                  </div>
                  <div className="req-block">
                    <span className="req-label">明确不做</span>
                    <ul className="req-not">
                      <li>不读渠道私有字段，渠道差异由网关翻译</li>
                      <li>不在代码里写令牌或密钥，凭据只从运行上下文读取</li>
                      <li>不修改契约目录与运行目录</li>
                    </ul>
                  </div>
                </div>

                <aside className="req-side">
                  <div className="req-meta">
                    <div><span>模板</span><b>{template.name}</b></div>
                    <div><span>类型</span><b>{TYPE_TEXT[template.type] ?? template.type}</b></div>
                    <div><span>语言</span><b>{project.lang === 'python' ? 'Python' : 'Node'}</b></div>
                    <div><span>渠道</span><b>{project.channels.join(' / ')}</b></div>
                  </div>
                  <div className="req-limits">
                    <span className="req-label">预算与熔断</span>
                    <div className="req-limit"><b>{project.limits.maxSteps}</b><span>最大步数</span></div>
                    <div className="req-limit"><b>${project.limits.maxCost}</b><span>单次成本</span></div>
                    <div className="req-limit"><b>{project.limits.timeout}s</b><span>超时</span></div>
                    <div className="req-limit"><b>{project.limits.concurrency}</b><span>并发</span></div>
                  </div>
                  <div className="req-policy">
                    <span className="req-label">策略</span>
                    <div><span>数据级别</span><b>{project.policy.dataClass === "internal" ? "内部" : project.policy.dataClass === "pii" ? "个人数据" : "公开"}</b></div>
                    <div><span>联网</span><b>{project.policy.allowNetwork ? '是' : '否'}</b></div>
                    <div><span>工具</span><b>{project.policy.tools}</b></div>
                  </div>
                </aside>
              </div>
            </div>
          )}

          {tab === 'engineering' && engTab === 'artifacts' && (
            <div className="studio-panel card studio-code-panel">
              <div className="studio-file-strip">
                {project.files.map((item) => (
                  <button key={item.path} data-active={item.path === file.path} onClick={() => setFilePath(item.path)}>
                    <span className="file-badge" data-lang={fileTone(item.language)}>
                      {item.language === 'json' ? '{}' : item.language === 'python' ? 'PY' : item.language === 'markdown' ? 'MD' : 'JS'}
                    </span>
                    <span>{item.path}</span>
                  </button>
                ))}
              </div>
              <div className="studio-code-head">
                <div className="studio-code-title">
                  <span className="file-badge" data-lang={fileTone(file.language)}>
                    {file.language === 'json' ? '{}' : file.language === 'python' ? 'PY' : file.language === 'markdown' ? 'MD' : 'JS'}
                  </span>
                  <b>{file.path}</b>
                  <span className="chip">{file.language}</span>
                </div>
                <div className="studio-code-actions">
                  <span className="studio-code-by">Agent 生成</span>
                  <button className="btn btn--sm" onClick={copy}>
                    <Icon name={copied ? 'check' : 'code'} size={12} />
                    {copied ? '已复制' : '复制'}
                  </button>
                </div>
              </div>

              <div className="studio-code">
                <div className="studio-code-lines">
                  {file.content.split('\n').map((_, i) => (
                    <span key={i}>{i + 1}</span>
                  ))}
                </div>
                <pre>{file.content}</pre>
              </div>

              <div className="studio-code-foot">
                <span>
                  <Icon name="check" size={12} />
                  只写 bots/{project.id}/，平台资产只读
                </span>
                <span>最后修改 · {project.updatedAt}</span>
              </div>
            </div>
          )}

          {tab === 'engineering' && engTab === 'checks' && (
            <div className="studio-panel card">
              <div className="studio-panel-head">
                <div>
                  <div className="panel-title">契约验证</div>
                  <div className="panel-sub">四个闸门全绿才算可发布；失败时 Agent 可以回到生成物里修。</div>
                </div>
                <div className="studio-check-summary">
                  <b>{passed}/{project.checks.length}</b>
                  <span>{allPass ? '全部通过' : busy ? '校验中' : '待补齐'}</span>
                </div>
              </div>

              <div className="studio-check-grid">
                {project.checks.map((c, i) => (
                  <div key={c.key} className="studio-check" data-state={c.state}>
                    <span className="studio-check-icon"><CheckIcon state={c.state} /></span>
                    <div>
                      <b>{c.label}</b>
                      <small>{c.detail}</small>
                    </div>
                    <span className="studio-check-state">{CHECK_TEXT[c.state]}</span>
                    <span className="studio-check-index">0{i + 1}</span>
                  </div>
                ))}
              </div>

              <div className="studio-runbar">
                <button className="btn btn--primary" disabled={busy} onClick={() => runStudioChecks(project.id)}>
                  <Icon name="play" size={12} />
                  {busy ? '校验中…' : '运行全部校验'}
                </button>
                <span>会起一个 6200–6299 的沙箱端口，不接生产流量</span>
                <div className="spacer" />
                <span className="chip mono">刚刚 · {project.updatedAt}</span>
              </div>

              <div className="studio-io">
                <div className="studio-io-block">
                  <div className="studio-io-head">
                    <span>样例事件</span>
                    <span className="chip">请求 /invoke</span>
                  </div>
                  <pre>{sampleEvent}</pre>
                </div>
                <div className="studio-io-block">
                  <div className="studio-io-head">
                    <span>响应</span>
                    <span className="chip" data-tone={allPass ? 'pass' : 'wait'}>{allPass ? '200 OK' : 'not run'}</span>
                  </div>
                  <pre>{allPass ? sampleResult : '// 运行校验后返回'}</pre>
                </div>
              </div>

              <div className="studio-trace">
                <span className="req-label">Agent 校验轨迹</span>
                <div className="studio-trace-steps">
                  {project.plan.map((p, i) => (
                    <div key={p.label} className="studio-trace-step" data-state={p.state}>
                      <span>{p.state === 'done' ? '✓' : String(i + 1).padStart(2, '0')}</span>
                      <b>{p.label}</b>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}

          {tab === 'release' && (
            <div className="studio-panel card">
              <div className="studio-panel-head">
                <div>
                  <div className="panel-title">发布到运行面</div>
                  <div className="panel-sub">发布前冻结版本与产物；通过审批后才写运行面注册表。</div>
                </div>
                <span className="studio-status" data-status={project.status}>
                  <span className="dot" data-status={project.status} />
                  {STUDIO_STATUS[project.status]}
                </span>
              </div>

              {published && (
                <div className="studio-published">
                  <Icon name="check" size={16} />
                  <div>
                    <b>已发布 · v{project.version}</b>
                    <span>{project.publishedAt} · 渠道 {project.channels.join(' / ')}</span>
                  </div>
                  <button className="btn btn--sm" disabled title="交接后接运行面 API">查看运行实例 · 待接</button>
                </div>
              )}

              <div className="publish-grid">
                <div className="publish-main">
                  <div className="publish-block">
                    <span className="req-label">版本</span>
                    <div className="publish-version">
                      <span>v{project.version}</span>
                      <Icon name="chevron" size={12} />
                      <span>v{project.version.split('.').slice(0, 2).join('.')}.{(Number(project.version.split('.')[2]) || 0) + 1}</span>
                      <span className="chip">下一版</span>
                    </div>
                    <small>发布会生成不可变版本目录；回滚只切版本指针。</small>
                  </div>

                  <div className="publish-block">
                    <span className="req-label">渠道绑定</span>
                    {project.channels.map((c) => (
                      <div key={c} className="publish-channel">
                        <b>{c}</b>
                        <span className="mono">secret://{project.template}/{c.toLowerCase()}</span>
                        <span className="chip" data-tone="pass">引用</span>
                      </div>
                    ))}
                  </div>

                  <div className="publish-block">
                    <span className="req-label">运行边界</span>
                    <div className="publish-limits">
                      <span>步数 <b>{project.limits.maxSteps}</b></span>
                      <span>成本 <b>${project.limits.maxCost}</b></span>
                      <span>超时 <b>{project.limits.timeout}s</b></span>
                      <span>并发 <b>{project.limits.concurrency}</b></span>
                    </div>
                  </div>

                  <div className="publish-block">
                    <span className="req-label">产物指纹</span>
                    <div className="publish-digest">
                      <span className="mono">sha256:9f2c{project.id.replace(/[^a-z0-9]/g, '').padEnd(8, '0')}...c41e</span>
                      <span>{project.files.length} 个文件 · {sizeText(project.files.reduce((n, f) => n + f.content.length, 0))}</span>
                    </div>
                  </div>
                </div>

                <aside className="publish-side">
                  <div className="approval-card">
                    <div className="approval-head">
                      <span className="req-label">发布检查</span>
                      <span className="chip" data-tone={allPass ? 'pass' : 'wait'}>{allPass ? '就绪' : '未就绪'}</span>
                    </div>
                    {[
                      ['契约 4/4 通过', allPass],
                      ['需求验收人已确认', project.status !== 'draft'],
                      ['渠道凭据使用引用', true],
                      ['版本与产物已冻结', allPass],
                      ['回滚指针已生成', allPass],
                    ].map(([label, ok]) => (
                      <div key={String(label)} className="approval-row" data-done={ok}>
                        <span>{ok ? '✓' : '·'}</span>
                        <b>{label}</b>
                      </div>
                    ))}
                  </div>

                  {reviewing ? (
                    <div className="publish-callout" data-tone="review">
                      <b>等待人工审批</b>
                      <span>审批通过后才会注册为运行实例；当前版本不会被新会话命中。</span>
                    </div>
                  ) : published ? (
                    <div className="publish-callout" data-tone="live">
                      <b>已在运行面</b>
                      <span>进程号与端口由运行层分配，可在 Bot 实例页核对。</span>
                    </div>
                  ) : (
                    <div className="publish-callout">
                      <b>还没提交审批</b>
                      <span>四道校验全绿后，提交发布单；人工确认前不会上线。</span>
                    </div>
                  )}

                  <button
                    className="btn btn--primary btn--block"
                    disabled={published || !allPass}
                    onClick={() => publishStudioProject(project.id)}
                  >
                    {published ? '已发布' : reviewing ? '确认发布（人工审批）' : '提交发布审批'}
                  </button>
                  {!allPass && <span className="publish-hint">先完成 4/4 校验。</span>}
                </aside>
              </div>
            </div>
          )}
        </section>
      </div>
    </div>
  )
}
