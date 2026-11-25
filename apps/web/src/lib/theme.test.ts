// @vitest-environment jsdom
/**
 * 主题三态：浅色 / 深色 / 跟随系统（`lib/theme.ts`）。
 *
 * 这一份钉住四件容易悄悄失效的事：
 *
 * 1. **老存档兼容**：M1 的存档里只有浅/深，没有"跟随系统"这个键；读不出来就按浅色，
 *    升级后不能自己变成另一种颜色。
 * 2. **系统监听**：选"跟随系统"后系统换色要跟着换；换成明确的浅/深之后监听必须摘掉，
 *    否则系统一变就把用户的选择盖回去。
 * 3. **回声不退出跟随**：设置面把解析值写回 store 会绕回来再调一次 `applyTheme`，
 *    这次调用**不能**被当成"用户明确选了浅/深"。
 * 4. **写盘失败不算成功**：隐私模式/配额满时只在本会话生效，并如实告诉调用方。
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  DEFAULT_THEME,
  THEME_PREFERENCE_STORAGE_KEY,
  applyTheme,
  isThemePreference,
  onSystemThemeChange,
  readThemePreference,
  resolveTheme,
  setThemePreference,
  systemTheme,
  type ThemeStorage,
} from './theme'

type Listener = (event: MediaQueryListEvent) => void

/** 内存存储；`failWrites` 用来模拟隐私模式（setItem 抛错）。 */
function memoryStorage(
  initial: Readonly<Record<string, string>> = {},
  options: { failWrites?: boolean } = {},
): ThemeStorage & { values: Map<string, string> } {
  const values = new Map<string, string>(Object.entries(initial))
  return {
    values,
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => {
      if (options.failWrites === true) throw new Error('QuotaExceededError')
      values.set(key, value)
    },
  }
}

let listeners: Listener[] = []

/**
 * 装一个可控的 `matchMedia`。
 *
 * 只实现 `theme.ts` 用到的形状（`matches` + `addEventListener` / `removeEventListener`）：
 * jsdom 没有 `matchMedia`，而完整的 `MediaQueryList` 也没有别的消费者。
 */
function installMatchMedia(initialDark: boolean): { setDark: (dark: boolean) => void } {
  let dark = initialDark
  const query = {
    get matches() {
      return dark
    },
    media: '(prefers-color-scheme: dark)',
    onchange: null,
    addEventListener: (type: string, listener: Listener): void => {
      if (type === 'change') listeners.push(listener)
    },
    removeEventListener: (type: string, listener: Listener): void => {
      if (type === 'change') listeners = listeners.filter((item) => item !== listener)
    },
    addListener: (): void => undefined,
    removeListener: (): void => undefined,
    dispatchEvent: (): boolean => false,
  }
  vi.stubGlobal('matchMedia', (): typeof query => query)
  return {
    setDark: (next: boolean): void => {
      dark = next
      for (const listener of [...listeners]) listener({ matches: next } as MediaQueryListEvent)
    },
  }
}

beforeEach(() => {
  localStorage.clear()
  listeners = []
  delete document.documentElement.dataset.theme
})

afterEach(() => {
  vi.unstubAllGlobals()
  localStorage.clear()
  delete document.documentElement.dataset.theme
})

describe('主题偏好的读取', () => {
  it('没有键时按默认主题（浅色），与 layout-prefs 的兜底一致', () => {
    expect(DEFAULT_THEME).toBe('light')
    expect(readThemePreference(memoryStorage())).toBe('light')
  })

  it('认得 system，也认得浅/深', () => {
    expect(readThemePreference(memoryStorage({ [THEME_PREFERENCE_STORAGE_KEY]: 'system' }))).toBe('system')
    expect(readThemePreference(memoryStorage({ [THEME_PREFERENCE_STORAGE_KEY]: 'dark' }))).toBe('dark')
  })

  it('垃圾值退回浅色，而不是让整个界面失去主题', () => {
    expect(readThemePreference(memoryStorage({ [THEME_PREFERENCE_STORAGE_KEY]: 'blue' }))).toBe('light')
    expect(readThemePreference(memoryStorage({ [THEME_PREFERENCE_STORAGE_KEY]: '' }))).toBe('light')
  })

  it('存储本身抛错时也退回浅色（受限 iframe 里访问 localStorage 就抛）', () => {
    const broken: ThemeStorage = {
      getItem: () => {
        throw new Error('SecurityError')
      },
      setItem: () => undefined,
    }
    expect(readThemePreference(broken)).toBe('light')
  })

  it('老存档（只有布局键、没有主题偏好键）读出来仍是浅色', () => {
    const storage = memoryStorage({
      'hbot.ide.workspace-prefs': JSON.stringify({ version: 3, theme: 'dark' }),
    })
    // 主题偏好的键与布局存档是两个键：布局里那个 'dark' 是解析结果，不是偏好。
    expect(readThemePreference(storage)).toBe('light')
  })

  it('isThemePreference 只认三个值', () => {
    expect(isThemePreference('light')).toBe(true)
    expect(isThemePreference('dark')).toBe(true)
    expect(isThemePreference('system')).toBe(true)
    expect(isThemePreference('blue')).toBe(false)
    expect(isThemePreference(null)).toBe(false)
    expect(isThemePreference(undefined)).toBe(false)
  })
})

