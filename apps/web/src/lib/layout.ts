import type { CSSProperties } from 'react'

/**
 * IDE 布局的唯一真源（docs/06-ide.md §2）。
 *
 * 侧栏 / Agent 栏 / 底部面板的宽度与折叠阈值只在这里定义：
 * 组件不得写死数值，只能读这里导出的常量、`clamp*` 函数或 `resolveLayout()` 结果。
 */

/** 活动栏宽度（图标列，固定）。 */
export const ACTIVITY_BAR_WIDTH = 48
/** 状态栏高度（固定）。 */
export const STATUS_BAR_HEIGHT = 24
/** 分隔条命中区厚度（拖拽手柄）。 */
export const DIVIDER_SIZE = 5
/** 文件树每层缩进。 */
export const TREE_INDENT = 12

/** 侧栏 240–420，默认 280。 */
export const SIDEBAR_MIN_WIDTH = 240
export const SIDEBAR_MAX_WIDTH = 420
export const SIDEBAR_DEFAULT_WIDTH = 280

/** Agent 栏 320–560，默认 380。 */
export const AGENT_MIN_WIDTH = 320
export const AGENT_MAX_WIDTH = 560
export const AGENT_DEFAULT_WIDTH = 380

/**
 * BotDeck 单壳的固定高度。
 *
 * 这些值不进 `LayoutState`：header / statusbar 不是用户可拖的，只是契约尺寸。
 * 放在这里而不是 CSS 里，是为了让 `botDeckStyleVars()` 与所有面板尺寸仍只有一个来源。
 */
export const BOTDECK_HEADER_HEIGHT = 64
export const BOTDECK_STATUS_BAR_HEIGHT = 26

/** BotDeck 侧栏 220–300：236 是静态预览核对过的默认值。 */
export const BOTDECK_SIDEBAR_MIN_WIDTH = 220
export const BOTDECK_SIDEBAR_MAX_WIDTH = 300
export const BOTDECK_SIDEBAR_DEFAULT_WIDTH = 236

/**
 * 单壳窄屏断点：低于它侧栏改成抽屉浮层、Agent 栏强制折叠。
 *
 * 760 是「平板竖屏 / 手机横屏」交界；桌面 Tauri 的最小窗口 960 不受影响，
 * 这条只服务浏览器预览与未来移动宿主。
 */
export const BOTDECK_COMPACT_BREAKPOINT = 760

/** BotDeck 的 Agent 栏沿用 IDE 的最小/最大宽度，默认更窄一点。 */
export const BOTDECK_AGENT_DEFAULT_WIDTH = 372

/** 底部面板 160–400，默认 220。 */
export const BOTTOM_PANEL_MIN_HEIGHT = 160
export const BOTTOM_PANEL_MAX_HEIGHT = 400
export const BOTTOM_PANEL_DEFAULT_HEIGHT = 220

/** 拖拽时的键盘步长（px）。 */
export const RESIZE_STEP = 8
export const RESIZE_STEP_LARGE = 32

/**
 * 调试面板里"调用栈"一列的宽度（px）。
 *
 * 调试面板本体挂在底部面板的 `--bottom-panel-height` 上（尺寸与开合唯一真源仍是
 * `resolveLayout`），这里只给内部分栏一个常量，免得组件里出现字面量像素。
 */
export const DEBUG_STACK_WIDTH = 240

/**
 * 侧栏当前显示哪个视图。
 *
 * 八个面按"bot 的生命周期"排（2026-11-21 首页改造）：
 * - `home` 首页：这个 bot 是谁、能不能跑、现在在做什么（**整页面**）；
 * - 编写：`capabilities`（hbot.json）/ `docs`（整页面）/ `explorer`（代码）；
 * - 运行：`channels`（真实渠道）；
 * - 观察：`conversations` / `board`（整页面，作业与等待的唯一完整面）；
 * - 工具：`settings`。
 *
 * 面只是"看什么"，不改变编辑区：文件仍然在编辑区的标签里。
 *
 * 放在 layout.ts 而不是 store 里：它和布局一起被持久化（见 `lib/layout-prefs.ts`），
 * 而且组件只从这里取类型，避免"布局真源"和"页签类型"分成两处分头维护。
 */
