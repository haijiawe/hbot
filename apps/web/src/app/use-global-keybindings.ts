/**
 * 全局快捷键：唯一入口。组件不再各自 `addEventListener('keydown')`（docs/06 §10）。
 *
 * 用捕获阶段拦截，确保焦点在 Monaco / 输入框里时快捷键仍然生效；命中即
 * `preventDefault + stopPropagation`，避免 Monaco 与浏览器默认行为重复触发。
 *
 * 两处例外（都不是"少写一个 case"，是故意的）：
 *
 * 1. **打字时不拦有副作用的键**（`TYPING_GUARDED`）：焦点在输入框 / textarea /
 *    contenteditable / Monaco 里时 `Ctrl+Enter` 不启停 bot。用户在设置表单或 Agent
 *    输入框里按 `Ctrl+Enter` 是想换行/提交那句话，把 bot 拉起来属于"偷走按键"。
 *    导航类（命令面板、快速打开、搜索……）保持拦截 —— 否则在表单里就没法开面板。
 * 2. **`scope: 'editor'` 的键位只登记不拦截**（格式化 `Shift+Alt+F`）：Monaco 自己有
 *    这条内置命令，拦下来反而没有第二处能执行它。
 */

import { useEffect, useRef } from 'react'
import type { Diagnostic } from '../lib/ipc'
import { keybindingFromEvent, type KeybindingId } from '../lib/keybindings'
import { useWorkspaceStore } from '../stores/workspace-store'

export interface ShortcutActions {
  openPalette: () => void
  openQuickOpen: () => void
  save: () => void
  saveAll: () => void
  /** 关闭当前标签；脏标签由调用方确认（`lib/close-tab.ts`）。 */
  closeTab: () => void
  /** 撤销最近一次关闭。 */
  reopenTab: () => void
  nextTab: () => void
  previousTab: () => void
  /**
   * 行内编辑（docs/06-ide.md §3.2）：让编辑器打开就地浮层。没有可编辑的选区时由
   * 调用方自己给可见反馈（状态栏 toast），这里不假设一定成功。
   */
  inlineEdit: () => void
  run: () => void
  stop: () => void
  toggleAgent: () => void
  toggleBottomPanel: () => void
  showProblems: () => void
  /** 打开全局搜索面板（底部的"搜索"页签 + 输入框抢焦点）。 */
  showSearch: () => void
  /** 调试：继续（未暂停时由 store 自己忽略，组件不必判）。 */
  debugContinue: () => void
  debugStepOver: () => void
  debugStepInto: () => void
  debugStepOut: () => void
}

/**
 * 有副作用、打字时不该被抢的键位（只有"启停"：会真的动 bot 状态）。
 *
 * 不在表里的键位保持原行为：`Ctrl+S` 在输入框里也该保存（VS Code 就是这样），
 * `Ctrl+Shift+P` 更必须能开面板。
 */
const TYPING_GUARDED: ReadonlySet<KeybindingId> = new Set<KeybindingId>(['run-bot', 'stop-bot'])

/**
 * "正在打字"的判定选择器。
 *
 * 用 `closest` 而不是只看 `tagName`：Monaco 的输入落在内部的 textarea 上，而
 * `isContentEditable` 在 jsdom 里没有实现 —— 属性选择器两条路都成立。
 */
const TYPING_TARGET_SELECTOR =
  'input, textarea, select, [contenteditable]:not([contenteditable="false"]), .monaco-editor'

/** 焦点是否在"正在打字"的地方（输入框 / 可编辑区 / Monaco）。 */
export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false
  return target.closest(TYPING_TARGET_SELECTOR) !== null
}

/**
 * 在诊断列表里找"下一个 / 上一个问题"的目标（F8 / Shift+F8）。
 *
 * 列表由 store 排过序（严重级 → 路径 → 行号），所以只按**行号**在同文件里找前后一条，
 * 找不到就跳到列表里的下一条 / 上一条，走到头回绕 —— 与 VS Code 的 F8 一致：
 * 连续按 F8 会把所有问题走一遍，不会卡在同一条上。
 *
 * `path === ''` 是项目级诊断（没有行可跳），不是可跳转的位置，直接跳过。
 * `anchor === null`（没开文件）从列表头/尾开始。
 */
