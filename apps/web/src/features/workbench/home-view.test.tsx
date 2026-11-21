// @vitest-environment jsdom
/**
 * 首页（`features/workbench/home-view.tsx`）：启停判据必须与状态栏同源。
 *
 * 这里断言的是"接线"，不是判据本身（判据的每条分支在 `lib/bot-action.test.ts`）：
 * 首页的大按钮文案/禁用态要跟着 `primaryAction` 走，degraded 要算"在跑"，
 * 过渡态要禁用 —— 这三件事此前三处各写一套，正好互相矛盾。
 */

import { act, cleanup, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { JobView } from '../../generated'
import type { BotStatus, BotSummary, Command } from '../../lib/ipc'
import { resetJobSnapshotForTests } from '../../lib/job-snapshot'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { HomeView } from './home-view'

let botsForList: BotSummary[] = []
let start = vi.fn(async () => {})
let stop = vi.fn(async () => {})
/** 快照命令返回什么：轮询测试要能在两次读取之间换一批数字。 */
let jobsPayload: JobView[] = []
/** 卡住 `bot_jobs` 等它放行：用来把首页停在「还没读到」的那一刻。 */
let jobsGate: { promise: Promise<void>; release: () => void } | null = null
/** `bot_jobs` 被读了几次：轮询与「状态一变就重读」都靠它数。 */
let jobReads = 0
/** 让 `fs.read` 失败：测「去修」打不开文件时的退路。 */
let fsReadFails = false

/** 一个可以手动放行的门：`await gate.promise` 会停住，直到 `gate.release()`。 */
function gate(): { promise: Promise<void>; release: () => void } {
  let release: () => void = () => {}
  const promise = new Promise<void>((resolve) => {
    release = resolve
  })
  return { promise, release }
}

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  const stub = vi.fn(async (command: Command) => {
    if (command.type === 'bot.list') return botsForList
    if (command.type === 'bot_jobs') {
      jobReads += 1
      if (jobsGate !== null) await jobsGate.promise
      return jobsPayload
    }
    if (command.type === 'bot_waits') return []
    if (command.type === 'fs.read') {
      if (fsReadFails) throw new Error('ENOENT: 没有这个文件')
      return { path: command.path, content: '{}', version: 1 }
    }
    return null
  })
  return { ...actual, dispatch: stub }
})

function bot(status: BotStatus, botId: string, name: string): BotSummary {
  return { botId, name, platform: 'local', status, updatedAt: 0 }
}

function withBots(status: BotStatus, others: BotStatus[] = []): void {
  const bots = [bot(status, 'bot-1', '客服一号')]
  others.forEach((other, index) => {
    bots.push(bot(other, 'bot-' + (index + 2), '备用 ' + (index + 2)))
  })
  botsForList = bots
  useRunStore.setState({
    bots,
    botId: 'bot-1',
    status,
    logs: [],
    busy: false,
    error: null,
    start,
    stop,
  })
}

function heroButton(name: string): HTMLButtonElement {
  return within(screen.getByLabelText('启动与身份')).getByRole('button', {
    name,
  }) as HTMLButtonElement
}

/** 一条作业的测试替身：只关心首页数得着的字段。 */
function job(id: string, state: string): JobView {
  return {
    id: id as JobView['id'],
    name: 'tick',
    state,
    attempts: 1,
    budgetMs: 60_000,
    conversation: null,
    nextAt: 0,
    lastError: null,
    createdAt: 1_700_000_000_000,
  }
}

/** 「现在」那一格里某个标签对应的数字。 */
function statOf(label: string): string | null {
  return screen.getByText(label).parentElement?.querySelector('.wb-stat__num')?.textContent ?? null
}

beforeEach(() => {
  start = vi.fn(async () => {})
  stop = vi.fn(async () => {})
  botsForList = []
  jobsPayload = []
  jobsGate = null
  jobReads = 0
  fsReadFails = false
  // 快照缓存在模块级：上一个用例留下的「已读到」会让「还没读到」那条假绿。
  resetJobSnapshotForTests()
  vi.mocked(useRunStore.setState)({})
  useWorkspaceStore.setState({
    projectRoot: '/proj',
    error: null,
    activePath: null,
    tabs: [],
    contents: {},
    saved: {},
  })
})

afterEach(cleanup)

describe('主按钮（与状态栏同一份判据）', () => {
  const cases: Array<[BotStatus, string, boolean]> = [
    ['stopped', '启动 bot', false],
    ['starting', '启动中…', true],
    ['running', '停止 bot', false],
    ['stopping', '停止中…', true],
    ['degraded', '停止 bot', false],
  ]

  it.each(cases)('%s → 「%s」 disabled=%s', (status, label, disabled) => {
    withBots(status)
    render(<HomeView />)

    const button = heroButton(label)
    expect(button.disabled).toBe(disabled)
    if (status === 'degraded') {
      // 降级是"进程还在、只是不健康"：要能停，文案也不该是"降级运行"。
      expect(screen.queryByText('降级运行')).toBeNull()
    }
  })

  it('「停止 bot」只调 stop，不顺手调 start', async () => {
    const user = userEvent.setup()
    withBots('degraded')
    render(<HomeView />)

    await user.click(heroButton('停止 bot'))

    expect(stop).toHaveBeenCalledTimes(1)
    expect(start).not.toHaveBeenCalled()
  })

  it('过渡态点击不会发出任何命令', async () => {
    const user = userEvent.setup()
    withBots('starting')
    render(<HomeView />)

    await user.click(heroButton('启动中…'))

    expect(start).not.toHaveBeenCalled()
    expect(stop).not.toHaveBeenCalled()
  })
})

