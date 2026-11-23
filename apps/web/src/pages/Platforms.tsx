import { useMemo, useState } from 'react'
import { Icon } from '../components/Icon'
import { AdapterActionPanel } from '../components/AdapterActionPanel'
import { platformMeta, PLATFORM_GROUP, PLATFORM_GROUP_META } from '../data'
import { useStore } from '../store'
import { ADAPTER_STATE_TEXT } from '../platformCapabilities'
import type {
  AdapterControlAction,
  AdapterInstance,
  AdapterState,
  LandscapePlatform,
  LandscapeStatus,
  PlatformGroup,
} from '../types'

const STATE_TONE: Record<AdapterState, 'ok' | 'run' | 'warn' | 'danger' | 'faint'> = {
  connected: 'ok',
  connecting: 'run',
  ready: 'run',
  reconnecting: 'warn',
  credentials_missing: 'warn',
  not_configured: 'warn',
  error: 'danger',
  stopped: 'faint',
  not_implemented: 'danger',
}

const ACTION_LABEL: Record<AdapterControlAction, string> = {
  start: '启动',
  stop: '停止',
  restart: '重启',
}

type AdapterFilter = 'all' | 'connected' | 'attention' | 'idle'
const ATTENTION_STATES: AdapterState[] = ['error', 'reconnecting', 'credentials_missing', 'not_configured']
const IDLE_STATES: AdapterState[] = ['stopped', 'ready', 'not_implemented']
const STATE_SORT: Record<AdapterState, number> = {
  error: 0,
  reconnecting: 1,
  credentials_missing: 2,
  not_configured: 3,
  connecting: 4,
  connected: 5,
  ready: 6,
  stopped: 7,
  not_implemented: 8,
}

/** 版图四态：已实现 / 仅目录 / 需资质或公网回调 / 无官方 Bot API */
const LANDSCAPE_STATUS_META: Record<LandscapeStatus, { label: string; tone: 'ok' | 'faint' | 'warn' | 'danger' }> = {
  implemented: { label: '已实现', tone: 'ok' },
  planned: { label: '仅目录', tone: 'faint' },
  gated: { label: '需资质或公网回调', tone: 'warn' },
  no_api: { label: '无官方 Bot API', tone: 'danger' },
}

function countStatuses(platforms: LandscapePlatform[]) {
  const counts: Record<LandscapeStatus, number> = { implemented: 0, planned: 0, gated: 0, no_api: 0 }
  for (const p of platforms) counts[p.status] += 1
  return counts
}

function canStart(a: AdapterInstance) {
  return a.implemented !== false && !['connected', 'connecting', 'reconnecting'].includes(a.state)
}
function canStop(a: AdapterInstance) {
  return a.implemented !== false && !['stopped', 'not_configured', 'credentials_missing', 'not_implemented'].includes(a.state)
}
function canRestart(a: AdapterInstance) {
  return a.implemented !== false && a.state !== 'not_implemented'
}

