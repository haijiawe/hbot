/**
 * 单壳侧栏：一个容器三态（启动 / 工坊 / 代码）。
 *
 * 侧栏只做导航与“当前工作区”身份，不拥有业务状态；所有页面切换都由
 * `BotDeckShell` 的 `view` 状态决定。代码态下文件树复用现有 `ExplorerView`，
 * 不在侧栏里再造一套文件树。
 */

import { lazy, Suspense } from 'react'
import { BotDeckIcon } from './botdeck-icons'
import type { HubPage } from '../features/hub/hub-pages'
import type { StudioPage, StudioSurface } from '../features/studio/studio-pages'
import { STUDIO_ROLES, STUDIO_TEMPLATES } from '../features/studio/studio-catalog'
import { BOT_STATUS_LABEL, isRunning } from '../lib/bot-action'
import { projectName } from '../lib/project-facts'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'
import type { BottomPanelTab } from '../lib/layout'

// 文件树带着写操作弹窗，不再塞进首屏 entry；代码态第一次打开时再拉这一块。
const ExplorerView = lazy(() =>
  import('../features/explorer/explorer-view').then((module) => ({ default: module.ExplorerView })),
)

export type ShellView = 'hub' | 'studio' | 'project' | 'code'
export type ShellMode = 'run' | 'dev'

export interface BotDeckSidebarProps {
  view: ShellView
  hubPage: HubPage
  studioPage: StudioPage
  studioSurface: StudioSurface
  onMode: (mode: ShellMode) => void
  onHubPage: (page: HubPage) => void
  onStudioHome: () => void
  onStudioPage: (page: StudioPage) => void
  onSurface: (surface: StudioSurface) => void
  onProject: () => void
  onCode: () => void
  onCodeTool: (tab: BottomPanelTab) => void
  /** 窄屏抽屉：绝对定位浮层，不占主网格列。 */
  overlay?: boolean
}

interface NavItem {
  key: string
  label: string
  icon: Parameters<typeof BotDeckIcon>[0]['name']
  hint?: string
  disabled?: boolean
}

interface SurfaceLink {
  key: StudioSurface
  label: string
  icon: Parameters<typeof BotDeckIcon>[0]['name']
}

const RUN_NAV: NavItem[] = [
  { key: 'overview', label: '当前 Bot', icon: 'home', hint: '运行现场' },
  { key: 'inspection', label: '巡检告警', icon: 'alert' },
  { key: 'logs', label: '运行日志', icon: 'logs' },
  { key: 'platforms', label: '平台接入', icon: 'plug' },
  { key: 'capabilities', label: '能力中心', icon: 'layers' },
  { key: 'roles', label: '角色库', icon: 'users' },
  { key: 'settings', label: '宿主设置', icon: 'settings' },
  { key: 'board', label: '作业看板', icon: 'board' },
  { key: 'docs', label: '设计文档', icon: 'docs' },
]

const CODE_TOOLS: { tab: BottomPanelTab; label: string; icon: Parameters<typeof BotDeckIcon>[0]['name'] }[] = [
  { tab: 'problems', label: '问题', icon: 'alert' },
  { tab: 'search', label: '搜索', icon: 'search' },
  { tab: 'debug', label: '调试', icon: 'bug' },
  { tab: 'tryrun', label: '试跑', icon: 'play' },
  { tab: 'device', label: '设备', icon: 'device' },
  { tab: 'replay', label: '回放', icon: 'replay' },
]

const DEV_SURFACE_LINKS: SurfaceLink[] = [
  { key: 'blueprint', label: '蓝图', icon: 'docs' },
  { key: 'capability', label: '能力', icon: 'layers' },
  { key: 'engineering', label: '工程', icon: 'code' },
]

const DELIVERY_SURFACE_LINKS: SurfaceLink[] = [
  { key: 'evaluation', label: '评测', icon: 'check' },
  { key: 'release', label: '发布', icon: 'arrow' },
  { key: 'observe', label: '观测', icon: 'logs' },
]

function navClass(active: boolean): string {
  return 'bd-nav-item' + (active ? ' is-active' : '')
}

