/**
 * 设置面。
 *
 * 这里只放**用户真的能改**的东西，以及**真的会被遵守**的数值：
 *
 * - 主题三选一（浅色 / 深色 / 跟随系统）现在是真的可写；
 * - 布局宽度是从 `lib/layout.ts` 读出来的事实（拖拽分隔线才能改），所以只显示范围不假装能编辑；
 * - 运行时后端是只读事实。
 *
 * 为什么不再写"M0 只读 / 主题 M1 接入"：那两句在主题已经能改之后就是假话，
 * 用户点不到的原因应该由按钮状态解释，而不是靠一句阶段说明。范围之外的写入
 * （布局数值、后端切换）确实还没有入口，所以写明"拖分隔线"，而不是留空的占位行。
 */

import { useEffect, useState } from 'react'

import { runtimeMode } from '../../lib/ipc'
import {
  ACTIVITY_BAR_WIDTH,
  AGENT_DEFAULT_WIDTH,
  AGENT_MAX_WIDTH,
  AGENT_MIN_WIDTH,
  BOTTOM_PANEL_DEFAULT_HEIGHT,
  BOTTOM_PANEL_MAX_HEIGHT,
  BOTTOM_PANEL_MIN_HEIGHT,
  EDITOR_MIN_WIDTH,
  SIDEBAR_DEFAULT_WIDTH,
  SIDEBAR_MAX_WIDTH,
  SIDEBAR_MIN_WIDTH,
  STATUS_BAR_HEIGHT,
} from '../../lib/layout'
import {
  type Theme,
  type ThemePreference,
  onSystemThemeChange,
  readThemePreference,
  setThemePreference,
  systemTheme,
} from '../../lib/theme'
import { useWorkspaceStore } from '../../stores/workspace-store'

/** 三选一，顺序按"最省心 → 最明确"排：默认那档放第一个。 */
const THEME_OPTIONS: readonly { value: ThemePreference; label: string }[] = [
  { value: 'system', label: '跟随系统' },
  { value: 'light', label: '浅色' },
  { value: 'dark', label: '深色' },
]

function preferenceLabel(preference: ThemePreference): string {
  switch (preference) {
    case 'system':
      return '跟随系统'
    case 'light':
      return '浅色'
    case 'dark':
      return '深色'
  }
}

function themeLabel(theme: Theme): string {
  return theme === 'dark' ? '深色' : '浅色'
}

export function SettingsView() {
  const mode = runtimeMode()
  const theme = useWorkspaceStore((state) => state.theme)
  const setTheme = useWorkspaceStore((state) => state.setTheme)

  // 偏好（三态）存自己的键，渲染值（二元）在 store 里 —— 见 lib/theme.ts 顶部注释。
  const [preference, setPreference] = useState<ThemePreference>(() => readThemePreference())
  const [system, setSystem] = useState<Theme>(() => systemTheme())
  // 写不进本地存储时（隐私模式/配额满）如实说"只在本次会话生效"，不假装成功。
  const [persisted, setPersisted] = useState(true)

  // 活动栏那个浅/深切换按钮也会改偏好键：store 的 theme 一变就重读，
  // 否则这里会一直显示"跟随系统"而实际已经切成明确的浅/深。
  useEffect(() => {
    setPreference(readThemePreference())
  }, [theme])

  // 跟随系统时系统换了深浅，界面上的文字（"当前深色"）也要跟着换。
  // 只在这张面板里订阅：别的面板只显示颜色，不显示"当前是哪一档"。
  useEffect(() => onSystemThemeChange(setSystem), [])

  // 跟随系统时用订阅到的系统值（而不是每次渲染都读一次 matchMedia）：
  // 系统在面板开着的时候换色，这里也要跟着变。
  const resolved: Theme = preference === 'system' ? system : preference

  function choose(next: ThemePreference): void {
    const choice = setThemePreference(next)
    setPreference(choice.preference)
    setSystem(systemTheme())
    setPersisted(choice.persisted)
    // store 的 theme 只认二元联合（Monaco 配色靠它），所以把解析值写进去；
    // 偏好是"跟随系统"时这一次写回会被 applyTheme 认成回声，监听不会被摘掉。
    setTheme(choice.resolved)
  }

  return (
    <section className="settings" aria-label="设置">
      <header className="panel-header">
        <h2 className="panel-header__title">设置</h2>
      </header>
      <div className="panel-scroll">
        <p className="panel-hint">
          主题与布局偏好存在这台机器上（本地存储，不上传）。宽度请拖分隔线调整，这里只列允许范围。
        </p>
        <div className="settings__theme" role="group" aria-label="主题">
          {THEME_OPTIONS.map((option) => {
            const active = preference === option.value
            return (
              <button
                key={option.value}
                type="button"
                className={active ? 'button button--primary' : 'button'}
                aria-pressed={active}
                onClick={() => choose(option.value)}
              >
                {option.label}
              </button>
            )
          })}
        </div>
        {persisted ? null : (
          <p className="settings__theme-note" role="status">
            本地存储写不进去（隐私模式或配额满）：这次选择只在本次会话生效。
          </p>
        )}
        <dl className="settings__list">
          <dt>主题</dt>
          <dd>
            {preferenceLabel(preference)}
            {preference === 'system' ? `（当前${themeLabel(resolved)}）` : null}
          </dd>
          {preference === 'system' && system !== theme ? (
            <>
              <dt>颜色生效</dt>
              <dd>界面已按系统主题重绘；编辑器配色要等下一次主题切换才跟上。</dd>
            </>
          ) : null}
          <dt>运行时后端</dt>
          <dd>
            {mode === 'tauri'
              ? 'Tauri（IPC：invoke("dispatch") + hbot://event 事件）'
              : '浏览器 mock（无后端）'}
          </dd>
          <dt>侧栏宽度</dt>
          <dd>
            {SIDEBAR_MIN_WIDTH}–{SIDEBAR_MAX_WIDTH}，默认 {SIDEBAR_DEFAULT_WIDTH}px
          </dd>
          <dt>Agent 栏宽度</dt>
          <dd>
            {AGENT_MIN_WIDTH}–{AGENT_MAX_WIDTH}，默认 {AGENT_DEFAULT_WIDTH}px
          </dd>
          <dt>编辑区最小宽度</dt>
          <dd>
            {EDITOR_MIN_WIDTH}px（窗口变窄时先压 Agent 栏，压到底就自动折叠它）
          </dd>
          <dt>底部面板高度</dt>
          <dd>
            {BOTTOM_PANEL_MIN_HEIGHT}–{BOTTOM_PANEL_MAX_HEIGHT}，默认 {BOTTOM_PANEL_DEFAULT_HEIGHT}px
          </dd>
          <dt>活动栏 / 状态栏</dt>
          <dd>
            {ACTIVITY_BAR_WIDTH}px / {STATUS_BAR_HEIGHT}px
          </dd>
        </dl>
      </div>
    </section>
  )
}
