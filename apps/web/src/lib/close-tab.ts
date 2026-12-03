/**
 * 关闭标签的统一入口。
 *
 * 脏标签必须先确认，而且确认框只在这一处出现：标签栏的 ×、命令面板、`Ctrl+W`
 * 都走同一个函数，避免三条路径里有一条悄悄丢缓冲区。
 */

import { useWorkspaceStore } from '../stores/workspace-store'

/** 关闭一个标签；脏标签返回 false 表示用户取消了。 */
export function closeTabWithConfirm(path: string): boolean {
  const state = useWorkspaceStore.getState()
  const tab = state.tabs.find((item) => item.path === path)
  if (tab === undefined) return false
  if (tab.dirty) {
    const ok = window.confirm(`“${path}”还有未保存的修改。关闭后可用“重新打开关闭的标签”恢复，确定关闭？`)
    if (!ok) return false
  }
  state.closeTab(path)
  return true
}

/** 关闭当前活动标签；没有活动标签时什么也不做。 */
export function closeActiveTab(): void {
  const activePath = useWorkspaceStore.getState().activePath
  if (activePath !== null) closeTabWithConfirm(activePath)
}
