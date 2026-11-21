// @vitest-environment jsdom
/**
 * 首页（`features/workbench/home-view.tsx`）：启停判据必须与状态栏同源。
 *
 * 这里断言的是"接线"，不是判据本身（判据的每条分支在 `lib/bot-action.test.ts`）：
 * 首页的大按钮文案/禁用态要跟着 `primaryAction` 走，degraded 要算"在跑"，
 * 过渡态要禁用 —— 这三件事此前三处各写一套，正好互相矛盾。
 */

import { cleanup, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { BotStatus, BotSummary, Command } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { HomeView } from './home-view'

let botsForList: BotSummary[] = []
let start = vi.fn(async () => {})
let stop = vi.fn(async () => {})

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  const stub = vi.fn(async (command: Command) => {
    if (command.type === 'bot.list') return botsForList
    if (command.type === 'bot_jobs' || command.type === 'bot_waits') return []
    if (command.type === 'fs.read') return { path: command.path, content: '{}', version: 1 }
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

beforeEach(() => {
  start = vi.fn(async () => {})
  stop = vi.fn(async () => {})
  botsForList = []
  vi.mocked(useRunStore.setState)({})
  useWorkspaceStore.setState({ projectRoot: '/proj', error: null })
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