export function BotDeckSidebar({
  view,
  hubPage,
  studioPage,
  studioSurface,
  onMode,
  onHubPage,
  onStudioHome,
  onStudioPage,
  onSurface,
  onProject,
  onCode,
  onCodeTool,
  overlay = false,
}: BotDeckSidebarProps) {
  const theme = useWorkspaceStore((state) => state.theme)
  const setTheme = useWorkspaceStore((state) => state.setTheme)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const rootName = useWorkspaceStore((state) => state.rootName)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const bots = useRunStore((state) => state.bots)
  const botId = useRunStore((state) => state.botId)
  const status = useRunStore((state) => state.status)
  const name = projectName(rootName, projectRoot)
  const projectFolder = projectName('', projectRoot)
  const currentBot = bots.find((bot) => bot.botId === botId) ?? bots[0] ?? null
  const currentStatus = currentBot?.status ?? status
  const dev = view !== 'hub'

  return (
    <aside
      className="bd-sidebar"
      aria-label="BotDeck 导航"
      data-mode={dev ? 'dev' : 'run'}
      data-overlay={overlay ? 'on' : 'off'}
    >
      <header className="bd-sidebar__brand">
        <span className="bd-brand-mark">BD</span>
        <span>
          <b>BotDeck</b>
          <small>{dev ? 'BOT LAB' : 'BOT RUNTIME'}</small>
        </span>
        <span className="bd-brand-version">v1</span>
      </header>

      <div className="bd-mode-switch" role="tablist" aria-label="启动与开发">
        <button
          type="button"
          role="tab"
          aria-selected={!dev}
          data-active={!dev}
          onClick={() => onMode('run')}
        >
          <BotDeckIcon name="play" size={14} />
          <span>
            <b>启动</b>
            <small>运行现场</small>
          </span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={dev}
          data-active={dev}
          onClick={() => onMode('dev')}
        >
          <BotDeckIcon name="spark" size={14} />
          <span>
            <b>开发</b>
            <small>当前 Bot</small>
          </span>
        </button>
      </div>

      <div className="bd-workspace-chip" title={projectRoot ?? '还没有打开项目'}>
        <span className="bd-workspace-chip__icon">
          <BotDeckIcon name={dev ? 'project' : 'bot'} size={14} />
        </span>
        <span>
          <b>{currentBot?.name ?? name}</b>
          <small>
            {dev
              ? projectRoot === null
                ? '还没有打开项目'
                : `${projectFolder} · ${bots.length} 个 Bot`
              : `${bots.length} 个 Bot · ${isRunning(currentStatus) ? BOT_STATUS_LABEL[currentStatus] : '待命'}`}
          </small>
        </span>
      </div>

      {view === 'code' ? (
        <CodeSidebarContent
          onProject={onProject}
          onCodeTool={onCodeTool}
          onOpenProject={() => showProjectDialog('open')}
        />
      ) : dev ? (
        <StudioSidebarContent
          projectFolder={projectFolder}
          projectRoot={projectRoot}
          view={view}
          studioPage={studioPage}
          studioSurface={studioSurface}
          onStudioHome={onStudioHome}
          onStudioPage={onStudioPage}
          onSurface={onSurface}
          onProject={onProject}
          onCode={onCode}
          onOpenProject={() => showProjectDialog('open')}
          onNewProject={() => showProjectDialog('create')}
        />
      ) : (
        <nav className="bd-nav" aria-label="启动导航">
          {RUN_NAV.map((item) => (
            <button
              key={item.key}
              type="button"
              className={navClass(hubPage === item.key)}
              aria-current={hubPage === item.key ? 'page' : undefined}
              onClick={() => onHubPage(item.key as HubPage)}
              title={item.hint}
            >
              <BotDeckIcon name={item.icon} size={15} />
              <span>{item.label}</span>
            </button>
          ))}
        </nav>
      )}

      <div className="bd-sidebar__foot">
        {!dev && projectRoot === null ? (
          <button type="button" className="bd-btn bd-btn--sm bd-btn--block" onClick={() => showProjectDialog('open')}>
            <BotDeckIcon name="folder" size={13} />
            打开项目…
          </button>
        ) : null}
        <button type="button" className="bd-theme-toggle" onClick={() => setTheme(theme === 'dark' ? 'light' : 'dark')}>
          <BotDeckIcon name={theme === 'dark' ? 'sun' : 'moon'} size={14} />
          {theme === 'dark' ? '浅色主题' : '深色主题'}
        </button>
        <p className="bd-sidebar__foot-note">
          {dev ? '开发是工坊；代码编辑是项目子工作区。' : '启动是运行控制台，不进入开发文件。'}
        </p>
      </div>
    </aside>
  )
}

