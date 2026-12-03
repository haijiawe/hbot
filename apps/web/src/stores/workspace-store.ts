/**
 * workspaceStore：文件树、打开的 tab、脏标记、布局。
 *
 * 铁律：store 之间不互相 import / set；跨域只走 `dispatch(command)` 或 `lib/events.ts`。
 * 也不直接读写磁盘：所有文件 IO 都经 `dispatch()` 到核心。
 */

import { create } from 'zustand'
import type { ApplySnapshot } from '../lib/edit-apply'
import { errorMessage } from '../lib/format'
import type { CoreEvent, Diagnostic, FileNode } from '../lib/ipc'
import { DIAGNOSTIC_SEVERITY_ORDER, dispatch } from '../lib/ipc'
import {
  clampAgentWidth,
  clampBottomPanelHeight,
  clampSidebarWidth,
  type BottomPanelTab,
  type LayoutState,
  type SidebarView,
} from '../lib/layout'
import { PREFS_VERSION, readPrefs, writePrefs, type WorkspacePrefs } from '../lib/layout-prefs'
import type { ManifestView } from '../lib/bot-manifest'
import { parseManifest } from '../lib/bot-manifest'
import type { SessionSnapshot } from '../lib/session-journal'
import type { Theme } from '../lib/theme'
import { closeTabPatch, cycleTabPath, renameTabPatch, reopenTabPatch } from './workspace-tab-ops'

/** 从项目根取显示名；同时接受 Windows 的 `\`、POSIX 的 `/` 与 `\\?\` 前缀。 */
function lastPathSegment(root: string): string {
  const trimmed = root.replace(/[\\/]+$/, '')
  const parts = trimmed.split(/[\\/]/)
  return parts[parts.length - 1] || root
}

/**
 * 底部面板页签。搜索结果、问题、调试暂停现场共用这一块区域
 * （布局数值只来自 `lib/layout.ts`）。
 *
 * 类型本身住在 `lib/layout.ts`（与布局一起持久化），这里转出去是为了保住既有
 * `from '../stores/workspace-store'` 的 import 路径。
 */
export type { BottomPanelTab, SidebarView }

/** 光标位置（1-based）。切项目/重开时按 path 恢复。 */
export interface CursorPosition {
  line: number
  column: number
}

/**
 * "跳转到某文件的某一行"的意图。
 *
 * 为什么不直接从 `features/editor/editor-surface.tsx` 导出 `openAt`：那个文件静态
 * `import * as monaco`，从任何组件静态 import 它都会把 Monaco 拉进入口 chunk
 * （首屏体积 ≈ 266 kB → 1.5 MB）。所以跳行意图放 store，由编辑器自己消费 ——
 * `seq` 让"同一行连点两次"也能再次触发（state 引用变化才会重跑 effect）。
 */
export interface RevealRequest {
  path: string
  /** 1-based 行号（核心的 `SearchMatch.line` 就是 1-based）。 */
  line: number
  /**
   * 1-based 列号。可选：搜索结果 / 栈帧只知道行号时省略，编辑器回落到第 1 列；
   * 「转到定义」能拿到 TS worker 的精确 `textSpan`，带上列号避免落在行首。
   */
  column?: number
  seq: number
}

export interface EditorTab {
  path: string
  dirty: boolean
  /** 最后一次读/写成功的磁盘版本，用于 M1 的外部改动检测。 */
  version: number
}

/**
 * 刚关闭的标签现场。
 *
 * 不落盘：这是“撤销关闭”的短期栈，不是会话恢复。超过 `MAX_CLOSED_TABS` 就丢最旧的。
 * 缓冲区存的是引用；干净标签与 `contents`/`saved` 共享同一个字符串，不额外复制字节。
 */
export interface ClosedTab {
  path: string
  content: string | undefined
  saved: string | undefined
  cursor: CursorPosition | undefined
  version: number
  /** 关闭前在标签栏里的位置，重开时插回原处（越界就夹到末尾）。 */
  index: number
  dirty: boolean
}

/** 项目对话框的两种模式：「打开项目…」/「新建项目…」。 */
export type ProjectDialogMode = 'open' | 'create' | 'remote'

/**
 * Agent 刚生成、但还没打开的项目。
 *
 * 这是 `project.created` 事件的 UI 现场：核心在 `project_create`（Agent 工具）里
 * 只生成不切换，前端用它显示「打开项目」卡片。打开动作必须由用户点击，走
 * `openProject`（先 flush 未保存缓冲区），不能由事件自动切。
 */
export interface CreatedProject {
  path: string
  name: string
}

/** `undoLastApply` 实际动了哪些路径（界面据此说明"哪些退回去了、哪些没动"）。 */
export interface UndoApplyResult {
  /** 缓冲区已回到应用前文本的文件。 */
  restored: string[]
  /** 这次 Diff 新建、标签已从编辑器移除的文件（**磁盘上的文件仍在**，见 `undoLastApply`）。 */
  closed: string[]
  /** 应用前没缓冲区、应用后出现了标签，但里面已经有用户改动 —— 留给用户，不动它。 */
  kept: string[]
}