export function nextProblemTarget(
  items: readonly Diagnostic[],
  anchor: { path: string; line: number } | null,
  direction: 1 | -1,
): Diagnostic | null {
  const jumps = items.filter((item) => item.path !== '')
  if (jumps.length === 0) return null
  const first = jumps[0]
  const last = jumps[jumps.length - 1]
  if (!first || !last) return null
  if (anchor === null) return direction === 1 ? first : last

  const sameFile: number[] = []
  for (let index = 0; index < jumps.length; index += 1) {
    const item = jumps[index]
    if (item && item.path === anchor.path) sameFile.push(index)
  }
  if (sameFile.length === 0) return direction === 1 ? first : last

  if (direction === 1) {
    const atOrAbove = sameFile.filter((index) => {
      const item = jumps[index]
      return item !== undefined && item.line <= anchor.line
    })
    const head = sameFile[0]
    if (head === undefined) return first
    const current = atOrAbove.length > 0 ? (atOrAbove[atOrAbove.length - 1] ?? head - 1) : head - 1
    return jumps[(current + 1) % jumps.length] ?? first
  }

  const atOrBelow = sameFile.filter((index) => {
    const item = jumps[index]
    return item !== undefined && item.line >= anchor.line
  })
  const tail = sameFile[sameFile.length - 1]
  if (tail === undefined) return last
  const current = atOrBelow.length > 0 ? (atOrBelow[0] ?? tail + 1) : tail + 1
  return jumps[(current - 1 + jumps.length) % jumps.length] ?? last
}

/**
 * 跳到下一个 / 上一个问题。没有诊断时打开问题面板（`setBottomPanelTab` 会同时展开
 * 面板）—— 让按键有可见反馈，而不是"按了没反应"。
 *
 * 为什么读 store 而不是走 `ShortcutActions`：F8 只依赖工作区状态（诊断 + 光标 + 当前
 * 文件），加一个必填回调会让 App.tsx 再抄一遍同样的逻辑；命令面板也复用这一个函数，
 * 保证"快捷键"与"命令"不是两份实现。
 */
export function jumpToProblem(direction: 1 | -1): void {
  const state = useWorkspaceStore.getState()
  const cursor = state.activePath === null ? undefined : state.cursors[state.activePath]
  const anchor =
    state.activePath === null ? null : { path: state.activePath, line: cursor?.line ?? 1 }
  const target = nextProblemTarget(state.diagnostics, anchor, direction)
  if (target === null) {
    state.setBottomPanelTab('problems')
    return
  }
  void state.openAt(target.path, target.line)
}

export function useGlobalKeybindings(actions: ShortcutActions): void {
  const actionsRef = useRef(actions)

  useEffect(() => {
    actionsRef.current = actions
  })

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent): void {
      if (event.repeat) return
      const binding = keybindingFromEvent(event)
      if (!binding) return
      // 交给获得焦点的编辑器自己执行（格式化）：这里拦下来会让它彻底没有执行者。
      if (binding.scope === 'editor') return
      // 打字时不抢有副作用的键（见文件头第 1 条例外）。
      if (TYPING_GUARDED.has(binding.id) && isTypingTarget(event.target)) return

      event.preventDefault()
      event.stopPropagation()

      const current = actionsRef.current
      switch (binding.id) {
        case 'command-palette':
          current.openPalette()
          break
        case 'quick-open':
          current.openQuickOpen()
          break
        case 'save':
          current.save()
          break
        case 'save-all':
          current.saveAll()
          break
        case 'close-tab':
          current.closeTab()
          break
        case 'reopen-tab':
          current.reopenTab()
          break
        case 'next-tab':
          current.nextTab()
          break
        case 'previous-tab':
          current.previousTab()
          break
        case 'inline-edit':
          current.inlineEdit()
          break
        case 'run-bot':
          current.run()
          break
        case 'stop-bot':
          current.stop()
          break
        case 'toggle-agent':
          current.toggleAgent()
          break
        case 'toggle-bottom-panel':
          current.toggleBottomPanel()
          break
        case 'problems-panel':
          current.showProblems()
          break
        case 'global-search':
          current.showSearch()
          break
        case 'next-problem':
          jumpToProblem(1)
          break
        case 'previous-problem':
          jumpToProblem(-1)
          break
        case 'format-document':
          // 走不到：editor 作用域的键位在上面已经放行给 Monaco（留着是为了穷尽检查）。
          break
        case 'debug-continue':
          current.debugContinue()
          break
        case 'debug-step-over':
          current.debugStepOver()
          break
        case 'debug-step-into':
          current.debugStepInto()
          break
        case 'debug-step-out':
          current.debugStepOut()
          break
        default: {
          const exhaustive: never = binding.id
          throw new Error(`未处理的快捷键：${String(exhaustive)}`)
        }
      }
    }

    window.addEventListener('keydown', handleKeyDown, true)
    return () => window.removeEventListener('keydown', handleKeyDown, true)
  }, [])
}
