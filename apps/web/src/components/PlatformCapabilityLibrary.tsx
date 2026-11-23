import { useMemo, useState } from 'react'
import { Icon } from './Icon'
import {
  CAPABILITY_STATUS_TEXT,
  capabilityGroups,
  capabilityKindText,
  capabilityPlatform,
  capabilityStats,
  capabilitiesFor,
  readinessWithAdapter,
  searchCapabilities,
} from '../platformCapabilities'
import type { AdapterInstance, BotProfile, Platform } from '../types'
import type { PlatformCapability } from '../platformCapabilities'

const KIND_TONE: Record<string, string> = { api: 'pass', event: 'wait', adapter: 'run', intent: 'wait' }
const RISK_TEXT: Record<string, string> = { read: '只读', write: '写操作', auth: '鉴权', connect: '连接' }

function CapabilityCard({
  cap,
  profile,
  adapter,
  open,
  onToggle,
}: {
  cap: PlatformCapability
  profile?: BotProfile | null
  adapter?: AdapterInstance | null
  open: boolean
  onToggle: () => void
}) {
  const readiness = readinessWithAdapter(cap, profile, adapter)
  return (
    <div className="cap-card" data-open={open}>
      <button type="button" className="cap-card-main" onClick={onToggle}>
        <span className="cap-kind" data-tone={KIND_TONE[cap.kind] || 'wait'}>{capabilityKindText(cap.kind)}</span>
        <span className="cap-card-copy">
          <span className="cap-card-title">
            <b>{cap.name}</b>
            <span className="cap-risk" data-risk={cap.risk}>{RISK_TEXT[cap.risk] || cap.risk}</span>
            {(profile || adapter) && <span className="cap-ready" data-status={readiness.status}>{CAPABILITY_STATUS_TEXT[readiness.status]}</span>}
          </span>
          <code>{cap.method} {cap.path}</code>
          <small>{cap.summary}</small>
        </span>
        <Icon name="chevron" size={12} />
      </button>
      {open && (
        <div className="cap-card-detail">
          <div className="cap-detail-grid">
            <div><span>鉴权</span><b>{cap.auth}</b></div>
            <div><span>接入模式</span><b>{cap.modeIds.join(' / ')}</b></div>
            <div><span>凭据字段</span><b>{cap.credentialFields.join(' / ') || '无需凭据'}</b></div>
            <div><span>路径参数</span><b>{cap.params.length ? cap.params.join(' / ') : '无'}</b></div>
          </div>
          <p className="cap-adapter">{cap.adapter}</p>
          {profile && readiness.missing.length > 0 && (
            <div className="cap-missing">
              <Icon name="alert" size={12} />
              <span>还缺：{readiness.missing.join('、')}{readiness.envHints.length ? ` · 环境变量 ${readiness.envHints.join(' / ')}` : ''}</span>
            </div>
          )}
          <div className="cap-detail-foot">
            <a href={cap.docsUrl} target="_blank" rel="noreferrer">官方文档 <Icon name="arrow" size={11} /></a>
            <span className="mono">{cap.id}</span>
          </div>
        </div>
      )}
    </div>
  )
}