export type SidebarView =
  | 'home'
  | 'capabilities'
  | 'conversations'
  | 'channels'
  // 首页 / 看板 / 文档是要整页宽度的面：它们的正文渲染在主区域，侧栏只放清单/统计。
  | 'board'
  | 'docs'
  | 'explorer'
  | 'settings'

/**
 * 面的显示名（命令面板的「打开 X」命令从这份枚举派生）。
 *
 * 放在这里而不是组件里：面是布局的一部分，命令面板只允许从枚举生成命令，
 * 面的名字必须和面的枚举同生共死 —— 加一个面时漏改这里会编译不过（Record 穷尽）。
 */
export const SIDEBAR_VIEW_TITLES: Record<SidebarView, string> = {
  home: '首页',
  capabilities: '能力',
  conversations: '会话',
  channels: '渠道',
  board: '看板',
  docs: '文档',
  explorer: '资源管理器',
  settings: '设置',
}

/** 面的全量清单（顺序即命令面板里的顺序），由 `SIDEBAR_VIEW_TITLES` 派生。 */
export const SIDEBAR_VIEWS: readonly SidebarView[] = Object.keys(
  SIDEBAR_VIEW_TITLES,
) as SidebarView[]

/**
 * 底部面板当前页签（同样随布局一起持久化）。
 * `tryrun` 是「本地试跑」面板，`device` 是「设备能力」面板（docs/09-device-capability.md），
 * `replay` 是「事件回放」面板（用当前代码重跑历史入站事件并逐条对账）。
 */
export type BottomPanelTab =
  | 'logs'
  | 'problems'
  | 'search'
  | 'debug'
  | 'tryrun'
  | 'device'
  | 'replay'

/** 可持久化的布局状态（只存"用户意图"，不存像素级派生值）。 */
export interface LayoutState {
  sidebarWidth: number
  agentWidth: number
  bottomPanelHeight: number
  sidebarCollapsed: boolean
  agentCollapsed: boolean
  bottomPanelCollapsed: boolean
}

export const DEFAULT_LAYOUT: LayoutState = {
  sidebarWidth: SIDEBAR_DEFAULT_WIDTH,
  agentWidth: AGENT_DEFAULT_WIDTH,
  bottomPanelHeight: BOTTOM_PANEL_DEFAULT_HEIGHT,
  sidebarCollapsed: false,
  agentCollapsed: false,
  bottomPanelCollapsed: false,
}

/**
 * 把数值夹到 [min, max]。
 * 非有限数（NaN / Infinity）回落到 min，避免把布局算成 NaN 后整块面板消失。
 */
export function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min
  const lower = Math.min(min, max)
  const upper = Math.max(min, max)
  return Math.min(Math.max(value, lower), upper)
}