describe('现在的数字', () => {
  it('degraded 也算「在跑的 bot」', () => {
    withBots('degraded', ['running', 'stopped'])
    render(<HomeView />)

    const label = screen.getByText('在跑的 bot')
    expect(label.parentElement?.querySelector('.wb-stat__num')?.textContent).toBe('2')
  })
})

describe('下一步', () => {
  it('没跑起来时出现', () => {
    withBots('stopped')
    render(<HomeView />)
    expect(screen.getByLabelText('下一步')).toBeTruthy()
  })

  it('degraded 算跑起来了，不再出现', () => {
    withBots('degraded')
    render(<HomeView />)
    expect(screen.queryByLabelText('下一步')).toBeNull()
  })
})

describe('作业与等待的快照（会自己更新）', () => {
  it('还没读到时不显示 0：数字是「—」，并给出 role=status 的「正在读取」', async () => {
    withBots('running')
    const held = gate()
    jobsGate = held
    render(<HomeView />)

    // 空的两种情形要分开：还没读到 ≠ 一个都没有。
    expect(await screen.findByText('正在读取作业与等待…')).toBeTruthy()
    expect(statOf('在途作业')).toBe('—')
    expect(statOf('待回应')).toBe('—')
    expect(statOf('失败作业')).toBe('—')

    held.release()
    jobsGate = null
    await waitFor(() => expect(statOf('在途作业')).toBe('0'))
    // 读到之后 0 才是真话，提示也该收起来。
    expect(screen.queryByText('正在读取作业与等待…')).toBeNull()
  })

  it('轮询：不用用户操作，过一阵子自动重读并换成新数字', async () => {
    vi.useFakeTimers()
    try {
      withBots('running')
      jobsPayload = [job('a', 'pending')]
      render(<HomeView />)
      await act(async () => {
        await vi.advanceTimersByTimeAsync(0)
      })
      expect(statOf('在途作业')).toBe('1')

      jobsPayload = [job('a', 'pending'), job('b', 'running'), job('c', 'failed')]
      await act(async () => {
        await vi.advanceTimersByTimeAsync(5_000)
      })
      expect(statOf('在途作业')).toBe('2')
      expect(statOf('失败作业')).toBe('1')
    } finally {
      vi.useRealTimers()
    }
  })

  it('bot 状态一变就立刻重读，不必等下一个轮询周期', async () => {
    vi.useFakeTimers()
    try {
      withBots('stopped')
      render(<HomeView />)
      await act(async () => {
        await vi.advanceTimersByTimeAsync(0)
      })
      const before = jobReads

      await act(async () => {
        useRunStore.setState({ status: 'running' })
        await vi.advanceTimersByTimeAsync(0)
      })
      expect(jobReads).toBe(before + 1)
    } finally {
      vi.useRealTimers()
    }
  })

  it('卸载后定时器被清掉，不再读快照', async () => {
    vi.useFakeTimers()
    try {
      withBots('running')
      const view = render(<HomeView />)
      await act(async () => {
        await vi.advanceTimersByTimeAsync(0)
      })
      const before = jobReads

      view.unmount()
      await act(async () => {
        await vi.advanceTimersByTimeAsync(30_000)
      })
      expect(jobReads).toBe(before)
    } finally {
      vi.useRealTimers()
    }
  })
})

describe('「去修」直接打开要改的文件', () => {
  it('按钮 title 给项目内的绝对路径，点下去打开的是相对路径', async () => {
    const user = userEvent.setup()
    withBots('stopped')
    render(<HomeView />)

    // 清单解析不出来 → 第一项 todo，要改的文件就是 hbot.json。
    const first = screen.getAllByRole('button', { name: '去修' })[0]
    if (first === undefined) throw new Error('首页没有「去修」按钮')
    expect(first.getAttribute('title')).toBe('打开 /proj/hbot.json')

    await user.click(first)
    await waitFor(() => expect(useWorkspaceStore.getState().activePath).toBe('hbot.json'))
    // 首页是整页面：打开文件后必须切回资源管理器，否则用户看到的是「点了没反应」。
    expect(useWorkspaceStore.getState().sidebarView).toBe('explorer')
  })

  it('打不开文件时退回原来那个面，不让按钮变成点了没反应', async () => {
    const user = userEvent.setup()
    fsReadFails = true
    withBots('stopped')
    useWorkspaceStore.setState({ sidebarView: 'channels' })
    render(<HomeView />)

    const first = screen.getAllByRole('button', { name: '去修' })[0]
    if (first === undefined) throw new Error('首页没有「去修」按钮')
    await user.click(first)

    await waitFor(() => expect(useWorkspaceStore.getState().sidebarView).toBe('explorer'))
    expect(useWorkspaceStore.getState().activePath).toBeNull()
  })
})