export interface WorkspaceState {
  rootName: string
  /**
   * 当前打开项目的根目录（核心 `project_open` 返回的规范化绝对路径）。
   *
   * 它是 journal 快照里的项目身份：恢复未保存缓冲区时只有"快照的项目根 === 这里的值"
   * 才允许写回（见 `lib/session-persistence.ts` 的 `isSameProject`）。启动时还没有打开
   * 项目，所以是 `null`——`null` 与任何快照都不匹配，宁可少恢复一次也不能串项目。
   */
  projectRoot: string | null
  files: FileNode[]
  treeLoaded: boolean
  /** 打开缓冲区的当前文本，按 path 索引。 */
  contents: Record<string, string>
  /** 最后一次读/写成功的磁盘文本，用于计算 dirty。 */
  saved: Record<string, string>
  tabs: EditorTab[]
  activePath: string | null
  /** 最近关闭的标签，供「重新打开关闭的标签」使用；切项目时清空。 */
  closedTabs: ClosedTab[]
  /** 每个打开文件的光标位置（编辑器上报，恢复会话时写回）。 */
  cursors: Record<string, CursorPosition>
  layout: LayoutState
  /** 浅色 / 深色。写进 `<html data-theme>`，见 lib/theme.ts。 */
  theme: Theme
  sidebarView: SidebarView
  /**
   * 文档面选中的文件（相对项目根的路径）。
   *
   * 不进 prefs：它是"这一眼在看哪份"，不是布局偏好；换项目时随 `files` 一起回落。
   */
  docPath: string
  bottomPanelTab: BottomPanelTab
  /** 启动时自动重开最近项目（显式 opt-in，默认关）。 */
  autoReopenLastProject: boolean
  error: string | null
  /** 待执行的"跳行"意图；编辑器消费后不清空（`seq` 保证重复点击也生效）。 */
  reveal: RevealRequest | null
  /**
   * 当前诊断（问题面板的数据源）。
   *
   * 一个扁平列表而不是按文件分桶：面板本来就是"全部问题"一栏，分组只影响展示顺序，
   * 排序在 `sortDiagnostics` 里做一次（严重级 → 路径 → 行号）。空数组 = 没有诊断，
   * 与"还没查过"是同一件事（面板文案一样，不需要第三种状态）。
   */
  diagnostics: Diagnostic[]
  /**
   * 清单（`hbot.json`）的只读视图（`null` = 还没读或没有项目）。
   *
   * 它只回答"声明了什么"：装配（宿主有没有接上模型/设备）与授权（用户有没有批）
   * 是另外两层，面板必须分开显示（ADR-0005）。
   */
  manifest: ManifestView | null
  /** 读清单失败的人话原因；成功时清空。 */
  manifestError: string | null
  /**
   * 最近一次读到的 `bots.json` 原文（`null` = 没读或没有这个文件）。
   *
   * 渠道面板要显示"这个项目声明了哪些平台"，而 `bot_list` 只返回已经落库的 bot；
   * 没启动过的声明不在库里。原文留着是为了让面板能说清"哪份文件解析失败"。
   */
  botsFile: string | null
  /** 读 `bots.json` 失败的人话原因。 */
  botsFileError: string | null
  /**
   * 当前打开着的项目对话框（`null` = 没有对话框）。
   *
   * 为什么放在 store 而不是命令面板的局部 state：命令面板只负责"发起"，执行完命令就
   * 卸载了，真正渲染对话框的是 `app/botdeck-shell.tsx`。跨组件的界面意图一律走 store
   * （同 `reveal`），否则得给面板加一堆回调 props。
   */
  projectDialog: ProjectDialogMode | null
  /** 新建项目时预选的模板 id（`null` = 标准脚手架）；由模板库「从模板创建」传入。 */
  projectTemplate: string | null
  /** Agent 刚生成、等待用户点击「打开项目」的项目；`null` = 没有待打开项。 */
  createdProject: CreatedProject | null
  /**
   * 最近一次成功应用的「应用前快照」（`null` = 没有可撤销的应用）。
   *
   * 为什么放在这里而不是 `agent-store`：撤销要同时回退**多个文件**的缓冲区与标签，
   * 而 Monaco 的撤销栈按 model 各自独立（一次 Ctrl+Z 只退当前文件），所以必须先留一份
   * "应用那一刻"的文本才能整组退回去。快照是编辑器现场的一部分，跟 `contents` 同域。
   */
  lastApply: ApplySnapshot | null

