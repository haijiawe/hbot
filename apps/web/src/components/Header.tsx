import { Icon } from './Icon'
import { useStore } from '../store'

export function Header({ title, sub }: { title: string; sub: string }) {
  const agentOpen = useStore((s) => s.agentOpen)
  const setAgentOpen = useStore((s) => s.setAgentOpen)
  const live = useStore((s) => s.live)
  const totals = useStore((s) => s.totals)
  const syncing = useStore((s) => s.syncing)
  const refresh = useStore((s) => s.refresh)
  const openCreate = useStore((s) => s.openCreate)
  const openNewProject = useStore((s) => s.openNewProject)
  const setCommandOpen = useStore((s) => s.setCommandOpen)
  const nav = useStore((s) => s.nav)
  const isStudio = nav === 'studio'
  const isRoles = nav === 'roles'
  const isDev = isStudio || isRoles
  const searchPlaceholder = isStudio ? '搜索项目 / 模板' : isRoles ? '搜索角色 / 人设' : '搜索实例 / 日志'

  return (
    <header className="header">
      <div>
        <div className="header-title">{title}</div>
        <div className="header-sub">{sub}</div>
      </div>
      <div className="header-actions">
        {isDev ? (
          <span className="chip source-chip" data-live="true" title={isRoles ? '角色库 · 可复用人设' : 'Bot 工坊 · 契约 v1'}>
            <Icon name={isRoles ? 'bot' : 'sparkle'} size={12} />
            {isRoles ? '角色库 · 人设资产' : '工坊 · 契约 v1'}
          </span>
        ) : (
          <button
            type="button"
            className="chip source-chip"
            data-live={live}
            data-syncing={syncing}
            onClick={() => void refresh()}
            title={live ? '数据来自 127.0.0.1:8787' : '点击重连运行层'}
          >
            <span className={`dot dot--${live ? 'online' : 'offline'}`} />
            {live ? `实时 · ${totals.running}/${totals.bots} 进程` : '离线演示'}
          </button>
        )}
        <button
          className="search"
          type="button"
          onClick={() => setCommandOpen(true)}
          aria-label="打开全局搜索"
          data-placeholder={searchPlaceholder}
          title="全局搜索（⌘K）"
        >
          <Icon name="search" size={14} />
          <span>{searchPlaceholder}</span>
          <kbd>⌘K</kbd>
        </button>
        <button
          className="agent-toggle"
          data-open={agentOpen}
          onClick={() => setAgentOpen(!agentOpen)}
          aria-pressed={agentOpen}
        >
          <Icon name="sparkle" size={14} />
          Agent
        </button>
        {isDev ? (
          <button className="btn btn--primary" onClick={() => openNewProject()}>
            <Icon name="plus" size={14} />
            新建 Bot
          </button>
        ) : (
          <button className="btn btn--primary" onClick={openCreate}>
            <Icon name="plus" size={14} />
            接入 Bot
          </button>
        )}
      </div>
    </header>
  )
}
