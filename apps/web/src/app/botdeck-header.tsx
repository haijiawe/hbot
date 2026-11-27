/**
 * 单壳顶栏：一个容器四态标题（启动台 / Bot 工坊 / 工坊项目 / 代码编辑器）。
 *
 * 顶栏不复制启停/保存逻辑：按钮直接调 runStore / workspaceStore 的唯一动作；
 * 搜索按钮只打开命令面板，不另造一个搜索框。
 */

import { BotDeckIcon } from './botdeck-icons'
import type { HubPage } from '../features/hub/hub-pages'
import type { StudioPage } from '../features/studio/studio-pages'
import type { ShellView } from './botdeck-sidebar'
import { primaryAction } from '../lib/bot-action'
import { projectPath } from '../lib/project-facts'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'

const HUB_TITLES: Record<HubPage, { title: string; sub: string }> = {
  overview: { title: '启动台', sub: '运行概览 · 当前项目' },
  bots: { title: 'Bot 实例', sub: '启停与平台' },
  inspection: { title: '巡检告警', sub: '运行健康' },
  logs: { title: '运行日志', sub: '实时输出' },
  platforms: { title: '平台接入', sub: '适配器与 Bot' },
  capabilities: { title: '能力中心', sub: 'hbot.json 清单' },
  roles: { title: '角色库', sub: '角色读模型' },
  settings: { title: '设置', sub: '主题 / 运行 / 设备' },
  board: { title: '作业看板', sub: '定时器与等待' },
  docs: { title: '设计文档', sub: '项目文档' },
}

export interface BotDeckHeaderProps {
  view: ShellView
  hubPage: HubPage
  studioPage: StudioPage
  onOpenPalette: () => void
  onStudioHome: () => void
  onProject: () => void
  onToggleAgent: () => void
  /** 窄屏时菜单按钮打开抽屉；宽屏时折叠/展开侧栏列。 */
  onToggleSidebar: () => void
  compact: boolean
  /** 窄屏 Agent 浮层是否已打开；只影响按钮文案，不改变桌面栏的折叠语义。 */
  agentOpen?: boolean
}

const STUDIO_TITLES: Record<StudioPage, { title: string; sub: string }> = {
  overview: { title: 'Bot 工坊', sub: '造 Bot 与发布 · 开发模式' },
  templates: { title: '模板库', sub: '业务原型目录 · 可从模板创建' },
  roles: { title: '角色库', sub: '人设与边界目录 · 可写回 Bot' },
}

export function BotDeckHeader({
  view,
  hubPage,
  studioPage,
  onOpenPalette,
  onStudioHome,
  onProject,
  onToggleAgent,
  onToggleSidebar,
  compact,
  agentOpen = false,
}: BotDeckHeaderProps) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const rootName = useWorkspaceStore((state) => state.rootName)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const tabCount = useWorkspaceStore((state) => state.tabs.length)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const saveActive = useWorkspaceStore((state) => state.saveActive)
  const status = useRunStore((state) => state.status)
  const busy = useRunStore((state) => state.busy)
  const bots = useRunStore((state) => state.bots)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const action = primaryAction(status)
  const noBot = bots.length === 0
  const hub = HUB_TITLES[hubPage]
  const studio = STUDIO_TITLES[studioPage]

  const title =
    view === 'hub'
      ? hub.title
      : view === 'studio'
        ? studio.title
        : view === 'project'
          ? '工坊项目'
          : '代码编辑器'
  const sub =
    view === 'hub'
      ? hub.sub
      : view === 'studio'
        ? studio.sub
        : view === 'project'
          ? `${rootName || '当前项目'} · 工坊 / 项目页`
          : `${activePath ?? '未打开文件'} · ${tabCount} 个标签`

  return (
    <header className="bd-header" data-view={view}>
      <div className="bd-header__brand">
        <span className="bd-header__mode">{view === 'hub' ? 'RUN' : 'BUILD'}</span>
        <div>
          <div className="bd-header__crumbs">
            {view === 'hub' ? (
              <span>当前项目</span>
            ) : (
              <button type="button" onClick={onStudioHome}>
                Bot 工坊
              </button>
            )}
            {(view === 'project' || view === 'code') && projectRoot !== null ? (
              <>
                <BotDeckIcon name="chevron" size={10} />
                <button type="button" onClick={onProject} title={projectPath(projectRoot)}>
                  {rootName || '当前项目'}
                </button>
              </>
            ) : null}
            {view === 'studio' && studioPage !== 'overview' ? (
              <>
                <BotDeckIcon name="chevron" size={10} />
                <span className="bd-header__current">{studio.title}</span>
              </>
            ) : null}
            {view === 'code' ? (
              <>
                <BotDeckIcon name="chevron" size={10} />
                <span className="bd-header__current">代码</span>
              </>
            ) : null}
          </div>
          <h1>{title}</h1>
          <p>{sub}</p>
        </div>
      </div>

      <div className="bd-header__actions">
        <button
          type="button"
          className="bd-icon-btn bd-sidebar-toggle"
          onClick={onToggleSidebar}
          aria-label={compact ? '打开导航抽屉' : '显示 / 隐藏导航'}
          title={compact ? '打开导航抽屉' : '显示 / 隐藏导航'}
        >
          <BotDeckIcon name="menu" size={16} />
        </button>
        <button type="button" className="bd-icon-btn" onClick={onOpenPalette} aria-label="打开命令面板" title="Ctrl / Cmd + Shift + P">
          <BotDeckIcon name="search" size={16} />
        </button>
        <button
          type="button"
          className="bd-icon-btn"
          onClick={onToggleAgent}
          aria-label={compact ? (agentOpen ? '关闭 Agent 面板' : '打开 Agent 面板') : '显示 / 隐藏 Agent 栏'}
          title={compact ? (agentOpen ? '关闭 Agent 面板' : '打开 Agent 面板') : 'Ctrl / Cmd + Shift + A'}
        >
          <BotDeckIcon name="panel" size={16} />
        </button>

        {view === 'hub' ? (
          <>
            {projectRoot === null ? (
              <button type="button" className="bd-btn" onClick={() => showProjectDialog('open')}>
                <BotDeckIcon name="folder" size={14} />
                打开项目
              </button>
            ) : null}
          </>
        ) : null}

        {view === 'studio' ? (
          <button type="button" className="bd-btn bd-btn--primary" onClick={() => showProjectDialog('create')}>
            <BotDeckIcon name="plus" size={14} />
            新建 Bot 项目
          </button>
        ) : null}

        {view === 'code' ? (
          <>
            <button type="button" className="bd-btn" onClick={() => void saveActive()}>
              保存
            </button>
            <button
              type="button"
              className="bd-btn bd-btn--primary"
              disabled={busy || action.disabled || noBot}
              title={noBot ? '项目里还没有 Bot：先在 bots.json 里登记一条' : undefined}
              onClick={() => (status === 'running' || status === 'degraded' ? void stop() : void start())}
            >
              <BotDeckIcon name={status === 'running' || status === 'degraded' ? 'panel' : 'play'} size={13} />
              {action.label} Bot
            </button>
          </>
        ) : null}
      </div>
    </header>
  )
}
