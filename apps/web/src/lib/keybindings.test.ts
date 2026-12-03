/**
 * 快捷键真源里批次 7 新增的三条：F8 / Shift+F8（问题导航）与 Shift+Alt+F（格式化）。
 *
 * 这里钉的是**键位表的形状**，不钉分发器的行为（那是
 * `app/use-global-keybindings.test.tsx` 的事）：一个测"声明"，一个测"接到了"。
 * 分开的理由很简单 —— 键位表被命令面板、编辑器和文档同时消费，它自己先要是对的。
 */

import { describe, expect, it } from 'vitest'

import {
  KEYBINDINGS,
  type KeybindingCategory,
  type KeybindingId,
  formatKeybinding,
  keybindingById,
  keybindingFromEvent,
} from './keybindings'

const CATEGORIES: readonly KeybindingCategory[] = ['导航', '文件', '运行', '查看', '调试']

describe('问题导航（F8 / Shift+F8）', () => {
  it('F8 就是"下一个问题"，且没有修饰键（与 VS Code 一致）', () => {
    expect(keybindingById('next-problem').chord).toEqual({ key: 'F8' })
  })

  it('Shift+F8 是"上一个问题"，除 Shift 外与 F8 同键', () => {
    expect(keybindingById('previous-problem').chord).toEqual({ key: 'F8', shift: true })
  })

  it('裸 F8 反查命中 next-problem，不是 previous-problem', () => {
    const binding = keybindingFromEvent(
      { key: 'F8', ctrlKey: false, metaKey: false, shiftKey: false, altKey: false },
      false,
    )
    expect(binding?.id).toBe('next-problem')
  })

  it('Shift+F8 反查命中 previous-problem', () => {
    const binding = keybindingFromEvent(
      { key: 'F8', ctrlKey: false, metaKey: false, shiftKey: true, altKey: false },
      false,
    )
    expect(binding?.id).toBe('previous-problem')
  })

  it('Ctrl+F8 没有绑定：别把浏览器/系统的组合键也抢走', () => {
    expect(
      keybindingFromEvent(
        { key: 'F8', ctrlKey: true, metaKey: false, shiftKey: false, altKey: false },
        false,
      ),
    ).toBeUndefined()
  })

  it('F8 的文案不含修饰键（非 mac 平台就是 F8 / Shift+F8）', () => {
    expect(formatKeybinding(keybindingById('next-problem'), false)).toBe('F8')
    expect(formatKeybinding(keybindingById('previous-problem'), false)).toBe('Shift+F8')
  })
})

describe('格式化（Shift+Alt+F，只登记不拦截）', () => {
  it('登记在键位表里，作用域是 editor', () => {
    const binding = keybindingById('format-document')
    expect(binding.chord).toEqual({ key: 'F', alt: true, shift: true })
    expect(binding.scope).toBe('editor')
  })

  it('反查能命中它（登记是真的），但分发器会按 scope 放行给 Monaco', () => {
    const binding = keybindingFromEvent(
      { key: 'f', ctrlKey: false, metaKey: false, shiftKey: true, altKey: true },
      false,
    )
    expect(binding?.id).toBe('format-document')
    expect(binding?.scope).toBe('editor')
  })

  it('只有它一条是 editor 作用域：其它键位都必须由全局层执行', () => {
    const editorScoped = KEYBINDINGS.filter((binding) => binding.scope === 'editor')
    expect(editorScoped.map((binding) => binding.id)).toEqual(['format-document'])
  })

  it('文案是 Alt+Shift+F（非 mac）', () => {
    expect(formatKeybinding(keybindingById('format-document'), false)).toBe('Alt+Shift+F')
  })
})

describe('标签快捷键', () => {
  it('Ctrl+W 关闭当前标签，Ctrl+Shift+T 重开', () => {
    expect(
      keybindingFromEvent(
        { key: 'w', ctrlKey: true, metaKey: false, shiftKey: false, altKey: false },
        false,
      )?.id,
    ).toBe('close-tab')
    expect(
      keybindingFromEvent(
        { key: 't', ctrlKey: true, metaKey: false, shiftKey: true, altKey: false },
        false,
      )?.id,
    ).toBe('reopen-tab')
  })

  it('Ctrl+Tab / Ctrl+Shift+Tab 切换标签；在 mac 上也是 Control 而不是 Cmd', () => {
    expect(
      keybindingFromEvent(
        { key: 'Tab', ctrlKey: true, metaKey: false, shiftKey: false, altKey: false },
        true,
      )?.id,
    ).toBe('next-tab')
    expect(
      keybindingFromEvent(
        { key: 'Tab', ctrlKey: true, metaKey: false, shiftKey: true, altKey: false },
        true,
      )?.id,
    ).toBe('previous-tab')
    // Cmd+Tab 是系统切应用，不能被网页抢走。
    expect(
      keybindingFromEvent(
        { key: 'Tab', ctrlKey: false, metaKey: true, shiftKey: false, altKey: false },
        true,
      ),
    ).toBeUndefined()
  })
})

describe('键位表的整体不变量', () => {
  it('id 不重复（新增一项不能靠覆盖旧项生效）', () => {
    const ids = KEYBINDINGS.map((binding) => binding.id)
    expect(new Set(ids).size).toBe(ids.length)
  })

  it('没有两行绑同一个键，否则分发器只会命中排在前面的那条', () => {
    const signatures = KEYBINDINGS.map((binding) => {
      const { key, primary, ctrl, meta, shift, alt } = binding.chord
      return JSON.stringify([
        key.toLowerCase(),
        primary ?? false,
        ctrl ?? false,
        meta ?? false,
        shift ?? false,
        alt ?? false,
      ])
    })
    expect(new Set(signatures).size).toBe(signatures.length)
  })

  it('每条的 id / title / category 都自洽，且 category 是已知值', () => {
    for (const binding of KEYBINDINGS) {
      expect(binding.title.length).toBeGreaterThan(0)
      expect(CATEGORIES).toContain(binding.category)
      // 反查函数必须能找到自己（表里没有"登记了但查不到"的行）。
      expect(keybindingById(binding.id)).toBe(binding)
    }
  })

  it('未知 id 抛错，而不是静默返回 undefined', () => {
    expect(() => keybindingById('no-such-binding' as KeybindingId)).toThrow(/未知快捷键/)
  })

  it('F8 与调试的 F5 / F10 / F11 不冲突（功能键都是独键，靠 key 区分）', () => {
    const f8 = keybindingFromEvent(
      { key: 'F8', ctrlKey: false, metaKey: false, shiftKey: false, altKey: false },
      false,
    )
    const f10 = keybindingFromEvent(
      { key: 'F10', ctrlKey: false, metaKey: false, shiftKey: false, altKey: false },
      false,
    )
    expect(f8?.id).toBe('next-problem')
    expect(f10?.id).toBe('debug-step-over')
  })
})