describe('系统主题', () => {
  it('没有 matchMedia 时按浅色（node、老宿主）', () => {
    vi.stubGlobal('matchMedia', undefined)
    expect(systemTheme()).toBe('light')
  })

  it('系统是深色时 systemTheme / resolveTheme 都跟着走', () => {
    installMatchMedia(true)
    expect(systemTheme()).toBe('dark')
    expect(resolveTheme('system')).toBe('dark')
    expect(resolveTheme('light')).toBe('light')
  })

  it('明确的浅/深不随系统变化', () => {
    const media = installMatchMedia(true)
    expect(resolveTheme('light')).toBe('light')
    media.setDark(false)
    expect(resolveTheme('dark')).toBe('dark')
  })
})

describe('setThemePreference', () => {
  it('写键、写 data-theme、返回解析值', () => {
    installMatchMedia(true)
    const storage = memoryStorage()
    const choice = setThemePreference('system', storage)
    expect(choice).toEqual({ preference: 'system', resolved: 'dark', persisted: true })
    expect(storage.values.get(THEME_PREFERENCE_STORAGE_KEY)).toBe('system')
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('写盘失败不抛错，只把 persisted 报成 false（这次会话仍然生效）', () => {
    installMatchMedia(false)
    const storage = memoryStorage({}, { failWrites: true })
    const choice = setThemePreference('dark', storage)
    expect(choice.persisted).toBe(false)
    expect(choice.resolved).toBe('dark')
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('选了跟随系统后系统换色，文档上的主题跟着换', () => {
    const media = installMatchMedia(false)
    setThemePreference('system', memoryStorage())
    expect(document.documentElement.dataset.theme).toBe('light')
    media.setDark(true)
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('换成明确的浅/深之后，系统再变也不覆盖用户的选择', () => {
    const media = installMatchMedia(false)
    setThemePreference('system', memoryStorage())
    setThemePreference('light', memoryStorage())
    media.setDark(true)
    expect(document.documentElement.dataset.theme).toBe('light')
  })
})

describe('applyTheme（启动与 store 回声）', () => {
  it('偏好是浅/深时直接落这个值', () => {
    localStorage.setItem(THEME_PREFERENCE_STORAGE_KEY, 'light')
    applyTheme('dark')
    expect(document.documentElement.dataset.theme).toBe('dark')
    // 偏好没变：applyTheme 不该偷偷改用户的选择。
    expect(localStorage.getItem(THEME_PREFERENCE_STORAGE_KEY)).toBe('light')
  })

  it('跟随系统时，store 传回来的解析值是回声：偏好不动，继续跟随', () => {
    const media = installMatchMedia(false)
    localStorage.setItem(THEME_PREFERENCE_STORAGE_KEY, 'system')
    applyTheme('light')
    expect(localStorage.getItem(THEME_PREFERENCE_STORAGE_KEY)).toBe('system')
    expect(document.documentElement.dataset.theme).toBe('light')

    // 回声之后再换系统色，仍然要跟着变（监听没被摘掉）。
    media.setDark(true)
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('跟随系统时用户明确选了相反的浅/深：写掉偏好，不再跟随', () => {
    const media = installMatchMedia(true)
    localStorage.setItem(THEME_PREFERENCE_STORAGE_KEY, 'system')
    // 先让文档上有一帧（`null` 是"还没画过"的首帧，那一路按系统兜底，见下一条用例）。
    applyTheme('dark')
    expect(document.documentElement.dataset.theme).toBe('dark')
    applyTheme('light')
    expect(localStorage.getItem(THEME_PREFERENCE_STORAGE_KEY)).toBe('light')
    expect(document.documentElement.dataset.theme).toBe('light')
    media.setDark(false)
    expect(document.documentElement.dataset.theme).toBe('light')
  })

  it('首帧（文档上还没有主题）跟随系统', () => {
    installMatchMedia(true)
    localStorage.setItem(THEME_PREFERENCE_STORAGE_KEY, 'system')
    applyTheme('light')
    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(localStorage.getItem(THEME_PREFERENCE_STORAGE_KEY)).toBe('system')
  })
})

describe('onSystemThemeChange', () => {
  it('系统换色时回调，取消订阅后不再回调', () => {
    const media = installMatchMedia(false)
    const seen: string[] = []
    const off = onSystemThemeChange((theme) => seen.push(theme))
    media.setDark(true)
    expect(seen).toEqual(['dark'])
    off()
    media.setDark(false)
    expect(seen).toEqual(['dark'])
  })

  it('没有 matchMedia 时返回可调用的空取消函数', () => {
    vi.stubGlobal('matchMedia', undefined)
    const off = onSystemThemeChange(() => {
      throw new Error('不该被调用')
    })
    expect(() => off()).not.toThrow()
  })
})
