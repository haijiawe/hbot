/**
 * 活动栏：切换侧栏的面、开关 Agent 栏。
 *
 * **只有「面」才在这里**（一个面 = 一块能独立回答问题的界面）。底部面板的页签不在这里
 * 再放一份镜像按钮 —— 那会让一堆图标点下去只是换底部页签，与页签本身重复
 * （2026-11-21 UI 收敛）。底部页签用 Ctrl+J 展开后直接点，命令面板里也都有。
 *
 * 顺序不是按重要性排的，是按 **bot 的生命周期**：首页（是谁 / 能不能跑 / 在做什么）→
 * 编写（清单、文档、代码）→ 运行（真实渠道）→ 观察（会话、作业）→ 工具（Agent、设置）。
 * 分组用分隔线表达，`title` 里带上组名，这样 48px 的图标列也能看出"这一排是干什么的"。
 */

import { useWorkspaceStore } from '../stores/workspace-store'

interface ActivityItem {
  id: string
  /** 组名（只进 title / aria-label，活动栏放不下文字）。 */
  group: string
  label: string
  icon: string
  active: boolean
  /** true 表示在这一项之前画一条分隔线（分组用，不参与按钮）。 */
  separatorBefore?: boolean
  onClick: () => void
}

export function ActivityBar() {
  const sidebarView = useWorkspaceStore((state) => state.sidebarView)
  const sidebarCollapsed = useWorkspaceStore((state) => state.layout.sidebarCollapsed)
  const agentCollapsed = useWorkspaceStore((state) => state.layout.agentCollapsed)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const toggleAgent = useWorkspaceStore((state) => state.toggleAgent)
  const theme = useWorkspaceStore((state) => state.theme)
  const setTheme = useWorkspaceStore((state) => state.setTheme)

  const items: ActivityItem[] = [
    {
      id: 'home',
      group: '首页',
      label: '首页',
      icon: '◱',
      active: sidebarView === 'home' && !sidebarCollapsed,
      onClick: () => setSidebarView('home'),
    },
    {
      id: 'capabilities',
      group: '编写',
      label: '能力（hbot.json）',
      icon: '⊞',
      separatorBefore: true,
      active: sidebarView === 'capabilities' && !sidebarCollapsed,
      onClick: () => setSidebarView('capabilities'),
    },
    {
      id: 'docs',
      group: '编写',
      label: '设计文档',
      icon: '▧',
      active: sidebarView === 'docs' && !sidebarCollapsed,
      onClick: () => setSidebarView('docs'),
    },
    {
      id: 'explorer',
      group: '编写',
      label: '资源管理器（代码）',
      icon: '▤',
      active: sidebarView === 'explorer' && !sidebarCollapsed,
      onClick: () => setSidebarView('explorer'),
    },
    {
      id: 'channels',
      group: '运行',
      label: '渠道',
      icon: '⇄',
      separatorBefore: true,
      active: sidebarView === 'channels' && !sidebarCollapsed,
      onClick: () => setSidebarView('channels'),
    },
    {
      id: 'conversations',
      group: '观察',
      label: '会话',
      icon: '✉',
      separatorBefore: true,
      active: sidebarView === 'conversations' && !sidebarCollapsed,
      onClick: () => setSidebarView('conversations'),
    },
    {
      id: 'board',
      group: '观察',
      label: '作业看板',
      icon: '▦',
      active: sidebarView === 'board' && !sidebarCollapsed,
      onClick: () => setSidebarView('board'),
    },
    {
      id: 'agent',
      group: '工具',
      label: 'Agent 栏（Ctrl+Shift+A）',
      icon: '✧',
      separatorBefore: true,
      active: !agentCollapsed,
      onClick: () => toggleAgent(),
    },
    {
      id: 'settings',
      group: '工具',
      label: '设置',
      icon: '⚙',
      active: sidebarView === 'settings' && !sidebarCollapsed,
      onClick: () => setSidebarView('settings'),
    },
  ]

  return (
    <nav className='activity-bar' aria-label='活动栏'>
      {/* 品牌块：Mino 的 .brand-mark。只有装饰作用，所以 aria-hidden。 */}
      <div className='activity-bar__brand' aria-hidden='true'>
        H
      </div>
      {items.map((item) => (
        <div key={item.id} className='activity-bar__slot'>
          {item.separatorBefore === true ? (
            <span className='activity-bar__separator' aria-hidden='true' />
          ) : null}
          <button
            type='button'
            className={'activity-bar__button' + (item.active ? ' activity-bar__button--active' : '')}
            aria-label={item.group + ' · ' + item.label}
            aria-pressed={item.active}
            title={item.group + ' · ' + item.label}
            onClick={() => item.onClick()}
          >
            <span aria-hidden='true'>{item.icon}</span>
          </button>
        </div>
      ))}
      {/* 主题切换贴在底部：它是「这台机器怎么显示」，不属于任何一个面。 */}
      <div className='activity-bar__footer'>
        <button
          type='button'
          className='activity-bar__button'
          aria-label={theme === 'dark' ? '切换到浅色主题' : '切换到深色主题'}
          title={theme === 'dark' ? '切换到浅色主题' : '切换到深色主题'}
          onClick={() => setTheme(theme === 'dark' ? 'light' : 'dark')}
        >
          <span aria-hidden='true'>{theme === 'dark' ? '☾' : '☀'}</span>
        </button>
      </div>
    </nav>
  )
}