  loadTree: () => Promise<void>
  /** 记下当前项目根（`project_open` 成功后由 `lib/session-persistence.ts` 调用）。 */
  setProjectRoot: (root: string | null) => void
  /** 打开项目对话框（`'create'` 时可带模板 id，模板库据此预选）。 */
  showProjectDialog: (mode: ProjectDialogMode, template?: string | null) => void
  /** 关掉项目对话框（确定成功 / 取消 / Esc）。 */
  closeProjectDialog: () => void
  /** 关掉「Agent 已创建项目」卡片（用户暂不打开 / 已打开）。 */
  dismissCreatedProject: () => void
  /**
   * 把一句"该让用户看到"的错误放进状态栏（`error` 字段由 `StatusBar` 渲染）。
   *
   * journal 这一层没有自己的 UI：写盘失败、跨项目丢弃恢复都必须走这里，不许只
   * `console.error` 了事（用户看不到就等于静默丢字）。
   */
  reportError: (message: string) => void
  /**
   * 清空编辑器会话（标签、缓冲区、脏标记、光标、活动标签），不改文件树与布局。
   *
   * 切项目时必须调用：旧项目的标签若留在编辑器里，下一次 `captureSession()` 就会把它们
   * 记到新项目的身份底下（跨项目污染）。清空是"丢弃旧现场"的唯一正确形状。
   */
  resetSession: () => void
  openFile: (path: string) => Promise<void>
  /** 打开文件并把光标跳到 `line`（搜索结果点击用）。 */
  openAt: (path: string, line: number, column?: number) => Promise<void>
  /** 拉一次诊断（问题面板挂载 / 切到该页签时调用）。 */
  refreshDiagnostics: () => Promise<void>
  /** 读一次项目清单（概览 / 能力面板挂载时调用；失败只记错，不清空上一次成功的值）。 */
  refreshManifest: () => Promise<void>
  /** 读一次 `bots.json` 原文（渠道面板挂载时调用）。 */
  refreshBotsFile: () => Promise<void>
  /** 核心推来 `diagnostics` 事件时并入当前列表。 */
  ingestEvent: (event: CoreEvent) => void
  closeTab: (path: string) => void
  /** 重开最近关闭的一个标签；脏缓冲区按关闭前内容恢复，干净标签重新读盘。 */
  reopenClosedTab: () => Promise<void>
  /** Ctrl+Tab / Ctrl+Shift+Tab：在打开的标签之间循环（没有活动标签时从首/尾开始）。 */
  cycleTab: (direction: 1 | -1) => void
  /** 文件重命名/移动成功后同步标签、缓冲区和光标（不重新读盘）。 */
  renameTab: (from: string, to: string) => void
  activateTab: (path: string) => void
  updateContent: (path: string, content: string) => void
  /** 编辑器光标移动后调用（节流由调用方负责，这里只存）。 */
  setCursor: (path: string, line: number, column: number) => void
  /**
   * 把 Agent 应用后的磁盘内容记为新的基线（`edit.apply` 成功后调用）。
   *
   * 冲突拒绝时磁盘**没有**变，所以只有真正应用成功的文件才调这个 —— 否则会把
   * 用户没保存的改动误判成"已存盘"，下次保存就丢了。
   */
  markDiskContent: (path: string, content: string) => void
  /**
   * 把一条/几条问题加进问题面板（Agent 应用被拒时用）。
   *
   * 走 `diagnostics` 而不是另开一个"应用错误"列表：用户已经知道去哪儿看问题。
   */
  reportProblems: (problems: readonly Diagnostic[]) => void
  /**
   * 记下这次应用的「应用前快照」（`edit.apply` 落盘成功后由 `features/agent/accept-edit.ts` 调）。
   *
   * 只记最近一次：卡片上只有"撤销这次应用"一个入口，历史应用由用户自己的 Ctrl+Z 负责。
   */
  recordApplySnapshot: (snapshot: ApplySnapshot) => void
  /**
   * 按快照撤销最近一次应用：缓冲区回到应用前文本，`saved`（磁盘基线）**不动**。
   *
   * 为什么 `saved` 不能跟着改：核心落盘后磁盘就是应用后的内容，撤销只退回编辑器里的文本
   * —— 于是这些文件立刻变成"有未保存改动"（这是正确状态，用户保存一次就把磁盘也退回去）。
   * 若在这里顺手改 `saved`，用户会以为磁盘已经退回去了，下次保存反而把应用后的内容又写一遍。
   *
   * 返回实际动过的路径；`null` = 没有快照或快照不属于这次编辑（无处可撤）。
   */
  undoLastApply: (editId: string) => UndoApplyResult | null
  /**
   * 恢复上次的会话现场（journal → 标签顺序/光标/活动标签/未保存缓冲区）。
   *
   * 每个标签都重新 `fs.read` 一次以拿到当前磁盘内容：journal 里只存脏标签的缓冲区，
   * 干净标签必须以磁盘为准（否则会把昨天的旧文本当成今天的文件内容）。
   */
  restoreSession: (snapshot: SessionSnapshot) => Promise<void>
  saveActive: () => Promise<void>
  saveAll: () => Promise<void>
  setSidebarView: (view: SidebarView) => void
  /** 选中文档面要编辑的文件（主区域据此 `fs.read`）。 */
  setDocPath: (path: string) => void
  setTheme: (theme: Theme) => void
  /** 打开/关闭“启动时自动重开最近项目”；写失败走 `error` 状态栏。 */
  setAutoReopenLastProject: (enabled: boolean) => void
  setBottomPanelTab: (tab: BottomPanelTab) => void
  setSidebarWidth: (width: number) => void
  setAgentWidth: (width: number) => void
  setBottomPanelHeight: (height: number) => void
  toggleSidebar: (collapsed?: boolean) => void
  toggleAgent: (collapsed?: boolean) => void
  toggleBottomPanel: (collapsed?: boolean) => void
  dismissError: () => void
}