function AdapterCard({
  adapter,
  busy,
  onControl,
}: {
  adapter: AdapterInstance
  busy: AdapterControlAction | null
  onControl: (botId: string, action: AdapterControlAction) => void
}) {
  const meta = platformMeta[adapter.platform]
  const counters = adapter.counters || { received: 0, delivered: 0, deduped: 0, failed: 0, reconnects: 0 }
  const tone = STATE_TONE[adapter.state] || 'faint'
  const running = ['connected', 'connecting', 'reconnecting', 'ready'].includes(adapter.state)
  const reasonText = adapter.state === 'connected' ? adapter.reason || '链路正常' : adapter.lastError?.message || adapter.reason || '—'
  const isGame = adapter.platform === 'minecraft' || (adapter.actions || []).length > 0

  return (
    <div className="platform-card card">
      <div className="platform-card-top">
        <span className="platform-badge" style={meta ? { background: meta.color } : undefined}>
          {meta?.short || adapter.platform}
        </span>
        <div style={{ minWidth: 0 }}>
          <div className="platform-name">{adapter.label || adapter.adapterId || adapter.botId}</div>
          <div className="panel-sub">{adapter.mode || '未选择接入模式'} · <span className="mono">{adapter.botId}</span></div>
        </div>
        <span className="adapter-badge" data-tone={tone} data-state={adapter.state} style={{ marginLeft: 'auto' }}>
          <span className={`dot dot--${running ? 'online' : 'offline'}`} />
          {ADAPTER_STATE_TEXT[adapter.state] || adapter.state}
        </span>
      </div>

      <div className="platform-meta">
        <div className="meta-item">
          <span>接入端点</span>
          <b className="meta-note">{adapter.endpoint || '—'}</b>
        </div>
        {adapter.platform === 'minecraft' && (
          <div className="meta-item">
            <span>接入方式</span>
            <b className="meta-note">Mineflayer 客户端 + RCON 出站</b>
          </div>
        )}
        <div className="meta-item">
          <span>状态原因</span>
          <b className="meta-note">{reasonText}</b>
        </div>
        <div className="meta-item">
          <span>订阅事件</span>
          <b>{(adapter.subscribedEvents || []).length} 个</b>
        </div>
        <div className="meta-item">
          <span>计数</span>
          <b>收 {counters.received ?? 0} · 投递 {counters.delivered ?? 0} · 失败 {counters.failed ?? 0}</b>
        </div>
        <div className="meta-item">
          <span>最近错误</span>
          <b className="meta-note">{adapter.lastError ? `${adapter.lastError.message}${adapter.lastError.at ? `（${adapter.lastError.at}）` : ''}` : '无'}</b>
        </div>
      </div>

      <div className="platform-card-foot">
        <button className="btn btn--sm" disabled={!canStart(adapter) || busy !== null} onClick={() => onControl(adapter.botId, 'start')}>
          <Icon name="play" size={12} />
          {busy === 'start' ? '启动中…' : ACTION_LABEL.start}
        </button>
        <button className="btn btn--sm" disabled={!canStop(adapter) || busy !== null} onClick={() => onControl(adapter.botId, 'stop')}>
          <Icon name="pause" size={12} />
          {busy === 'stop' ? '停止中…' : ACTION_LABEL.stop}
        </button>
        <button className="btn btn--sm" disabled={!canRestart(adapter) || busy !== null} onClick={() => onControl(adapter.botId, 'restart')}>
          <Icon name="refresh" size={12} />
          {busy === 'restart' ? '重启中…' : ACTION_LABEL.restart}
        </button>
      </div>

      {isGame && <AdapterActionPanel adapter={adapter} />}
    </div>
  )
}

function LandscapeRow({ item }: { item: LandscapePlatform }) {
  const status = LANDSCAPE_STATUS_META[item.status] || LANDSCAPE_STATUS_META.planned
  const meta = item.platform ? platformMeta[item.platform] : undefined
  return (
    <div className="landscape-row">
      <div className="landscape-cell landscape-cell--platform">
        <span className="platform-badge platform-badge--sm" style={meta ? { background: meta.color } : undefined}>
          {meta?.short || item.id.slice(0, 2).toUpperCase()}
        </span>
        <div>
          <b>{item.label}</b>
          <small>{item.platform || '候选平台'}</small>
        </div>
      </div>
      <div className="landscape-cell">
        <span className="adapter-badge" data-tone={status.tone} data-status={item.status}>
          {status.label}
        </span>
      </div>
      <div className="landscape-cell landscape-cell--modes">
        {item.modes.length ? item.modes.join(' / ') : '—'}
      </div>
      <div className="landscape-cell landscape-cell--req">{item.requirement || '—'}</div>
      <div className="landscape-cell landscape-cell--note">{item.note || '—'}</div>
      <div className="landscape-cell landscape-cell--docs">
        <div className="landscape-links">
          {item.applyUrl ? (
            <a href={item.applyUrl} target="_blank" rel="noreferrer">
              {item.applyLabel || '开放平台'} <Icon name="arrow" size={11} />
            </a>
          ) : null}
          {item.docsUrl ? (
            <a href={item.docsUrl} target="_blank" rel="noreferrer">
              官方文档 <Icon name="arrow" size={11} />
            </a>
          ) : null}
          {!item.applyUrl && !item.docsUrl ? '—' : null}
        </div>
      </div>
    </div>
  )
}

