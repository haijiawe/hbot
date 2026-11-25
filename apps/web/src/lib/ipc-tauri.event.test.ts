// @vitest-environment jsdom
/**
 * `subscribeCoreEvents` 的 payload 解包（`lib/ipc-tauri.ts`）。
 *
 * Tauri 2 的 event 插件回调拿到的是 `{ event, id, payload }`，不是核心事件本身。
 * 旧实现把整个外层对象交给 `isCoreEvent`，顶层没有 `type`，所有事件都会被当成
 * “无法识别”丢掉，UI 只剩命令快照。这里钉住两件事：
 * - 外层有 `payload` 时只解一层，并把里面的核心事件原样交给订阅者；
 * - 没有外层包装的旧桥形状仍然可用，不能为了修桌面端把 mock / 旧桥一起判死。
 */

import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Event as CoreEvent } from '../generated'
import { EVENT_CHANNEL, subscribeCoreEvents } from './ipc-tauri'

type Internals = {
  invoke: (command: string, args?: unknown) => Promise<unknown>
  transformCallback: (callback: (raw: unknown) => void, once?: boolean) => number
}

function installFakeTauri(handlers: Array<(raw: unknown) => void>): Internals {
  const internals: Internals = {
    invoke: vi.fn(async (command: string) => {
      if (command === 'plugin:event|listen' || command === 'plugin:event|unlisten') return 7
      throw new Error(`未知命令：${command}`)
    }),
    transformCallback: vi.fn((callback: (raw: unknown) => void) => {
      handlers.push(callback)
      return 7
    }),
  }
  Object.defineProperty(window, '__TAURI_INTERNALS__', {
    configurable: true,
    writable: true,
    value: internals,
  })
  return internals
}

afterEach(() => {
  delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
})

const searchEvent: CoreEvent = {
  type: 'file.search',
  searchId: 'search-1',
  matches: [{ path: 'src/main.ts', line: 1, column: 1, text: 'defineBot({})' }],
}

describe('subscribeCoreEvents', () => {
  it('从 Tauri 事件外层解出 payload，再交给订阅者', async () => {
    const handlers: Array<(raw: unknown) => void> = []
    const internals = installFakeTauri(handlers)
    const received: CoreEvent[] = []

    const off = await subscribeCoreEvents((event) => received.push(event))

    expect(internals.invoke).toHaveBeenCalledWith('plugin:event|listen', {
      event: EVENT_CHANNEL,
      target: { kind: 'Any' },
      handler: 7,
    })
    expect(handlers).toHaveLength(1)

    handlers[0]?.({ event: EVENT_CHANNEL, id: 7, payload: searchEvent })

    expect(received).toEqual([searchEvent])
    off()
  })

  it('旧桥直接给核心事件时不再多解一层（兼容路径）', async () => {
    const handlers: Array<(raw: unknown) => void> = []
    installFakeTauri(handlers)
    const received: CoreEvent[] = []

    const off = await subscribeCoreEvents((event) => received.push(event))
    handlers[0]?.(searchEvent)

    expect(received).toEqual([searchEvent])
    off()
  })

  it('外层 payload 不是核心事件时丢弃，不给订阅者送坏数据', async () => {
    const handlers: Array<(raw: unknown) => void> = []
    installFakeTauri(handlers)
    const received: CoreEvent[] = []
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})

    const off = await subscribeCoreEvents((event) => received.push(event))
    handlers[0]?.({ event: EVENT_CHANNEL, id: 7, payload: { hello: 'world' } })

    expect(received).toEqual([])
    expect(warn).toHaveBeenCalledWith('[ipc] 丢弃无法识别的事件', { hello: 'world' })
    warn.mockRestore()
    off()
  })
})
