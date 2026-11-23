import { useEffect, useMemo, useState } from 'react'
import { Icon } from '../components/Icon'
import { useStore } from '../store'
import { fetchAgentTools } from '../studioApi'
import type { AgentToolDefinition } from '../types'

const ROLE_META: Record<string, { label: string; desc: string }> = {
  planner: { label: '规划', desc: '先拆目标、读状态、决定下一步' },
  operator: { label: '执行', desc: '真正读取或改动运行面与项目' },
  critic: { label: '校验', desc: '检查契约、风险与结果是否闭环' },
}

const RISK_META: Record<AgentToolDefinition['risk'], { label: string; desc: string }> = {
  read: { label: '只读', desc: '不改外部状态' },
  write: { label: '写操作', desc: '改项目 / 实例 / 连接状态' },
  high: { label: '高风险', desc: '真实外呼、切流量或回滚' },
}

const ROLE_ORDER = ['planner', 'operator', 'critic']

function parameterChips(tool: AgentToolDefinition) {
  const params = tool.schema?.parameters
  const properties = params?.properties || {}
  const required = new Set(params?.required || [])
  return Object.entries(properties)
    .slice(0, 6)
    .map(([key, spec]) => ({
      key,
      required: required.has(key),
      type: spec?.type || 'any',
      enum: spec?.enum || [],
    }))
}

function toolPrompt(tool: AgentToolDefinition) {
  if (tool.risk === 'read') {
    return `请用 ${tool.label}（${tool.name}）做一次只读试运行：先说明参数，再调用；不要改动任何外部状态。`
  }
  return `请为 ${tool.label}（${tool.name}）生成一次最小化调用方案，先停在人工审批，不要直接执行写操作。`
}