function StudioSidebarContent({
  projectFolder,
  projectRoot,
  view,
  studioPage,
  studioSurface,
  onStudioHome,
  onStudioPage,
  onSurface,
  onProject,
  onCode,
  onOpenProject,
  onNewProject,
}: {
  projectFolder: string
  projectRoot: string | null
  view: ShellView
  studioPage: StudioPage
  studioSurface: StudioSurface
  onStudioHome: () => void
  onStudioPage: (page: StudioPage) => void
  onSurface: (surface: StudioSurface) => void
  onProject: () => void
  onCode: () => void
  onOpenProject: () => void
  onNewProject: () => void
}) {
  const atHome = view === 'studio' && studioPage === 'overview'
  const projectSurface = view === 'project' ? studioSurface : null
  return (
    <nav className="bd-nav" aria-label="工坊导航">
      <button
        type="button"
        className={navClass(atHome)}
        aria-current={atHome ? 'page' : undefined}
        onClick={onStudioHome}
      >
        <BotDeckIcon name="grid" size={15} />
        <span>Bot 工作台</span>
      </button>
      <button
        type="button"
        className={navClass(view === 'studio' && studioPage === 'templates')}
        aria-current={view === 'studio' && studioPage === 'templates' ? 'page' : undefined}
        onClick={() => onStudioPage('templates')}
      >
        <BotDeckIcon name="template" size={15} />
        <span>模板库</span>
        <i>{STUDIO_TEMPLATES.length} 项</i>
      </button>
      <button
        type="button"
        className={navClass(view === 'studio' && studioPage === 'roles')}
        aria-current={view === 'studio' && studioPage === 'roles' ? 'page' : undefined}
        onClick={() => onStudioPage('roles')}
      >
        <BotDeckIcon name="users" size={15} />
        <span>角色库</span>
        <i>{STUDIO_ROLES.length} 项</i>
      </button>

      <p className="bd-nav-label">当前 Bot 项目</p>
      {projectRoot === null ? (
        <button type="button" className="bd-nav-item" onClick={onOpenProject}>
          <BotDeckIcon name="folder" size={15} />
          <span>打开项目…</span>
        </button>
      ) : (
        <button
          type="button"
          className={navClass(view === 'project')}
          onClick={onProject}
        >
          <span className="bd-nav-project-icon">HB</span>
          <span>{projectFolder}</span>
          <i>当前</i>
        </button>
      )}
      <button type="button" className="bd-nav-item bd-nav-item--new" onClick={onNewProject}>
        <BotDeckIcon name="plus" size={15} />
        <span>新建 Bot 项目</span>
      </button>

      {projectRoot !== null ? (
        <>
          <p className="bd-nav-label">代码</p>
          <button
            type="button"
            className={navClass(view === 'code')}
            aria-current={view === 'code' ? 'page' : undefined}
            onClick={onCode}
          >
            <BotDeckIcon name="code" size={15} />
            <span>代码编辑子工作区</span>
            <BotDeckIcon name="chevron" size={11} />
          </button>
          <p className="bd-nav-label">开发工作面</p>
          <button
            type="button"
            className={navClass(projectSurface === 'conversations')}
            aria-current={projectSurface === 'conversations' ? 'page' : undefined}
            onClick={() => onSurface('conversations')}
          >
            <BotDeckIcon name="users" size={15} />
            <span>会话覆盖</span>
            <BotDeckIcon name="chevron" size={11} />
          </button>
          <div className="bd-nav-subgrid" role="group" aria-label="蓝图、能力与工程">
            {DEV_SURFACE_LINKS.map((item) => (
              <button
                key={item.key}
                type="button"
                className={'bd-nav-subitem' + (projectSurface === item.key ? ' is-active' : '')}
                aria-current={projectSurface === item.key ? 'page' : undefined}
                onClick={() => onSurface(item.key)}
              >
                <BotDeckIcon name={item.icon} size={12} />
                <span>{item.label}</span>
              </button>
            ))}
          </div>
          <p className="bd-nav-label">交付工作面</p>
          <div className="bd-nav-subgrid" role="group" aria-label="评测、发布与观测">
            {DELIVERY_SURFACE_LINKS.map((item) => (
              <button
                key={item.key}
                type="button"
                className={'bd-nav-subitem' + (projectSurface === item.key ? ' is-active' : '')}
                aria-current={projectSurface === item.key ? 'page' : undefined}
                onClick={() => onSurface(item.key)}
              >
                <BotDeckIcon name={item.icon} size={12} />
                <span>{item.label}</span>
              </button>
            ))}
          </div>
        </>
      ) : null}
    </nav>
  )
}

function CodeSidebarContent({
  onProject,
  onCodeTool,
  onOpenProject,
}: {
  onProject: () => void
  onCodeTool: (tab: BottomPanelTab) => void
  onOpenProject: () => void
}) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const bottomPanelTab = useWorkspaceStore((state) => state.bottomPanelTab)
  const bottomPanelCollapsed = useWorkspaceStore((state) => state.layout.bottomPanelCollapsed)
  return (
    <div className="bd-code-sidebar">
      <button type="button" className="bd-back-project" onClick={onProject}>
        <BotDeckIcon name="chevron" size={12} />
        返回 Bot 工作面
      </button>

      <div className="bd-code-tools">
        <div className="bd-code-tool bd-code-tool--static is-active" aria-current="page">
          <BotDeckIcon name="file" size={14} />
          <span>文件</span>
        </div>
        {CODE_TOOLS.map((tool) => {
          const active = !bottomPanelCollapsed && bottomPanelTab === tool.tab
          return (
            <button
              key={tool.tab}
              type="button"
              className={'bd-code-tool' + (active ? ' is-active' : '')}
              aria-pressed={active}
              onClick={() => onCodeTool(tool.tab)}
            >
              <BotDeckIcon name={tool.icon} size={14} />
              <span>{tool.label}</span>
            </button>
          )
        })}
      </div>

      <p className="bd-nav-label">文件树</p>
      {projectRoot === null ? (
        <button type="button" className="bd-nav-item" onClick={onOpenProject}>
          <BotDeckIcon name="folder" size={15} />
          <span>打开项目…</span>
        </button>
      ) : (
        <div className="bd-code-tree">
          <Suspense fallback={<p className="panel-empty">正在加载文件树…</p>}>
            <ExplorerView />
          </Suspense>
        </div>
      )}
    </div>
  )
}
