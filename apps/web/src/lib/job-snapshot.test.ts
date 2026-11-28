// @vitest-environment jsdom
/**
 * 作业/等待共享快照的三条不变量：**只有一份定时器、一拍只发一轮、失效立刻重读**。
 *
 * 这些性质在组件测试里测不出来（HomeView 里看到的只是数字），所以直接打模块。
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const { dispatchMock } = vi.hoisted(() => ({ dispatchMock: vi.fn() }))

vi.mock('./ipc', () => ({ dispatch: dispatchMock }))

import {
  getJobSnapshot,
  invalidateJobSnapshot,
  resetJobSnapshotForTests,
  subscribeJobSnapshot,
} from './job-snapshot'

/** 让微任务跑完：`reload()` 里的 `await Promise.all` 要两拍才落地。 */
async function flush(): Promise<void> {
  for (let i = 0; i < 6; i += 1) await Promise.resolve()
}

beforeEach(() => {
  dispatchMock.mockReset()
  dispatchMock.mockImplementation((command: { type: string }) => {
    if (command.type === 'bot_jobs') {
      return Promise.resolve([{ id: 'job-1', name: 'digest', state: 'running' }])
    }
    if (command.type === 'bot_waits') {
      return Promise.resolve([{ id: 'wait-1', state: 'pending' }])
    }
    if (command.type === 'bot_tickets') {
      return Promise.resolve([{ id: 'T1', status: 'open' }])
    }
    return Promise.resolve(null)
  })
  resetJobSnapshotForTests()
  vi.useFakeTimers()
})

afterEach(() => {
  resetJobSnapshotForTests()
  vi.useRealTimers()
})

describe('jobSnapshot', () => {
  it('两个订阅者共用一拍：一次只发三条命令，不是六条', async () => {
    const a = subscribeJobSnapshot('bot-1', () => {})
    const b = subscribeJobSnapshot('bot-1', () => {})
    await flush()

    expect(dispatchMock).toHaveBeenCalledTimes(3)
    expect(dispatchMock).toHaveBeenNthCalledWith(1, expect.objectContaining({ type: 'bot_jobs' }))
    expect(dispatchMock).toHaveBeenNthCalledWith(2, expect.objectContaining({ type: 'bot_waits' }))
    expect(dispatchMock).toHaveBeenNthCalledWith(3, expect.objectContaining({ type: 'bot_tickets' }))
    expect(getJobSnapshot().loaded).toBe(true)
    expect(getJobSnapshot().jobs).toHaveLength(1)
    expect(getJobSnapshot().tickets).toHaveLength(1)

    // 下一拍也只发一轮（两个订阅者各挂一条定时器的旧写法这里会是六条）。
    await vi.advanceTimersByTimeAsync(5_000)
    expect(dispatchMock).toHaveBeenCalledTimes(6)

    a()
    b()
  })

  it('invalidate 立刻重读，不等下一拍', async () => {
    const off = subscribeJobSnapshot('bot-1', () => {})
    await flush()
    expect(dispatchMock).toHaveBeenCalledTimes(3)

    invalidateJobSnapshot()
    await flush()
    expect(dispatchMock).toHaveBeenCalledTimes(6)

    off()
  })

  it('最后一个订阅者退订后停表：再推进时钟也不发请求', async () => {
    const off = subscribeJobSnapshot('bot-1', () => {})
    await flush()
    expect(dispatchMock).toHaveBeenCalledTimes(3)

    off()
    await vi.advanceTimersByTimeAsync(30_000)
    expect(dispatchMock).toHaveBeenCalledTimes(3)

    // 没有订阅者时 invalidate 也不该发请求（没人要看）。
    invalidateJobSnapshot()
    await flush()
    expect(dispatchMock).toHaveBeenCalledTimes(3)
  })

  it('读取失败保留上一批数字，只挂一行错', async () => {
    const off = subscribeJobSnapshot('bot-1', () => {})
    await flush()
    expect(getJobSnapshot().jobs).toHaveLength(1)

    dispatchMock.mockImplementation(() => Promise.reject(new Error('核心没响应')))
    invalidateJobSnapshot()
    await flush()

    const snapshot = getJobSnapshot()
    expect(snapshot.error).toContain('读取作业快照失败')
    expect(snapshot.error).toContain('核心没响应')
    // 数字还是上一份真实快照，不清成 0：0 会被读成"现在什么都没在跑"。
    expect(snapshot.jobs).toHaveLength(1)
    expect(snapshot.loaded).toBe(true)

    off()
  })

  it('换 bot 立刻清空成未加载，不把上一台的数字摆到这一台下面', async () => {
    const offA = subscribeJobSnapshot('bot-a', () => {})
    await flush()
    expect(getJobSnapshot().loaded).toBe(true)

    const offB = subscribeJobSnapshot('bot-b', () => {})
    const snapshot = getJobSnapshot()
    expect(snapshot.botId).toBe('bot-b')
    expect(snapshot.loaded).toBe(false)
    expect(snapshot.jobs).toHaveLength(0)

    offA()
    offB()
  })

  it('慢响应期间又要求重读：串行补一轮，不并发连发', async () => {
    // 每一轮 `bot_jobs` 都卡住，由测试逐个放行：这样能数清「同时有几轮在飞」。
    const pending: Array<() => void> = []
    let jobCalls = 0
    dispatchMock.mockImplementation((command: { type: string }) => {
      if (command.type === 'bot_jobs') {
        jobCalls += 1
        return new Promise((resolve) => {
          pending.push(() => resolve([]))
        })
      }
      return Promise.resolve([])
    })
    const off = subscribeJobSnapshot('bot-1', () => {})
    expect(jobCalls).toBe(1)

    // 第一轮还卡着：这时再要求重读只记账，不该另起一轮。
    invalidateJobSnapshot()
    expect(jobCalls).toBe(1)

    pending[0]?.()
    await flush()
    // 补的那一轮串行开始：现在才是第 2 次。
    expect(jobCalls).toBe(2)
    pending[1]?.()
    await flush()
    expect(getJobSnapshot().loaded).toBe(true)

    off()
  })
})
