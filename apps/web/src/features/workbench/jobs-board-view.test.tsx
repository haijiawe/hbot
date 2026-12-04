// @vitest-environment jsdom
/**
 * 作业看板（`features/workbench/jobs-board-view.tsx`）：只断言「接线」。
 *
 * 三类接线曾经各错一次：
 * 1. 没选中 bot 的空态把用户指去「Bot」面 —— 那个面早就合并进首页了，照着找会找不到；
 * 2. 等待行直接打印 `pending · sender` 的英文原值，和同一页作业列的中文标签对不上；
 * 3. 首帧 `jobs` 是空数组，pill 直接数成「0 条 · 0 在途」—— 把「还没读」说成了「没有作业」
 *    （docs/pitfalls.md 153：未就绪 / 就绪 / 失败 三态）。
 */

import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { JobView, WaitView } from '../../generated'
import type { Command } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { JobsBoardView } from './jobs-board-view'

let waits: WaitView[] = []
/** `bot_jobs` 当前返回的行；写操作会原地改它，模拟后端重读。 */
let jobs: JobView[] = []
/** 非 null 时 `bot_jobs` 挂在这个 Promise 上（模拟"还没回来"）。 */
let jobsGate: (() => Promise<JobView[]>) | null = null
/** 非 null 时 `bot_jobs` 抛这个错误（模拟读失败）。 */
let jobsFailure: string | null = null
/** `openFile` 的调用记录：空态按钮必须真的能把用户送到文件。 */
const opened: string[] = []

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  const stub = vi.fn(async (command: Command) => {
    if (command.type === 'bot_jobs') {
      if (jobsFailure !== null) throw new Error(jobsFailure)
      if (jobsGate !== null) return jobsGate()
      return jobs
    }
    if (command.type === 'bot_waits') return waits
    if (command.type === 'bot.list') return []
    if (command.type === 'bot_job_retry' || command.type === 'bot_job_cancel') {
      const job = jobs.find((item) => item.id === command.jobId)
      if (!job) throw new Error('job not found')
      if (command.type === 'bot_job_retry') {
        job.state = 'pending'
        job.attempts = 0
        job.lastError = null
      } else {
        job.state = 'cancelled'
      }
      return { ...job }
    }
    return null
  })
  return { ...actual, dispatch: stub }
})

function wait(overrides: Partial<WaitView> = {}): WaitView {
  return {
    id: 'w1' as WaitView['id'],
    key: '确认收款',
    prompt: '请确认是否已收款',
    scope: 'sender',
    state: 'pending',
    conversation: 'c-001',
    deadline: 0,
    remindersLeft: 0,
    timeoutMs: 60_000,
    createdAt: 0,
    ...overrides,
  }
}

/** 一个手动放行的 Promise：用来把首帧钉在「还没读」上。 */
function gate(): { promise: Promise<JobView[]>; release: (rows: JobView[]) => void } {
  let release: (rows: JobView[]) => void = () => {}
  const promise = new Promise<JobView[]>((resolve) => {
    release = resolve
  })
  return { promise, release }
}

function job(overrides: Partial<JobView> = {}): JobView {
  return {
    id: 'j1' as JobView['id'],
    name: 'digest',
    state: 'pending',
    attempts: 0,
    budgetMs: 60_000,
    conversation: null,
    nextAt: 0,
    lastError: null,
    createdAt: 0,
    ...overrides,
  }
}

beforeEach(() => {
  waits = []
  jobs = []
  jobsGate = null
  jobsFailure = null
  opened.length = 0
  useWorkspaceStore.setState({
    projectRoot: '/proj',
    error: null,
    // 真 `openFile` 会走 `fs.read` 并改标签页；这里只记参数，断言"按钮点得动"。
    openFile: async (path: string) => {
      opened.push(path)
    },
  })
  useRunStore.setState({ bots: [], botId: 'bot-1', status: 'stopped' })
})

afterEach(cleanup)

