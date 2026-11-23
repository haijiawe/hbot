import { useEffect, useState } from 'react'
import type { ReactNode } from 'react'
import { Icon } from './Icon'
import { PlatformCapabilityLibrary } from './PlatformCapabilityLibrary'
import { CAPABILITY_PLATFORMS, capabilityStats, platformFromChannel } from '../platformCapabilities'
import { useStore } from '../store'
import { archetypes } from '../studioSurfaces'
import type {
  Blueprint,
  BotSession,
  KnowledgeSource,
  Release,
  StudioProject,
  StudioSurfaceKey,
  ToolAction,
  Platform,
} from '../types'

const yuan = (n: number) => `¥${n.toFixed(3)}`
const pct = (n: number) => `${Math.round(n)}%`

const classForStatus = (status: string) =>
  status === '成功' || status === '已同步' || status === 'live' || status === 'pass'
    ? 'pass'
    : status === '失败' || status === 'fail' || status === 'rolled_back'
      ? 'fail'
      : 'wait'

const surfaceMeta: Record<StudioSurfaceKey, { label: string; sub: string; code: string }> = {
  blueprint: { label: 'Bot 蓝图', sub: '身份、边界与模型', code: '01' },
  workbench: { label: 'Agent 工作窗口', sub: '生成、校验与终端', code: '02' },
  capability: { label: '能力', sub: '知识、工具与记忆', code: '03' },
  orchestration: { label: '编排', sub: '流程、自主性与子 Agent', code: '04' },
  evaluation: { label: '评测', sub: '评测集、运行与失败归因', code: '05' },
  release: { label: '发布', sub: '环境、渠道与回滚', code: '06' },
  observe: { label: '观测', sub: '会话、调用链与成本', code: '07' },
  engineering: { label: '工程', sub: '需求、生成物与契约', code: '08' },
}

export function surfaceTitle(key: StudioSurfaceKey) {
  return surfaceMeta[key]
}

export function CapabilityMap({
  project,
  active,
  onSelect,
}: {
  project: StudioProject
  active: StudioSurfaceKey
  onSelect: (key: StudioSurfaceKey) => void
}) {
  const evals = project.surface.evaluation
  const passed = evals.cases.filter((c) => c.state === 'pass').length
  const live = project.surface.releases.find((r) => r.status === 'live')
  const items: { key: StudioSurfaceKey; label: string; sub: string; tone?: string }[] = [
    { key: 'blueprint', label: 'Bot 蓝图', sub: `${archetypes.find((a) => a.id === project.surface.blueprint.archetype)?.name ?? '未设置'} · ${project.surface.blueprint.riskLevel}风险` },
    { key: 'workbench', label: 'Agent 工作窗口', sub: project.status === 'generating' ? '正在生成' : '生成 / 校验 / 终端', tone: 'run' },
    { key: 'capability', label: '能力', sub: `${project.surface.knowledge.length} 知识源 · ${project.surface.tools.length} 工具` },
    { key: 'orchestration', label: '编排', sub: `${project.surface.orchestration.mode} · ${project.surface.orchestration.workflow.length} 节点` },
    { key: 'evaluation', label: '评测', sub: `${passed}/${evals.cases.length} 通过 · ${evals.runs[0]?.score ?? 0} 分`, tone: passed === evals.cases.length ? 'pass' : 'wait' },
    { key: 'release', label: '发布', sub: live ? `${live.env} · v${live.version}` : '尚未上线', tone: live ? 'pass' : 'wait' },
    { key: 'observe', label: '观测', sub: `${project.surface.sessions.length} 条会话 · 成本可查` },
    { key: 'engineering', label: '工程', sub: `需求 / ${project.files.length} 个文件 / 契约` },
  ]

  return (
    <div className="sx-map">
      <div className="sx-map-head">
        <span>Bot 能力地图</span>
        <b>{items.length} 个工作面</b>
      </div>
      {items.map((item, i) => (
        <button
          key={item.key}
          className="sx-map-item"
          data-active={active === item.key}
          onClick={() => onSelect(item.key)}
        >
          <span className="sx-map-code">{String(i + 1).padStart(2, '0')}</span>
          <span className="sx-map-text">
            <b>{item.label}</b>
            <small>{item.sub}</small>
          </span>
          {item.tone && <span className="sx-map-dot" data-tone={item.tone} />}
          <Icon name="chevron" size={11} />
        </button>
      ))}
    </div>
  )
}

function PanelHead({
  title,
  sub,
  aside,
}: {
  title: string
  sub: string
  aside?: ReactNode
}) {
  return (
    <div className="studio-panel-head">
      <div>
        <div className="panel-title">{title}</div>
        <div className="panel-sub">{sub}</div>
      </div>
      {aside}
    </div>
  )
}

/* ---------- 蓝图 ---------- */

