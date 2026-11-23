import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from './Icon'
import { rustProjectLibraryAvailable } from '../projectsApi'
import { useUIStore } from '../uiStore'

type Group = '操作' | '面板'

interface Entry {
  key: string
  group: Group
  label: string
  meta: string
  icon: string
  run: () => void
}

export function CommandPalette() {
  const open = useUIStore((s) => s.commandOpen)
  const setOpen = useUIStore((s) => s.setCommandOpen)
  const page = useUIStore((s) => s.page)
  const setPage = useUIStore((s) => s.setPage)
  const agentOpen = useUIStore((s) => s.agentOpen)
  const setAgentOpen = useUIStore((s) => s.setAgentOpen)
  const native = rustProjectLibraryAvailable()
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)
  const listRef = useRef<HTMLDivElement>(null)

  const entries = useMemo<Entry[]>(() => {
    if (!native) return []
    return [
      {
        key: 'action-refresh',
        group: '操作',
        label: '刷新项目库',
        meta: '重新扫描 projects/*/hbot.json',
        icon: 'refresh',
        run: () => window.dispatchEvent(new Event('botdeck:refresh-projects')),
      },
      {
        key: 'action-create',
        group: '操作',
        label: '新建项目',
        meta: '在 projects/ 下生成 Rust 脚手架',
        icon: 'plus',
        run: () => window.dispatchEvent(new Event('botdeck:new-project')),
      },
      {
        key: 'action-project-page',
        group: '面板',
        label: page === 'projects' ? '项目库（当前）' : '打开项目库',
        meta: '扫描 projects/*/hbot.json 并启停项目',
        icon: 'projects',
        run: () => setPage('projects'),
      },
      {
        key: 'action-bots-page',
        group: '面板',
        label: page === 'bots' ? 'Bots 运行面（当前）' : '打开 Bots 运行面',
        meta: '当前项目的 Bot、会话、作业、等待与日志',
        icon: 'bot',
        run: () => setPage('bots'),
      },
      {
        key: 'action-settings-page',
        group: '面板',
        label: page === 'settings' ? '设置（当前）' : '打开设置',
        meta: '模型、密钥是否存在、命令沙箱的只读状态',
        icon: 'settings',
        run: () => setPage('settings'),
      },
      {
        key: 'action-agent',
        group: '面板',
        label: agentOpen ? '关闭 Agent' : '打开 Agent',
        meta: agentOpen ? '收起项目代码 Agent 面板' : '读写项目代码，审批后落盘',
        icon: 'sparkle',
        run: () => setAgentOpen(!agentOpen),
      },
    ]
  }, [agentOpen, native, page, setAgentOpen, setPage])

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return entries
    return entries.filter((entry) => `${entry.group} ${entry.label} ${entry.meta}`.toLowerCase().includes(q))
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

  const groups = Array.from(new Set(visible.map((entry) => entry.group)))
  let flatIndex = -1

  return (
    <div className="cmd-mask" role="presentation" onMouseDown={(event) => event.target === event.currentTarget && close()}>
      <div className="cmd-panel card" role="dialog" aria-modal="true" aria-label="命令面板">
        <div className="cmd-input">
          <Icon name="search" size={16} />
          <input
            ref={inputRef}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Escape') {
                event.preventDefault()
                close()
              } else if (event.key === 'ArrowDown') {
                event.preventDefault()
                setIndex((current) => Math.min(visible.length - 1, current + 1))
              } else if (event.key === 'ArrowUp') {
                event.preventDefault()
                setIndex((current) => Math.max(0, current - 1))
              } else if (event.key === 'Enter') {
                event.preventDefault()
                runEntry(visible[index])
              }
            }}
            placeholder={native ? '搜索项目操作、Bots、设置、Agent…' : '浏览器预览没有 Rust IPC'}            aria-label="搜索项目操作"
          />
          <button className="cmd-close" onClick={close} aria-label="关闭命令面板">
            <Icon name="x" size={14} />
          </button>
        </div>

        <div className="cmd-list" ref={listRef}>
          {groups.map((group) => {
            const groupItems = visible.filter((entry) => entry.group === group)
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
              <b>{native ? '没有匹配结果' : '浏览器预览没有 Rust IPC'}</b>
              <span>{native ? '试试「刷新」「新建」「Bots」「设置」「Agent」。' : '启动 Rust 桌面端后，这里可以刷新项目库和新建项目。'}</span>
            </div>
          )}
        </div>

        <div className="cmd-foot">
          <span><kbd>↑</kbd><kbd>↓</kbd> 选择</span>
          <span><kbd>↵</kbd> 执行</span>
          <span><kbd>esc</kbd> 关闭</span>
        </div>
      </div>
    </div>
  )
}