export function clampSidebarWidth(width: number): number {
  return clamp(width, SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
}

/** BotDeck 单壳的侧栏与 IDE 侧栏是两个尺度：236 是单壳预览核对过的默认值。 */
export function clampBotDeckSidebarWidth(width: number): number {
  return clamp(width, BOTDECK_SIDEBAR_MIN_WIDTH, BOTDECK_SIDEBAR_MAX_WIDTH)
}

export function clampAgentWidth(width: number): number {
  return clamp(width, AGENT_MIN_WIDTH, AGENT_MAX_WIDTH)
}

export function clampBottomPanelHeight(height: number): number {
  return clamp(height, BOTTOM_PANEL_MIN_HEIGHT, BOTTOM_PANEL_MAX_HEIGHT)
}

/** 解析后的布局：折叠时尺寸为 0，其余已 clamp。 */
export interface ResolvedLayout {
  activityBarWidth: number
  statusBarHeight: number
  dividerSize: number
  sidebarWidth: number
  agentWidth: number
  bottomPanelHeight: number
  sidebarVisible: boolean
  agentVisible: boolean
  bottomPanelVisible: boolean
}

/**
 * 编辑区的最小宽度（px）：窗口再小也不能把代码挤没（P1-9 最小窗口）。
 *
 * 960×600 的 7 英寸窗口是验收线。没有它时侧栏 + Agent 栏会把编辑区压到
 * 200px 出头，Monaco 里一行代码要横向滚三次，等于没有编辑区。
 */
export const EDITOR_MIN_WIDTH = 320

/**
 * 侧栏 + Agent 栏能占的最大宽度：视口扣掉活动栏、两条分隔线和编辑区下限。
 *
 * 分隔线按「显示了几块」逐条减（折叠的面不画分隔线），调用方不必自己算。
 */
export function freeWidthForPanels(viewportWidth: number, sidebarVisible = true): number {
  const sidebarDivider = sidebarVisible ? DIVIDER_SIZE : 0
  return viewportWidth - ACTIVITY_BAR_WIDTH - EDITOR_MIN_WIDTH - sidebarDivider - DIVIDER_SIZE
}

/**
 * 唯一的布局解析入口：组件只能消费它的输出。
 *
 * `viewportWidth` 省略（或非有限数）时不做窗口宽度钳制 —— 那是「还没量到视口」的
 * 首帧与 node 测试环境，保持旧行为，不能把整块面板算成 NaN 或 0。
 *
 * 钳制规则（P1-9）：侧栏 + Agent 栏不得超过 `freeWidthForPanels()`。先压 Agent 栏
 * 宽度（不低于 `AGENT_MIN_WIDTH`）；压到下限仍放不下就自动折叠 Agent 栏，把空间
 * 还给编辑区。侧栏保持用户设定的宽度（有下限），因为它是导航，先砍它用户就找不到文件。
 */
export function resolveLayout(state: LayoutState, viewportWidth?: number): ResolvedLayout {
  const sidebarVisible = !state.sidebarCollapsed
  const sidebarWidth = sidebarVisible ? clampSidebarWidth(state.sidebarWidth) : 0
  let agentVisible = !state.agentCollapsed
  let agentWidth = agentVisible ? clampAgentWidth(state.agentWidth) : 0

  if (agentVisible && typeof viewportWidth === 'number' && Number.isFinite(viewportWidth)) {
    const freeForAgent = freeWidthForPanels(viewportWidth, sidebarVisible) - sidebarWidth
    if (freeForAgent < AGENT_MIN_WIDTH) {
      // 连 Agent 栏的宽度下限都放不下：自动折叠，比把它裁到 200px 更像是「还能用」。
      agentVisible = false
      agentWidth = 0
    } else {
      agentWidth = Math.min(agentWidth, Math.floor(freeForAgent))
    }
  }

  return {
    activityBarWidth: ACTIVITY_BAR_WIDTH,
    statusBarHeight: STATUS_BAR_HEIGHT,
    dividerSize: DIVIDER_SIZE,
    sidebarWidth,
    agentWidth,
    bottomPanelHeight: state.bottomPanelCollapsed ? 0 : clampBottomPanelHeight(state.bottomPanelHeight),
    sidebarVisible,
    agentVisible,
    bottomPanelVisible: !state.bottomPanelCollapsed,
  }
}

/**
 * 把解析结果转成 CSS 自定义属性，挂在 `.ide` 根节点上。
 * CSS 里用 `var(--sidebar-width)`，保证宽度只有 layout.ts 一个出处。
 */
export function layoutStyleVars(layout: ResolvedLayout): CSSProperties {
  const vars: Record<string, string> = {
    '--activity-bar-width': `${layout.activityBarWidth}px`,
    '--status-bar-height': `${layout.statusBarHeight}px`,
    '--divider-size': `${layout.dividerSize}px`,
    '--sidebar-width': `${layout.sidebarWidth}px`,
    '--agent-width': `${layout.agentWidth}px`,
    '--bottom-panel-height': `${layout.bottomPanelHeight}px`,
  }
  // CSS 自定义属性不在 React.CSSProperties 的类型里，这里是有意为之的唯一转换点。
  return vars as unknown as CSSProperties
}

/**
 * BotDeck 单壳的布局解析：没有活动栏、header/statusbar 更高。
 *
 * 规则与 `resolveLayout` 一样，只把活动栏那 48px 去掉、侧栏换成单壳尺度：
 * 窗口放不下 Agent 栏时先折叠 Agent，而不是把编辑区压没。侧栏仍优先保留。
 */
export interface BotDeckResolvedLayout {
  headerHeight: number
  statusBarHeight: number
  dividerSize: number
  sidebarWidth: number
  agentWidth: number
  bottomPanelHeight: number
  sidebarVisible: boolean
  agentVisible: boolean
  bottomPanelVisible: boolean
  /** 窄屏：侧栏变抽屉浮层、Agent 栏无论如何不占列。 */
  compact: boolean
}

export function resolveBotDeckLayout(
  state: LayoutState,
  viewportWidth?: number,
): BotDeckResolvedLayout {
  const compact =
    typeof viewportWidth === 'number' &&
    Number.isFinite(viewportWidth) &&
    viewportWidth < BOTDECK_COMPACT_BREAKPOINT
  const sidebarVisible = !state.sidebarCollapsed
  // 抽屉是临时浮层，用户桌面端把侧栏折叠过也必须有可读宽度；不能沿用 0。
  const sidebarWidth = compact || sidebarVisible ? clampBotDeckSidebarWidth(state.sidebarWidth) : 0
  let agentVisible = !state.agentCollapsed
  let agentWidth = agentVisible ? clampAgentWidth(state.agentWidth) : 0

  if (compact) {
    // 窄屏先保内容：Agent 栏一律让位，侧栏不占网格列（由壳按抽屉浮层渲染）。
    agentVisible = false
    agentWidth = 0
  } else if (agentVisible && typeof viewportWidth === 'number' && Number.isFinite(viewportWidth)) {
    // 单壳没有活动栏：视口 − 侧栏 − 编辑区下限 − 两条分隔线。
    const freeForAgent =
      viewportWidth - sidebarWidth - EDITOR_MIN_WIDTH - DIVIDER_SIZE * 2
    if (freeForAgent < AGENT_MIN_WIDTH) {
      agentVisible = false
      agentWidth = 0
    } else {
      agentWidth = Math.min(agentWidth, Math.floor(freeForAgent))
    }
  }

  return {
    headerHeight: BOTDECK_HEADER_HEIGHT,
    statusBarHeight: BOTDECK_STATUS_BAR_HEIGHT,
    dividerSize: DIVIDER_SIZE,
    sidebarWidth,
    agentWidth,
    bottomPanelHeight: state.bottomPanelCollapsed
      ? 0
      : clampBottomPanelHeight(state.bottomPanelHeight),
    sidebarVisible,
    agentVisible,
    bottomPanelVisible: !state.bottomPanelCollapsed,
    compact,
  }
}

/** BotDeck 单壳的 CSS 变量；与 `layoutStyleVars` 同形，但多了 header/statusbar。 */
export function botDeckStyleVars(layout: BotDeckResolvedLayout): CSSProperties {
  const vars: Record<string, string> = {
    '--bd-header-height': `${layout.headerHeight}px`,
    '--bd-statusbar-height': `${layout.statusBarHeight}px`,
    '--status-bar-height': `${layout.statusBarHeight}px`,
    '--divider-size': `${layout.dividerSize}px`,
    '--sidebar-width': `${layout.sidebarWidth}px`,
    '--agent-width': `${layout.agentWidth}px`,
    '--bottom-panel-height': `${layout.bottomPanelHeight}px`,
  }
  return vars as unknown as CSSProperties
}