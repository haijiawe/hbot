/**
 * 对话框焦点陷阱（纯判据 + 一个 hook）。
 *
 * 为什么需要：`project-dialog.tsx` 与 `grant-dialog.tsx` 都是 `role="dialog" aria-modal="true"`，
 * 但此前只做了"打开时 focus 一次"和"Esc 关闭"：Tab 走到最后一个按钮后会跑到对话框外面
 * （背景里的编辑器、工具栏），键盘用户于是失去上下文；关闭后焦点又留在 body 上，
 * 想回到原来的入口得自己重新 Tab 过去。ARIA 的 modal dialog 要求这两点都由页面负责。
 *
 * 分层：
 * - 纯函数（`focusableWithin` / `nextFocusIndex` / `isFocusable` / `isEditableElement` /
 *   `focusIsInEditable`）不依赖 React，jsdom 里可以直接测；
 * - `useFocusTrap` 只负责挂监听与生命周期：打开时记下"谁打开的" → 焦点进第一个可聚焦元素 →
 *   Tab/Shift+Tab 在容器内循环 → Esc 调 onClose → 关闭/卸载时把焦点还回去。
 *
 * 三个刻意的取舍：
 * 1. **不用 `offsetParent` 判可见**：jsdom 里它恒为 `null`（没有布局），用它会让所有元素在
 *    测试里都"不可见"，hook 就变成不可测的。这里只排除显式不可聚焦的：`disabled` /
 *    `hidden` / `inert` / `aria-hidden="true"` / `type="hidden"` / `tabindex="-1"`。
 * 2. **不把容器自身放进 Tab 循环**：容器用 `tabIndex={-1}` 只作为"一个可聚焦元素都没有"时
 *    的落脚点；它本来也不在浏览器 Tab 顺序里，放进循环会多出一站。
 * 3. **回调不进 effect 依赖**：调用方常写内联箭头函数，每渲染一次都是新引用，放进去会让
 *    陷阱反复重挂、每次都把焦点抢回第一个元素。用 ref 转存，effect 只依赖"开/关"与容器。
 */

import { useEffect, useRef } from 'react'

/**
 * 可聚焦元素的 CSS 选择器。
 *
 * 按"浏览器默认 Tab 顺序会经过的标签"列，宽一点没关系 —— 真正的裁剪在 `isFocusable`
 * （`<a>` 没有 href 不算、`tabindex="-1"` 不算……）。
 */
export const FOCUSABLE_SELECTOR = [
  'a[href]',
  'area[href]',
  'button',
  'input',
  'select',
  'textarea',
  'iframe',
  'audio[controls]',
  'video[controls]',
  '[contenteditable="true"]',
  '[tabindex]',
].join(', ')

/** 文本类 input 的 `type`：只有它们算"用户正在输入"（checkbox/radio/button 不算）。 */
const TEXT_INPUT_TYPES: ReadonlySet<string> = new Set([
  'text',
  'search',
  'url',
  'tel',
  'email',
  'password',
  'number',
  'date',
  'datetime-local',
  'month',
  'week',
  'time',
])

/**
 * 这个元素本身能不能拿焦点（不含"是否可见"的布局判断，原因见文件头）。
 *
 * 是类型守卫：`isFocusable(document.activeElement)` 之后可以直接调 `.focus()`。
 */
export function isFocusable(element: Element | null): element is HTMLElement {
  if (element === null) return false
  if (typeof HTMLElement === 'undefined' || !(element instanceof HTMLElement)) return false
  if (element.hasAttribute('disabled')) return false
  if (element.getAttribute('tabindex') === '-1') return false
  if (element instanceof HTMLInputElement && element.type === 'hidden') return false
  // hidden / inert / aria-hidden 的祖先会把整棵子树从无障碍与 Tab 顺序里拿掉。
  if (element.closest('[hidden], [inert], [aria-hidden="true"]') !== null) return false
  return true
}

/**
 * 容器内按 DOM 顺序排列的可聚焦元素（Tab 顺序就是数组顺序）。
 *
 * 空数组是合法结果：调用方应把焦点落到容器自身（`tabIndex={-1}`）。
 */
export function focusableWithin(container: Element | null): HTMLElement[] {
  if (container === null) return []
  const result: HTMLElement[] = []
  for (const node of container.querySelectorAll(FOCUSABLE_SELECTOR)) {
    if (isFocusable(node)) result.push(node)
  }
  return result
}

/**
 * Tab / Shift+Tab 在 `count` 个元素里的下一站（纯算术，测起来不用 DOM）。
 *
 * - `currentIndex < 0`（焦点不在列表里，比如落在容器本身）：正向从头开始，反向从尾开始；
 * - 其余情况按 `count` 取模循环 —— 最后一个 Tab 回第一个，第一个 Shift+Tab 去最后一个；
 * - `count <= 0` 返回 -1（没有可去的地方）。
 */
