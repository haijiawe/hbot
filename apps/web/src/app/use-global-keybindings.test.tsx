// @vitest-environment jsdom
/**
 * 全局快捷键里新增的**行内编辑**（`app/use-global-keybindings.ts` + `lib/keybindings.ts`）。
 *
 * 快捷键的唯一真源是 `lib/keybindings.ts`：这里不自己写 `event.key === 'k'`，而是
 * 通过真实的 `keydown` 事件验证"表里的那一行真的接到了动作上"。历史教训是快捷键表与
 * 分发器各写一份，改一处忘一处 —— `switch` 里的 `never` 检查只能在编译期挡新增 id。
 */

import { cleanup, fireEvent, render } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  KEYBINDINGS,
  formatKeybinding,
  keybindingById,
  keybindingFromEvent,
} from '../lib/keybindings'
import { registerInlineEditOpener, requestInlineEdit } from '../lib/inline-edit'
import { useGlobalKeybindings, type ShortcutActions } from './use-global-keybindings'

function Harness({ actions }: { actions: ShortcutActions }): null {
  useGlobalKeybindings(actions)
  return null
}

function actions(patch: Partial<ShortcutActions> = {}): ShortcutActions {
  // 默认每个动作都是**各自的** spy：用例里既能断言"命中一个"，也能断言"其它都没被打到"。
  const spy = (): (() => void) => vi.fn()
  return {
    openPalette: spy(),
    openQuickOpen: spy(),
    save: spy(),
    saveAll: spy(),
    closeTab: spy(),
    reopenTab: spy(),
    nextTab: spy(),
    previousTab: spy(),
    inlineEdit: spy(),
    run: spy(),
    stop: spy(),
    toggleAgent: spy(),
    toggleBottomPanel: spy(),
    showProblems: spy(),
    showSearch: spy(),
    debugContinue: spy(),
    debugStepOver: spy(),
    debugStepInto: spy(),
    debugStepOut: spy(),
    ...patch,
  }
}

afterEach(cleanup)

describe('行内编辑快捷键', () => {
  it('表里有一项 inline-edit，键是 primary+K（唯一真源）', () => {
    const binding = keybindingById('inline-edit')
    expect(binding.chord).toEqual({ key: 'k', primary: true })
    expect(binding.title).toContain('行内编辑')
    // 反查路径也要能命中（分发器就是走这条）。
    expect(
      keybindingFromEvent(
        { key: 'k', ctrlKey: true, metaKey: false, shiftKey: false, altKey: false },
        false,
      )?.id,
    ).toBe('inline-edit')
  })

  it('Ctrl+K 把动作发给 inlineEdit，且只发给它', () => {
    const inlineEdit = vi.fn()
    const others = actions({ inlineEdit })
    const spies = Object.entries(others)
      .filter(([key]) => key !== 'inlineEdit')
      .map(([, action]) => action as () => void)
    render(<Harness actions={others} />)

    fireEvent.keyDown(window, { key: 'k', ctrlKey: true })

    expect(inlineEdit).toHaveBeenCalledTimes(1)
    for (const spy of spies) expect(spy).not.toHaveBeenCalled()
  })

  it('没按修饰键的 k 不触发（编辑代码里打 k 不能被抢）', () => {
    const inlineEdit = vi.fn()
    render(<Harness actions={actions({ inlineEdit })} />)

    fireEvent.keyDown(window, { key: 'k' })

    expect(inlineEdit).not.toHaveBeenCalled()
  })

  it('多按一个 Shift 也不触发（修饰键必须完全一致）', () => {
    const inlineEdit = vi.fn()
    render(<Harness actions={actions({ inlineEdit })} />)

    fireEvent.keyDown(window, { key: 'k', ctrlKey: true, shiftKey: true })

    expect(inlineEdit).not.toHaveBeenCalled()
  })

  it('新增这一项没有挤掉既有快捷键：Ctrl+S 仍然保存', () => {
    const save = vi.fn()
    const inlineEdit = vi.fn()
    render(<Harness actions={actions({ save, inlineEdit })} />)

    fireEvent.keyDown(window, { key: 's', ctrlKey: true })

    expect(save).toHaveBeenCalledTimes(1)
    expect(inlineEdit).not.toHaveBeenCalled()
  })

  it('文案与真源一致（非 mac 平台渲染成 Ctrl+K）', () => {
    expect(formatKeybinding(keybindingById('inline-edit'), false)).toBe('Ctrl+K')
  })

  it('表里没有重复的 id（新增一项不能靠覆盖旧项生效）', () => {
    const ids = KEYBINDINGS.map((binding) => binding.id)
    expect(new Set(ids).size).toBe(ids.length)
  })

  it('没有两行绑同一个键（否则分发器只会命中排在前面的那个）', () => {
    const signatures = KEYBINDINGS.map((binding) => {
      const { key, primary, ctrl, meta, shift, alt } = binding.chord
      return JSON.stringify([key.toLowerCase(), primary ?? false, ctrl ?? false, meta ?? false, shift ?? false, alt ?? false])
    })
    expect(new Set(signatures).size).toBe(signatures.length)
  })

  it('Ctrl+K 一路打到"打开浮层"：快捷键 → requestInlineEdit → 编辑器注册的 opener', () => {
    // 这条是端到端形状：编辑器与快捷键之间只有 `registerInlineEditOpener` 这一条桥，
    // 中间没有再存第二份选区状态。
    const opener = vi.fn(() => true)
    const unregister = registerInlineEditOpener(opener)
    try {
      render(
        <Harness
          actions={actions({
            inlineEdit: () => {
              requestInlineEdit()
            },
          })}
        />,
      )

      fireEvent.keyDown(window, { key: 'k', ctrlKey: true })

      expect(opener).toHaveBeenCalledTimes(1)
    } finally {
      unregister()
    }
  })

  it('没有编辑器（没打开文件）时 requestInlineEdit 返回 false，让调用方去报提示', () => {
    expect(requestInlineEdit()).toBe(false)
  })
})

