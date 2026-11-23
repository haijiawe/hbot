import { Icon } from './Icon'
import { useStore } from '../store'
import { STUDIO_STATUS, templates } from '../studioData'
import { roleLibrary } from '../roleLibrary'
import type { NavKey } from '../types'

const runGroups: { label: string; items: { key: NavKey; label: string; icon: string }[] }[] = [
  {
    label: '启动与运行',
    items: [
      { key: 'overview', label: '启动台', icon: 'terminal' },
      { key: 'bots', label: 'Bot 实例', icon: 'bot' },
      { key: 'inspection', label: '巡检告警', icon: 'alert' },
      { key: 'logs', label: '运行日志', icon: 'logs' },
    ],
  },
  {
    label: '接入与配置',
    items: [
      { key: 'platforms', label: '平台接入', icon: 'platforms' },
      { key: 'extensions', label: '能力中心', icon: 'extensions' },
      { key: 'settings', label: '设置', icon: 'settings' },
    ],
  },
]

export function Sidebar() {
  const nav = useStore((s) => s.nav)
  const setNav = useStore((s) => s.setNav)
  const bots = useStore((s) => s.bots)
  const projects = useStore((s) => s.studioProjects)
  const studioProjectId = useStore((s) => s.studioProjectId)
  const openStudioProject = useStore((s) => s.openStudioProject)
  const openNewProject = useStore((s) => s.openNewProject)
  const theme = useStore((s) => s.theme)
  const toggleTheme = useStore((s) => s.toggleTheme)
  const isDev = nav === 'studio' || nav === 'roles'

  const showTemplates = () => {
    setNav('studio')
    window.setTimeout(() => {
      document.getElementById('studio-templates')?.scrollIntoView({ behavior: 'smooth', block: 'start' })
    }, 80)
  }

  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">BD</div>
        <div>
          <div className="brand-name">BotDeck</div>
          <span className="brand-sub">{isDev ? 'Bot 开发工坊' : '启动控制台'}</span>
        </div>
      </div>

      <div className="mode-switch" role="tablist" aria-label="工作模式">
        <button
          type="button"
          role="tab"
          aria-selected={!isDev}
          data-active={!isDev}
          onClick={() => isDev && setNav('overview')}
        >
          <Icon name="terminal" size={14} />
          <span>
            <b>启动</b>
            <small>运行与接管</small>
          </span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={isDev}
          data-active={isDev}
          onClick={() => !isDev && setNav('studio')}
        >
          <Icon name="code" size={14} />
          <span>
            <b>开发</b>
            <small>造 Bot 与发布</small>
          </span>
        </button>
      </div>

      <div className="workspace">
        <Icon name={isDev ? 'code' : 'bot'} size={14} />
        <b>{isDev ? '开发工作区' : '主集群'}</b>
        <span className="badge-env">{isDev ? `${projects.length} 个项目` : `生产 · ${bots.length} 个 Bot`}</span>
      </div>

      {isDev ? (
        <nav className="nav nav--dev" aria-label="开发导航">
          <div className="nav-group">
            <div className="nav-label">开发</div>
            <button
              className="nav-item"
              data-active={!studioProjectId && nav !== 'roles'}
              onClick={() => setNav('studio')}
            >
              <Icon name="sparkle" />
              <span>工坊总览</span>
            </button>
          </div>

          <div className="dev-projects">
            <div className="dev-project-head">
              <span>开发项目</span>
              <b>{projects.length}</b>
            </div>
            {projects.map((p) => (
              <button
                key={p.id}
                type="button"
                className="dev-project"
                data-active={studioProjectId === p.id}
                title={`${p.name} · ${STUDIO_STATUS[p.status]}`}
                onClick={() => openStudioProject(p.id)}
              >
                <span className="dot" data-status={p.status} />
                <span className="dev-project-name">{p.name}</span>
                <span className="dev-project-state">{STUDIO_STATUS[p.status]}</span>
              </button>
            ))}
          </div>

          <button type="button" className="dev-create" onClick={() => openNewProject()}>
            <Icon name="plus" size={13} />
            新建 Bot 项目
          </button>

          <div className="nav-group">
            <div className="nav-label">资源</div>
            <button className="nav-item" onClick={showTemplates}>
              <Icon name="overview" />
              <span>模板库</span>
              <span className="count">{templates.length}</span>
            </button>
            <button
              className="nav-item"
              data-active={nav === 'roles'}
              onClick={() => setNav('roles')}
            >
              <Icon name="bot" />
              <span>角色库</span>
              <span className="count">{roleLibrary.length}</span>
            </button>
          </div>
        </nav>
      ) : (
        <nav className="nav" aria-label="启动导航">
          {runGroups.map((group) => (
            <div key={group.label} className="nav-group">
              <div className="nav-label">{group.label}</div>
              {group.items.map((item) => (
                <button
                  key={item.key}
                  className="nav-item"
                  data-active={nav === item.key}
                  onClick={() => setNav(item.key)}
                >
                  <Icon name={item.icon} />
                  <span>{item.label}</span>
                  {item.key === 'bots' && <span className="count">{bots.length}</span>}
                  {item.key === 'logs' && <span className="count">实时</span>}
                </button>
              ))}
            </div>
          ))}
        </nav>
      )}

      <div className="sidebar-foot">
        <button className="theme-toggle" onClick={toggleTheme} aria-label="切换主题">
          <Icon name={theme === 'light' ? 'moon' : 'sun'} size={14} />
          <span>{theme === 'light' ? '深色模式' : '浅色模式'}</span>
          <span className="switch" data-on={theme === 'dark'} aria-hidden="true" />
        </button>
        <div className="user">
          <span className="avatar">运维</span>
          <div>
            <div className="user-name">ops@botdeck</div>
            <span className="user-role">集群管理员</span>
          </div>
        </div>
      </div>
    </aside>
  )
}
