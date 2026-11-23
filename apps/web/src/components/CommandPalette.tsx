import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from './Icon'
import { platformMeta } from '../data'
import { STUDIO_STATUS, templateOf } from '../studioData'
import { useStore } from '../store'
import type { NavKey, StudioTemplateId } from '../types'

type Group = '快捷操作' | '页面' | '实例' | '工坊项目' | '模板'
interface Entry {
  key: string
  group: Group
  label: string
  meta: string
  icon: string
  run: () => void
}

const pageEntries: { key: NavKey; label: string; icon: string; meta: string }[] = [
  { key: 'overview', label: '启动台', icon: 'terminal', meta: '启动、停止与接管 Bot 实例' },
  { key: 'bots', label: 'Bot 实例', icon: 'bot', meta: '进程、端口、启停与健康状态' },
  { key: 'inspection', label: '运行巡检', icon: 'alert', meta: '适配器、心跳、告警与恢复' },
  { key: 'studio', label: 'Bot 工坊首页', icon: 'sparkle', meta: '模板、项目与新建向导' },
  { key: 'logs', label: '运行日志', icon: 'logs', meta: '按级别、实例与关键词筛选' },
  { key: 'platforms', label: '平台接入', icon: 'platforms', meta: 'QQ、飞书、Discord、Telegram、企微' },
  { key: 'extensions', label: '能力与插件', icon: 'puzzle', meta: '插件开关、插件市场与隔离策略' },
  { key: 'settings', label: '设置', icon: 'settings', meta: '集群参数、凭据与运行策略' },
]