export function Extensions() {
  const setNav = useStore((s) => s.setNav)
  const setAgentOpen = useStore((s) => s.setAgentOpen)
  const setAgentDraft = useStore((s) => s.setAgentDraft)
  const adapters = useStore((s) => s.adapters)
  const bots = useStore((s) => s.bots)
  const studioApiMode = useStore((s) => s.studioApi.mode)
  const [tools, setTools] = useState<AgentToolDefinition[]>([])
  const [toolsError, setToolsError] = useState('')
  const [toolsLoading, setToolsLoading] = useState(true)
  const [query, setQuery] = useState('')
  const [risk, setRisk] = useState<'all' | AgentToolDefinition['risk']>('all')

  useEffect(() => {
    let alive = true
    setToolsLoading(true)
    fetchAgentTools()
      .then((res) => {
        if (!alive) return
        setTools(res.tools)
        setToolsError('')
      })
      .catch((err: Error) => {
        if (!alive) return
        setTools([])
        setToolsError(err.message || 'Agent 工具目录不可达')
      })
      .finally(() => alive && setToolsLoading(false))
    return () => {
      alive = false
    }
  }, [])

  const toolsFiltered = useMemo(() => {
    const q = query.trim().toLowerCase()
    return tools.filter((tool) => {
      if (risk !== 'all' && tool.risk !== risk) return false
      if (!q) return true
      return `${tool.name} ${tool.label} ${tool.description} ${tool.role}`.toLowerCase().includes(q)
    })
  }, [tools, query, risk])

  const groupedTools = useMemo(() => {
    const groups = ROLE_ORDER.map((role) => ({
      role,
      label: ROLE_META[role].label,
      desc: ROLE_META[role].desc,
      tools: toolsFiltered.filter((tool) => tool.role === role),
    }))
    const other = toolsFiltered.filter((tool) => !ROLE_ORDER.includes(tool.role))
    if (other.length) groups.push({ role: 'other', label: '其他', desc: '未标注角色的工具', tools: other })
    return groups.filter((group) => group.tools.length > 0)
  }, [toolsFiltered])

  const riskCounts = useMemo(() => {
    const counts = { read: 0, write: 0, high: 0 }
    for (const tool of tools) counts[tool.risk] += 1
    return counts
  }, [tools])

  const pluginBots = bots.filter((bot) => Boolean(bot.manifest)).length
  const connectedAdapters = adapters.filter((a) => a.state === 'connected').length

  const trialTool = (tool: AgentToolDefinition) => {
    setAgentDraft(toolPrompt(tool))
    setAgentOpen(true)
  }

  return (
    <div className="content-inner">
      <div className="ability-summary">
        <div className="ability-stat card" data-active="true">
          <span className="ability-stat-icon"><Icon name="sparkle" size={16} /></span>
          <span className="ability-stat-copy">
            <b>{toolsLoading ? '…' : tools.length}</b>
            <small>规划 / 执行 / 校验</small>
          </span>
          <span className="ability-stat-side">只读 {riskCounts.read} / 写 {riskCounts.write} / 高 {riskCounts.high}</span>
        </div>
        <div className="ability-stat card">
          <span className="ability-stat-icon"><Icon name="extensions" size={16} /></span>
          <span className="ability-stat-copy">
            <b>{pluginBots}/{bots.length}</b>
            <small>Bot 插件 · 去 Bot 后台</small>
          </span>
          <button type="button" className="ability-stat-link" onClick={() => setNav('bots')}>去启动台 <Icon name="arrow" size={11} /></button>
        </div>
        <div className="ability-stat card">
          <span className="ability-stat-icon"><Icon name="platforms" size={16} /></span>
          <span className="ability-stat-copy">
            <b>{connectedAdapters}/{adapters.length || 9}</b>
            <small>适配器已连接</small>
          </span>
          <button type="button" className="ability-stat-link" onClick={() => setNav('platforms')}>平台接入 <Icon name="arrow" size={11} /></button>
        </div>
        <div className="ability-stat card">
          <span className="ability-stat-icon"><Icon name="code" size={16} /></span>
          <span className="ability-stat-copy">
            <b>{studioApiMode === 'online' ? '在线' : '本地'}</b>
            <small>工坊后端</small>
          </span>
          <button type="button" className="ability-stat-link" onClick={() => setNav('studio')}>去工坊 <Icon name="arrow" size={11} /></button>
        </div>
      </div>

      <div className="ability-note">
        <span><Icon name="alert" size={12} /> Bot 插件已从能力中心移到 Bot 后台；从启动台点任一 Bot 进入独立实例页，有 Bot manifest 的实例可在“Bot 插件”标签安装。能力中心只保留 Agent 工具目录。</span>
        <button className="btn btn--sm" onClick={() => setNav('bots')}>去启动台 <Icon name="arrow" size={11} /></button>
      </div>

      <div className="toolbar toolbar--wrap">
        <div className="cap-group-tabs ability-tabs">
          <button type="button" data-active="true">Agent 能力 <span>{tools.length}</span></button>
        </div>
        <div className="spacer" />
        {(['all', 'read', 'write', 'high'] as const).map((value) => (
          <button
            key={value}
            className="filter"
            data-active={risk === value}
            onClick={() => setRisk(value)}
          >
            {value === 'all' ? '全部风险' : RISK_META[value].label}
            {value !== 'all' && <b>{riskCounts[value]}</b>}
          </button>
        ))}
        <label className="table-search">
          <Icon name="search" size={12} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="搜索工具 / 能力 / 说明" aria-label="搜索 Agent 工具" />
        </label>
      </div>

      <div className="ability-note">
        <span><Icon name="alert" size={12} /> 写操作与高风险工具默认停在人工审批；这里只展示真实工具目录，不伪造“已启用”。</span>
        <button className="btn btn--sm" onClick={() => setNav('studio')}>在工坊配置工具 <Icon name="arrow" size={11} /></button>
      </div>

      {toolsLoading && (
        <div className="panel card"><div className="panel-sub">正在读取运行层 /api/agent/tools…</div></div>
      )}
      {!toolsLoading && toolsError && (
        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">工具目录不可达</div>
              <div className="panel-sub">{toolsError}。没有本地假数据兜底，启动运行层后这里会自动出现真实工具。</div>
            </div>
          </div>
        </div>
      )}
      {!toolsLoading && !toolsError && groupedTools.length === 0 && (
        <div className="panel card"><div className="panel-sub">没有匹配的工具，换个关键词或切回「全部风险」。</div></div>
      )}

      {groupedTools.map((group) => (
        <section className="ability-group" key={group.role}>
          <div className="ability-group-head">
            <div>
              <b>{group.label}</b>
              <span>{group.desc}</span>
            </div>
            <span className="chip chip--soft">{group.tools.length} 个工具</span>
          </div>
          <div className="ability-tool-grid">
            {group.tools.map((tool) => {
              const chips = parameterChips(tool)
              const required = chips.filter((c) => c.required).length
              return (
                <div className="ability-tool card" key={tool.name}>
                  <div className="ability-tool-head">
                    <div>
                      <b>{tool.label}</b>
                      <code>{tool.name}</code>
                    </div>
                    <span className="ability-risk" data-risk={tool.risk}>{RISK_META[tool.risk]?.label || tool.risk}</span>
                  </div>
                  <div className="ability-tool-desc">{tool.description}</div>
                  <div className="ability-tool-params">
                    {chips.length ? chips.map((chip) => (
                      <span key={chip.key} className="ability-param" data-required={chip.required}>
                        {chip.key}<i>{chip.type}</i>{chip.required ? '*' : ''}
                        {chip.enum.length ? <em>{chip.enum.slice(0, 3).join(' / ')}</em> : null}
                      </span>
                    )) : <span className="ability-param ability-param--empty">无必填参数</span>}
                  </div>
                  <div className="ability-tool-foot">
                    <span>{required ? `${required} 个必填` : '无必填'} · {RISK_META[tool.risk]?.desc}</span>
                    <button className="btn btn--sm" onClick={() => trialTool(tool)}>
                      <Icon name="send" size={11} />
                      让 Agent 试用
                    </button>
                  </div>
                </div>
              )
            })}
          </div>
        </section>
      ))}
    </div>
  )
}