export function Platforms() {
  const adapters = useStore((s) => s.adapters)
  const adaptersStale = useStore((s) => s.adaptersStale)
  const adaptersReachable = useStore((s) => s.adaptersReachable)
  const adaptersError = useStore((s) => s.adaptersError)
  const controlAdapter = useStore((s) => s.controlAdapter)
  const notify = useStore((s) => s.notify)
  const landscape = useStore((s) => s.landscape)
  const landscapeState = useStore((s) => s.landscapeState)
  const landscapeError = useStore((s) => s.landscapeError)
  const [busyByBot, setBusyByBot] = useState<Record<string, AdapterControlAction>>({})
  const [group, setGroup] = useState<PlatformGroup>('domestic')
  const [landscapeOpen, setLandscapeOpen] = useState(true)
  const [adapterQuery, setAdapterQuery] = useState('')
  const [adapterFilter, setAdapterFilter] = useState<AdapterFilter>('all')

  const connected = adapters.filter((a) => a.state === 'connected').length
  const unreachable = adaptersReachable === false
  const checking = adaptersReachable === null
  const busy = (botId: string) => busyByBot[botId] || null

  const instancesByGroup = PLATFORM_GROUP_META.map((g) => ({
    ...g,
    instances: adapters.filter((a) => PLATFORM_GROUP[a.platform] === g.id),
  }))
  const groupInstances = instancesByGroup.find((g) => g.id === group)?.instances || []
  const groupCounts = {
    all: groupInstances.length,
    connected: groupInstances.filter((a) => a.state === 'connected').length,
    attention: groupInstances.filter((a) => ATTENTION_STATES.includes(a.state)).length,
    idle: groupInstances.filter((a) => IDLE_STATES.includes(a.state)).length,
  }
  const activeInstances = useMemo(() => {
    const q = adapterQuery.trim().toLowerCase()
    return groupInstances
      .filter((a) => {
        if (adapterFilter === 'connected' && a.state !== 'connected') return false
        if (adapterFilter === 'attention' && !ATTENTION_STATES.includes(a.state)) return false
        if (adapterFilter === 'idle' && !IDLE_STATES.includes(a.state)) return false
        if (!q) return true
        return `${a.botId} ${a.label} ${a.mode} ${a.platform} ${a.adapterId}`.toLowerCase().includes(q)
      })
      .sort((a, b) => (STATE_SORT[a.state] ?? 99) - (STATE_SORT[b.state] ?? 99))
  }, [groupInstances, adapterQuery, adapterFilter])

  const filterDirty = adapterQuery.trim().length > 0 || adapterFilter !== 'all'

  const landscapeGroups = landscape?.groups || []
  const landscapeByGroup = (id: PlatformGroup) => landscapeGroups.filter((g) => g.id === id)
  const landscapeTotals = landscapeGroups.flatMap((g) => g.platforms)
  const totalCounts = countStatuses(landscapeTotals)

  const onControl = async (botId: string, action: AdapterControlAction) => {
    setBusyByBot((prev) => ({ ...prev, [botId]: action }))
    const res = await controlAdapter(botId, action)
    setBusyByBot((prev) => {
      const next = { ...prev }
      delete next[botId]
      return next
    })
    if (res.ok) notify(`适配器 ${botId} 已${ACTION_LABEL[action]}，状态以运行层刷新为准`)
    else notify(res.error || '适配器操作失败')
  }

  return (
    <div className="content-inner">
      <div className="toolbar">
        <div className="cap-group-tabs platform-group-tabs">
          {instancesByGroup.map((g) => (
            <button key={g.id} type="button" data-active={group === g.id} onClick={() => setGroup(g.id)}>
              {g.label} <span>{g.instances.length} 实例</span>
            </button>
          ))}
        </div>
        <div className="spacer" />
        {adaptersStale && <span className="chip chip--soft">状态可能过期</span>}
        <span className="chip">{connected} 个已连接</span>
      </div>

      <div className="toolbar toolbar--wrap platform-filterbar">
        <label className="table-search platform-search">
          <Icon name="search" size={12} />
          <input
            value={adapterQuery}
            onChange={(e) => setAdapterQuery(e.target.value)}
            placeholder="搜索实例 / 模式 / 平台标识"
            aria-label="搜索实例"
          />
        </label>
        {([
          ['all', '全部', groupCounts.all],
          ['attention', '需处理', groupCounts.attention],
          ['connected', '已连接', groupCounts.connected],
          ['idle', '待启动', groupCounts.idle],
        ] as const).map(([value, label, count]) => (
          <button
            key={value}
            type="button"
            className="filter"
            data-active={adapterFilter === value}
            onClick={() => setAdapterFilter(value)}
          >
            {label} <b>{count}</b>
          </button>
        ))}
        <div className="spacer" />
        <span className="platform-sort-note"><Icon name="alert" size={11} /> 异常与待处理实例排在前面</span>
        {filterDirty && (
          <button className="btn btn--sm" onClick={() => { setAdapterQuery(''); setAdapterFilter('all') }}>
            <Icon name="x" size={11} />
            清空筛选
          </button>
        )}
      </div>

      {unreachable && (
        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">运行层未连接</div>
              <div className="panel-sub">适配器状态来自运行层 /api/adapters；{adaptersError || '当前拉取失败'}，启动运行层后会自动刷新，这里不展示本地假连接。</div>
            </div>
          </div>
        </div>
      )}

      {checking && (
        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">正在连接运行层</div>
              <div className="panel-sub">首次拉取适配器状态中，完成后自动刷新。</div>
            </div>
          </div>
        </div>
      )}

      {!unreachable && !checking && groupInstances.length === 0 && (
        <div className="panel card">
          <div className="panel-head">
            <div>
              <div className="panel-title">该分组没有适配器实例</div>
              <div className="panel-sub">运行层已响应，但当前分组（{PLATFORM_GROUP_META.find((g) => g.id === group)?.label}）还没有登记任何平台适配器；创建 Bot 并选择接入模式后会出现在这里。</div>
            </div>
          </div>
        </div>
      )}

      {!unreachable && !checking && groupInstances.length > 0 && activeInstances.length === 0 && (
        <div className="panel card platform-empty">
          <div className="panel-head">
            <div>
              <div className="panel-title">筛选后没有匹配的实例</div>
              <div className="panel-sub">该分组共 {groupInstances.length} 个实例，当前条件下没有命中。换个状态或清空搜索词。</div>
            </div>
            <button className="btn btn--sm" onClick={() => { setAdapterQuery(''); setAdapterFilter('all') }}>清空筛选</button>
          </div>
        </div>
      )}

      <div className="platform-grid">
        {activeInstances.map((adapter) => (
          <AdapterCard key={adapter.botId} adapter={adapter} busy={busy(adapter.botId)} onControl={onControl} />
        ))}
      </div>

      <div className="panel card landscape-panel">
        <button type="button" className="landscape-toggle" onClick={() => setLandscapeOpen((v) => !v)}>
          <Icon name="chevron" size={12} className={landscapeOpen ? 'rotate-90' : ''} />
          <div>
            <div className="panel-title">平台版图</div>
            <div className="panel-sub">候选平台事实清单，按国内 / 国外 / 游戏分组；版图讲平台覆盖，不等于本机已运行实例。</div>
          </div>
          <div className="spacer" />
          {landscapeState === 'ready' && (
            <span className="landscape-totals">
              <span className="chip chip--soft">已实现 {totalCounts.implemented}</span>
              <span className="chip chip--soft">仅目录 {totalCounts.planned}</span>
              <span className="chip chip--soft">需资质 {totalCounts.gated}</span>
              <span className="chip chip--soft">无官方 API {totalCounts.no_api}</span>
            </span>
          )}
        </button>

        {landscapeOpen && (
          <div className="landscape-body">
            {landscapeState === 'missing' && (
              <div className="landscape-missing">
                <Icon name="alert" size={14} />
                <div>
                  <b>版图数据缺失（runtime/platform-landscape.json 未生成）</b>
                  <div className="panel-sub">{landscapeError || '运行层尚未暴露 GET /api/platforms/landscape；在此之前不展示候选平台，也不把任何平台标记为已接入。'}</div>
                </div>
              </div>
            )}

            {landscapeState === 'ready' && landscapeGroups.length === 0 && (
              <div className="landscape-missing">
                <div className="panel-sub">版图已响应，但分组为空。</div>
              </div>
            )}

            {landscapeState === 'ready' &&
              PLATFORM_GROUP_META.map((g) => {
                const groups = landscapeByGroup(g.id)
                const platforms = groups.flatMap((x) => x.platforms)
                const counts = countStatuses(platforms)
                return (
                  <div className="landscape-group" key={g.id}>
                    <div className="landscape-group-head">
                      <b>{g.label}</b>
                      <span className="panel-sub">{platforms.length} 个候选</span>
                      <span className="landscape-group-counts">
                        <span>已实现 {counts.implemented}</span>
                        <span>仅目录 {counts.planned}</span>
                        <span>需资质 {counts.gated}</span>
                        <span>无官方 API {counts.no_api}</span>
                      </span>
                    </div>
                    {platforms.length === 0 ? (
                      <div className="panel-sub landscape-group-empty">该分组暂无版图条目。</div>
                    ) : (
                      <div className="landscape-table">
                        <div className="landscape-row landscape-row--head">
                          <div className="landscape-cell">平台</div>
                          <div className="landscape-cell">状态</div>
                          <div className="landscape-cell">模式</div>
                          <div className="landscape-cell">要求</div>
                          <div className="landscape-cell">说明</div>
                          <div className="landscape-cell">跳转</div>
                        </div>
                        {platforms.map((p) => (
                          <LandscapeRow key={p.id || `${g.id}-${p.platform}`} item={p} />
                        ))}
                      </div>
                    )}
                  </div>
                )
              })}
          </div>
        )}
      </div>
    </div>
  )
}
