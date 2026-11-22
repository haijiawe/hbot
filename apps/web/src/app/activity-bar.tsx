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

import type { ReactNode } from 'react'

import { useWorkspaceStore } from '../stores/workspace-store'

/**
 * 16×16 线性图标：stroke 1.5、currentColor、无填充。
 *
 * 2026-11-22 换掉五个方格系字形（U+25F1 / U+229E / U+25A7 / U+25A4 / U+25A6）：
 * 它们在多数字体里会退化成同一坨方块（或者豆腐），而且"首页/能力/文档/资源管理器/看板"
 * 看着一模一样 —— 图标是这一列唯一的语义载体，不能只是"一个方块"
 * （docs/plans/2026-11-22 §6.2）。
 */
function Icon({ children }: { children: ReactNode }) {
  return (
    <svg
      width='16'
      height='16'
      viewBox='0 0 16 16'
      fill='none'
      stroke='currentColor'
      strokeWidth={1.5}
      strokeLinecap='round'
      strokeLinejoin='round'
      aria-hidden='true'
    >
      {children}
    </svg>
  )
}

/** 首页：屋顶 + 门（"这台 bot 是什么"）。 */
const HomeIcon = () => (
  <Icon>
    <path d='M2.6 7.6 8 2.8l5.4 4.8' />
    <path d='M4.3 6.7v6.5h7.4V6.7' />
    <path d='M6.6 13.2v-3.1h2.8v3.1' />
  </Icon>
)

/** 能力：电源插头（hbot.json 里声明的东西才真的接上了电）。 */
const CapabilitiesIcon = () => (
  <Icon>
    <path d='M6.1 2.6v2.5M9.9 2.6v2.5' />
    <path d='M4.4 5.1h7.2v2.5a3.6 3.6 0 0 1-7.2 0z' />
    <path d='M8 11.2v2.2' />
  </Icon>
)

/** 设计文档：纸 + 折角 + 两行字。 */
const DocsIcon = () => (
  <Icon>
    <path d='M4.1 2.6h5.1l3.1 3.2v7.6H4.1z' />
    <path d='M9.2 2.6v3.2h3.1' />
    <path d='M6.2 9.1h4M6.2 11h3' />
  </Icon>
)

/** 资源管理器：文件夹 + 其中的目录树。 */
const ExplorerIcon = () => (
  <Icon>
    <path d='M2.6 4.4h3.3l1.1 1.3h6.4v7.4H2.6z' />
    <path d='M5.3 7.7v3.8M5.3 9.6h3M5.3 11.5h2.2' />
  </Icon>
)

/** 作业看板：三列（待办 / 进行中 / 完成）。 */
const BoardIcon = () => (
  <Icon>
    <rect x='2.6' y='3.2' width='10.8' height='9.6' rx='1.2' />
    <path d='M6.2 3.2v9.6M9.8 3.2v9.6' />
  </Icon>
)

interface ActivityItem {
  id: string
  /** 组名（只进 title / aria-label，活动栏放不下文字）。 */
  group: string
  label: string
  /** 图标节点：已是内联 SVG（文字字形请写进 label，不要塞进图标位）。 */
  icon: ReactNode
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
      icon: <HomeIcon />,
      active: sidebarView === 'home' && !sidebarCollapsed,
      onClick: () => setSidebarView('home'),
    },
    {
      id: 'overview',
      group: '首页',
      label: '概览',
      icon: '◈',
      active: sidebarView === 'overview' && !sidebarCollapsed,
      onClick: () => setSidebarView('overview'),
    },
    {
      id: 'capabilities',
      group: '编写',
      label: '能力（hbot.json）',
      icon: <CapabilitiesIcon />,
      separatorBefore: true,
      active: sidebarView === 'capabilities' && !sidebarCollapsed,
      onClick: () => setSidebarView('capabilities'),
    },
    {
      id: 'docs',
      group: '编写',
      label: '设计文档',
      icon: <DocsIcon />,
      active: sidebarView === 'docs' && !sidebarCollapsed,
      onClick: () => setSidebarView('docs'),
    },
    {
      id: 'explorer',
      group: '编写',
      label: '资源管理器（代码）',
      icon: <ExplorerIcon />,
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
      id: 'templates',
      group: '编写',
      label: '模板',
      icon: '▦',
      active: sidebarView === 'templates' && !sidebarCollapsed,
      onClick: () => setSidebarView('templates'),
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
      icon: <BoardIcon />,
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
            {item.icon}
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