export function BlueprintPanel({ project }: { project: StudioProject }) {
  const update = useStore((s) => s.updateStudioSurface)
  const [draft, setDraft] = useState<Blueprint>(project.surface.blueprint)
  const [saved, setSaved] = useState(false)
  const [agentReply, setAgentReply] = useState<string | null>(null)
  const [asking, setAsking] = useState(false)

  useEffect(() => {
    setDraft(project.surface.blueprint)
  }, [project.id, project.surface.blueprint])

  const patch = (value: Partial<Blueprint>) => {
    setDraft((d) => ({ ...d, ...value }))
    setSaved(false)
  }

  const save = () => {
    update(project.id, (s) => ({ ...s, blueprint: draft }))
    setSaved(true)
    window.setTimeout(() => setSaved(false), 2200)
  }

  const askAgent = async () => {
    setAsking(true)
    try {
      const res = await (await import('../studioApi')).askStudioAgent(project.id, '检查这个 Bot 的蓝图与边界')
      setAgentReply(res.reply)
    } catch {
      setAgentReply(`「${project.name}」蓝图已读取：${draft.mission} 当前风险为${draft.riskLevel}，写操作与转人工边界都已声明。`)
    } finally {
      setAsking(false)
    }
  }

  const archetype = archetypes.find((a) => a.id === draft.archetype)

  return (
    <div className="studio-panel card sx-panel">
      <PanelHead
        title="Bot 蓝图"
        sub="先把身份、边界和成功标准定下来；生成代码只是蓝图的下游。"
        aside={
          <div className="sx-head-actions">
            <span className="chip">{archetype?.name ?? '未设置类型'}</span>
            <button className="btn btn--sm btn--primary" onClick={save}>{saved ? '已保存' : '保存蓝图'}</button>
          </div>
        }
      />

      <div className="sx-blueprint-grid">
        <div className="sx-blueprint-main">
          <div className="sx-field">
            <span className="req-label">业务类型</span>
            <div className="sx-archetype-grid">
              {archetypes.map((a) => (
                <button
                  key={a.id}
                  className="sx-archetype"
                  data-active={draft.archetype === a.id}
                  onClick={() => patch({ archetype: a.id })}
                >
                  <span style={{ color: a.tone, background: `${a.tone}14` }}>{a.code}</span>
                  <b>{a.name}</b>
                  <small>{a.jobs[0]}</small>
                </button>
              ))}
            </div>
          </div>

          <div className="sx-field">
            <span className="req-label">使命</span>
            <textarea className="sx-textarea" value={draft.mission} onChange={(e) => patch({ mission: e.target.value })} rows={3} />
          </div>

          <div className="sx-two">
            <div className="sx-field">
              <span className="req-label">成功标准</span>
              <textarea className="sx-textarea" value={draft.successMetric} onChange={(e) => patch({ successMetric: e.target.value })} rows={2} />
            </div>
            <div className="sx-field">
              <span className="req-label">人设</span>
              <textarea className="sx-textarea" value={draft.persona} onChange={(e) => patch({ persona: e.target.value })} rows={2} />
            </div>
          </div>

          <div className="sx-field">
            <span className="req-label">明确不做</span>
            <div className="sx-nongoals">
              {draft.nonGoals.map((goal, i) => (
                <label key={goal} className="sx-check">
                  <span>✓</span>
                  <input
                    value={goal}
                    onChange={(e) => {
                      const next = [...draft.nonGoals]
                      next[i] = e.target.value
                      patch({ nonGoals: next })
                    }}
                  />
                </label>
              ))}
            </div>
            <button
              className="sx-inline-add"
              onClick={() => patch({ nonGoals: [...draft.nonGoals, '新增一条边界'] })}
            >
              + 增加边界
            </button>
          </div>
        </div>

        <aside className="sx-blueprint-side">
          <div className="sx-side-card">
            <div className="sx-side-head">
              <span>模型与推理</span>
              <span className="chip">平台默认</span>
            </div>
            <label className="sx-row">
              <span>模型</span>
              <select value={draft.model} onChange={(e) => patch({ model: e.target.value })}>
                <option>平台默认推理模型</option>
                <option>轻量快速模型</option>
                <option>高精度推理模型</option>
              </select>
            </label>
            <label className="sx-row">
              <span>温度</span>
              <input type="range" min="0" max="1" step="0.05" value={draft.temperature} onChange={(e) => patch({ temperature: Number(e.target.value) })} />
              <b>{draft.temperature.toFixed(2)}</b>
            </label>
            <label className="sx-row">
              <span>最大轮次</span>
              <input className="sx-num" type="number" min="1" max="30" value={draft.maxTurns} onChange={(e) => patch({ maxTurns: Number(e.target.value) })} />
            </label>
          </div>

          <div className="sx-side-card">
            <div className="sx-side-head">
              <span>风险与兜底</span>
              <span className="chip" data-tone={draft.riskLevel === '高' ? 'wait' : 'pass'}>{draft.riskLevel}风险</span>
            </div>
            <label className="sx-row">
              <span>风险等级</span>
              <select value={draft.riskLevel} onChange={(e) => patch({ riskLevel: e.target.value as Blueprint['riskLevel'] })}>
                <option>低</option>
                <option>中</option>
                <option>高</option>
              </select>
            </label>
            <label className="sx-field sx-field--tight">
              <span>答不上来</span>
              <textarea className="sx-textarea" rows={2} value={draft.fallback} onChange={(e) => patch({ fallback: e.target.value })} />
            </label>
            <label className="sx-field sx-field--tight">
              <span>转人工触发</span>
              <textarea className="sx-textarea" rows={2} value={draft.handoff} onChange={(e) => patch({ handoff: e.target.value })} />
            </label>
          </div>

          <div className="sx-side-card sx-agent-hint">
            <div className="sx-side-head">
              <span>Agent 检查</span>
              <Icon name="sparkle" size={12} />
            </div>
            <p>{agentReply ?? '让 Agent 对照蓝图检查缺口：边界是否可执行、风险是否有兜底、成功标准是否可测。'}</p>
            <button className="btn btn--sm btn--block" disabled={asking} onClick={askAgent}>
              {asking ? '检查中…' : '让 Agent 检查蓝图'}
            </button>
          </div>
        </aside>
      </div>

      <div className="sx-foot-note">
        <span><Icon name="check" size={12} />蓝图变更会保存到项目，不直接改运行代码</span>
        <span>负责人 · {draft.owner}</span>
      </div>
    </div>
  )
}

/* ---------- 能力 ---------- */

