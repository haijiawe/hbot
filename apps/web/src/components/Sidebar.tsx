import { Icon } from './Icon'
import { rustProjectLibraryAvailable } from '../projectsApi'
import { useUIStore } from '../uiStore'

export function Sidebar() {
  const page = useUIStore((s) => s.page)
  const setPage = useUIStore((s) => s.setPage)
  const agentOpen = useUIStore((s) => s.agentOpen)
  const setAgentOpen = useUIStore((s) => s.setAgentOpen)
  const theme = useUIStore((s) => s.theme)
  const toggleTheme = useUIStore((s) => s.toggleTheme)
  const native = rustProjectLibraryAvailable()

  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">BD</div>
        <div>
          <div className="brand-name">BotDeck</div>
          <span className="brand-sub">Rust 宿主</span>
        </div>
      </div>

      <div className="workspace">
        <Icon name="projects" size={14} />
        <b>projects/</b>
        <span className="badge-env">{native ? 'Rust 项目库' : '浏览器预览'}</span>
      </div>

      <nav className="nav" aria-label="BotDeck 导航">
        <div className="nav-group">
          <div className="nav-label">桌面端</div>
          <button
            className="nav-item"
            data-active={page === 'projects'}
            type="button"
            onClick={() => setPage('projects')}
          >
            <Icon name="projects" />
            <span>项目库</span>
          </button>
          <button
            className="nav-item"
            data-active={page === 'bots'}
            type="button"
            onClick={() => setPage('bots')}
            title={native ? '当前项目的 Bot 运行面' : '需要 Rust 桌面端'}
          >
            <Icon name="bot" />
            <span>Bots</span>
            {!native && <span className="count">桌面端</span>}
          </button>
          <button
            className="nav-item"
            data-active={page === 'settings'}
            type="button"
            onClick={() => setPage('settings')}
            title={native ? '宿主设置只读状态' : '需要 Rust 桌面端'}
          >
            <Icon name="settings" />
            <span>设置</span>
            {!native && <span className="count">桌面端</span>}
          </button>
          <button
            className="nav-item"
            data-active={agentOpen}
            type="button"
            onClick={() => setAgentOpen(!agentOpen)}
            disabled={!native}
            title={native ? '打开项目代码 Agent' : '需要 Rust 桌面端'}
          >
            <Icon name="sparkle" />
            <span>Agent</span>
            {!native && <span className="count">桌面端</span>}
          </button>
        </div>
        <div className="native-migration-note">
          前端是 React/TS，数据与动作全部走 Rust/Tauri：项目库、Bots、设置、进程启停、QuickJS 启停、Agent、模板生成。
          旧 Node 运行层已移除；这里不再显示任何 8787/8788 的入口。
        </div>
      </nav>

      <div className="sidebar-foot">
        <button className="theme-toggle" onClick={toggleTheme} aria-label="切换主题">
          <Icon name={theme === 'light' ? 'moon' : 'sun'} size={14} />
          <span>{theme === 'light' ? '深色模式' : '浅色模式'}</span>
          <span className="switch" data-on={theme === 'dark'} aria-hidden="true" />
        </button>
        <div className="user">
          <span className="avatar">RD</span>
          <div>
            <div className="user-name">Rust + React/TS</div>
            <span className="user-role">单一宿主 · 无 Node 产品后端</span>
          </div>
        </div>
      </div>
    </aside>
  )
}
