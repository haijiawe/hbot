/**
 * 主题：浅色 / 深色 / 跟随系统。
 *
 * 两套调色板都在 `styles/theme.css` 里，组件一律用变量，所以切换主题只做两件事：
 * 把 `data-theme` 写到 `<html>` 上；以及"跟随系统"时听 `prefers-color-scheme`。
 *
 * 为什么"跟随系统"这个偏好存在**自己的键**里，而不是和布局一起存：
 * `lib/layout-prefs.ts` 的 `theme` 字段是**解析后**的浅/深（`main.tsx` 启动、
 * `monacoTheme()` 与编辑器面板都按 `'light' | 'dark'` 消费），把三态塞进去会让
 * `Theme` 不再等于那二元联合，连带 `lib/monaco/setup.ts:monacoTheme()` 与
 * `features/editor/editor-surface.tsx` 全部要改。所以：
 *
 * - `prefs.theme` 继续存解析结果 —— 老存档（M1 只有浅/深）天然兼容，不需要迁移；
 * - 只有"用户选了跟随系统"这件事存在本文件的键里，两个写者不会写同一个键。
 */

export type Theme = 'light' | 'dark'

/** 用户在设置里的选择：`'system'` = 跟随系统。 */
export type ThemePreference = Theme | 'system'

export const DEFAULT_THEME: Theme = 'light'

/**
 * 主题**偏好**的存储键。
 *
 * 缺省（老存档里根本没有这个键）按 `DEFAULT_THEME` 解释，与 `layout-prefs` 里
 * `theme` 的兜底一致 —— 升级后界面不会自己变成另一种颜色。
 */
export const THEME_PREFERENCE_STORAGE_KEY = 'hbot.ide.theme-preference'

/** 只要求 localStorage 的两个方法，测试可以注入假的（node 环境没有 localStorage）。 */
export interface ThemeStorage {
  getItem: (key: string) => string | null
  setItem: (key: string, value: string) => void
}

export function isTheme(value: unknown): value is Theme {
  return value === 'light' || value === 'dark'
}

export function isThemePreference(value: unknown): value is ThemePreference {
  return value === 'system' || isTheme(value)
}

/** 浏览器里的 localStorage；没有（node 测试 / 受限 iframe）时返回 null。 */
function defaultStorage(): ThemeStorage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    // 某些沙箱 iframe 里访问 localStorage 本身就抛 SecurityError：那只是"没有存储"。
    return null
  }
}

/** 读偏好。没有键 / 值不认识 / 存储不可用 → 浅色。 */
export function readThemePreference(
  storage: ThemeStorage | null = defaultStorage(),
): ThemePreference {
  if (storage === null) return DEFAULT_THEME
  try {
    const raw = storage.getItem(THEME_PREFERENCE_STORAGE_KEY)
    return isThemePreference(raw) ? raw : DEFAULT_THEME
  } catch {
    return DEFAULT_THEME
  }
}

function systemQuery(): MediaQueryList | null {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return null
  return window.matchMedia('(prefers-color-scheme: dark)')
}

/** 系统当前的深浅。拿不到 `matchMedia`（node、老宿主）时按浅色 —— 与默认主题一致。 */
export function systemTheme(): Theme {
  return systemQuery()?.matches === true ? 'dark' : 'light'
}

/** 把一条偏好解析成真正生效的浅/深。 */
export function resolveTheme(preference: ThemePreference): Theme {
  return preference === 'system' ? systemTheme() : preference
}

/** 文档上现在生效的浅/深；还没写过 `data-theme` 时是 `null`。 */
function renderedTheme(): Theme | null {
  if (typeof document === 'undefined') return null
  const value = document.documentElement.dataset.theme
  return isTheme(value) ? value : null
}

function paint(theme: Theme): void {
  if (typeof document === 'undefined') return
  document.documentElement.dataset.theme = theme
}

let watched: MediaQueryList | null = null

