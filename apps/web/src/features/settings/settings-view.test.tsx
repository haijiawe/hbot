// @vitest-environment jsdom
/**
 * 设置面（`features/settings/settings-view.tsx`）。
 *
 * 这份测试盯的是「设置面说的和做的是不是一回事」：
 *
 * - 主题三选一必须**真的**写进文档根（`data-theme`）与本地存储，而不是只换个 button 样式；
 * - 上一版那句「M0 只读 / 主题 M1 接入 / 深色（固定）」在主题能改之后就是假话，
 *   所以有一条专门断言这些字样不再出现 —— 假文案比没有文案更糟；
 * - 布局宽度是"只显示范围"的事实，必须来自 `lib/layout.ts`，不能在这里写死一个 320。
 */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { EDITOR_MIN_WIDTH } from '../../lib/layout'
import { confirmLeaveGuard } from '../../lib/navigation-guard'
import { THEME_PREFERENCE_STORAGE_KEY, systemTheme } from '../../lib/theme'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { SettingsView } from './settings-view'

const INITIAL_STORE = useWorkspaceStore.getState()

/** 只在需要"跟随系统"的用例里装：jsdom 没有 matchMedia。 */
function installMatchMedia(dark: boolean): void {
  const query = {
    matches: dark,
    media: '(prefers-color-scheme: dark)',
    onchange: null,
    addEventListener: (): void => undefined,
    removeEventListener: (): void => undefined,
    addListener: (): void => undefined,
    removeListener: (): void => undefined,
    dispatchEvent: (): boolean => false,
  }
  vi.stubGlobal('matchMedia', (): typeof query => query)
}

function themeButton(label: string): HTMLElement {
  const button = screen.getByRole('button', { name: label })
  return button
}

beforeEach(() => {
  localStorage.clear()
  useWorkspaceStore.setState(INITIAL_STORE, true)
  delete document.documentElement.dataset.theme
})

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  localStorage.clear()
  useWorkspaceStore.setState(INITIAL_STORE, true)
  delete document.documentElement.dataset.theme
})

describe('主题三选一', () => {
  it('主题按钮收在“外观”分组里，不再悬在提示文字下面', () => {
    render(<SettingsView />)

    const appearance = screen.getByRole('group', { name: '外观' })
    expect(within(appearance).getByRole('group', { name: '主题' })).toBeTruthy()
    expect(within(appearance).getByRole('button', { name: '浅色' })).toBeTruthy()
  })

  it('默认是浅色：三档都在，只有浅色被按下', () => {
    render(<SettingsView />)

    expect(themeButton('跟随系统').getAttribute('aria-pressed')).toBe('false')
    expect(themeButton('浅色').getAttribute('aria-pressed')).toBe('true')
    expect(themeButton('深色').getAttribute('aria-pressed')).toBe('false')
  })

  it('点深色：文档根、本地存储、store 三处一起变', () => {
    render(<SettingsView />)

    fireEvent.click(themeButton('深色'))

    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(localStorage.getItem(THEME_PREFERENCE_STORAGE_KEY)).toBe('dark')
    expect(useWorkspaceStore.getState().theme).toBe('dark')
    expect(themeButton('深色').getAttribute('aria-pressed')).toBe('true')
  })

  it('点跟随系统：偏好存 system，颜色按系统解析', () => {
    installMatchMedia(true)
    render(<SettingsView />)

    fireEvent.click(themeButton('跟随系统'))

    expect(localStorage.getItem(THEME_PREFERENCE_STORAGE_KEY)).toBe('system')
    expect(document.documentElement.dataset.theme).toBe(systemTheme())
    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(themeButton('跟随系统').getAttribute('aria-pressed')).toBe('true')
  })

  it('跟随系统时如实写出"当前是哪一档"，而不是只写"跟随系统"', () => {
    installMatchMedia(true)
    render(<SettingsView />)

    fireEvent.click(themeButton('跟随系统'))

    expect(screen.getByText('跟随系统（当前深色）')).toBeTruthy()
  })

  it('重挂载后保持上次的选择（不是只存在 React state 里）', () => {
    const first = render(<SettingsView />)
    fireEvent.click(themeButton('深色'))
    first.unmount()

    render(<SettingsView />)

    expect(themeButton('深色').getAttribute('aria-pressed')).toBe('true')
    expect(localStorage.getItem(THEME_PREFERENCE_STORAGE_KEY)).toBe('dark')
  })

  it('写不进本地存储时如实说"只在本次会话生效"，并且颜色仍然换了', () => {
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('QuotaExceededError')
    })
    render(<SettingsView />)

    fireEvent.click(themeButton('深色'))

    const notice = screen.getByRole('status')
    expect(notice.textContent).toContain('只在本次会话生效')
    expect(document.documentElement.dataset.theme).toBe('dark')
  })
})