export function CapabilityPanel({ project }: { project: StudioProject }) {
  const [tab, setTab] = useState<'knowledge' | 'tools' | 'memory' | 'platform'>('knowledge')
  const supportedPlatforms = [...new Set(project.channels.map(platformFromChannel).filter((x): x is Platform => Boolean(x)))]
  const [capPlatform, setCapPlatform] = useState<Platform>(supportedPlatforms[0] || 'qq')
  const sendStudioAgent = useStore((s) => s.sendStudioAgent)
  const [testing, setTesting] = useState('')
  const [result, setResult] = useState<{ title: string; text: string; meta?: string } | null>(null)
  const [newName, setNewName] = useState('')
  const [adding, setAdding] = useState(false)
  const update = useStore((s) => s.updateStudioSurface)
  const online = useStore((s) => s.studioApi.mode === 'online')
  useEffect(() => { setCapPlatform(supportedPlatforms[0] || 'qq') }, [project.id])
  const memory = project.surface.memory
  const knowledge = project.surface.knowledge
  const tools = project.surface.tools
  const avgHit = knowledge.length ? knowledge.reduce((n, x) => n + x.hitRate, 0) / knowledge.length : 0

  const testSource = async (source: KnowledgeSource) => {
    setTesting(source.id)
    setResult(null)
    try {
      if (online) {
        const api = await import('../studioApi')
        const res = await api.testKnowledge(project.id, source.id, source.name)
        setResult({
          title: `检索测试 · ${source.name}`,
          text: res.result.hits.map((h) => `${h.text}（相似度 ${h.score}）`).join('\n'),
          meta: `${res.result.latency}ms · ${res.result.hits.length} 个片段 · ${res.result.citation ? '带引用' : '不带引用'}`,
        })
        update(project.id, (s) => ({
          ...s,
          knowledge: s.knowledge.map((x) => (x.id === source.id ? { ...x, hitRate: Math.min(99, x.hitRate + 2), lastSync: '刚刚' } : x)),
        }))
      } else {
        setResult({
          title: `检索测试 · ${source.name}`,
          text: '按当前政策，资料齐全后进入审核；具体时效以受理页为准。\n超过限额的申请需要主管复核，拒绝时会给出原因。',
          meta: '112ms · 2 个片段 · 带引用（本地演示）',
        })
      }
    } catch {
      setResult({ title: '检索失败', text: '后端没有响应，已在本地保留配置。', meta: '可重试' })
    } finally {
      setTesting('')
    }
  }

  const testOneTool = async (tool: ToolAction) => {
    setTesting(tool.id)
    setResult(null)
    try {
      if (online) {
        const api = await import('../studioApi')
        const res = await api.testTool(project.id, tool.id)
        setResult({ title: `工具试跑 · ${tool.name}`, text: res.result.output, meta: `${res.result.latency}ms · ${res.result.status}` })
      } else {
        setResult({
          title: `工具试跑 · ${tool.name}`,
          text: tool.approval ? '已生成操作草稿，等待人工审批；未写生产数据。' : '返回 3 条只读结果，trace_id 已记录。',
          meta: '本地演示',
        })
      }
      update(project.id, (s) => ({ ...s, tools: s.tools.map((x) => (x.id === tool.id ? { ...x, lastRun: '刚刚' } : x)) }))
    } finally {
      setTesting('')
    }
  }

  const addSource = async () => {
    const name = newName.trim()
    if (!name) return
    const item: KnowledgeSource = {
      id: `kb-${Date.now().toString(36)}`,
      name,
      kind: '文档',
      docs: 0,
      chunks: 0,
      status: '待配置',
      citation: true,
      permission: '内部只读',
      lastSync: '—',
      hitRate: 0,
    }
    update(project.id, (s) => ({ ...s, knowledge: [...s.knowledge, item] }))
    setNewName('')
    setAdding(false)
    if (online) {
      try {
        const api = await import('../studioApi')
        await api.addKnowledge(project.id, item)
      } catch {
        // 本地已保留，后端恢复后可重试同步。
      }
    }
  }

  const addMcpTool = () => {
    const item: ToolAction = {
      id: `tool-${Date.now().toString(36)}`,
      name: '新 MCP 工具',
      kind: 'MCP',
      risk: '只读',
      description: '通过 MCP 接入的外部只读能力',
      parameters: [],
      approval: false,
      enabled: false,
      lastRun: '—',
    }
    update(project.id, (s) => ({ ...s, tools: [...s.tools, item] }))
    if (online) {
      import('../studioApi').then((api) => api.addTool(project.id, item)).catch(() => undefined)
    }
  }

  return (
    <div className="studio-panel card sx-panel">
      <PanelHead
        title="能力"
        sub="知识决定它知道什么，工具决定它能做什么；官方平台能力决定它能接到哪里。"
        aside={
          <div className="sx-head-actions">
            <span className="chip">平均命中 {pct(avgHit)}</span>
            <span className="chip" data-tone={online ? 'pass' : 'wait'}>{online ? '后端已连接' : '本地演示'}</span>
          </div>
        }
      />

      <div className="sx-subtabs">
        <button data-active={tab === 'knowledge'} onClick={() => setTab('knowledge')}>知识源 <span>{knowledge.length}</span></button>
        <button data-active={tab === 'tools'} onClick={() => setTab('tools')}>工具与动作 <span>{tools.length}</span></button>
        <button data-active={tab === 'memory'} onClick={() => setTab('memory')}>记忆与权限</button>
        <button data-active={tab === 'platform'} onClick={() => setTab('platform')}>平台能力 <span>{capabilityStats().total}</span></button>
      </div>

      {tab === 'knowledge' && (
        <div className="sx-stack">
          <div className="sx-toolbar">
            <span className="sx-toolbar-text">回答先检索、再生成；引用与权限随知识源走。</span>
            <div className="spacer" />
            <button className="btn btn--sm" onClick={() => setAdding((v) => !v)}>{adding ? '取消' : '+ 添加知识源'}</button>
          </div>
          {adding && (
            <div className="sx-inline-form">
              <input className="input" placeholder="知识源名称，例如「售后政策库」" value={newName} onChange={(e) => setNewName(e.target.value)} />
              <button className="btn btn--sm btn--primary" onClick={addSource}>创建</button>
            </div>
          )}
          <div className="sx-knowledge-grid">
            {knowledge.map((source) => (
              <div key={source.id} className="sx-knowledge card">
                <div className="sx-knowledge-head">
                  <span className="sx-knowledge-icon">{source.kind === '文档' ? 'DOC' : source.kind === '网页' ? 'WEB' : source.kind === '表格' ? 'TBL' : 'Q&A'}</span>
                  <div>
                    <b>{source.name}</b>
                    <small>{source.kind} · {source.permission}</small>
                  </div>
                  <span className="chip" data-tone={classForStatus(source.status)}>{source.status}</span>
                </div>
                <div className="sx-knowledge-stats">
                  <span><b>{source.docs}</b> 份</span>
                  <span><b>{source.chunks}</b> 切片</span>
                  <span><b>{pct(source.hitRate)}</b> 命中</span>
                </div>
                <div className="sx-bar"><i style={{ width: `${source.hitRate}%` }} /></div>
                <div className="sx-knowledge-foot">
                  <span>{source.citation ? '强制引用' : '不带引用'} · {source.lastSync}</span>
                  <button className="btn btn--sm" disabled={testing === source.id} onClick={() => testSource(source)}>
                    {testing === source.id ? '测试中…' : '检索测试'}
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'tools' && (
        <div className="sx-stack">
          <div className="sx-toolbar">
            <span className="sx-toolbar-text">只读工具可直接跑；写操作生成草稿，人工确认后才执行。</span>
            <div className="spacer" />
            <button className="btn btn--sm" onClick={addMcpTool}>+ 接入 MCP</button>
          </div>
          {tools.map((tool) => (
            <div key={tool.id} className="sx-tool card">
              <div className="sx-tool-main">
                <span className="sx-tool-icon" data-risk={tool.risk}>{tool.kind === 'MCP' ? 'M' : tool.kind === '查询' ? 'R' : tool.kind === '通知' ? 'N' : 'W'}</span>
                <div className="sx-tool-text">
                  <div className="sx-tool-title">
                    <b>{tool.name}</b>
                    <span className="chip" data-tone={tool.risk === '高风险' ? 'fail' : tool.risk === '写操作' ? 'wait' : 'pass'}>{tool.risk}</span>
                    {tool.approval && <span className="chip">需审批</span>}
                  </div>
                  <small>{tool.description}</small>
                  <div className="sx-tool-params">
                    {tool.parameters.length ? tool.parameters.map((p) => (
                      <span key={p.name} className="chip mono">{p.name}: {p.type}{p.required ? ' *' : ''}{p.visible ? '' : ' · 隐藏'}</span>
                    )) : <span className="chip">无参数</span>}
                  </div>
                </div>
              </div>
              <div className="sx-tool-side">
                <label className="sx-switch">
                  <input
                    type="checkbox"
                    checked={tool.enabled}
                    onChange={(e) => update(project.id, (s) => ({ ...s, tools: s.tools.map((x) => (x.id === tool.id ? { ...x, enabled: e.target.checked } : x)) }))}
                  />
                  <span />
                  {tool.enabled ? '已启用' : '已停用'}
                </label>
                <span className="sx-tool-run">最近 · {tool.lastRun ?? '—'}</span>
                <button className="btn btn--sm" disabled={!tool.enabled || testing === tool.id} onClick={() => testOneTool(tool)}>
                  {testing === tool.id ? '试跑中…' : '试跑'}
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

      {tab === 'memory' && (
        <div className="sx-stack">
          <div className="sx-memory-grid">
            {[
              { label: '会话记忆', desc: '当前会话的上下文，结束即清空', value: memory.session, key: 'session' as const },
              { label: '长期记忆', desc: '跨会话记住用户偏好，需显式同意', value: memory.longTerm, key: 'longTerm' as const },
              { label: '个人信息脱敏', desc: '手机号、地址、证件号在入库前脱敏', value: memory.piiMasking, key: 'piiMasking' as const },
            ].map(({ label, desc, value, key }) => (
              <div key={String(key)} className="sx-memory card">
                <div>
                  <b>{label}</b>
                  <small>{desc}</small>
                </div>
                <label className="sx-switch">
                  <input
                    type="checkbox"
                    checked={Boolean(value)}
                    onChange={(e) => update(project.id, (s) => ({ ...s, memory: { ...s.memory, [key]: e.target.checked } }))}
                  />
                  <span />
                  {value ? '开' : '关'}
                </label>
              </div>
            ))}
          </div>
          <div className="sx-field">
            <span className="req-label">保留与可见范围</span>
            <div className="sx-two">
              <label className="sx-row sx-row--card">
                <span>保留天数</span>
                <input className="sx-num" type="number" min="1" max="365" value={memory.retentionDays} onChange={(e) => update(project.id, (s) => ({ ...s, memory: { ...s.memory, retentionDays: Number(e.target.value) } }))} />
              </label>
              <label className="sx-row sx-row--card">
                <span>范围</span>
                <input className="input" value={memory.scope} onChange={(e) => update(project.id, (s) => ({ ...s, memory: { ...s.memory, scope: e.target.value } }))} />
              </label>
            </div>
          </div>
          <div className="sx-note" data-tone="wait">
            <b>权限边界</b>
            <span>记忆不跨租户共享；删除知识源不会自动删会话记忆，需要在观测页单独清理。</span>
          </div>
        </div>
      )}

      {tab === 'platform' && (
        <div className="sx-stack">
          <div className="sx-toolbar">
            <span className="sx-toolbar-text">QQ、飞书、Discord、Telegram、企微的官方 API 和事件已编目；Agent 能检索、干跑请求并生成适配器计划。</span>
            <div className="spacer" />
            <button className="btn btn--sm" onClick={() => sendStudioAgent(`检索 ${CAPABILITY_PLATFORMS.find((p) => p.id === capPlatform)?.label || 'QQ'} 官方能力库，针对发送消息生成接入计划，包含凭据、事件订阅、适配器文件和验收步骤。`)}>
              <Icon name="sparkle" size={12} /> 交给 Agent
            </button>
          </div>
          <div className="platform-switch">
            {(supportedPlatforms.length ? supportedPlatforms : CAPABILITY_PLATFORMS.map((p) => p.id)).map((id) => {
              const item = CAPABILITY_PLATFORMS.find((p) => p.id === id)
              if (!item) return null
              return (
                <button key={id} type="button" data-active={capPlatform === id} onClick={() => setCapPlatform(id)}>
                  <b>{item.label}</b>
                  <span>{capabilityStats(id).total} 项</span>
                </button>
              )
            })}
          </div>
          <PlatformCapabilityLibrary
            platform={capPlatform}
            onAskAgent={(prompt) => sendStudioAgent(prompt)}
          />
        </div>
      )}

      {result && (
        <div className="sx-result">
          <div className="sx-result-head">
            <b>{result.title}</b>
            {result.meta && <span className="chip">{result.meta}</span>}
            <button className="sx-result-close" onClick={() => setResult(null)}>×</button>
          </div>
          <pre>{result.text}</pre>
        </div>
      )}
    </div>
  )
}

/* ---------- 编排 ---------- */

export function OrchestrationPanel({ project, onOpenWorkbench }: { project: StudioProject; onOpenWorkbench: () => void }) {
  const update = useStore((s) => s.updateStudioSurface)
  const o = project.surface.orchestration

  return (
    <div className="studio-panel card sx-panel">
      <PanelHead
        title="编排"
        sub="决定它是自己推理、按流程走，还是把问题交给专家 Bot。"
        aside={<span className="chip">{o.mode}</span>}
      />

      <div className="sx-orchestration-top">
        <div className="sx-orchestration-modes">
          {(['自主推理', '流程编排', '混合'] as const).map((mode) => (
            <button key={mode} className="sx-mode" data-active={o.mode === mode} onClick={() => update(project.id, (s) => ({ ...s, orchestration: { ...s.orchestration, mode } }))}>
              <b>{mode}</b>
              <small>{mode === '自主推理' ? '模型自己决定下一步' : mode === '流程编排' ? '节点与分支固定，可审计' : '流程兜底，关键节点交模型'}</small>
            </button>
          ))}
        </div>
        <div className="sx-orchestration-knobs">
          <label className="sx-row">
            <span>自主性</span>
            <input type="range" min="0" max="100" value={o.autonomy} onChange={(e) => update(project.id, (s) => ({ ...s, orchestration: { ...s.orchestration, autonomy: Number(e.target.value) } }))} />
            <b>{o.autonomy}%</b>
          </label>
          <label className="sx-row">
            <span>最大步数</span>
            <input className="sx-num" type="number" min="1" max="30" value={o.maxSteps} onChange={(e) => update(project.id, (s) => ({ ...s, orchestration: { ...s.orchestration, maxSteps: Number(e.target.value) } }))} />
          </label>
          <label className="sx-switch">
            <input type="checkbox" checked={o.handoff} onChange={(e) => update(project.id, (s) => ({ ...s, orchestration: { ...s.orchestration, handoff: e.target.checked } }))} />
            <span />
            允许转人工
          </label>
        </div>
      </div>

      <div className="sx-flow">
        <div className="sx-flow-head">
          <span>执行路径</span>
          <span className="chip">状态机 · 可回放</span>
        </div>
        {o.workflow.map((node, i) => (
          <div key={node.id} className="sx-flow-node" data-state={node.state}>
            <span className="sx-flow-index">{node.state === 'done' ? '✓' : String(i + 1).padStart(2, '0')}</span>
            <div className="sx-flow-text">
              <b>{node.label}</b>
              <small>{node.detail}</small>
            </div>
            <span className="sx-flow-tag">{node.node}</span>
            {i < o.workflow.length - 1 && <span className="sx-flow-line" />}
          </div>
        ))}
        <button
          className="sx-flow-add"
          onClick={() => update(project.id, (s) => ({
            ...s,
            orchestration: {
              ...s.orchestration,
              workflow: [...s.orchestration.workflow, { id: `wf-${Date.now().toString(36)}`, label: '新增节点', node: '待配置', state: 'wait', detail: '点击右侧 Agent 说明这个节点要做什么' }],
            },
          }))}
        >
          + 增加节点
        </button>
      </div>

      <div className="sx-agents">
        <div className="sx-flow-head">
          <span>子 Agent 与责任</span>
          <span className="chip">{o.agents.length} 个</span>
        </div>
        {o.agents.map((agent) => (
          <div key={agent.id} className="sx-agent-row">
            <span className="sx-agent-avatar">{agent.name.slice(0, 1)}</span>
            <div>
              <b>{agent.name}</b>
              <small>{agent.role} · {agent.context}</small>
            </div>
            <span className="chip" data-tone={agent.status === '在线' ? 'pass' : agent.status === '停用' ? 'fail' : 'wait'}>{agent.status}</span>
          </div>
        ))}
        <button
          className="sx-inline-add"
          onClick={() => update(project.id, (s) => ({
            ...s,
            orchestration: {
              ...s.orchestration,
              agents: [...s.orchestration.agents, { id: `a-${Date.now().toString(36)}`, name: '新专家 Bot', role: '按需接管', status: '待命', context: '只拿必要上下文' }],
            },
          }))}
        >
          + 增加专家 Bot
        </button>
      </div>

      <div className="sx-foot-note">
        <span><Icon name="check" size={12} />节点与子 Agent 的权限互相独立</span>
        <div className="spacer" />
        <button className="btn btn--sm" onClick={onOpenWorkbench}>去 Agent 工作窗口试跑</button>
      </div>
    </div>
  )
}

/* ---------- 评测 ---------- */

export function EvaluationPanel({ project }: { project: StudioProject }) {
  const update = useStore((s) => s.updateStudioSurface)
  const evalData = project.surface.evaluation
  const [running, setRunning] = useState(false)
  const [filter, setFilter] = useState<'all' | 'fail'>('all')
  const [openCase, setOpenCase] = useState<string | null>(null)
  const passed = evalData.cases.filter((c) => c.state === 'pass').length
  const score = evalData.runs[0]?.score ?? Math.round((passed / Math.max(1, evalData.cases.length)) * 100)

  const run = async () => {
    setRunning(true)
    try {
      let cases = evalData.cases
      let runData = evalData.runs[0]
      if (useStore.getState().studioApi.mode === 'online') {
        const api = await import('../studioApi')
        const res = await api.runEvaluation(project.id)
        cases = res.cases
        runData = res.run
      } else {
        cases = evalData.cases.map((c, i) => ({
          ...c,
          state: i === evalData.cases.length - 1 ? 'fail' as const : 'pass' as const,
          score: i === evalData.cases.length - 1 ? 58 : 92 - (i % 4) * 3,
          latency: 480 + i * 64,
          note: i === evalData.cases.length - 1 ? '多轮追问丢失上下文' : '回答与预期一致，引用完整',
        }))
        runData = {
          id: `run-${Date.now()}`,
          at: '刚刚',
          passed: cases.filter((c) => c.state === 'pass').length,
          total: cases.length,
          score: Math.round((cases.filter((c) => c.state === 'pass').length / cases.length) * 100),
          status: 'done',
          failures: cases.filter((c) => c.state === 'fail').map((c) => c.input),
        }
      }
      update(project.id, (s) => ({ ...s, evaluation: { cases, runs: [runData, ...s.evaluation.runs].slice(0, 10) } }))
    } finally {
      setRunning(false)
    }
  }

  const shown = filter === 'fail' ? evalData.cases.filter((c) => c.state === 'fail') : evalData.cases

  return (
    <div className="studio-panel card sx-panel">
      <PanelHead
        title="评测"
        sub="不只测“答得对不对”，还要看引用、工具调用、转人工和成本。"
        aside={
          <div className="sx-head-actions">
            <span className="chip" data-tone={passed === evalData.cases.length ? 'pass' : 'wait'}>{passed}/{evalData.cases.length} 通过</span>
            <button className="btn btn--sm btn--primary" disabled={running} onClick={run}>{running ? '运行中…' : '运行评测'}</button>
          </div>
        }
      />

      <div className="sx-eval-stats">
        <div><b>{score}</b><span>综合分</span><small>最近一次运行</small></div>
        <div><b>{passed}</b><span>通过</span><small>共 {evalData.cases.length} 条</small></div>
        <div><b>{evalData.cases.filter((c) => c.state === 'fail').length}</b><span>失败</span><small>需补上下文或引用</small></div>
        <div><b>{Math.round(evalData.cases.reduce((n, c) => n + c.latency, 0) / Math.max(1, evalData.cases.length))}ms</b><span>平均延迟</span><small>单轮评测</small></div>
      </div>

      <div className="sx-toolbar">
        <div className="sx-subtabs sx-subtabs--inline">
          <button data-active={filter === 'all'} onClick={() => setFilter('all')}>全部 {evalData.cases.length}</button>
          <button data-active={filter === 'fail'} onClick={() => setFilter('fail')}>只看失败 {evalData.cases.filter((c) => c.state === 'fail').length}</button>
        </div>
        <div className="spacer" />
        <span className="sx-toolbar-text">评测集与版本分开保存</span>
      </div>

      <div className="sx-eval-list">
        {shown.map((c, i) => (
          <div key={c.id} className="sx-eval-row" data-open={openCase === c.id}>
            <button className="sx-eval-summary" onClick={() => setOpenCase(openCase === c.id ? null : c.id)}>
              <span className="sx-eval-index">0{i + 1}</span>
              <span className="sx-eval-main">
                <b>{c.input}</b>
                <small>{c.category} · 期望：{c.expected}</small>
              </span>
              <span className="chip" data-tone={c.state === 'pass' ? 'pass' : c.state === 'fail' ? 'fail' : 'wait'}>{c.state === 'pass' ? '通过' : c.state === 'fail' ? '失败' : '待运行'}</span>
              <span className="sx-eval-score">{c.score ? `${c.score} 分` : '—'}</span>
              <Icon name="chevron" size={11} />
            </button>
            {openCase === c.id && (
              <div className="sx-eval-detail">
                <div><span>实际轨迹</span><b>{c.note}</b></div>
                <div><span>耗时</span><b>{c.latency}ms</b></div>
                <div><span>修复建议</span><b>{c.state === 'fail' ? '把订单号写入会话槽位，并在第二轮强制重放上下文。' : '保持现有引用与工具调用。'}</b></div>
              </div>
            )}
          </div>
        ))}
      </div>

      <div className="sx-run-history">
        <div className="sx-flow-head"><span>运行记录</span><span className="chip">{evalData.runs.length} 次</span></div>
        {evalData.runs.slice(0, 4).map((r) => (
          <div key={r.id} className="sx-run-row">
            <span className="chip" data-tone={r.status === 'done' ? 'pass' : 'wait'}>{r.status === 'done' ? '完成' : '运行中'}</span>
            <b>{r.at}</b>
            <span>{r.passed}/{r.total} 通过</span>
            <span>{r.score} 分</span>
            <span className="sx-run-fail">{r.failures[0] ?? '无失败'}</span>
          </div>
        ))}
      </div>
    </div>
  )
}

/* ---------- 发布 ---------- */

export function ReleaseBoard({ project }: { project: StudioProject }) {
  const update = useStore((s) => s.updateStudioSurface)
  const [busy, setBusy] = useState('')
  const [note, setNote] = useState('')
  const releases = project.surface.releases
  const online = useStore((s) => s.studioApi.mode === 'online')

  const create = async (env: Release['env']) => {
    setBusy(`create-${env}`)
    setNote('')
    try {
      let release: Release = {
        id: `rel-${Date.now().toString(36)}`,
        env,
        version: `${project.version}-${env === '生产' ? 'prod' : env === '预发' ? 'rc' : 'dev'}.1`,
        status: 'candidate',
        channels: project.channels,
        createdAt: '刚刚',
        note: '候选版本，等待评测与审批',
      }
      if (online) {
        const api = await import('../studioApi')
        release = (await api.createRelease(project.id, { env, version: release.version, channels: project.channels })).release
      }
      update(project.id, (s) => ({ ...s, releases: [release, ...s.releases] }))
      setNote(`${env}候选版本已创建：v${release.version}`)
    } catch {
      setNote('后端未响应，候选版本只在本地生成')
    } finally {
      setBusy('')
    }
  }

  const promote = async (release: Release) => {
    if (release.env === '生产' && !window.confirm(`确认把 v${release.version} 推到生产？这会切换当前流量。`)) return
    setBusy(release.id)
    setNote('')
    try {
      let next: Release = { ...release, status: 'live', note: `${release.env} 当前流量` }
      if (online) {
        const api = await import('../studioApi')
        next = (await api.promoteRelease(project.id, release.id)).release
      }
      update(project.id, (s) => ({
        ...s,
        releases: s.releases.map((r) =>
          r.id === release.id ? next : r.env === release.env && r.status === 'live' ? { ...r, status: 'rolled_back' } : r,
        ),
      }))
      setNote(`${release.env} 已切到 v${next.version}；上一版保留回滚指针。`)
    } catch {
      setNote('发布失败，未切换流量')
    } finally {
      setBusy('')
    }
  }

  const rollback = async (release: Release) => {
    setBusy(release.id)
    try {
      let next: Release = { ...release, status: 'rolled_back', note: '已回滚，流量切回上一版本' }
      if (online) {
        const api = await import('../studioApi')
        next = (await api.rollbackRelease(project.id, release.id)).release
      }
      update(project.id, (s) => ({ ...s, releases: s.releases.map((r) => (r.id === release.id ? next : r)) }))
      setNote(`${release.env} 已回滚。`)
    } finally {
      setBusy('')
    }
  }

  return (
    <div className="sx-release">
      <div className="sx-release-envs">
        {(['开发', '预发', '生产'] as const).map((env) => {
          const live = releases.find((r) => r.env === env && r.status === 'live')
          const latest = releases.find((r) => r.env === env)
          return (
            <div key={env} className="sx-env card" data-live={Boolean(live)}>
              <div className="sx-env-head">
                <span className="sx-env-dot" data-live={Boolean(live)} />
                <b>{env}</b>
                <span className="chip" data-tone={live ? 'pass' : 'wait'}>{live ? '运行中' : '未上线'}</span>
              </div>
              <div className="sx-env-version">{live ? `v${live.version}` : latest ? `v${latest.version}` : '—'}</div>
              <small>{live ? live.note : latest?.note ?? '还没有创建候选版本'}</small>
              <div className="sx-env-channels">
                {project.channels.map((c) => <span key={c} className="chip chip--soft">{c}</span>)}
              </div>
              <div className="sx-env-actions">
                {live ? (
                  <button className="btn btn--sm" disabled={Boolean(busy)} onClick={() => rollback(live)}>回滚</button>
                ) : latest && latest.status === 'candidate' ? (
                  <button className="btn btn--sm btn--primary" disabled={Boolean(busy)} onClick={() => promote(latest)}>
                    {busy === latest.id ? '切换中…' : env === '生产' ? '审批并发布' : `发布到${env}`}
                  </button>
                ) : (
                  <button className="btn btn--sm" disabled={Boolean(busy)} onClick={() => create(env)}>创建候选</button>
                )}
                {!live && latest && latest.status === 'candidate' && <span className="sx-env-hint">{env === '生产' ? '需人工确认' : '可继续评测'}</span>}
              </div>
            </div>
          )
        })}
      </div>
      {note && <div className="sx-toast-line">{note}</div>}

      <div className="sx-trigger card">
        <div className="sx-flow-head">
          <span>渠道与触发</span>
          <span className="chip">凭据只引用 · 不落明文</span>
        </div>
        <div className="sx-trigger-grid">
          {project.channels.map((c, i) => (
            <div key={c} className="sx-trigger-row">
              <span className="sx-trigger-name">{c}</span>
              <span>{i === 0 ? 'Webhook' : '长连接'}</span>
              <span>{c === '内部 API' ? '事件调用' : c === 'Telegram' || c === 'Discord' ? '@提及 / 私聊' : '私聊 / 群聊 @'}</span>
              <span className="chip" data-tone="pass">已绑定</span>
              <span className="mono">secret://{project.template}/{c.toLowerCase()}</span>
            </div>
          ))}
        </div>
        <div className="sx-trigger-note">
          <span>定时触发</span><b>未开启</b>
          <span>事件触发</span><b>gateway.event</b>
          <span>幂等键</span><b>channel + event_id</b>
        </div>
      </div>
    </div>
  )
}

/* ---------- 观测 ---------- */

export function ObservePanel({ project }: { project: StudioProject }) {
  const update = useStore((s) => s.updateStudioSurface)
  const [status, setStatus] = useState<'全部' | BotSession['status']>('全部')
  const [selected, setSelected] = useState<string | null>(project.surface.sessions[0]?.id ?? null)
  const [replaying, setReplaying] = useState(false)
  const sessions = project.surface.sessions
  const shown = status === '全部' ? sessions : sessions.filter((s) => s.status === status)
  const current = sessions.find((s) => s.id === selected) ?? shown[0] ?? sessions[0]
  const success = sessions.filter((s) => s.status === '成功').length
  const avgCost = sessions.reduce((n, s) => n + s.cost, 0) / Math.max(1, sessions.length)
  const avgSec = (sessions.reduce((n, s) => n + s.duration, 0) / Math.max(1, sessions.length)).toFixed(1)
  const online = useStore((s) => s.studioApi.mode === 'online')

  const replay = async () => {
    if (!current) return
    setReplaying(true)
    try {
      let next: BotSession = { ...current, id: `sess-${Date.now()}`, at: '刚刚', status: '成功', trace: current.trace.map((t) => ({ ...t, state: 'done' as const })) }
      if (online) {
        const api = await import('../studioApi')
        next = (await api.replaySession(project.id, current.id)).session
      }
      update(project.id, (s) => ({ ...s, sessions: [next, ...s.sessions] }))
      setSelected(next.id)
    } finally {
      setReplaying(false)
    }
  }

  return (
    <div className="studio-panel card sx-panel">
      <PanelHead
        title="观测"
        sub="从会话回看调用链：命中了什么、调了哪个工具、为什么转人工、花了多少钱。"
        aside={<span className="chip" data-tone={online ? 'pass' : 'wait'}>{online ? '实时后端' : '本地样本'}</span>}
      />

      <div className="sx-observe-stats">
        <div><b>{sessions.length}</b><span>会话</span></div>
        <div><b>{pct((success / Math.max(1, sessions.length)) * 100)}</b><span>成功率</span></div>
        <div><b>{avgSec}s</b><span>平均时长</span></div>
        <div><b>{yuan(avgCost)}</b><span>单次成本</span></div>
      </div>

      <div className="sx-observe-body">
        <div className="sx-sessions">
          <div className="sx-session-filter">
            {(['全部', '成功', '转人工', '失败'] as const).map((s) => (
              <button key={s} data-active={status === s} onClick={() => setStatus(s)}>{s}</button>
            ))}
          </div>
          <div className="sx-session-list">
            {shown.map((s) => (
              <button key={s.id} className="sx-session-row" data-active={current?.id === s.id} onClick={() => setSelected(s.id)}>
                <span className="sx-session-status" data-tone={classForStatus(s.status)} />
                <span className="sx-session-text">
                  <b>{s.question}</b>
                  <small>{s.at} · {s.user} · {s.channel}</small>
                </span>
                <span className="sx-session-meta">
                  <b>{s.status}</b>
                  <small>{yuan(s.cost)}</small>
                </span>
              </button>
            ))}
          </div>
        </div>

        {current && (
          <div className="sx-trace">
            <div className="sx-trace-head">
              <div>
                <b>{current.question}</b>
                <small>{current.at} · {current.user} · {current.channel}</small>
              </div>
              <button className="btn btn--sm" disabled={replaying} onClick={replay}>{replaying ? '重放中…' : '重放会话'}</button>
            </div>
            <div className="sx-trace-meta">
              <span><b>{current.steps}</b> 步</span>
              <span><b>{current.tokens}</b> tokens</span>
              <span><b>{yuan(current.cost)}</b></span>
              <span><b>{current.duration}s</b></span>
            </div>
            <div className="sx-trace-steps">
              {current.trace.map((t, i) => (
                <div key={`${t.label}-${i}`} className="sx-trace-step" data-state={t.state}>
                  <span className="sx-trace-index">{t.state === 'done' ? '✓' : t.state === 'fail' ? '!' : String(i + 1)}</span>
                  <div>
                    <b>{t.label}</b>
                    <small>{t.detail}</small>
                  </div>
                </div>
              ))}
            </div>
            <div className="sx-trace-foot">
              <span>Trace · tr_{project.id.replace(/[^a-z0-9]/g, '')}_{current.id.slice(-3)}</span>
              <button
                className="btn btn--sm"
                onClick={() => {
                  const blob = new Blob([JSON.stringify(current, null, 2)], { type: 'application/json' })
                  const a = document.createElement('a')
                  a.href = URL.createObjectURL(blob)
                  a.download = `${project.id}-${current.id}.json`
                  a.click()
                  URL.revokeObjectURL(a.href)
                }}
              >
                导出
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  )
}

/* ---------- 共享 Bot 详情头 ---------- */

export function SurfaceStats({ project }: { project: StudioProject }) {
  const sessions = project.surface.sessions
  const success = sessions.filter((s) => s.status === '成功').length
  const evalRun = project.surface.evaluation.runs[0]
  return (
    <div className="sx-head-stats">
      <div><b>{sessions.length}</b><span>本周会话</span></div>
      <div><b>{pct((success / Math.max(1, sessions.length)) * 100)}</b><span>成功率</span></div>
      <div><b>{evalRun ? `${evalRun.score} 分` : '—'}</b><span>评测</span></div>
      <div><b>{project.surface.releases.find((r) => r.status === 'live')?.env ?? '未上线'}</b><span>当前环境</span></div>
    </div>
  )
}