function isDirty(content: string | undefined, saved: string | undefined): boolean {
  return content !== undefined && saved !== undefined && content !== saved
}

function severityRank(severity: Diagnostic['severity']): number {
  const index = DIAGNOSTIC_SEVERITY_ORDER.indexOf(severity)
  return index === -1 ? DIAGNOSTIC_SEVERITY_ORDER.length : index
}

/**
 * 收到过几条 `diagnostics` 事件。
 *
 * `refreshDiagnostics()` 是"发请求 → 等响应"，而核心在响应之前就会推一条同样的
 * `diagnostics` 事件（`crates/hbot-rpc` 的 `diagnostics` 命令必定推事件）。面板挂载时
 * 这两条路会撞车：事件先到（新），响应后到（旧快照），直接 `set` 会把刚到的诊断打回去。
 * 所以请求发出时记下这个计数器，响应回来发现它变了就让事件赢。
 */
let diagnosticsEventSeq = 0

/**
 * 稳定排序：严重级 → 路径 → 行号 → 列号。
 *
 * 面板按这个顺序渲染，用户不用自己找"哪条最要紧"；`Array.prototype.sort` 在 V8 上
 * 是稳定排序，所以同一严重级、同一位置的条目保持核心给的先后顺序。
 */
export function sortDiagnostics(items: readonly Diagnostic[]): Diagnostic[] {
  return [...items].sort(
    (left, right) =>
      severityRank(left.severity) - severityRank(right.severity) ||
      left.path.localeCompare(right.path) ||
      left.line - right.line ||
      left.column - right.column,
  )
}

/**
 * 并入一条 `diagnostics` 事件。
 *
 * 事件只带**一个 path 的条目**（`path === ''` 表示项目级/整包），所以按 path 覆盖：
 * 同一文件的新一批诊断要整体替换旧的，否则改了错的行号之后旧条目会留在面板上。
 */
export function mergeDiagnostics(
  current: readonly Diagnostic[],
  path: string,
  items: readonly Diagnostic[],
): Diagnostic[] {
  if (path === '') return sortDiagnostics(items)
  return sortDiagnostics([...current.filter((item) => item.path !== path), ...items])
}

/**
 * 布局 / 侧栏 / 底部页签一起持久化（`lib/layout-prefs.ts`）。
 *
 * 失败返回一句人话交给 `error`：布局存不下来不是灭顶之灾（用户在界面上仍能拖动），
 * 但绝不静默 —— 状态栏会把这句话显示出来。
 */
function savePrefsError(next: WorkspacePrefs): string | null {
  try {
    writePrefs(next)
    return null
  } catch (error) {
    return `布局没能保存：${errorMessage(error)}`
  }
}

/** 处理"改了布局的一部分，顺手落盘"的公共壳子。 */
function withPrefs(
  state: WorkspaceState,
  patch: Partial<
    Pick<
      WorkspaceState,
      'layout' | 'sidebarView' | 'bottomPanelTab' | 'theme' | 'autoReopenLastProject'
    >
  >,
): Partial<WorkspaceState> {
  const error = savePrefsError({
    version: PREFS_VERSION,
    theme: patch.theme ?? state.theme,
    layout: patch.layout ?? state.layout,
    sidebarView: patch.sidebarView ?? state.sidebarView,
    bottomPanelTab: patch.bottomPanelTab ?? state.bottomPanelTab,
    autoReopenLastProject:
      patch.autoReopenLastProject ?? state.autoReopenLastProject,
  })
  return error === null ? patch : { ...patch, error }
}

/**
 * 「整页面」判据：这几个面把主编辑区整块占掉（单壳的页面路由）。
 *
 * 只有一份清单：`renderPage` 渲染哪几面、`openFile` 要不要先切回 `explorer`，都读这里，
 * 免得"哪些面占满编辑区"在 store 与外壳里各维护一份（任务书 §1.2 坑 148/149）。
 */
const FULL_PAGE_VIEWS: readonly SidebarView[] = ['home', 'board', 'docs']

/** 这个侧栏面是不是整页面（是 → 编辑区被它占掉，跳文件必须先切回 `explorer`）。 */
export function isFullPageView(view: SidebarView): boolean {
  return FULL_PAGE_VIEWS.includes(view)
}

