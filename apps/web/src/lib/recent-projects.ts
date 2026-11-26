/**
 * 最近打开的项目（只存路径 + 显示名，不存项目内容）。
 *
 * 为什么需要：桌面端启动**默认自动重开最近一条**（设置页可关；失败会停在启动台并说明原因），
 * 但用户仍需要手动切换项目；启动台空态如果只给“粘贴绝对路径”一个入口，每次都要重新找目录。
 * 这里只做**本地最近列表**，不猜、不伪造打开成功；点一条仍然走 `openProject()` 的完整门闩与身份校验。
 *
 * 存储用 localStorage 而不是 IndexedDB：只有几十字节，同步读、失败可降级；项目缓冲区
 * 的 journal 仍在 IndexedDB，两者不要混。
 */

import { projectPath } from './project-facts'

export interface RecentProject {
  /** 核心返回的规范化项目根；打开动作仍会再走一次 `project.open`。 */
  path: string
  /** 用户看到的短名；拿不到清单名时就是路径最后一段。 */
  name: string
  /** 最近一次成功打开/新建的时间（epoch ms），只用于排序。 */
  at: number
}

export const RECENT_PROJECTS_STORAGE_KEY = 'hbot.recent-projects.v1'
export const RECENT_PROJECTS_LIMIT = 6

type RecentStorage = Pick<Storage, 'getItem' | 'setItem'>

function browserStorage(): RecentStorage | null {
  try {
    if (typeof localStorage === 'undefined') return null
    return localStorage
  } catch {
    // 受限 iframe / 隐私模式下访问 localStorage 会抛 SecurityError：当作没有存储。
    return null
  }
}

/** 路径最后一段，兼容 Windows `\`、POSIX `/` 与尾部分隔符。 */
export function projectFolderName(path: string): string {
  const clean = projectPath(path).replace(/[\\/]+$/, '')
  const parts = clean.split(/[\\/]/)
  return parts[parts.length - 1] ?? clean
}

function isRecentProject(value: unknown): value is RecentProject {
  if (typeof value !== 'object' || value === null) return false
  const item = value as Record<string, unknown>
  return (
    typeof item.path === 'string' &&
    item.path.trim().length > 0 &&
    typeof item.name === 'string' &&
    typeof item.at === 'number' &&
    Number.isFinite(item.at)
  )
}

/**
 * 读出最近项目；坏条目直接丢弃，整个存档坏掉就返回空数组。
 * 不向调用方抛错：空列表只是少了一个快捷入口，不该让启动台白屏。
 */
export function readRecentProjects(storage: RecentStorage | null = browserStorage()): RecentProject[] {
  if (storage === null) return []
  try {
    const raw = storage.getItem(RECENT_PROJECTS_STORAGE_KEY)
    if (raw === null) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed
      .filter(isRecentProject)
      .sort((a, b) => b.at - a.at)
      .slice(0, RECENT_PROJECTS_LIMIT)
  } catch {
    return []
  }
}

/**
 * 记住一个项目。同路径只保留一条（更新名字与时间），列表按最近打开倒序。
 * 写入失败不抛：项目已经打开了，不能因为一个快捷入口没记住就把打开动作判失败。
 */
export function rememberRecentProject(
  path: string,
  name?: string,
  at: number = Date.now(),
  storage: RecentStorage | null = browserStorage(),
): RecentProject[] {
  const cleanPath = path.trim()
  if (cleanPath.length === 0) return readRecentProjects(storage)
  const cleanName = name?.trim() ?? ''
  const next: RecentProject = {
    path: cleanPath,
    name: cleanName.length > 0 ? cleanName : projectFolderName(cleanPath),
    at,
  }
  const previous = readRecentProjects(storage).filter((item) => item.path !== cleanPath)
  const list = [next, ...previous].slice(0, RECENT_PROJECTS_LIMIT)
  if (storage !== null) {
    try {
      storage.setItem(RECENT_PROJECTS_STORAGE_KEY, JSON.stringify(list))
    } catch {
      // 存不下就只在内存里用；下次启动少一条最近项目，不升级成错误。
    }
  }
  return list
}

/** 清空最近列表（给后续“清除记录”入口用；当前 UI 不默认调用）。 */
export function clearRecentProjects(storage: RecentStorage | null = browserStorage()): void {
  if (storage === null) return
  try {
    storage.setItem(RECENT_PROJECTS_STORAGE_KEY, '[]')
  } catch {
    // 同 remember：清不掉不影响项目本身。
  }
}