export function PlatformCapabilityLibrary({
  platform,
  profile,
  adapter,
  modeId,
  compact = false,
  onAskAgent,
}: {
  platform: Platform
  profile?: BotProfile | null
  adapter?: AdapterInstance | null
  modeId?: string
  compact?: boolean
  onAskAgent?: (prompt: string) => void
}) {
  const [group, setGroup] = useState('全部')
  const [kind, setKind] = useState('全部')
  const [query, setQuery] = useState('')
  const [expanded, setExpanded] = useState(!compact)
  const [openId, setOpenId] = useState('')

  const catalog = capabilityPlatform(platform)
  const stats = capabilityStats(platform)
  const groups = useMemo(() => capabilityGroups(platform), [platform])
  const list = useMemo(() => {
    let items = [...capabilitiesFor(platform)].sort((a, b) => Number(b.modeIds.includes(modeId || '')) - Number(a.modeIds.includes(modeId || '')))
    if (group !== '全部') items = items.filter((c) => c.group === group)
    if (kind !== '全部') items = items.filter((c) => c.kind === kind)
    if (query.trim()) {
      items = searchCapabilities({
        platform,
        keyword: query,
        group: group === '全部' ? '' : group,
        kind: kind === '全部' ? '' : kind,
        limit: 200,
      })
    }
    return items
  }, [platform, modeId, group, kind, query])

  const limit = compact && !expanded ? 6 : expanded ? 200 : 10
  const visible = list.slice(0, limit)
  const hasMore = list.length > visible.length

  const askAgent = () => {
    if (!onAskAgent) return
    const target = list.find((x) => x.kind === 'api') || list[0]
    onAskAgent(
      `检索 ${catalog.label} 官方能力库${target ? `，针对「${target.name}」` : ''}生成接入计划：说明凭据、环境变量、事件订阅、适配器文件、干跑请求和验收步骤。`,
    )
  }

  return (
    <div className="platform-lib" data-compact={compact} data-kind={catalog.kind || 'social'}>
      <div className="platform-lib-head">
        <div>
          <div className="platform-lib-title">
            <Icon name="platforms" size={14} />
            <b>官方能力库</b>
            <span className="chip">{stats.total} 项</span>
            {!compact && <span className="chip chip--soft">{catalog.label}</span>}
          </div>
          <p>
            来自官方文档的 {stats.api} 个 API、{stats.event + stats.intent} 个事件
            {stats.adapter ? `、${stats.adapter} 个适配器动作` : ''}；Agent 可直接检索并生成接入计划。
          </p>
        </div>
        <div className="platform-lib-actions">
          {onAskAgent && (
            <button type="button" className="btn btn--sm" onClick={askAgent}>
              <Icon name="sparkle" size={12} /> 交给 Agent 做接入
            </button>
          )}
          {compact && <button type="button" className="btn btn--sm" onClick={() => setExpanded((v) => !v)}>{expanded ? '收起' : `展开 ${stats.total} 项`}</button>}
        </div>
      </div>

      {(expanded || !compact) && (
        <>
          <div className="platform-lib-toolbar">
            <div className="cap-group-tabs">
              <button type="button" data-active={group === '全部'} onClick={() => setGroup('全部')}>全部 <span>{stats.total}</span></button>
              {groups.map((g) => (
                <button type="button" key={g.name} data-active={group === g.name} onClick={() => setGroup(g.name)}>
                  {g.name} <span>{g.total}</span>
                </button>
              ))}
            </div>
            <div className="cap-lib-filters">
              <div className="cap-search">
                <Icon name="search" size={12} />
                <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="搜接口、事件、路径…" />
              </div>
              <select value={kind} onChange={(e) => setKind(e.target.value)}>
                <option>全部</option>
                <option value="api">API</option>
                <option value="event">事件</option>
                <option value="adapter">适配器</option>
              </select>
            </div>
          </div>

          <div className="cap-list">
            {visible.map((cap) => (
              <CapabilityCard
                key={cap.id}
                cap={cap}
                profile={profile}
                adapter={adapter}
                open={openId === cap.id}
                onToggle={() => setOpenId((id) => (id === cap.id ? '' : cap.id))}
              />
            ))}
            {!visible.length && <div className="cap-empty">没有匹配的能力；换一个关键词或分组。</div>}
          </div>

          {hasMore && (
            <button type="button" className="cap-more" onClick={() => setExpanded(true)}>
              还有 {list.length - visible.length} 项，展开全部 <Icon name="chevron" size={11} />
            </button>
          )}
          {!hasMore && expanded && list.length > 10 && (
            <div className="cap-lib-foot">
              共 {list.length} 项 · 官方文档核对时间 {catalog.capabilities.find((c) => c.verified)?.id ? '已抽检' : '2026-11'} · 真实调用需要平台凭据
            </div>
          )}
        </>
      )}

      {!expanded && compact && (
        <div className="cap-compact-note">
          当前只显示当前接入模式的前 6 项；展开后可按 API / 事件 / 适配器筛选。
        </div>
      )}
    </div>
  )
}