/** 启动时先读回来的布局快照（同步读，首帧就是上次离开时的样子）。 */
const initialPrefs = readPrefs()

/**
 * 保存成功之后重算"从磁盘派生"的两份视图：清单（`hbot.json`）与诊断。
 *
 * 为什么必须做（任务书 §7 P1-3）：坑 60 —— 核心侧改了 `hbot.json` 会重建 isolate，
 * Web 这边不重读就还在显示上一版的声明；诊断同理，编辑之后行号会漂。
 * 为什么不会成环：两个 refresh 只读（`fs.read` / `diagnostics`），不写盘、不触发保存；
 * 它们各自把失败写进 `manifestError` / `error`，这里也不 await —— 保存不该等一轮读盘。
 */
function refreshAfterSave(get: () => WorkspaceState): void {
  void get().refreshManifest()
  void get().refreshDiagnostics()
}

export const useWorkspaceStore = create<WorkspaceState>()((set, get) => ({
  rootName: 'hbot-project',
  projectRoot: null,
  files: [],
  treeLoaded: false,
  contents: {},
  saved: {},
  tabs: [],
  activePath: null,
  closedTabs: [],
  cursors: {},
  layout: initialPrefs.layout,
  theme: initialPrefs.theme,
  sidebarView: initialPrefs.sidebarView,
  docPath: '',
  bottomPanelTab: initialPrefs.bottomPanelTab,
  autoReopenLastProject: initialPrefs.autoReopenLastProject,
  error: null,
  reveal: null,
  diagnostics: [],
  manifest: null,
  manifestError: null,
  botsFile: null,
  botsFileError: null,
  projectDialog: null,
  projectTemplate: null,
  createdProject: null,
  lastApply: null,

  async loadTree() {
    try {
      const files = await dispatch({ type: 'workspace.tree' })
      set({ files, treeLoaded: true, error: null })
    } catch (error) {
      set({ error: `读取文件树失败：${errorMessage(error)}`, treeLoaded: true })
    }
  },

  setProjectRoot(root) {
    set((state) => ({
      projectRoot: root,
      // 打开任何项目后，待打开卡片都过期：用户已经在「打开项目」里做了选择。
      createdProject: root === null ? state.createdProject : null,
      // 项目名不能一直是初始的 hbot-project：打开 examples/chat 后侧栏、状态栏、
      // 工坊项目页都应显示 chat。mock:// 保持原显示名，避免演示截图变形。
      rootName:
        root === null || root.startsWith('mock://') ? state.rootName : lastPathSegment(root),
    }))
  },

  showProjectDialog(mode, template = null) {
    set({ projectDialog: mode, projectTemplate: mode === 'create' ? template : null })
  },

  closeProjectDialog() {
    set({ projectDialog: null, projectTemplate: null })
  },

  dismissCreatedProject() {
    set({ createdProject: null })
  },

  reportError(message) {
    set({ error: message })
  },

  resetSession() {
    // 快照跟着现场一起丢：切项目后拿旧项目的"应用前文本"去"撤销"会把别人的文件写脏。
    set({ tabs: [], contents: {}, saved: {}, cursors: {}, activePath: null, closedTabs: [], lastApply: null })
  },

  async openFile(path) {
    const existing = get().tabs.find((tab) => tab.path === path)
    if (existing) {
      set({ activePath: path })
    } else {
      try {
        const result = await dispatch({ type: 'fs.read', path })
        set((state) => ({
          contents: { ...state.contents, [path]: result.content },
          saved: { ...state.saved, [path]: result.content },
          tabs: [...state.tabs, { path, dirty: false, version: result.version }],
          activePath: path,
          error: null,
        }))
      } catch (error) {
        set({ error: `打开 ${path} 失败：${errorMessage(error)}` })
        // 没打开就没有"目标"可言：别把用户从首页/文档踢走，保持他刚才所在的页。
        return
      }
    }
    // 导航不变量：跳转必须保证目标可见（任务书 §3.1）。首页 / 看板 / 文档是整页面，
    // 它们把编辑区整块占掉 —— 不先切回 `explorer`，用户看到的是"点了没反应"
    // （搜索结果、调试栈帧、Agent Diff 的「打开文件」全走这条路）。
    // 只对整页面动手：能力 / 渠道 / 会话 / 设置这些面编辑区本来就在，不该被抢走。
    if (isFullPageView(get().sidebarView)) get().setSidebarView('explorer')
  },

  async openAt(path, line, column) {
    await get().openFile(path)
    // 打开失败时 `openFile` 只设 error、不动 activePath —— 别再往编辑器发跳行意图。
    if (get().activePath !== path) return
    set((state) => ({
      // 只在调用方真的知道列时写入；用 undefined 占位会让旧调用方多一个无意义字段。
      reveal: {
        path,
        line,
        ...(column === undefined ? {} : { column }),
        seq: (state.reveal?.seq ?? 0) + 1,
      },
    }))
  },

  async refreshDiagnostics() {
    // 请求期间如果来了 `diagnostics` 事件，事件比这条响应新（见 `diagnosticsEventSeq`）。
    const seqAtRequest = diagnosticsEventSeq
    try {
      const items = await dispatch({ type: 'diagnostics', path: null })
      if (diagnosticsEventSeq !== seqAtRequest) return
      set({ diagnostics: sortDiagnostics(items), error: null })
    } catch (error) {
      // 失败时保留上一批诊断：清空面板等于告诉用户"问题都没了"，那是撒谎。
      set({ error: `读取诊断失败：${errorMessage(error)}` })
    }
  },

  async refreshManifest() {
    if (get().projectRoot === null) {
      set({ manifest: null, manifestError: null })
      return
    }
    try {
      const result = await dispatch({ type: 'fs.read', path: 'hbot.json' })
      const parsed = parseManifest(result.content)
      if (parsed.ok) {
        const manifestName = parsed.view.name.trim()
        // `hbot.json` 的 name 是项目真名（project_create 就是写进去的那个）；
        // 根目录名只用来兜底，否则用户填的「验收 Bot 项目」会被显示成目录名。
        set((state) => ({
          manifest: parsed.view,
          manifestError: null,
          rootName: manifestName.length > 0 ? manifestName : state.rootName,
        }))
      } else set({ manifestError: parsed.reason })
    } catch (error) {
      // 读不到清单不是灭顶之灾（项目可能还没建完），但必须让用户看见。
      set({ manifestError: `读取 hbot.json 失败：${errorMessage(error)}` })
    }
  },

  async refreshBotsFile() {
    if (get().projectRoot === null) {
      set({ botsFile: null, botsFileError: null })
      return
    }
    try {
      const result = await dispatch({ type: 'fs.read', path: 'bots.json' })
      set({ botsFile: result.content, botsFileError: null })
    } catch (error) {
      set({ botsFile: null, botsFileError: `读取 bots.json 失败：${errorMessage(error)}` })
    }
  },
  ingestEvent(event) {
    if (event.type === 'project.created') {
      set({ createdProject: { path: event.path, name: event.name } })
      return
    }
    if (event.type !== 'diagnostics') return
    diagnosticsEventSeq += 1
    set((state) => ({ diagnostics: mergeDiagnostics(state.diagnostics, event.path, event.items) }))
  },

  closeTab(path) {
    set((state) => closeTabPatch(state, path) ?? state)
  },

  async reopenClosedTab() {
    const closed = get().closedTabs.at(-1)
    if (closed === undefined) return
    const existing = get().tabs.find((tab) => tab.path === closed.path)
    if (existing !== undefined) {
      set({ activePath: closed.path, closedTabs: get().closedTabs.slice(0, -1) })
      return
    }

    // 干净标签以磁盘为准；脏标签保留用户没保存的缓冲区，但把 saved/version 更新到
    // 当前磁盘，避免重开后第一次保存用过期版本静默覆盖外部改动。
    let diskContent = closed.saved
    let version = closed.version
    try {
      const result = await dispatch({ type: 'fs.read', path: closed.path })
      diskContent = result.content
      version = result.version
    } catch (error) {
      if (closed.content === undefined) {
        set({ error: `重新打开 ${closed.path} 失败：${errorMessage(error)}` })
        return
      }
      // 文件已被删掉：仍然把缓冲区还给用户，至少还能另存/复制；
      // 但明确告诉用户磁盘上已经没有了，不要让“重开成功”变成静默错觉。
      set({ error: `重新打开 ${closed.path}：磁盘上的文件已不存在，已恢复未保存的缓冲区。` })
    }

    const content = closed.dirty ? (closed.content ?? diskContent) : diskContent
    set((state) => reopenTabPatch(state, closed, content, diskContent, version))
  },

  cycleTab(direction) {
    const target = cycleTabPath(get().tabs, get().activePath, direction)
    if (target !== null) set({ activePath: target })
  },

  renameTab(from, to) {
    set((state) => renameTabPatch(state, from, to) ?? state)
  },

  activateTab(path) {
    set({ activePath: path })
  },

  updateContent(path, content) {
    set((state) => {
      const tabs = state.tabs.map((tab) =>
        tab.path === path ? { ...tab, dirty: isDirty(content, state.saved[path]) } : tab,
      )
      return { ...state, contents: { ...state.contents, [path]: content }, tabs }
    })
  },

  setCursor(path, line, column) {
    set((state) => {
      const current = state.cursors[path]
      // 同一个位置反复上报（编辑器每帧都可能报）不值得换一次 state 引用。
      if (current !== undefined && current.line === line && current.column === column) return state
      return { cursors: { ...state.cursors, [path]: { line, column } } }
    })
  },

  markDiskContent(path, content) {
    set((state) => {
      const exists = state.tabs.some((tab) => tab.path === path)
      if (!exists) return state
      const buffer = state.contents[path]
      return {
        saved: { ...state.saved, [path]: content },
        tabs: state.tabs.map((tab) =>
          tab.path === path ? { ...tab, dirty: isDirty(buffer, content) } : tab,
        ),
      }
    })
  },

  reportProblems(problems) {
    if (problems.length === 0) return
    set((state) => {
      // 同一条（path + message）已经在面板上就别叠第二条：用户连点两次"应用"只该看到一条。
      const known = new Set(state.diagnostics.map((item) => `${item.path}\u0000${item.message}`))
      const fresh = problems.filter((item) => !known.has(`${item.path}\u0000${item.message}`))
      if (fresh.length === 0) return state
      return { diagnostics: sortDiagnostics([...state.diagnostics, ...fresh]) }
    })
  },

  recordApplySnapshot(snapshot) {
    set({ lastApply: snapshot })
  },

  undoLastApply(editId) {
    const snapshot = get().lastApply
    if (snapshot === null || snapshot.editId !== editId) return null

    const state = get()
    const contents = { ...state.contents }
    const saved = { ...state.saved }
    const cursors = { ...state.cursors }
    let tabs = state.tabs
    const restored: string[] = []
    const closed: string[] = []
    const kept: string[] = []

    for (const file of snapshot.files) {
      if (file.before !== null) {
        // 标签在应用后被用户关掉了：没有缓冲区可回退，磁盘内容也不在这里猜（不碰盘）。
        if (contents[file.path] === undefined) continue
        contents[file.path] = file.before
        restored.push(file.path)
        continue
      }

      // 应用前没有缓冲区（这次 Diff 新建 / 本来没打开的文件）：没有文本可恢复，
      // 只能把应用后出现的标签移掉。
      const tab = tabs.find((item) => item.path === file.path)
      if (tab === undefined) continue
      const buffer = contents[file.path]
      const baseline = saved[file.path]
      // 用户在应用之后打开这个新文件又敲了字：撤销不能吞掉用户的输入（脏就不动它）。
      if (buffer !== undefined && baseline !== undefined && buffer !== baseline) {
        kept.push(file.path)
        continue
      }
      tabs = tabs.filter((item) => item.path !== file.path)
      delete contents[file.path]
      delete saved[file.path]
      delete cursors[file.path]
      closed.push(file.path)
    }

    const alive = new Set(tabs.map((item) => item.path))
    let activePath = state.activePath
    if (activePath !== null && !alive.has(activePath)) {
      // 活动标签正是被撤掉的那个新文件：退回最后一个标签即可（邻居选谁不影响语义）。
      const fallback = tabs[tabs.length - 1]
      activePath = fallback === undefined ? null : fallback.path
    }

    set({
      contents,
      saved,
      cursors,
      activePath,
      tabs: tabs.map((tab) => ({ ...tab, dirty: isDirty(contents[tab.path], saved[tab.path]) })),
      // 一次应用只能撤销一次：快照用完即作废，否则再点一次会把后来的编辑一起退掉。
      lastApply: null,
    })
    return { restored, closed, kept }
  },

  async restoreSession(snapshot) {
    const restored: EditorTab[] = []
    const contents: Record<string, string> = {}
    const saved: Record<string, string> = {}
    const cursors: Record<string, CursorPosition> = {}
    const failures: string[] = []
    // 顺序串行读：标签顺序必须与 journal 一致（并行读会让完成顺序决定 tab 顺序）。
    for (const entry of snapshot.tabs) {
      try {
        const result = await dispatch({ type: 'fs.read', path: entry.path })
        // 只有脏标签带缓冲区；干净标签一律以磁盘为准（journal 里存的是昨天的事）。
        const buffer = entry.content ?? result.content
        contents[entry.path] = buffer
        saved[entry.path] = result.content
        restored.push({ path: entry.path, dirty: buffer !== result.content, version: result.version })
        cursors[entry.path] = entry.cursor
      } catch (error) {
        // 文件可能已被删除/改名：这一个标签恢复不了，其余照常恢复，并把原因说出来。
        failures.push(`恢复 ${entry.path} 失败：${errorMessage(error)}`)
      }
    }
    const wanted = snapshot.activePath
    const activePath =
      wanted !== null && restored.some((tab) => tab.path === wanted)
        ? wanted
        : (restored[0]?.path ?? null)
    set({
      tabs: restored,
      contents,
      saved,
      cursors,
      activePath,
      closedTabs: [],
      // 恢复出来的现场里没有"刚才那次应用"：快照必须一起清空（否则撤销会退到别人的文本）。
      lastApply: null,
      error: failures.length > 0 ? failures.join('；') : null,
    })
  },

  async saveActive() {
    const { activePath, tabs, contents } = get()
    if (!activePath) return
    const tab = tabs.find((item) => item.path === activePath)
    const content = contents[activePath]
    if (!tab || content === undefined) return
    try {
      const result = await dispatch({ type: 'fs.write', path: activePath, content })
      set((state) => ({
        saved: { ...state.saved, [activePath]: content },
        tabs: state.tabs.map((item) =>
          item.path === activePath ? { ...item, dirty: false, version: result.version } : item,
        ),
        error: null,
      }))
      // 磁盘变了：清单与诊断都得重算（坑 60：核心已按新清单热重载，Web 必须跟上）。
      refreshAfterSave(get)
    } catch (error) {
      set({ error: `保存 ${activePath} 失败：${errorMessage(error)}` })
    }
  },

  async saveAll() {
    const { tabs } = get()
    const dirtyPaths = tabs.filter((tab) => tab.dirty).map((tab) => tab.path)
    let wrote = false
    for (const path of dirtyPaths) {
      const content = get().contents[path]
      if (content === undefined) continue
      try {
        const result = await dispatch({ type: 'fs.write', path, content })
        set((state) => ({
          saved: { ...state.saved, [path]: content },
          tabs: state.tabs.map((tab) =>
            tab.path === path ? { ...tab, dirty: false, version: result.version } : tab,
          ),
          error: null,
        }))
        wrote = true
      } catch (error) {
        // 逐个上报，不中断其他文件的保存（docs/06 §4.2：全有或全无由核心事务保证）。
        set({ error: `保存 ${path} 失败：${errorMessage(error)}` })
      }
    }
    // 一批保存只刷一次派生视图：按文件重复读盘没有意义（清单与诊断都是项目级的）。
    if (wrote) refreshAfterSave(get)
  },

  setTheme(theme) {
    set((state) => withPrefs(state, { theme }))
  },

  setAutoReopenLastProject(enabled) {
    set((state) => withPrefs(state, { autoReopenLastProject: enabled }))
  },

  setSidebarView(view) {
    set((state) =>
      withPrefs(state, {
        sidebarView: view,
        layout: { ...state.layout, sidebarCollapsed: false },
      }),
    )
  },

  setDocPath(path) {
    set({ docPath: path })
  },

  setBottomPanelTab(tab) {
    set((state) =>
      withPrefs(state, {
        bottomPanelTab: tab,
        layout: { ...state.layout, bottomPanelCollapsed: false },
      }),
    )
  },

  setSidebarWidth(width) {
    set((state) =>
      withPrefs(state, { layout: { ...state.layout, sidebarWidth: clampSidebarWidth(width) } }),
    )
  },

  setAgentWidth(width) {
    set((state) =>
      withPrefs(state, { layout: { ...state.layout, agentWidth: clampAgentWidth(width) } }),
    )
  },

  setBottomPanelHeight(height) {
    set((state) =>
      withPrefs(state, {
        layout: { ...state.layout, bottomPanelHeight: clampBottomPanelHeight(height) },
      }),
    )
  },

  toggleSidebar(collapsed) {
    set((state) =>
      withPrefs(state, {
        layout: {
          ...state.layout,
          sidebarCollapsed: collapsed ?? !state.layout.sidebarCollapsed,
        },
      }),
    )
  },

  toggleAgent(collapsed) {
    set((state) =>
      withPrefs(state, {
        layout: { ...state.layout, agentCollapsed: collapsed ?? !state.layout.agentCollapsed },
      }),
    )
  },

  toggleBottomPanel(collapsed) {
    set((state) =>
      withPrefs(state, {
        layout: {
          ...state.layout,
          bottomPanelCollapsed: collapsed ?? !state.layout.bottomPanelCollapsed,
        },
      }),
    )
  },

  dismissError() {
    set({ error: null })
  },
}))

