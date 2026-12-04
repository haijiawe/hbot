/**
 * BotDeck 单壳：唯一根组件。
 *
 * `view` 是壳内视图（hub / studio / project / code），顶层的「启动 / 开发」只由
 * `hub` 与其余三态派生；`project` 和 `code` 都属于「开发」，不是第三、第四个顶层模式。
 *
 * 所有跨域副作用（主题、会话、核心事件、快捷键、Agent 栏、命令面板、项目对话框、
 * 状态栏）都在这里收口；页面组件只读 store，不再各自挂第二套壳。
 */

import { lazy, Suspense, useCallback, useEffect, useRef, useState } from 'react'
import { AgentPanel } from '../features/agent/agent-panel'
import type { PaletteMode } from '../features/command-palette/command-palette'
import { openSearch } from '../features/search/open-search'
import type { StudioPage, StudioSurface } from '../features/studio/studio-pages'
import type { HubPage } from '../features/hub/hub-pages'
import { requestInlineEdit } from '../lib/inline-edit'
import { closeActiveTab } from '../lib/close-tab'
import { confirmLeaveGuard } from '../lib/navigation-guard'
import { applyTheme, onSystemThemeChange, readThemePreference } from '../lib/theme'
import { botDeckStyleVars, resolveBotDeckLayout } from '../lib/layout'
import { openProject } from '../lib/project-actions'
import { readRecentProjects } from '../lib/recent-projects'
import { restoreSessionIfSameProject, startSessionPersistence } from '../lib/session-persistence'
import type { JournalStore } from '../lib/session-journal'
import { useDebugStore } from '../stores/debug-store'
import { useDeviceStore } from '../stores/device-store'
import { useRunStore } from '../stores/run-store'
import { useTryRunStore } from '../stores/tryrun-store'
import { useWorkspaceStore } from '../stores/workspace-store'
import { ErrorBoundary } from './error-boundary'
import { BotDeckHeader } from './botdeck-header'
import { BotDeckSidebar, type ShellMode, type ShellView } from './botdeck-sidebar'
import { BotDeckStatusBar } from './botdeck-status-bar'
import { useCoreEvents } from './use-core-events'
import { useGlobalKeybindings } from './use-global-keybindings'
import { readShellUrl, shellUrl } from './shell-url'

const NOTICE_DURATION_MS = 4000

// 页面按视图懒加载：启动台/工坊/代码互斥，没必要把三套页面都塞进首屏入口。
const HubPageView = lazy(() => import('../features/hub/hub-pages').then((module) => ({ default: module.HubPageView })))
const BotDevHome = lazy(() => import('../features/bot/bot-dev-home').then((module) => ({ default: module.BotDevHome })))
const StudioHome = lazy(() =>
  import('../features/studio/studio-pages').then((module) => ({ default: module.StudioHome })),
)
const StudioProjectPage = lazy(() =>
  import('../features/studio/studio-pages').then((module) => ({ default: module.StudioProjectPage })),
)
const CodeWorkspace = lazy(() =>
  import('../features/studio/code-workspace').then((module) => ({ default: module.CodeWorkspace })),
)
// 命令面板与项目对话框是覆盖层，不进首屏：它们只在快捷键/按钮触发后挂载，
// 也是 `project-dialog` 里那套焦点陷阱与目录浏览的主要体积（audit C-01）。
const CommandPalette = lazy(() =>
  import('../features/command-palette/command-palette').then((module) => ({
    default: module.CommandPalette,
  })),
)
const ProjectDialog = lazy(() =>
  import('../features/command-palette/project-dialog').then((module) => ({
    default: module.ProjectDialog,
  })),
)

/**
 * 单壳的可注入依赖。
 *
 * `journalStore` 只给测试用：生产走 IndexedDB，jsdom 没有它；组件测试用内存后端
 * 验证“挂载即恢复”这条接线，避免为了测试去 mock 整个 session-persistence 模块
 * （那会把要验的接线一起 mock 掉）。
 */
export interface BotDeckShellProps {
  journalStore?: JournalStore
}