export function CommandPalette() {
  const open = useStore((s) => s.commandOpen)
  const setOpen = useStore((s) => s.setCommandOpen)
  const setNav = useStore((s) => s.setNav)
  const openBot = useStore((s) => s.openBot)
  const openStudioProject = useStore((s) => s.openStudioProject)
  const openNewProject = useStore((s) => s.openNewProject)
  const openCreate = useStore((s) => s.openCreate)
  const bots = useStore((s) => s.bots)
  const projects = useStore((s) => s.studioProjects)
  const nav = useStore((s) => s.nav)
  const isDev = nav === 'studio'
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)
  const listRef = useRef<HTMLDivElement>(null)

  const entries = useMemo<Entry[]>(() => {
    const switchMode = {
      key: isDev ? 'action-switch-run' : 'action-switch-dev',
      group: '快捷操作' as const,
      label: isDev ? '切换到启动台' : '切换到 Bot 工坊',
      meta: isDev ? '进入运行面，查看进程与运行日志' : '进入开发面，从模板开始造 Bot',
      icon: isDev ? 'terminal' : 'code',
      run: () => setNav(isDev ? 'overview' : 'studio'),
    }
    const actions = isDev
      ? [
          switchMode,
          { key: 'action-new-project', group: '快捷操作' as const, label: '新建 Bot 项目', meta: '打开四步向导，选模板并生成代码', icon: 'plus', run: () => openNewProject() },
        ]
      : [
          switchMode,
          { key: 'action-connect-bot', group: '快捷操作' as const, label: '接入一个 Bot 实例', meta: '登记平台、端口并拉起独立进程', icon: 'bot', run: () => openCreate() },
        ]
    const pages = pageEntries
      .filter((p) => (isDev ? p.key === 'studio' : p.key !== 'studio'))
      .map((p) => ({
        key: `page-${p.key}`,
        group: '页面' as const,
        label: p.label,
        meta: p.meta,
        icon: p.icon,
        run: () => setNav(p.key),
      }))
    const botEntries = isDev
      ? []
      : bots.map((b) => ({
          key: `bot-${b.id}`,
          group: '实例' as const,
          label: b.name,
          meta: `${platformMeta[b.platform].label} · ${b.id} · 端口 ${b.port}`,
          icon: 'bot',
          run: () => openBot(b.id),
        }))
    const projectEntries = isDev
      ? projects.map((p) => ({
          key: `studio-${p.id}`,
          group: '工坊项目' as const,
          label: p.name,
          meta: `${STUDIO_STATUS[p.status]} · v${p.version} · ${templateOf(p.template).name}`,
          icon: 'sparkle',
          run: () => openStudioProject(p.id),
        }))
      : []
    const templateEntries = isDev
      ? ['chat', 'agent', 'community', 'embedded', 'realtime', 'stream', 'node'].map((id) => {
          const t = templateOf(id as StudioTemplateId)
          return {
            key: `template-${id}`,
            group: '模板' as const,
            label: t.name,
            meta: `${t.lang === 'python' ? 'Python' : 'Node'} · ${t.bestFor}`,
            icon: 'code',
            run: () => openNewProject(id as StudioTemplateId),
          }
        })
      : []
    return [...actions, ...pages, ...botEntries, ...projectEntries, ...templateEntries]
  }, [bots, projects, setNav, openBot, openStudioProject, openNewProject, openCreate, isDev])

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return entries
    return entries.filter((e) => `${e.group} ${e.label} ${e.meta}`.toLowerCase().includes(q))
  }, [entries, query])

  useEffect(() => {
    if (!open) return
    setQuery('')
    setIndex(0)
    window.setTimeout(() => inputRef.current?.focus(), 20)
  }, [open])

  useEffect(() => {
    setIndex(0)
  }, [query])

  useEffect(() => {
    const item = listRef.current?.querySelector<HTMLElement>(`[data-cmd-index="${index}"]`)
    item?.scrollIntoView({ block: 'nearest' })
  }, [index])

  const close = () => setOpen(false)
  const runEntry = (entry?: Entry) => {
    if (!entry) return
    close()
    entry.run()
  }

  if (!open) return null

  const groups = Array.from(new Set(visible.map((v) => v.group)))
  let flatIndex = -1

  return (
    <div className="cmd-mask" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="cmd-panel card" role="dialog" aria-modal="true" aria-label="全局搜索">
        <div className="cmd-input">
          <Icon name="search" size={16} />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.preventDefault()
                close()
              } else if (e.key === 'ArrowDown') {
                e.preventDefault()
                setIndex((i) => Math.min(visible.length - 1, i + 1))
              } else if (e.key === 'ArrowUp') {
                e.preventDefault()
                setIndex((i) => Math.max(0, i - 1))
              } else if (e.key === 'Enter') {
                e.preventDefault()
                runEntry(visible[index])
              }
            }}
            placeholder={isDev ? '搜索项目、模板或开发页面…' : '搜索实例、日志或启动页面…'}
            aria-label={isDev ? '搜索项目、模板或开发页面' : '搜索实例、日志或启动页面'}
          />
          <button className="cmd-close" onClick={close} aria-label="关闭搜索">
            <Icon name="x" size={14} />
          </button>
        </div>

        <div className="cmd-list" ref={listRef}>
          {groups.map((group) => {
            const groupItems = visible.filter((v) => v.group === group)
            return (
              <div key={group} className="cmd-group">
                <div className="cmd-group-label">{group}</div>
                {groupItems.map((entry) => {
                  flatIndex += 1
                  const current = flatIndex
                  return (
                    <button
                      key={entry.key}
                      type="button"
                      className="cmd-item"
                      data-active={index === current}
                      data-cmd-index={current}
                      onMouseEnter={() => setIndex(current)}
                      onClick={() => runEntry(entry)}
                    >
                      <span className="cmd-item-icon"><Icon name={entry.icon} size={14} /></span>
                      <span className="cmd-item-main">
                        <b>{entry.label}</b>
                        <small>{entry.meta}</small>
                      </span>
                      <span className="cmd-enter">↵</span>
                    </button>
                  )
                })}
              </div>
            )
          })}
          {!visible.length && (
            <div className="cmd-empty">
              <Icon name="search" size={18} />
              <b>没有匹配结果</b>
              <span>{isDev ? '换个关键词，或搜「项目」「模板」「新建」。' : '换个关键词，或搜「实例」「日志」「设置」。'}</span>
            </div>
          )}
        </div>

        <div className="cmd-foot">
          <span><kbd>↑</kbd><kbd>↓</kbd> 选择</span>
          <span><kbd>↵</kbd> 打开</span>
          <span><kbd>esc</kbd> 关闭</span>
        </div>
      </div>
    </div>
  )
}