describe('模型与沙箱设置', () => {
  it('读回 agent.json 的安全投影，并列出配置文件与密钥存在性（不回显密钥）', async () => {
    const { container } = render(<SettingsView />)

    await screen.findByLabelText('Base URL')
    expect(container.textContent).toContain('配置文件')
    expect(container.textContent).toContain('API key')
    expect(container.textContent).toContain('未配置')
    expect(container.textContent).not.toContain('sk-')
  })

  it('改模型并保存：发 settings_set，成功后回显保存结果', async () => {
    render(<SettingsView />)

    const model = await screen.findByLabelText('模型')
    fireEvent.change(model, { target: { value: 'gpt-test' } })
    fireEvent.click(screen.getByRole('button', { name: '保存模型与沙箱设置' }))

    await waitFor(() => {
      expect(screen.getByRole('status').textContent).toContain('设置已保存')
    })
  })

  it('API key 只写不回显：保存后输入框清空，页面里不出现密钥值', async () => {
    const { container } = render(<SettingsView />)

    const apiKey = await screen.findByLabelText('API key')
    fireEvent.change(apiKey, { target: { value: 'sk-test-secret' } })
    fireEvent.click(screen.getByRole('button', { name: '保存模型与沙箱设置' }))

    await waitFor(() => {
      expect(screen.getByRole('status').textContent).toContain('已写入 agent.json')
    })
    expect((apiKey as HTMLInputElement).value).toBe('')
    expect(container.textContent).not.toContain('sk-test-secret')
    expect(container.textContent).toContain('已配置')
  })

  it('非法 baseUrl 不静默成功：显示后端原文，表单仍可继续改', async () => {
    render(<SettingsView />)

    const baseUrl = await screen.findByLabelText('Base URL')
    fireEvent.change(baseUrl, { target: { value: 'ftp://example.com' } })
    fireEvent.click(screen.getByRole('button', { name: '保存模型与沙箱设置' }))

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('baseUrl 必须是 http(s) 地址')
  })

  it('有未保存修改时显示提醒，离开守卫会询问；保存后解除', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false)
    render(<SettingsView />)

    const model = await screen.findByLabelText('模型')
    fireEvent.change(model, { target: { value: 'gpt-dirty' } })

    await screen.findByText(/宿主设置还有未保存的修改/)
    await waitFor(() => {
      expect(confirmLeaveGuard()).toBe(false)
    })
    expect(confirm).toHaveBeenCalledWith('宿主设置还有未保存的修改，确定离开这一页？')

    fireEvent.click(screen.getByRole('button', { name: '保存模型与沙箱设置' }))
    await waitFor(() => {
      expect(screen.queryByText(/宿主设置还有未保存的修改/)).toBeNull()
    })
    await waitFor(() => {
      expect(confirmLeaveGuard()).toBe(true)
    })
  })
})

describe('关于', () => {
  it('从 app_info 读版本 / 构建号 / 许可证 / 数据目录，不手写占位', async () => {
    const { container } = render(<SettingsView />)
    expect(await screen.findByText('mock-build')).toBeTruthy()
    expect(container.textContent).toContain('Apache-2.0')
    expect(container.textContent).toContain('（浏览器 mock 无 data_dir）')
  })
})

describe('文案诚实', () => {
  it('不再出现 M0 只读 / 主题 M1 / 深色（固定）这类已经过期的说明', () => {
    const { container } = render(<SettingsView />)
    const text = container.textContent ?? ''

    expect(text).not.toContain('M0 只读')
    expect(text).not.toContain('M1 接入')
    expect(text).not.toContain('深色（固定）')
  })

  it('把编辑区最小宽度列出来，且数值来自 layout.ts', () => {
    const { container } = render(<SettingsView />)

    expect(container.textContent).toContain(`${EDITOR_MIN_WIDTH}px`)
    expect(EDITOR_MIN_WIDTH).toBe(320)
  })

  it('运行时后端按实际情况显示（jsdom 里没有桥 = 浏览器 mock）', () => {
    render(<SettingsView />)

    expect(screen.getByText('浏览器 mock（无后端）')).toBeTruthy()
  })
})