function onSystemChange(): void {
  // 只改文档上的 `data-theme`：偏好不动（用户仍然选了"跟随系统"），
  // store 里的 `theme` 也不动 —— 那里存的是"上一次明确选中的值"。
  paint(systemTheme())
}

/** 跟随系统时挂上监听；不跟随（或宿主没有 matchMedia）时摘掉。 */
function watchSystem(follow: boolean): void {
  if (watched !== null) {
    watched.removeEventListener('change', onSystemChange)
    watched = null
  }
  if (!follow) return
  const query = systemQuery()
  if (query === null) return
  query.addEventListener('change', onSystemChange)
  watched = query
}

function writePreference(
  preference: ThemePreference,
  storage: ThemeStorage | null = defaultStorage(),
): boolean {
  if (storage === null) return false
  try {
    storage.setItem(THEME_PREFERENCE_STORAGE_KEY, preference)
    return true
  } catch {
    return false
  }
}

/** 一次主题选择的完整结果：解析后的浅/深 + 偏好是否真的落盘了。 */
export interface ThemeChoice {
  preference: ThemePreference
  /** 解析后的浅/深：调用方要把它塞进 store（store 的 `theme` 只认二元联合）。 */
  resolved: Theme
  /** 偏好是否写进了本地存储（隐私模式/配额满时是 `false`，只在本次会话有效）。 */
  persisted: boolean
}

/**
 * 在设置面里选一个新偏好：写键、写 `data-theme`、按需挂/摘系统监听。
 *
 * 调用方拿到 `resolved` 后要调 `workspaceStore.setTheme(resolved)`，Monaco 配色才跟得上
 * （`monacoTheme()` 只认二元联合）。
 */
export function setThemePreference(
  preference: ThemePreference,
  storage: ThemeStorage | null = defaultStorage(),
): ThemeChoice {
  // 写不进去不能连"这次会话跟随系统"也一起放弃：如实告诉调用方只在本次生效。
  const persisted = writePreference(preference, storage)
  const resolved = resolveTheme(preference)
  paint(resolved)
  watchSystem(preference === 'system')
  return { preference, resolved, persisted }
}

/**
 * 订阅系统深浅的变化（"跟随系统"时让界面上的文字也跟着变）。
 *
 * 返回取消函数；宿主没有 `matchMedia` 时什么也不做 —— 与 `systemTheme()` 的兜底一致。
 * 这里不做节流/去重：系统主题切换是低频事件，订阅方（设置面）只 setState 一次。
 */
export function onSystemThemeChange(listener: (theme: Theme) => void): () => void {
  const query = systemQuery()
  if (query === null) return () => {}
  const handle = (): void => {
    listener(systemTheme())
  }
  query.addEventListener('change', handle)
  return () => {
    query.removeEventListener('change', handle)
  }
}

/**
 * 把主题写进文档根（`main.tsx` 启动与 store 的 `theme` 变化都走这里）。
 *
 * 签名保持 `(theme: Theme) => void`：老调用点不需要改。当偏好是"跟随系统"时，
 * 它负责两件事：
 *
 * 1. **启动兜底**：`prefs.theme` 只记得上次解析结果，系统在这期间换过就过期了；
 *    这里按系统重新解析（`document` 上还没有值 = 首帧）。
 * 2. **回声识别**：设置面选"跟随系统"后会把解析值写进 store，于是又绕回来调一次 ——
 *    传进来的值等于已渲染的值，说明这是回声，继续跟随。
 *
 * 传进来的值既不是已渲染的值、也不是系统当前值，才当成"用户明确选了浅/深"：
 * 跟随系统到此结束（写掉偏好键），否则活动栏那个切换按钮永远只能切系统色。
 */
export function applyTheme(theme: Theme): void {
  const preference = readThemePreference()
  if (preference !== 'system') {
    watchSystem(false)
    paint(theme)
    return
  }
  const resolved = systemTheme()
  const rendered = renderedTheme()
  if (rendered !== null && rendered !== theme && resolved !== theme) {
    writePreference(theme)
    watchSystem(false)
    paint(theme)
    return
  }
  paint(resolved)
  watchSystem(true)
}
