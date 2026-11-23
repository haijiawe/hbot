/**
 * 当前 Rust workspace 的项目上下文。
 *
 * `project_open` 会停掉上一个项目的 Bot、清空待审 Diff 和 Agent 回合，所以前端不能
 * 每次点页面都无脑重开同一个项目。这里只记“最近一次确认打开”的路径，用来判断
 * 是否需要真的再发 `project_open`。
 */

let activeDisplay: string | null = null
let activeKey: string | null = null

export function displayProjectPath(path: string): string {
  const prefix = String.fromCharCode(92, 92, 63, 92)
  return path.startsWith(prefix) ? path.slice(prefix.length) : path
}

export function projectPathKey(path: string): string {
  return displayProjectPath(path)
    .replace(/\//g, String.fromCharCode(92))
    .replace(/\\+$/, '')
    .toLowerCase()
}

/** 记下 Rust 已经打开的项目；路径变化时通知页面重置本地快照。 */
export function noteActiveProject(path: string): void {
  const nextKey = projectPathKey(path)
  if (!nextKey) return
  const changed = activeKey !== null && activeKey !== nextKey
  activeKey = nextKey
  activeDisplay = displayProjectPath(path)
  if (changed && typeof window !== 'undefined') {
    window.dispatchEvent(new Event('botdeck:project-opened'))
  }
}

export function isProjectOpen(path: string): boolean {
  return activeKey !== null && activeKey === projectPathKey(path)
}

export function activeProjectPath(): string | null {
  return activeDisplay
}
