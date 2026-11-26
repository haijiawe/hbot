/**
 * 布局 / 侧栏 / 底部页签的持久化（localStorage）。
 *
 * 为什么这里用 localStorage 而缓冲区用 IndexedDB：这些是几十字节的小数据，同步读出来
 * 首帧就能用（不会像 IndexedDB 那样先闪一下默认布局再跳），配额也完全够。1 MB 的源文件
 * 才必须进 IndexedDB（见 `lib/session-journal.ts`）。
 */

import {
  DEFAULT_LAYOUT,
  clampAgentWidth,
  clampBottomPanelHeight,
  clampSidebarWidth,
  type BottomPanelTab,
  type LayoutState,
  type SidebarView,
} from './layout'
import { DEFAULT_THEME, isTheme, type Theme } from './theme'

/** 存储键：布局 + 侧栏视图 + 底部页签。 */
export const LAYOUT_STORAGE_KEY = 'hbot.ide.workspace-prefs'

/**
 * 偏好存档的版本。
 *
 * 版本只在"面的语义变了"时才升 —— 升版本等于把用户的侧栏选择作废一次，
 * 换来的是不把旧 ID 解释成新面（那会让用户以为界面坏了）。
 * - v1（两层：资源管理器 / 设置）→ v2：六个 bot 视角 + 两个旧视图，默认改成概览；
 * - v2 → v3（2026-11-21 首页改造）：`overview` 并入 `home`，`bots` 与 `runtime` 两个面撤销
 *   （启停与数字都进了首页）。旧 ID 在 v3 里不存在，照搬会落到"没有这个面"。
 */
export const PREFS_VERSION = 3

/** 可持久化的工作区偏好（标签页与未保存缓冲区不在这里，见 journal）。 */
export interface WorkspacePrefs {
  version: number
  /** 浅色是默认（Mino 的形态）；深色是同一套变量的另一组取值。 */
  theme: Theme
  layout: LayoutState
  sidebarView: SidebarView
  bottomPanelTab: BottomPanelTab
  /**
   * 启动时自动打开最近项目；默认开启，显式 `false` 才关闭。
   *
   * 首次启动没有最近项目时仍然停在启动台，不会凭空造一个项目；这个开关只影响
   * "已经选过项目"的后续启动。
   */
  autoReopenLastProject: boolean
}

export const DEFAULT_WORKSPACE_PREFS: WorkspacePrefs = {
  version: PREFS_VERSION,
  theme: DEFAULT_THEME,
  layout: DEFAULT_LAYOUT,
  sidebarView: 'home',
  bottomPanelTab: 'logs',
  autoReopenLastProject: true,
}

const SIDEBAR_VIEWS: readonly SidebarView[] = [
  'home',
  'capabilities',
  'conversations',
  'channels',
  'board',
  'docs',
  'explorer',
  'settings',
]
const BOTTOM_PANEL_TABS: readonly BottomPanelTab[] = [
  'logs',
  'problems',
  'search',
  'debug',
  'tryrun',
  'device',
  'replay',
]

/** 只要求 localStorage 的两个方法，测试可以注入假的（node 环境没有 localStorage）。 */
export interface PrefsStorage {
  getItem: (key: string) => string | null
  setItem: (key: string, value: string) => void
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function readWidth(value: unknown, fallback: number, clampFn: (width: number) => number): number {
  return typeof value === 'number' && Number.isFinite(value) ? clampFn(value) : fallback
}

/**
 * 把存储里读到的东西校验成偏好。
 *
 * 逐字段兜底：只有一条坏字段时其余偏好仍然生效，整份坏掉时才回落默认值 ——
 * 布局是纯表现层，绝不因为存档坏了让 IDE 起不来。
 */
export function sanitizePrefs(raw: unknown): WorkspacePrefs {
  if (!isRecord(raw)) return DEFAULT_WORKSPACE_PREFS
  const layout = isRecord(raw.layout) ? raw.layout : {}
  // v1 存档的侧栏值不采信（那时只有资源管理器 / 设置两项，见 PREFS_VERSION 的注释）。
  const current = raw.version === PREFS_VERSION
  const sidebarView = current ? SIDEBAR_VIEWS.find((view) => view === raw.sidebarView) : undefined
  const bottomPanelTab = BOTTOM_PANEL_TABS.find((tab) => tab === raw.bottomPanelTab)
  return {
    version: PREFS_VERSION,
    // 主题不跟版本门：老存档没有这个字段就是浅色，有就照办（深色是新选项，不存在"旧界面的默认值"）。
    theme: isTheme(raw.theme) ? raw.theme : DEFAULT_THEME,
    layout: {
      sidebarWidth: readWidth(layout.sidebarWidth, DEFAULT_LAYOUT.sidebarWidth, clampSidebarWidth),
      agentWidth: readWidth(layout.agentWidth, DEFAULT_LAYOUT.agentWidth, clampAgentWidth),
      bottomPanelHeight: readWidth(
        layout.bottomPanelHeight,
        DEFAULT_LAYOUT.bottomPanelHeight,
        clampBottomPanelHeight,
      ),
      sidebarCollapsed: layout.sidebarCollapsed === true,
      agentCollapsed: layout.agentCollapsed === true,
      bottomPanelCollapsed: layout.bottomPanelCollapsed === true,
    },
    sidebarView: sidebarView ?? DEFAULT_WORKSPACE_PREFS.sidebarView,
    bottomPanelTab: bottomPanelTab ?? DEFAULT_WORKSPACE_PREFS.bottomPanelTab,
    // 默认开启：老存档没有这个字段时按 true；只有用户显式存了 `false` 才关闭。
    // 非布尔坏值不采信，回默认值而不是把 `"false"` 当真。
    autoReopenLastProject:
      typeof raw.autoReopenLastProject === 'boolean'
        ? raw.autoReopenLastProject
        : DEFAULT_WORKSPACE_PREFS.autoReopenLastProject,
  }
}

/** 浏览器里的 localStorage；没有（node / 受限 iframe）时返回 null。 */
function defaultStorage(): PrefsStorage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    // 某些沙箱 iframe 里访问 localStorage 本身就抛 SecurityError：
    // 这里吞掉是"没有存储可用"，不是"写失败被忽略"——写失败会照常抛给调用方。
    return null
  }
}

/** 读偏好。读失败（JSON 坏了 / 没有存储）回落默认值。 */
export function readPrefs(storage: PrefsStorage | null = defaultStorage()): WorkspacePrefs {
  if (storage === null) return DEFAULT_WORKSPACE_PREFS
  try {
    const raw = storage.getItem(LAYOUT_STORAGE_KEY)
    if (raw === null) return DEFAULT_WORKSPACE_PREFS
    return sanitizePrefs(JSON.parse(raw))
  } catch {
    // 存档坏了就回默认布局：不阻塞启动，也不静默改用户数据（只读，不重写）。
    return DEFAULT_WORKSPACE_PREFS
  }
}

/**
 * 写偏好。**失败直接抛**（配额满 / 隐私模式）：调用方在 workspace-store 里把它转成
 * `error` 显示出来，不做"写不进去也当成功"的静默降级。
 */
export function writePrefs(prefs: WorkspacePrefs, storage: PrefsStorage | null = defaultStorage()): void {
  if (storage === null) return
  storage.setItem(LAYOUT_STORAGE_KEY, JSON.stringify(prefs))
}