import { useEffect, useMemo, useState } from 'react'
import { Icon } from '../components/Icon'
import { defaultBotProfile } from '../botProfiles'
import { roleCategories, roleLibrary, type RoleCard } from '../roleLibrary'
import { useStore } from '../store'

const ALL = '全部'

function copyText(text: string) {
  if (navigator.clipboard?.writeText) return navigator.clipboard.writeText(text)
  const area = document.createElement('textarea')
  area.value = text
  area.style.position = 'fixed'
  area.style.opacity = '0'
  document.body.appendChild(area)
  area.select()
  document.execCommand('copy')
  document.body.removeChild(area)
  return Promise.resolve()
}

export function Roles() {
  const bots = useStore((s) => s.bots)
  const updateBot = useStore((s) => s.updateBot)
  const notify = useStore((s) => s.notify)
  const [category, setCategory] = useState<string>(ALL)
  const [query, setQuery] = useState('')
  const [selectedId, setSelectedId] = useState<string>('')
  const [targetBot, setTargetBot] = useState('')
  const [applying, setApplying] = useState(false)

  useEffect(() => {
    if (!targetBot && bots[0]) setTargetBot(bots[0].id)
    if (targetBot && !bots.some((bot) => bot.id === targetBot)) setTargetBot(bots[0]?.id || '')
  }, [bots, targetBot])

  const selected = selectedId ? roleLibrary.find((role) => role.id === selectedId) : undefined

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    return roleLibrary.filter((role) => {
      if (category !== ALL && role.category !== category) return false
      if (!q) return true
      return `${role.name} ${role.title} ${role.summary} ${role.persona.tags.join(' ')} ${role.channels.join(' ')}`
        .toLowerCase()
        .includes(q)
    })
  }, [category, query])

  const usageOf = (role: RoleCard) =>
    bots.filter((bot) => bot.profile?.persona.role === role.persona.role || bot.role === role.persona.role).length

  const applyRole = async (role: RoleCard) => {
    const bot = bots.find((item) => item.id === targetBot)
    if (!bot) {
      notify('先选择一个 Bot 实例，再套用角色')
      return
    }
    setApplying(true)
    const base = bot.profile || defaultBotProfile(bot.platform, { name: bot.name, role: bot.role || '' })
    const profile = { ...base, persona: { ...base.persona, ...role.persona } }
    const ok = await updateBot(bot.id, {
      role: role.persona.role,
      tone: role.persona.tone,
      tags: role.persona.tags,
      profile,
    })
    setApplying(false)
    if (ok) notify(`已把「${role.title}」的人设套用到 ${bot.name}；模型、知识和工具保持不变`)
  }

  const copyPrompt = (role: RoleCard) => {
    copyText(role.persona.systemPrompt)
      .then(() => notify(`已复制「${role.title}」的系统提示词`))
      .catch(() => notify('复制失败，请手动选择提示词'))
  }

  return (
    <div className="content-inner roles-page">
      <section className="roles-hero card">
        <div className="roles-hero-main">
          <div className="roles-kicker"><Icon name="bot" size={13} /> 人设资产</div>
          <h2>角色库</h2>
          <p>
            这里存的不是一组建好的 Bot，而是可复用的人设：身份、语气、职责、边界和系统提示词。
            选一个角色套到已有实例，模型、知识与工具仍按原配置保留。
          </p>
        </div>
        <div className="roles-hero-stats">
          <div><b>{roleLibrary.length}</b><span>个角色模板</span></div>
          <div><b>{roleCategories.length}</b><span>个使用场景</span></div>
          <div><b>{bots.length}</b><span>个可套用实例</span></div>
        </div>
      </section>

      <div className="toolbar toolbar--wrap roles-toolbar">
        <div className="cap-group-tabs ability-tabs">
          <button type="button" data-active={category === ALL} onClick={() => setCategory(ALL)}>
            全部 <span>{roleLibrary.length}</span>
          </button>
          {roleCategories.map((item) => {
            const count = roleLibrary.filter((role) => role.category === item).length
            return (
              <button key={item} type="button" data-active={category === item} onClick={() => setCategory(item)}>
                {item} <span>{count}</span>
              </button>
            )
          })}
        </div>
        <div className="spacer" />
        <label className="table-search">
          <Icon name="search" size={12} />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索角色 / 语气 / 渠道"
            aria-label="搜索角色库"
          />
        </label>
      </div>

      {selected && (
        <section className="role-sheet card">
          <div className="role-sheet-head">
            <div className="role-avatar" style={{ background: selected.color }}>{selected.name.slice(0, 1)}</div>
            <div className="role-sheet-title">
              <div className="role-sheet-line">
                <b>{selected.title}</b>
                <span className="role-tag">{selected.category}</span>
                <span className="role-version">{selected.version}</span>
              </div>
              <small>{selected.name} · {selected.persona.tone} · {selected.channels.join(' / ')}</small>
            </div>
            <button type="button" className="icon-btn" onClick={() => setSelectedId('')} aria-label="收起角色卡">
              <Icon name="x" size={13} />
            </button>
          </div>

          <div className="role-sheet-body">
            <div className="role-sheet-col">
              <div className="role-section">
                <h3>职责</h3>
                <ul>{selected.duties.map((item) => <li key={item}>{item}</li>)}</ul>
              </div>
              <div className="role-section">
                <h3>边界</h3>
                <ul className="role-boundaries">{selected.boundaries.map((item) => <li key={item}>{item}</li>)}</ul>
              </div>
              <div className="role-resource-row">
                <span><Icon name="extensions" size={11} /> {selected.defaultKnowledge}</span>
                <span><Icon name="terminal" size={11} /> {selected.defaultTools.join(' · ')}</span>
              </div>
            </div>

            <div className="role-sheet-col role-sheet-col--prompt">
              <div className="role-section">
                <h3>系统提示词</h3>
                <pre className="role-prompt">{selected.persona.systemPrompt}</pre>
              </div>
              <div className="role-quick-lines">
                <span><b>欢迎语</b>{selected.persona.welcome}</span>
                <span><b>兜底</b>{selected.persona.fallback}</span>
                <span><b>转人工</b>{selected.persona.handoff}</span>
              </div>
            </div>
          </div>

          <div className="role-sheet-foot">
            <div className="role-apply">
              <label>
                <span>套用到</span>
                <select value={targetBot} onChange={(event) => setTargetBot(event.target.value)} disabled={!bots.length}>
                  {bots.length === 0 && <option value="">还没有 Bot 实例</option>}
                  {bots.map((bot) => <option key={bot.id} value={bot.id}>{bot.name} · {bot.id}</option>)}
                </select>
              </label>
              <button
                type="button"
                className="btn btn--sm btn--primary"
                onClick={() => applyRole(selected)}
                disabled={!bots.length || applying}
              >
                <Icon name="check" size={12} />
                {applying ? '正在套用…' : '套用人设'}
              </button>
            </div>
            <span className="role-foot-note">只替换人设字段；模型、知识库、工具、渠道与运行状态不变。</span>
            <div className="spacer" />
            <button type="button" className="btn btn--sm" onClick={() => copyPrompt(selected)}>
              <Icon name="copy" size={12} />
              复制提示词
            </button>
            <span className="role-usage">当前 {usageOf(selected)} 个实例在用</span>
          </div>
        </section>
      )}

      <div className="role-grid">
        {visible.map((role) => {
          const usage = usageOf(role)
          return (
            <article
              key={role.id}
              className="role-card card"
              data-active={selectedId === role.id}
              tabIndex={0}
              role="button"
              onClick={() => setSelectedId(role.id)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' || event.key === ' ') {
                  event.preventDefault()
                  setSelectedId(role.id)
                }
              }}
            >
              <div className="role-card-head">
                <div className="role-avatar role-avatar--sm" style={{ background: role.color }}>{role.name.slice(0, 1)}</div>
                <div>
                  <b>{role.title}</b>
                  <small>{role.name} · {role.category}</small>
                </div>
                <span className="role-version">{role.version}</span>
              </div>
              <p className="role-summary">{role.summary}</p>
              <div className="role-chips">
                {role.persona.tags.slice(0, 3).map((tag) => <span key={tag}>{tag}</span>)}
              </div>
              <div className="role-card-foot">
                <span>{role.channels.join(' / ')}</span>
                <span>{usage > 0 ? `${usage} 个实例在用` : '尚未套用'}</span>
                <span className="role-open">打开角色卡 <Icon name="chevron" size={10} /></span>
              </div>
            </article>
          )
        })}
      </div>

      {visible.length === 0 && (
        <div className="panel card"><div className="panel-sub">没有匹配的角色，换个关键词或切回「全部」。</div></div>
      )}

      <div className="roles-note">
        <Icon name="alert" size={12} />
        <span>角色只定义“怎么说话、负责什么、什么不做”；知识、工具和渠道仍要在 Bot 配置里单独绑定。套用不会重启实例。</span>
      </div>
    </div>
  )
}