describe('JobsBoardView 空态与等待标签', () => {
  it('没选中 bot 时把用户指去「首页」（「Bot」面已经没有了）', () => {
    useRunStore.setState({ botId: '' })
    render(<JobsBoardView />)

    expect(screen.getByText(/还没有选中的 bot/).textContent).toContain('首页')
  })

  it('等待行把状态做成标签，范围与会话单独一组', async () => {
    waits = [wait(), wait({ id: 'w2' as WaitView['id'], state: 'paused2', scope: 'everyone' })]
    render(<JobsBoardView />)

    const pendingTag = await screen.findByText('等待中')
    expect(pendingTag.className).toContain('wb-tag--neutral')
    expect(screen.getByText('仅发送者 · c-001')).toBeTruthy()
    // 契约是开放字符串：不认识的原样显示，绝不替换成「未知」。
    expect(screen.getByText('paused2')).toBeTruthy()
    expect(screen.getByText('everyone · c-001')).toBeTruthy()
  })

  it('超时等待用红标签，和等待中一眼能分开', async () => {
    waits = [wait({ state: 'expired' })]
    render(<JobsBoardView />)

    const expired = await screen.findByText('已超时')
    expect(expired.className).toContain('wb-tag--bad')
  })
})

describe('JobsBoardView 三态（docs/pitfalls.md 153）', () => {
  it('首帧不把「还没读」画成 0：pill 是 —，并有一条读屏能读到的说明', async () => {
    const g = gate()
    jobsGate = () => g.promise
    render(<JobsBoardView />)

    expect(screen.getByText('—')).toBeTruthy()
    expect(screen.getByRole('status').textContent).toContain('正在读取作业与等待')
    // 未就绪绝不能同时说「还没有作业」：那是"读到了，里面是空的"。
    expect(screen.queryByText(/还没有作业/)).toBeNull()

    g.release([])
    expect(await screen.findByText('0 个作业 · 0 排队 / 0 运行 / 0 结束 · 0 个等待')).toBeTruthy()
  })

  it('读失败给出错与重试，而不是「还没有作业」', async () => {
    jobsFailure = 'IPC 断了'
    render(<JobsBoardView />)

    expect(await screen.findByText('读取作业失败：IPC 断了')).toBeTruthy()
    expect(screen.getByRole('button', { name: '重试' })).toBeTruthy()
    expect(screen.queryByText(/还没有作业/)).toBeNull()
  })

  it('真空态给可点的下一步：打开 hbot.json', async () => {
    render(<JobsBoardView />)

    const button = await screen.findByRole('button', { name: '打开 hbot.json' })
    fireEvent.click(button)
    expect(opened).toEqual(['hbot.json'])
  })
})

describe('JobsBoardView 写操作', () => {
  it('失败作业能重试，并在重读后回到排队列', async () => {
    jobs = [job({ state: 'failed', attempts: 2, lastError: '超时' })]
    render(<JobsBoardView />)

    const button = await screen.findByRole('button', { name: '重试' })
    fireEvent.click(button)

    expect(await screen.findByText('已把「digest」重新排队。')).toBeTruthy()
    expect(await screen.findByText('排队中', { selector: '.wb-tag' })).toBeTruthy()
    expect(jobs[0]?.state).toBe('pending')
    expect(jobs[0]?.attempts).toBe(0)
  })

  it('排队作业能取消，运行中不给取消按钮', async () => {
    jobs = [
      job({ id: 'j1' as JobView['id'], state: 'pending' }),
      job({ id: 'j2' as JobView['id'], state: 'running', name: 'daily-report' }),
    ]
    render(<JobsBoardView />)

    const button = await screen.findByRole('button', { name: '取消排队' })
    fireEvent.click(button)

    expect(await screen.findByText('已取消「digest」的排队。')).toBeTruthy()
    expect(jobs.find((item) => item.id === 'j2')?.state).toBe('running')
    expect(screen.queryByRole('button', { name: /取消/ })).toBeNull()
  })
})