/**
 * 把当前的编辑器现场压成一份 journal 快照（`lib/session-persistence.ts` 的录制数据源）。
 *
 * 三条约定，与 `restoreSession` 严格对称：
 * - `activePath` 就是活动标签（没有活动标签时是 `null`，恢复侧会退回第一个标签）；
 * - `cursor` 取编辑器上报过的位置，没上报过按 1:1 存（恢复侧直接写回，不用猜）；
 * - `content` **只有脏标签才有**：干净标签重启后按 path 从磁盘重读，存进 journal 只会
 *   把昨天的旧文本塞回今天的文件（也会白白占配额）。
 *
 * 这里不做节流 / 防抖：调用的频率由订阅方决定，真正的 500ms 合并窗口在 journal 里
 * （`createBufferJournal`），别在外面再压一层。
 */
export function captureSession(): SessionSnapshot {
  const state = useWorkspaceStore.getState()
  return {
    version: 1,
    savedAt: Date.now(),
    projectRoot: state.projectRoot,
    activePath: state.activePath,
    tabs: state.tabs.map((tab) => {
      const cursor = state.cursors[tab.path]
      return {
        path: tab.path,
        dirty: tab.dirty,
        cursor: cursor === undefined ? { line: 1, column: 1 } : { ...cursor },
        content: tab.dirty ? (state.contents[tab.path] ?? null) : null,
      }
    }),
  }
}