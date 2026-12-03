/**
 * IDE 快捷键的唯一真源（docs/06-ide.md §10）。
 *
 * 命令面板从同一张表生成，组件不得自己绑快捷键。
 */

export type KeybindingId =
  | 'command-palette'
  | 'quick-open'
  | 'global-search'
  | 'save'
  | 'save-all'
  | 'close-tab'
  | 'reopen-tab'
  | 'next-tab'
  | 'previous-tab'
  | 'inline-edit'
  | 'run-bot'
  | 'stop-bot'
  | 'toggle-agent'
  | 'toggle-bottom-panel'
  | 'problems-panel'
  | 'next-problem'
  | 'previous-problem'
  | 'format-document'
  | 'debug-continue'
  | 'debug-step-over'
  | 'debug-step-into'
  | 'debug-step-out'

export type KeybindingCategory = '导航' | '文件' | '运行' | '查看' | '调试'

export interface KeyChord {
  /** 物理按键，比较时忽略大小写；`Enter`、`.`、`F8` 等特殊键原样比较。 */
  key: string
  /** Cmd（macOS）/ Ctrl（Windows、Linux）。 */
  primary?: boolean
  ctrl?: boolean
  /** 显式 Cmd（macOS），与 `primary` 互补。 */
  meta?: boolean
  shift?: boolean
  alt?: boolean
}

export interface Keybinding {
  id: KeybindingId
  title: string
  category: KeybindingCategory
  chord: KeyChord
  /**
   * 谁执行这条键位。
   *
   * - `'global'`（默认）：全局快捷键层拦截并执行；
   * - `'editor'`：只登记键位，实际由获得焦点的编辑器自己执行（`Shift+Alt+F` 是 Monaco
   *   内置的格式化命令）。全局层**不拦截**，因为拦下来就没有第二处能执行它；命令面板
   *   也不列它，否则会多出一条点了没反应的命令。
   */
  scope?: 'editor'
}

export const KEYBINDINGS: readonly Keybinding[] = [
  { id: 'command-palette', title: '命令面板', category: '导航', chord: { key: 'p', primary: true, shift: true } },
  { id: 'quick-open', title: '快速打开文件', category: '导航', chord: { key: 'p', primary: true } },
  { id: 'global-search', title: '全局搜索', category: '导航', chord: { key: 'f', primary: true, shift: true } },
  { id: 'save', title: '保存', category: '文件', chord: { key: 's', primary: true } },
  { id: 'save-all', title: '全部保存', category: '文件', chord: { key: 's', primary: true, alt: true } },
  // 标签操作（docs/06-ide.md 的 MVP 清单：切换、关闭、重新打开；分栏仍未做）。
  { id: 'close-tab', title: '关闭当前标签', category: '文件', chord: { key: 'w', primary: true } },
  { id: 'reopen-tab', title: '重新打开关闭的标签', category: '文件', chord: { key: 't', primary: true, shift: true } },
  // Ctrl+Tab 在 VS Code 里跨平台都是 Control（mac 不是 Cmd），所以这里写 ctrl 而不是 primary。
  { id: 'next-tab', title: '下一个标签', category: '导航', chord: { key: 'Tab', ctrl: true } },
  { id: 'previous-tab', title: '上一个标签', category: '导航', chord: { key: 'Tab', ctrl: true, shift: true } },
  // 行内编辑（docs/06-ide.md §3.2 / §5.3）：选中一段代码（或光标所在行）让 Agent 改写。
  { id: 'inline-edit', title: '行内编辑（让 Agent 改选中的代码）', category: '文件', chord: { key: 'k', primary: true } },
  { id: 'run-bot', title: '运行 bot', category: '运行', chord: { key: 'Enter', primary: true } },
  { id: 'stop-bot', title: '停止 bot', category: '运行', chord: { key: '.', primary: true } },
  { id: 'toggle-agent', title: '切换 Agent 栏', category: '查看', chord: { key: 'a', primary: true, shift: true } },
  { id: 'toggle-bottom-panel', title: '切换底部面板', category: '查看', chord: { key: 'j', primary: true } },
  { id: 'problems-panel', title: '问题面板', category: '查看', chord: { key: 'm', primary: true, shift: true } },
  // 问题导航（docs/06-ide.md §10）：与 VS Code 一致，F8 在问题之间跳，不加修饰键。
  { id: 'next-problem', title: '下一个问题', category: '查看', chord: { key: 'F8' } },
  { id: 'previous-problem', title: '上一个问题', category: '查看', chord: { key: 'F8', shift: true } },
  // 格式化是 Monaco 的内置命令（Shift+Option+F / Shift+Alt+F）：全局层登记但不拦截。
  {
    id: 'format-document',
    title: '格式化文档',
    category: '文件',
    chord: { key: 'F', alt: true, shift: true },
    scope: 'editor',
  },
  // 调试（docs/06-ide.md §6.2）：F5/F10/F11/Shift+F11 与 VS Code 一致，不加 primary 修饰键。
  { id: 'debug-continue', title: '继续', category: '调试', chord: { key: 'F5' } },
  { id: 'debug-step-over', title: '单步跳过', category: '调试', chord: { key: 'F10' } },
  { id: 'debug-step-into', title: '单步进入', category: '调试', chord: { key: 'F11' } },
  { id: 'debug-step-out', title: '单步跳出', category: '调试', chord: { key: 'F11', shift: true } },
]

