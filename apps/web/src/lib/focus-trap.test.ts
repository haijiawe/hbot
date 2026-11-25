// @vitest-environment jsdom
/**
 * 焦点陷阱（`lib/focus-trap.ts`）。
 *
 * 两类断言分开写：
 * - **纯函数**：可聚焦元素的裁剪、Tab 循环算术、"是否正在输入"的判定 —— 不碰 React；
 * - **hook**：首焦点、Tab/Shift+Tab 真的在容器内循环、Esc 调 onClose、关闭后回焦。
 *   用一个最小 harness（不是真对话框）测，这样这条测试不依赖 project-dialog 的 DOM 细节。
 *
 * 为什么 harness 用 `createElement` 而不是 JSX：本文件按 write scope 是 `.ts`（不是 `.tsx`）。
 */

import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createElement, useRef } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  focusableWithin,
  focusIsInEditable,
  isEditableElement,
  nextFocusIndex,
  useFocusTrap,
} from './focus-trap'

afterEach(cleanup)

describe('focusableWithin：可聚焦元素的裁剪', () => {
  it('按 DOM 顺序返回，跳过 disabled / tabindex=-1 / hidden 子树 / type=hidden', () => {
    const box = document.createElement('div')
    box.innerHTML = [
      '<button id="a">a</button>',
      '<button id="b" disabled>b</button>',
      '<input id="c" type="hidden">',
      '<span id="d" tabindex="-1">d</span>',
      '<div hidden><button id="e">e</button></div>',
      '<a id="f" href="#x">f</a>',
      '<textarea id="g"></textarea>',
    ].join('')
    document.body.append(box)

    expect(focusableWithin(box).map((element) => element.id)).toEqual(['a', 'f', 'g'])
  })

  it('容器为 null 或里面没有可聚焦元素时返回空数组', () => {
    expect(focusableWithin(null)).toEqual([])
    const box = document.createElement('div')
    box.innerHTML = '<p>纯文本</p>'
    expect(focusableWithin(box)).toEqual([])
  })
})

describe('nextFocusIndex：Tab 循环算术', () => {
  it('正向与反向都按元素个数取模循环', () => {
    expect(nextFocusIndex(0, 3, false)).toBe(1)
    expect(nextFocusIndex(2, 3, false)).toBe(0)
    expect(nextFocusIndex(0, 3, true)).toBe(2)
    expect(nextFocusIndex(1, 3, true)).toBe(0)
  })

  it('焦点不在列表里时正向从头、反向从尾；没有元素时返回 -1', () => {
    expect(nextFocusIndex(-1, 3, false)).toBe(0)
    expect(nextFocusIndex(-1, 3, true)).toBe(2)
    expect(nextFocusIndex(0, 0, false)).toBe(-1)
  })
})

describe('isEditableElement / focusIsInEditable：\"正在输入\"判定', () => {
  it('只有 textarea / 文本类 input / contentEditable 算可编辑，checkbox 不算', () => {
    const textarea = document.createElement('textarea')
    const text = document.createElement('input')
    const checkbox = document.createElement('input')
    checkbox.type = 'checkbox'
    const editable = document.createElement('div')
    editable.setAttribute('contenteditable', 'true')
    const readOnly = document.createElement('textarea')
    readOnly.readOnly = true

    expect(isEditableElement(textarea)).toBe(true)
    expect(isEditableElement(text)).toBe(true)
    expect(isEditableElement(checkbox)).toBe(false)
    expect(isEditableElement(editable)).toBe(true)
    expect(isEditableElement(readOnly)).toBe(false)
    expect(isEditableElement(null)).toBe(false)
    expect(isEditableElement(document.body)).toBe(false)
  })

  it('focusIsInEditable 读当前焦点；落在 exclude 里的不算', () => {
    const card = document.createElement('div')
    const outerInput = document.createElement('input')
    const innerInput = document.createElement('textarea')
    card.append(innerInput)
    document.body.append(outerInput, card)

    outerInput.focus()
    expect(focusIsInEditable()).toBe(true)
    expect(focusIsInEditable(card)).toBe(true)

    innerInput.focus()
    expect(focusIsInEditable()).toBe(true)
    expect(focusIsInEditable(card)).toBe(false)
  })
})

interface HarnessProps {
  open: boolean
  onClose: () => void
}

/** 最小陷阱容器：一个入口按钮 + 打开时的三个可聚焦控件。 */
function Harness({ open, onClose }: HarnessProps) {
  const ref = useRef<HTMLDivElement | null>(null)
  useFocusTrap(ref, { active: open, onClose })
  return createElement(
    'div',
    null,
    createElement('button', { type: 'button' }, '入口按钮'),
    open
      ? createElement(
          'div',
          { ref, tabIndex: -1, 'aria-label': '测试对话框' },
          createElement('button', { type: 'button' }, '一'),
          createElement('button', { type: 'button' }, '二'),
          createElement('input', { type: 'text', 'aria-label': '输入框' }),
        )
      : null,
  )
}

function EmptyHarness({ onClose }: { onClose: () => void }) {
  const ref = useRef<HTMLDivElement | null>(null)
  useFocusTrap(ref, { onClose })
  return createElement('div', { ref, tabIndex: -1, 'aria-label': '空对话框' })
}

describe('useFocusTrap', () => {
  it('打开时焦点进第一个元素，Tab/Shift+Tab 在容器内循环，Esc 调 onClose，关闭后回焦', async () => {
    const user = userEvent.setup()
    const onClose = vi.fn()
    const view = render(createElement(Harness, { open: false, onClose }))

    const opener = screen.getByRole('button', { name: '入口按钮' })
    opener.focus()

    view.rerender(createElement(Harness, { open: true, onClose }))
    expect(document.activeElement?.textContent).toBe('一')

    // 正向：一 → 二 → 输入框 → 回到一（不跑到容器外）。
    await user.tab()
    expect(document.activeElement?.textContent).toBe('二')
    await user.tab()
    expect(document.activeElement?.getAttribute('aria-label')).toBe('输入框')
    await user.tab()
    expect(document.activeElement?.textContent).toBe('一')

    // 反向：从第一个 Shift+Tab 去最后一个。
    await user.keyboard('{Shift>}{Tab}{/Shift}')
    expect(document.activeElement?.getAttribute('aria-label')).toBe('输入框')

    await user.keyboard('{Escape}')
    expect(onClose).toHaveBeenCalledTimes(1)

    view.rerender(createElement(Harness, { open: false, onClose }))
    expect(document.activeElement).toBe(opener)
  })

  it('父组件每帧传新的 onClose 不会让焦点被抢回第一个元素', async () => {
    const user = userEvent.setup()
    const view = render(createElement(Harness, { open: true, onClose: () => {} }))
    expect(document.activeElement?.textContent).toBe('一')

    await user.tab()
    expect(document.activeElement?.textContent).toBe('二')

    view.rerender(createElement(Harness, { open: true, onClose: () => {} }))
    expect(document.activeElement?.textContent).toBe('二')
  })

  it('容器里没有可聚焦元素时，焦点落在容器自己身上（tabIndex=-1）', () => {
    render(createElement(EmptyHarness, { onClose: () => {} }))
    expect(document.activeElement?.getAttribute('aria-label')).toBe('空对话框')
  })
})
