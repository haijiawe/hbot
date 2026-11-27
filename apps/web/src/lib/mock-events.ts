/**
 * 浏览器 mock 的内存事件总线。
 *
 * 单独成模块，是因为 `ipc.ts` 的 `onEvent` 在浏览器模式下必须同步拿到订阅函数；
 * 而真正几十 KB 的 `ipc-mock` 分发器只在第一次 `dispatch` 时才动态加载。
 */

import type { Event as CoreEvent } from '../generated'

export type MockEventListener = (event: CoreEvent) => void

const eventListeners = new Set<MockEventListener>()

/** 订阅 mock 事件，返回取消订阅函数（`ipc.ts` 的 `onEvent` 用它兜住 mock 模式）。 */
export function subscribeMockEvents(listener: MockEventListener): () => void {
  eventListeners.add(listener)
  return () => {
    eventListeners.delete(listener)
  }
}

/** 广播一条 mock 事件；先复制监听者，回调里退订不影响本次派发。 */
export function emitMockEvent(event: CoreEvent): void {
  for (const listener of [...eventListeners]) listener(event)
}