export function nextFocusIndex(currentIndex: number, count: number, shift: boolean): number {
  if (count <= 0) return -1
  if (currentIndex < 0) return shift ? count - 1 : 0
  const step = shift ? -1 : 1
  return (currentIndex + step + count) % count
}

/**
 * 这个元素是不是"用户正在往里打字"的地方。
 *
 * 只认 textarea / 文本类 input / contentEditable：审批卡片自己那个"以后都放行"的
 * checkbox 不算（否则卡片里的勾选框会把"没在打字"误判成"在打字"）。
 */
export function isEditableElement(element: Element | null): element is HTMLElement {
  if (element === null) return false
  if (typeof HTMLElement === 'undefined') return false
  if (element instanceof HTMLTextAreaElement) {
    return !element.disabled && !element.readOnly
  }
  if (element instanceof HTMLInputElement) {
    return !element.disabled && !element.readOnly && TEXT_INPUT_TYPES.has(element.type)
  }
  if (!(element instanceof HTMLElement)) return false
  if (element.isContentEditable) return true
  // jsdom 没有实现 `isContentEditable`（恒为 false），所以属性也要认：
  // 浏览器里靠前一句、测试里靠这一句，语义一致。
  const editable = element.getAttribute('contenteditable')
  return editable === '' || editable === 'true' || editable === 'plaintext-only'
}

/**
 * 当前焦点是不是落在某个输入控件里（`exclude` 内的不算：那是卡片自己）。
 *
 * 审批卡片拿它决定"要不要抢焦点"：用户正在草稿框里打字时，异步来的审批把光标拽走
 * 会吞掉正在敲的字，那种情况下只播报、不移动焦点。
 */
export function focusIsInEditable(exclude?: Element | null): boolean {
  const active = typeof document === 'undefined' ? null : document.activeElement
  if (!isEditableElement(active)) return false
  if (exclude !== undefined && exclude !== null && exclude.contains(active)) return false
  return true
}

/** hook 只需要一个 `current`，这样组件的 `useRef<HTMLFormElement | null>(null)` 可以直接传。 */
export interface FocusTrapTarget {
  readonly current: HTMLElement | null
}

export interface FocusTrapOptions {
  /** Esc 时要做什么（调用方决定关的是哪个对话框）。 */
  onClose: () => void
  /** 是否启用；对话框还关着时传 `false`。默认 `true`。 */
  active?: boolean
}

/**
 * 把焦点困在容器里，并在关闭时还回去。
 *
 * 注意：effect 依赖是 `[active, target]`，所以**容器元素本身被替换**（不是显隐，是换了一个
 * DOM 节点）时不会重新聚焦。两个调用方都不会这样（同一个 form 元素只是增删字段）。
 */
export function useFocusTrap(target: FocusTrapTarget, options: FocusTrapOptions): void {
  const { onClose, active = true } = options
  const closeRef = useRef(onClose)
  closeRef.current = onClose

  useEffect(() => {
    if (!active) return
    const container = target.current
    if (container === null) return

    // 谁打开的：它可能是一个按钮、也可能是输入框。body 不算（没有它焦点也会落在 body 上）。
    const activeElement = document.activeElement
    const opener =
      activeElement instanceof HTMLElement && activeElement !== document.body ? activeElement : null

    // 打开时焦点进第一个可聚焦元素；一个都没有就落在容器自己身上（调用方给 tabIndex={-1}）。
    const items = focusableWithin(container)
    const first = items[0]
    if (first !== undefined) first.focus()
    else container.focus()

    function onKeyDown(event: KeyboardEvent): void {
      if (event.key === 'Escape') {
        // 阻止冒泡：对话框的 Esc 归它自己，别同时触发全局"关闭面板"的快捷键。
        event.preventDefault()
        event.stopPropagation()
        closeRef.current()
        return
      }
      if (event.key !== 'Tab') return
      const list = focusableWithin(container)
      const current = document.activeElement instanceof HTMLElement
        ? list.indexOf(document.activeElement)
        : -1
      const next = nextFocusIndex(current, list.length, event.shiftKey)
      // 一律接管默认行为：否则最后一项 Tab 会走出对话框（那就是这个 hook 要防的事）。
      event.preventDefault()
      list[next]?.focus()
    }

    container.addEventListener('keydown', onKeyDown)
    return () => {
      container.removeEventListener('keydown', onKeyDown)
      // 关闭后焦点回到打开它的元素；入口已经被卸载（例如命令面板收起）就交给浏览器。
      if (opener !== null && opener.isConnected) opener.focus()
    }
  }, [active, target])
}
