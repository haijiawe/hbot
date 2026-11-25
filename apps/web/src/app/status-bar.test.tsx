// @vitest-environment jsdom
/**
 * 状态栏（`app/status-bar.tsx`）：第二启停入口 + 运行态错误通道。
 *
 * 两条断言是这一批的核心：
 * 1. 状态栏与首页**同一份判据**（`lib/bot-action.ts`）：degraded 的主动作是停止、
 *    过渡态禁用。以前这里能停、首页却让启动，按下去核心回 -32003。
 * 2. `runStore.error` 在这里有渲染处：底部面板收起时（首页整页最常见的形态），
 *    启动失败曾经唯一的显示点在底部 RunControls，收起后就是"点了没反应"。
 */

import { cleanup, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { BotStatus, BotSummary } from '../lib/ipc'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'
import { StatusBar } from './status-bar'

function bot(status: BotStatus, botId = 'bot-1'): BotSummary {
  return { botId, name: '客服一号', platform: 'local', status, updatedAt: 0 }
}

const start = vi.fn(async () => {})
const stop = vi.fn(async () => {})

/** 状态栏里那颗 bot 药丸（唯一带 aria-label 的启停按钮）。 */
function botPill(): HTMLButtonElement {
  return screen.getByRole('button', { name: /bot / }) as HTMLButtonElement
}

beforeEach(() => {
  start.mockClear()
  stop.mockClear()
  useRunStore.setState({
    botId: 'bot-1',
    bots: [bot('stopped')],
    status: 'stopped',
    logs: [],
    busy: false,
    error: null,
    start,
    stop,
  })
  useWorkspaceStore.setState({
    error: null,
    activePath: null,
    tabs: [],
    files: [],
    contents: {},
    saved: {},
    diagnostics: [],
  })
})

afterEach(cleanup)

describe('状态栏启停：与首页同一份判据', () => {
  it.each([
    ['stopped', '启动', false],
    ['starting', '启动', true],
    ['running', '停止', false],
    ['stopping', '停止', true],
    ['degraded', '停止', false],
  ] as const)('%s → 主动作「%s」，disabled=%s', (status, label, disabled) => {
    useRunStore.setState({ status, bots: [bot(status)] })
    render(<StatusBar notice={null} />)

    const pill = botPill()
    // 后缀那个动词就是主动作；首页用的是同一个 `primaryAction`。
    expect(within(pill).getByText(label).className).toBe('status-bar__bot-action')
    expect(pill.disabled).toBe(disabled)
  })

  it('degraded 点下去发的是 stop，不是 start', async () => {
    const user = userEvent.setup()
    useRunStore.setState({ status: 'degraded', bots: [bot('degraded')] })
    render(<StatusBar notice={null} />)

    await user.click(botPill())

    expect(stop).toHaveBeenCalledTimes(1)
    expect(start).not.toHaveBeenCalled()
  })

  it('过渡态点了没反应（按钮禁用，不会并发 start/stop）', async () => {
    const user = userEvent.setup()
    useRunStore.setState({ status: 'starting', bots: [bot('starting')] })
    render(<StatusBar notice={null} />)

    await user.click(botPill())

    expect(start).not.toHaveBeenCalled()
    expect(stop).not.toHaveBeenCalled()
  })

  it('stopped 点下去发 start', async () => {
    const user = userEvent.setup()
    render(<StatusBar notice={null} />)

    await user.click(botPill())

    expect(start).toHaveBeenCalledTimes(1)
    expect(stop).not.toHaveBeenCalled()
  })

  it('降级只有一种说法（不再是「降级运行」）', () => {
    useRunStore.setState({ status: 'degraded', bots: [bot('degraded')] })
    render(<StatusBar notice={null} />)

    const text = botPill().textContent ?? ''
    expect(text).toContain('bot 降级')
    expect(text).not.toContain('降级运行')
  })

  it('项目里没有 bot 时禁用，并说清楚原因', () => {
    useRunStore.setState({ bots: [], status: 'stopped' })
    render(<StatusBar notice={null} />)

    const pill = screen.getByRole('button', { name: '这个项目还没有可启动的 bot' }) as HTMLButtonElement
    expect(pill.disabled).toBe(true)
    // 没有 bot 时不显示动作后缀，"启动"是无处可点的空承诺。
    expect(pill.querySelector('.status-bar__bot-action')).toBeNull()
  })
})

describe('状态栏错误通道：runStore.error 必须可见', () => {
  it('run 错误以 role=alert 显示，dismiss 后消失', async () => {
    const user = userEvent.setup()
    useRunStore.setState({ error: '启动失败：-32002 清单不合法' })
    render(<StatusBar notice={null} />)

    const alert = screen.getByRole('alert')
    expect(alert.textContent).toContain('-32002')

    await user.click(screen.getByLabelText('关闭运行错误提示'))

    expect(useRunStore.getState().error).toBeNull()
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('两个 store 的错误并列渲染，各自 dismiss 互不牵连', async () => {
    const user = userEvent.setup()
    useRunStore.setState({ error: '运行错' })
    useWorkspaceStore.setState({ error: '工作区错' })
    render(<StatusBar notice={null} />)

    expect(screen.getAllByRole('alert')).toHaveLength(2)

    await user.click(screen.getByLabelText('关闭错误提示'))

    expect(useWorkspaceStore.getState().error).toBeNull()
    // 只关掉了工作区那条，运行错误还在。
    expect(useRunStore.getState().error).toBe('运行错')
    expect(screen.getAllByRole('alert')).toHaveLength(1)
  })

  it('命令在途（busy）时也禁用：不会把同一条命令发两遍', () => {
    useRunStore.setState({ busy: true })
    render(<StatusBar notice={null} />)

    expect(botPill().disabled).toBe(true)
  })
})