/**
 * 批次 7 新增的两件事：**打字时不抢启停键**、**F8 在问题之间跳**。
 *
 * 前面那些用例钉的是"键位表接到了动作"；这里钉的是"该放行的时候真的放行了"。
 * 输入守卫这类行为最容易写的测试是自己调一遍纯函数就算过 —— 那样测的是
 * `closest` 的选择器，而不是"焦点在输入框里按 Ctrl+Enter 会不会真的把 bot 拉起来"。
 * 所以下面既有一层真 `keydown` 的分发用例，也有一层纯函数用例覆盖回绕与锚点。
 */

import type { Diagnostic } from '../lib/ipc'
import { useWorkspaceStore } from '../stores/workspace-store'
import { isTypingTarget, jumpToProblem, nextProblemTarget } from './use-global-keybindings'

const INITIAL_STORE = useWorkspaceStore.getState()

afterEach(() => {
  // 每条用例都可能改诊断/光标：整份状态换回去，避免顺序依赖。
  useWorkspaceStore.setState(INITIAL_STORE, true)
  document.body.innerHTML = ''
})

function diagnose(path: string, line: number, message = 'boom'): Diagnostic {
  return { path, line, column: 1, severity: 'error', message, code: null }
}

describe('打字守卫（isTypingTarget）', () => {
  it('输入框、textarea、select、contenteditable、Monaco 都算"正在打字"', () => {
    for (const html of [
      '<input />',
      '<textarea></textarea>',
      '<select></select>',
      '<div contenteditable="true"></div>',
      '<div class="monaco-editor"></div>',
    ]) {
      document.body.innerHTML = html
      const element = document.body.firstElementChild
      expect(isTypingTarget(element)).toBe(true)
    }
  })

  it('元素内部的节点也算（Monaco 的焦点落在里层的 textarea 上）', () => {
    document.body.innerHTML = '<div class="monaco-editor"><textarea></textarea></div>'
    expect(isTypingTarget(document.querySelector('textarea'))).toBe(true)
  })

  it('contenteditable="false" 与普通容器不算', () => {
    document.body.innerHTML = '<div contenteditable="false"></div><div class="panel"></div>'
    const [readonly, panel] = Array.from(document.body.children)
    expect(isTypingTarget(readonly ?? null)).toBe(false)
    expect(isTypingTarget(panel ?? null)).toBe(false)
  })

  it('null / 非元素目标不算（keydown 可能落在 window 上）', () => {
    expect(isTypingTarget(null)).toBe(false)
    expect(isTypingTarget(new EventTarget())).toBe(false)
  })
})

describe('启停键的打字守卫（真 keydown）', () => {
  it('焦点在输入框里按 Ctrl+Enter 不启动 bot', () => {
    const run = vi.fn()
    render(<Harness actions={actions({ run })} />)
    document.body.innerHTML = '<input />'
    const input = document.body.firstElementChild
    if (!input) throw new Error('缺少输入框')

    fireEvent.keyDown(input, { key: 'Enter', ctrlKey: true })

    expect(run).not.toHaveBeenCalled()
  })

  it('焦点在输入框里按 Ctrl+. 不停止 bot', () => {
    const stop = vi.fn()
    render(<Harness actions={actions({ stop })} />)
    document.body.innerHTML = '<textarea></textarea>'
    const area = document.body.firstElementChild
    if (!area) throw new Error('缺少 textarea')

    fireEvent.keyDown(area, { key: '.', ctrlKey: true })

    expect(stop).not.toHaveBeenCalled()
  })

  it('焦点不在输入框时 Ctrl+Enter 照常启动（守卫只针对打字目标）', () => {
    const run = vi.fn()
    render(<Harness actions={actions({ run })} />)

    fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true })

    expect(run).toHaveBeenCalledTimes(1)
  })

  it('导航键不受守卫影响：输入框里 Ctrl+Shift+P 仍然开命令面板', () => {
    const openPalette = vi.fn()
    render(<Harness actions={actions({ openPalette })} />)
    document.body.innerHTML = '<input />'
    const input = document.body.firstElementChild
    if (!input) throw new Error('缺少输入框')

    fireEvent.keyDown(input, { key: 'p', ctrlKey: true, shiftKey: true })

    expect(openPalette).toHaveBeenCalledTimes(1)
  })

  it('editor 作用域的键不拦：Shift+Alt+F 不触发任何全局动作', () => {
    const save = vi.fn()
    const saveAll = vi.fn()
    render(<Harness actions={actions({ save, saveAll })} />)

    const event = new KeyboardEvent('keydown', {
      key: 'f',
      altKey: true,
      shiftKey: true,
      cancelable: true,
    })
    window.dispatchEvent(event)

    expect(save).not.toHaveBeenCalled()
    expect(saveAll).not.toHaveBeenCalled()
    // 没有 preventDefault：Monaco 自己还要处理这条键。
    expect(event.defaultPrevented).toBe(false)
  })
})

