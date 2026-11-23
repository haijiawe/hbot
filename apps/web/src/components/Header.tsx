import { Icon } from './Icon'
import { rustProjectLibraryAvailable } from '../projectsApi'
import { useUIStore } from '../uiStore'

export function Header({ title, sub }: { title: string; sub: string }) {
  const agentOpen = useUIStore((s) => s.agentOpen)
  const setAgentOpen = useUIStore((s) => s.setAgentOpen)
  const setCommandOpen = useUIStore((s) => s.setCommandOpen)
  const native = rustProjectLibraryAvailable()

  return (
    <header className="header">
      <div>
        <div className="header-title">{title}</div>
        <div className="header-sub">{sub}</div>
      </div>
      <div className="header-actions">
        <span
          className="chip source-chip"
          data-live={native}
          title={native ? '项目来自 projects/，由 Rust 扫描与调度' : '浏览器预览没有 Tauri IPC，请打开桌面端'}
        >
          <Icon name="projects" size={12} />
          {native ? 'Rust 项目库' : '浏览器预览 · 无 IPC'}
        </span>
        <button
          className="search"
          type="button"
          onClick={() => setCommandOpen(true)}
          aria-label="打开命令面板"
          data-placeholder="项目 / Agent"
          title="命令面板（⌘K）"
        >
          <Icon name="search" size={14} />
          <span>项目 / Agent</span>
          <kbd>⌘K</kbd>
        </button>
        {native && (
          <button
            className="agent-toggle"
            data-open={agentOpen}
            onClick={() => setAgentOpen(!agentOpen)}
            aria-pressed={agentOpen}
          >
            <Icon name="sparkle" size={14} />
            Agent
          </button>
        )}
      </div>
    </header>
  )
}