export function BotDeckShell({ journalStore }: BotDeckShellProps = {}) {
  const layout = useWorkspaceStore((state) => state.layout)
  const theme = useWorkspaceStore((state) => state.theme)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const autoReopenLastProject = useWorkspaceStore((state) => state.autoReopenLastProject)
  const projectDialog = useWorkspaceStore((state) => state.projectDialog)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const loadTree = useWorkspaceStore((state) => state.loadTree)
  const toggleAgent = useWorkspaceStore((state) => state.toggleAgent)
  const toggleSidebar = useWorkspaceStore((state) => state.toggleSidebar)
  const toggleBottomPanel = useWorkspaceStore((state) => state.toggleBottomPanel)
  const setBottomPanelTab = useWorkspaceStore((state) => state.setBottomPanelTab)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const saveActive = useWorkspaceStore((state) => state.saveActive)
  const saveAll = useWorkspaceStore((state) => state.saveAll)
  const reopenClosedTab = useWorkspaceStore((state) => state.reopenClosedTab)
  const cycleTab = useWorkspaceStore((state) => state.cycleTab)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const refreshBots = useRunStore((state) => state.refresh)
  const resetBots = useRunStore((state) => state.resetProject)
  const runBotId = useRunStore((state) => state.botId)
  const inspectionNotice = useRunStore((state) => state.inspectionNotice)
  const setDebugBotId = useDebugStore((state) => state.setBotId)
  const setDeviceBotId = useDeviceStore((state) => state.setBotId)
  const setTryRunBotId = useTryRunStore((state) => state.setBotId)
  const refreshDevice = useDeviceStore((state) => state.refresh)
  const debugResume = useDebugStore((state) => state.resume)
  const debugStep = useDebugStore((state) => state.step)

  const [initialUrl] = useState(() => readShellUrl(typeof window === 'undefined' ? '' : window.location.search))
  const [view, setView] = useState<ShellView>(initialUrl.view)
  const [hubPage, setHubPage] = useState<HubPage>(initialUrl.hubPage)
  const [studioPage, setStudioPage] = useState<StudioPage>(initialUrl.studioPage)
  const [studioSurface, setStudioSurface] = useState<StudioSurface>(initialUrl.studioSurface)
  const [paletteMode, setPaletteMode] = useState<PaletteMode | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [drawerOpen, setDrawerOpen] = useState(false)
  const [agentDrawerOpen, setAgentDrawerOpen] = useState(false)
  const noticeTimer = useRef<number | null>(null)
  const shownInspectionNotice = useRef(0)
  const reopenAttempted = useRef(false)
  const urlSynced = useRef(false)
  const [viewportWidth, setViewportWidth] = useState(() => (typeof window === 'undefined' ? 1440 : window.innerWidth))

  useEffect(() => {
    function handleResize(): void {
      setViewportWidth(window.innerWidth)
    }
    window.addEventListener('resize', handleResize)
    return () => window.removeEventListener('resize', handleResize)
  }, [])

  const resolved = resolveBotDeckLayout(layout, viewportWidth)
  const styleVars = botDeckStyleVars(resolved)

  useEffect(() => {
    if (!drawerOpen && !agentDrawerOpen) return
    function handleKey(event: KeyboardEvent): void {
      if (event.key === 'Escape') {
        setDrawerOpen(false)
        setAgentDrawerOpen(false)
      }
    }
    window.addEventListener('keydown', handleKey)
    return () => window.removeEventListener('keydown', handleKey)
  }, [drawerOpen, agentDrawerOpen])

  // 拉宽到桌面布局时两个浮层都没有意义，立刻收回，避免它们继续盖住主区。
  useEffect(() => {
    if (!resolved.compact) {
      setDrawerOpen(false)
      setAgentDrawerOpen(false)
    }
  }, [resolved.compact])

  // 换页面就收起 Agent 浮层；窄屏下它盖住主区，不能跟着跳到下一个页面。
  useEffect(() => {
    setAgentDrawerOpen(false)
  }, [view, hubPage, studioPage, studioSurface])

  const notify = useCallback((message: string) => {
    setNotice(message)
    if (noticeTimer.current !== null) window.clearTimeout(noticeTimer.current)
    noticeTimer.current = window.setTimeout(() => setNotice(null), NOTICE_DURATION_MS)
  }, [])

  useEffect(() => {
    applyTheme(theme)
  }, [theme])

  // 巡检自动恢复是后台事件：不管用户停在哪一页，都用状态栏给一次可见反馈。
  // `id` 单调递增，避免同一对象重渲染时重复弹提示。
  useEffect(() => {
    if (inspectionNotice === null || inspectionNotice.id <= shownInspectionNotice.current) return
    shownInspectionNotice.current = inspectionNotice.id
    const outcome = inspectionNotice.outcome === 'started' ? '已拉起' : '拉起失败'
    notify(
      `巡检自动恢复：${inspectionNotice.botName} 第 ${inspectionNotice.attempt} 次${outcome}` +
        (inspectionNotice.error === null ? '' : `（${inspectionNotice.error}）`),
    )
  }, [inspectionNotice, notify])

  // 跟随系统时，系统换色只改 data-theme 不够：Monaco 读的是 store 的 theme。
  // 常驻监听而不是按当前偏好挂载：偏好可能在运行中从“固定浅/深”切到“跟随系统”，
  // 而解析后的 theme 不一定变化；回调里再读一次偏好，避免固定主题被系统事件改掉。
  useEffect(() => {
    return onSystemThemeChange((next) => {
      if (readThemePreference() !== 'system') return
      useWorkspaceStore.getState().setTheme(next)
    })
  }, [])

  // 页面状态写回查询串：首次挂载用 replaceState（别多一条历史），之后用 pushState。
  useEffect(() => {
    const next = shellUrl({ view, hubPage, studioPage, studioSurface })
    const current = `${window.location.pathname}${window.location.search}`
    if (next !== current) {
      if (urlSynced.current) window.history.pushState(null, '', next)
      else window.history.replaceState(null, '', next)
    }
    urlSynced.current = true
  }, [view, hubPage, studioPage, studioSurface])

  // 浏览器前进/后退：查询串是唯一真源，读回后同步四个状态。
  useEffect(() => {
    function handlePopState(): void {
      if (!confirmLeaveGuard()) {
        // 后退已经改了地址栏；用户取消时把地址推回当前页面，状态保持不变。
        window.history.pushState(null, '', shellUrl({ view, hubPage, studioPage, studioSurface }))
        return
      }
      const next = readShellUrl(window.location.search)
      setView(next.view)
      setHubPage(next.hubPage)
      setStudioPage(next.studioPage)
      setStudioSurface(next.studioSurface)
      urlSynced.current = true
    }
    window.addEventListener('popstate', handlePopState)
    return () => window.removeEventListener('popstate', handlePopState)
  }, [view, hubPage, studioPage, studioSurface])

  useEffect(() => {
    return () => {
      if (noticeTimer.current !== null) window.clearTimeout(noticeTimer.current)
    }
  }, [])

  useEffect(() => {
    if (projectRoot === null) return
    // 换项目先清上一台的选中 bot / 日志，再重播种新项目的列表；否则日志会串项目。
    resetBots()
    void loadTree()
    void refreshBots()
  }, [projectRoot, loadTree, refreshBots, resetBots])

  useEffect(() => {
    const stop = startSessionPersistence(journalStore ? { store: journalStore } : {})
    void restoreSessionIfSameProject()
    return stop
  }, [journalStore])

  // 启动自动重开最近项目：只在用户显式打开偏好时做，且整次启动最多尝试一次。
  // 失败不重试、不弹假成功：`openProject` 自己把原因写进状态栏，项目仍停在启动台。
  useEffect(() => {
    if (reopenAttempted.current) return
    reopenAttempted.current = true
    if (!autoReopenLastProject || projectRoot !== null) return
    const last = readRecentProjects()[0]
    if (!last) return
    void openProject(last.path).catch(() => {
      // 失败已由 openProject 上报；这里只负责不再重试。
    })
  }, [autoReopenLastProject, projectRoot])

  useEffect(() => {
    setDebugBotId(runBotId)
  }, [runBotId, setDebugBotId])

  useEffect(() => {
    setDeviceBotId(runBotId)
    if (runBotId.length > 0) void refreshDevice(runBotId)
  }, [runBotId, setDeviceBotId, refreshDevice])

  useEffect(() => {
    setTryRunBotId(runBotId)
  }, [runBotId, setTryRunBotId])

  useEffect(() => {
    if (view === 'code') setSidebarView('explorer')
  }, [view, setSidebarView])

  useCoreEvents()

  useGlobalKeybindings({
    openPalette: () => setPaletteMode('commands'),
    openQuickOpen: () => setPaletteMode('files'),
    save: () => void saveActive(),
    saveAll: () => void saveAll(),
    closeTab: () => closeActiveTab(),
    reopenTab: () => void reopenClosedTab(),
    nextTab: () => cycleTab(1),
    previousTab: () => cycleTab(-1),
    inlineEdit: () => {
      if (!requestInlineEdit()) notify('没有可编辑的选区：先打开一个文件，把光标放到要改的那一行。')
    },
    run: () => void start(),
    stop: () => void stop(),
    toggleAgent: () => toggleAgent(),
    toggleBottomPanel: () => {
      if (view === 'code') toggleBottomPanel()
      else notify('底部面板只在代码编辑器中显示。')
    },
    showProblems: () => setBottomPanelTab('problems'),
    showSearch: () => openSearch(),
    debugContinue: () => void debugResume(),
    debugStepOver: () => void debugStep('over'),
    debugStepInto: () => void debugStep('into'),
    debugStepOut: () => void debugStep('out'),
  })

  function handleMode(next: ShellMode): void {
    if (next === 'run' && view === 'hub') return
    if (next === 'dev' && view === 'studio' && studioPage === 'overview') return
    if (!confirmLeaveGuard()) return
    setDrawerOpen(false)
    if (next === 'run') setView('hub')
    else {
      setView('studio')
      setStudioPage('overview')
    }
  }

  function handleHubPage(next: HubPage): void {
    if (view === 'hub' && hubPage === next) return
    if (!confirmLeaveGuard()) return
    setDrawerOpen(false)
    setHubPage(next)
    setView('hub')
  }

  function handleStudioHome(): void {
    if (view === 'studio' && studioPage === 'overview' && studioSurface === 'workbench') return
    if (!confirmLeaveGuard()) return
    setDrawerOpen(false)
    setView('studio')
    setStudioPage('overview')
    setStudioSurface('workbench')
  }

  function handleStudioPage(next: StudioPage): void {
    if (view === 'studio' && studioPage === next) return
    if (!confirmLeaveGuard()) return
    setDrawerOpen(false)
    setView('studio')
    setStudioPage(next)
  }

  function handleProject(): void {
    if (view === 'project' && studioSurface === 'workbench') return
    if (!confirmLeaveGuard()) return
    setDrawerOpen(false)
    setView('project')
    setStudioSurface('workbench')
  }

  function handleCode(path?: string): void {
    if (view === 'code' && path === undefined) return
    if (view !== 'code' && !confirmLeaveGuard()) return
    setDrawerOpen(false)
    setView('code')
    setSidebarView('explorer')
    toggleBottomPanel(false)
    if (path !== undefined) void openFile(path)
  }

  function handleCodeTool(tab: Parameters<typeof setBottomPanelTab>[0]): void {
    setDrawerOpen(false)
    setBottomPanelTab(tab)
    toggleBottomPanel(false)
  }

  function handleSurface(next: StudioSurface): void {
    if (view === 'project' && studioSurface === next) return
    if (!confirmLeaveGuard()) return
    setDrawerOpen(false)
    setStudioSurface(next)
    setView('project')
  }

  function handleToggleAgent(): void {
    if (!resolved.compact) {
      toggleAgent()
      return
    }
    // 窄屏只有一个浮层：打开 Agent 底 drawer 时先收起导航，避免两块遮罩叠在一起。
    setDrawerOpen(false)
    setAgentDrawerOpen((open) => !open)
  }

  function handleToggleSidebar(): void {
    setAgentDrawerOpen(false)
    if (!resolved.compact) {
      toggleSidebar()
      return
    }
    // 抽屉是临时覆盖层，不写回“用户把侧栏收起来了”的持久偏好。
    setDrawerOpen((open) => !open)
  }

  return (
    <div
      className="bd-shell"
      style={styleVars}
      data-shell="botdeck"
      data-view={view}
      data-compact={resolved.compact ? 'on' : 'off'}
      data-agent={resolved.agentVisible ? 'on' : 'off'}
      data-agent-drawer={agentDrawerOpen ? 'on' : 'off'}
    >
      <BotDeckHeader
        view={view}
        hubPage={hubPage}
        studioPage={studioPage}
        onOpenPalette={() => setPaletteMode('commands')}
        onStudioHome={handleStudioHome}
        onProject={handleProject}
        onToggleAgent={handleToggleAgent}
        onToggleSidebar={handleToggleSidebar}
        compact={resolved.compact}
        agentOpen={agentDrawerOpen}
      />

      {resolved.compact && (drawerOpen || agentDrawerOpen) ? (
        <button
          type="button"
          className="bd-drawer-backdrop"
          aria-label={agentDrawerOpen ? '关闭 Agent 面板遮罩' : '关闭导航抽屉'}
          onClick={() => {
            setDrawerOpen(false)
            setAgentDrawerOpen(false)
          }}
        />
      ) : null}

      {(resolved.compact ? drawerOpen : resolved.sidebarVisible) ? (
        <BotDeckSidebar
          overlay={resolved.compact}
          view={view}
          hubPage={hubPage}
          studioPage={studioPage}
          studioSurface={studioSurface}
          onMode={handleMode}
          onHubPage={handleHubPage}
          onStudioHome={handleStudioHome}
          onStudioPage={handleStudioPage}
          onSurface={handleSurface}
          onProject={handleProject}
          onCode={() => handleCode()}
          onCodeTool={handleCodeTool}
        />
      ) : null}

      <main
        className="bd-main"
        aria-label={
          view === 'hub' ? '启动台' : view === 'studio' ? 'Bot 工坊' : view === 'project' ? '工坊项目' : '代码编辑器'
        }
      >
        <ErrorBoundary
          name="主工作区"
          resetKey={`${projectRoot ?? ''}:${view}:${hubPage}:${studioPage}:${studioSurface}`}
        >
          <Suspense
            fallback={
              <div className="bd-page" role="status" aria-live="polite">
                <div className="bd-card bd-card--center">
                  {view === 'code' ? '正在加载编辑器（首次打开需要载入 Monaco 组件）…' : '正在加载视图…'}
                </div>
              </div>
            }
          >
            {view === 'hub' ? (
              <HubPageView
                page={hubPage}
                onNavigate={handleHubPage}
                onOpenDev={() => handleMode('dev')}
                onOpenBot={() => handleSurface('settings')}
                onOpenSettings={() => handleSurface('settings')}
                onOpenChannels={() => handleSurface('channels')}
              />
            ) : null}
            {view === 'studio' && studioPage === 'overview' ? (
              <BotDevHome
                onOpenRun={() => handleMode('run')}
                onOpenProjectPage={handleProject}
                onOpenCode={handleCode}
                onSurface={handleSurface}
                onPage={handleStudioPage}
                onNewProject={() => showProjectDialog('create')}
              />
            ) : null}
            {view === 'studio' && studioPage !== 'overview' ? (
              <StudioHome page={studioPage} onPage={handleStudioPage} />
            ) : null}
            {view === 'project' ? (
              <StudioProjectPage
                surface={studioSurface}
                onSurface={handleSurface}
                onOpenCode={handleCode}
                onStudioHome={handleStudioHome}
              />
            ) : null}
            {view === 'code' ? (
              <CodeWorkspace
                bottomPanelVisible={resolved.bottomPanelVisible}
                onQuickOpen={() => setPaletteMode('files')}
                onOpenProject={() => showProjectDialog('open')}
              />
            ) : null}
          </Suspense>
        </ErrorBoundary>
      </main>

      {resolved.agentVisible || (resolved.compact && agentDrawerOpen) ? (
        <aside
          className={resolved.compact ? 'bd-agent bd-agent--sheet' : 'bd-agent'}
          aria-label="Agent 栏"
          role={resolved.compact ? 'dialog' : undefined}
          aria-modal={resolved.compact ? true : undefined}
        >
          <ErrorBoundary name="Agent">
            <AgentPanel />
          </ErrorBoundary>
        </aside>
      ) : null}

      <BotDeckStatusBar view={view} studioPage={studioPage} notice={notice} />

      {paletteMode !== null ? (
        <Suspense fallback={null}>
          <CommandPalette mode={paletteMode} onClose={() => setPaletteMode(null)} onNotice={notify} />
        </Suspense>
      ) : null}
      {projectDialog !== null ? (
        <Suspense fallback={null}>
          <ProjectDialog onNotice={notify} />
        </Suspense>
      ) : null}
    </div>
  )
}