/** 只取键盘事件里判断快捷键需要的字段，便于单测与复用。 */
export type KeyboardEventLike = Pick<
  KeyboardEvent,
  'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'
>

/** macOS 判定：快捷键在 mac 上用 Cmd，其他平台用 Ctrl。 */
export function isApplePlatform(userAgent: string = navigator.userAgent): boolean {
  return /Mac|iPhone|iPad|iPod/.test(userAgent)
}

function expectedModifiers(chord: KeyChord, apple: boolean): {
  ctrl: boolean
  meta: boolean
  shift: boolean
  alt: boolean
} {
  return {
    ctrl: chord.primary ? !apple : Boolean(chord.ctrl),
    meta: chord.primary ? apple : Boolean(chord.meta),
    shift: Boolean(chord.shift),
    alt: Boolean(chord.alt),
  }
}

/** 事件是否精确匹配某个按键组合（修饰键必须完全一致）。 */
export function matchesChord(event: KeyboardEventLike, chord: KeyChord, apple: boolean): boolean {
  const mods = expectedModifiers(chord, apple)
  return (
    event.key.toLowerCase() === chord.key.toLowerCase() &&
    event.ctrlKey === mods.ctrl &&
    event.metaKey === mods.meta &&
    event.shiftKey === mods.shift &&
    event.altKey === mods.alt
  )
}

/** 从键盘事件反查快捷键表里的命令；没有匹配返回 undefined。 */
export function keybindingFromEvent(
  event: KeyboardEventLike,
  apple: boolean = isApplePlatform(),
): Keybinding | undefined {
  return KEYBINDINGS.find((binding) => matchesChord(event, binding.chord, apple))
}

function formatKey(key: string): string {
  return key.length === 1 ? key.toUpperCase() : key
}

/** 人类可读的按键串：mac 用符号（⌘⇧P），其他平台用 Ctrl+Shift+P。 */
export function formatChord(chord: KeyChord, apple: boolean): string {
  const parts: string[] = []
  if (apple) {
    if (chord.ctrl) parts.push('⌃')
    if (chord.alt) parts.push('⌥')
    if (chord.shift) parts.push('⇧')
    if (chord.primary) parts.push('⌘')
  } else {
    if (chord.primary || chord.ctrl) parts.push('Ctrl')
    if (chord.alt) parts.push('Alt')
    if (chord.shift) parts.push('Shift')
  }
  parts.push(formatKey(chord.key))
  return apple ? parts.join('') : parts.join('+')
}

export function formatKeybinding(
  binding: Keybinding,
  apple: boolean = isApplePlatform(),
): string {
  return formatChord(binding.chord, apple)
}

export function keybindingById(id: KeybindingId): Keybinding {
  const binding = KEYBINDINGS.find((candidate) => candidate.id === id)
  if (!binding) throw new Error(`未知快捷键：${id}`)
  return binding
}