describe('nextProblemTarget（纯函数：顺序与回绕）', () => {
  const list: readonly Diagnostic[] = [
    diagnose('a.ts', 3),
    diagnose('a.ts', 9),
    diagnose('b.ts', 1),
  ]

  it('没有诊断时返回 null', () => {
    expect(nextProblemTarget([], null, 1)).toBeNull()
  })

  it('没有锚点时从头 / 从尾开始', () => {
    expect(nextProblemTarget(list, null, 1)?.line).toBe(3)
    expect(nextProblemTarget(list, null, -1)?.line).toBe(1)
  })

  it('没有文件级诊断（path 为空）时跳过它，而不是跳到一个没有行号的位置', () => {
    const withProjectLevel: readonly Diagnostic[] = [
      diagnose('', 0, '项目级'),
      diagnose('a.ts', 2),
    ]
    expect(nextProblemTarget(withProjectLevel, null, 1)?.path).toBe('a.ts')
  })

  it('同文件按行号向后走，走完再跨到下一个文件', () => {
    expect(nextProblemTarget(list, { path: 'a.ts', line: 1 }, 1)?.line).toBe(3)
    expect(nextProblemTarget(list, { path: 'a.ts', line: 3 }, 1)?.line).toBe(9)
    expect(nextProblemTarget(list, { path: 'a.ts', line: 9 }, 1)).toMatchObject({
      path: 'b.ts',
      line: 1,
    })
  })

  it('最后一个（本文件+全局最后一条）再按 F8 回绕到第一条', () => {
    expect(nextProblemTarget(list, { path: 'b.ts', line: 1 }, 1)).toMatchObject({
      path: 'a.ts',
      line: 3,
    })
  })

  it('Shift+F8 反向：从当前行往前，走到头回绕到末尾', () => {
    expect(nextProblemTarget(list, { path: 'a.ts', line: 9 }, -1)?.line).toBe(3)
    expect(nextProblemTarget(list, { path: 'a.ts', line: 3 }, -1)).toMatchObject({
      path: 'b.ts',
      line: 1,
    })
  })

  it('当前文件不在列表里时从头 / 从尾开始（不是"什么都不做"）', () => {
    expect(nextProblemTarget(list, { path: 'c.ts', line: 1 }, 1)?.path).toBe('a.ts')
    expect(nextProblemTarget(list, { path: 'c.ts', line: 1 }, -1)?.path).toBe('b.ts')
  })
})

describe('F8 接到跳转上（真 keydown）', () => {
  it('F8 打开当前光标的下一处诊断', () => {
    const openAt = vi.fn(async () => undefined)
    useWorkspaceStore.setState({
      diagnostics: [diagnose('a.ts', 3), diagnose('a.ts', 9)],
      activePath: 'a.ts',
      cursors: { 'a.ts': { line: 3, column: 1 } },
      openAt,
    })
    render(<Harness actions={actions()} />)

    fireEvent.keyDown(window, { key: 'F8' })

    expect(openAt).toHaveBeenCalledWith('a.ts', 9)
  })

  it('Shift+F8 往回跳', () => {
    const openAt = vi.fn(async () => undefined)
    useWorkspaceStore.setState({
      diagnostics: [diagnose('a.ts', 3), diagnose('a.ts', 9)],
      activePath: 'a.ts',
      cursors: { 'a.ts': { line: 9, column: 1 } },
      openAt,
    })
    render(<Harness actions={actions()} />)

    fireEvent.keyDown(window, { key: 'F8', shiftKey: true })

    expect(openAt).toHaveBeenCalledWith('a.ts', 3)
  })

  it('一条诊断都没有时打开问题面板，让按键有可见反馈', () => {
    const setBottomPanelTab = vi.fn()
    useWorkspaceStore.setState({ diagnostics: [], activePath: null, setBottomPanelTab })
    render(<Harness actions={actions()} />)

    fireEvent.keyDown(window, { key: 'F8' })

    expect(setBottomPanelTab).toHaveBeenCalledWith('problems')
  })

  it('jumpToProblem 没有文件打开时也能跳（走 diagnostics 头/尾）', () => {
    const openAt = vi.fn(async () => undefined)
    useWorkspaceStore.setState({
      diagnostics: [diagnose('b.ts', 5)],
      activePath: null,
      openAt,
    })

    jumpToProblem(1)

    expect(openAt).toHaveBeenCalledWith('b.ts', 5)
  })
})
