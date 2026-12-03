/**
 * 标签栏的纯状态变换。
 *
 * 这些逻辑只依赖当前 `WorkspaceState` 的快照，不读盘、不发命令，因此可以从
 * zustand store 里拆出来单独测；store 只负责 `set((state) => patch)`。
 */

import type { ClosedTab, EditorTab, WorkspaceState } from './workspace-store'

const MAX_CLOSED_TABS = 12

/** 关闭标签：移除缓冲区现场，记录可撤销的关闭栈，并把活动标签挪到邻居。 */
export function closeTabPatch(state: WorkspaceState, path: string): Partial<WorkspaceState> | null {
  const index = state.tabs.findIndex((tab) => tab.path === path)
  if (index === -1) return null
  const tab = state.tabs[index]
  if (tab === undefined) return null
  const tabs = state.tabs.filter((item) => item.path !== path)
  const contents = { ...state.contents }
  delete contents[path]
  const saved = { ...state.saved }
  delete saved[path]
  const cursors = { ...state.cursors }
  delete cursors[path]
  let activePath = state.activePath
  if (activePath === path) {
    const neighbour = tabs[index] ?? tabs[index - 1] ?? null
    activePath = neighbour ? neighbour.path : null
  }
  const docPath = state.docPath === path ? (activePath ?? '') : state.docPath
  // 重开同一个路径时只保留最近一次关闭现场，避免旧缓冲区把新内容顶掉。
  const closed: ClosedTab = {
    path,
    content: state.contents[path],
    saved: state.saved[path],
    cursor: state.cursors[path],
    version: tab.version,
    index,
    dirty: tab.dirty,
  }
  const closedTabs = [...state.closedTabs.filter((item) => item.path !== path), closed].slice(-MAX_CLOSED_TABS)
  return { tabs, contents, saved, cursors, activePath, docPath, closedTabs }
}

/** 把刚关闭的标签插回原位置；`content` / `saved` / `version` 已由读盘结果决定。 */
export function reopenTabPatch(
  state: WorkspaceState,
  closed: ClosedTab,
  content: string | undefined,
  saved: string | undefined,
  version: number,
): Partial<WorkspaceState> {
  if (state.tabs.some((tab) => tab.path === closed.path)) return {}
  const dirty = content !== undefined && saved !== undefined && content !== saved
  const tabs = [...state.tabs]
  const index = Math.min(Math.max(closed.index, 0), tabs.length)
  tabs.splice(index, 0, { path: closed.path, dirty, version })
  return {
    tabs,
    contents: content === undefined ? state.contents : { ...state.contents, [closed.path]: content },
    saved: saved === undefined ? state.saved : { ...state.saved, [closed.path]: saved },
    cursors: closed.cursor === undefined ? state.cursors : { ...state.cursors, [closed.path]: closed.cursor },
    activePath: closed.path,
    closedTabs: state.closedTabs.slice(0, -1),
  }
}

/** `Ctrl+Tab` / `Ctrl+Shift+Tab` 的目标路径；少于两个标签时返回 null。 */
export function cycleTabPath(tabs: readonly EditorTab[], activePath: string | null, direction: 1 | -1): string | null {
  if (tabs.length < 2) return null
  const current = tabs.findIndex((tab) => tab.path === activePath)
  const next =
    current === -1 ? (direction === 1 ? 0 : tabs.length - 1) : (current + direction + tabs.length) % tabs.length
  return tabs[next]?.path ?? null
}

/** 重命名标签：目标已存在时保持原状，由调用方提示冲突，绝不静默覆盖。 */
export function renameTabPatch(state: WorkspaceState, from: string, to: string): Partial<WorkspaceState> | null {
  if (from === to) return null
  const tab = state.tabs.find((item) => item.path === from)
  if (tab === undefined) return null
  if (state.tabs.some((item) => item.path === to && item.path !== from)) return null

  const contents = { ...state.contents }
  const saved = { ...state.saved }
  const cursors = { ...state.cursors }
  const content = contents[from]
  const savedContent = saved[from]
  const cursor = cursors[from]
  if (content !== undefined) {
    contents[to] = content
    delete contents[from]
  }
  if (savedContent !== undefined) {
    saved[to] = savedContent
    delete saved[from]
  }
  if (cursor !== undefined) {
    cursors[to] = cursor
    delete cursors[from]
  }
  return {
    tabs: state.tabs.map((item) => (item.path === from ? { ...item, path: to } : item)),
    contents,
    saved,
    cursors,
    activePath: state.activePath === from ? to : state.activePath,
    docPath: state.docPath === from ? to : state.docPath,
  }
}
