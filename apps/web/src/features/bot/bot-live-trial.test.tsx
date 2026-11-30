// @vitest-environment jsdom
/**
 * 运行时联调只碰 `bot_inject`，不把本地试聊的 `.hbot/bot_sessions` 混进来：
 * - Bot 没跑时只提示，不发命令；
 * - 已跑时读 `bot_conversations`，注入走真实 runtime；
 * - 回复只从 `run-store` 的 `[reply] ` 日志投影出来。
 */

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Command } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { BotLiveTrial } from './bot-live-trial'

const INITIAL_RUN_STORE = useRunStore.getState()

function bot(status: 'stopped' | 'running') {
  return {
    botId: 'bot-1',
    name: '验收 Bot',
    platform: 'local',
    status,
    updatedAt: 1,
  }
}

let dispatchMock: ReturnType<typeof vi.fn>

beforeEach(() => {
  useRunStore.setState(INITIAL_RUN_STORE, true)
  useRunStore.setState({
    bots: [bot('running')],
    botId: 'bot-1',
    status: 'running',
    logs: [],
    busy: false,
    error: null,
    hydrated: true,
    live: false,
  })
  dispatchMock = vi.fn()
  window.__HBOT__ = { dispatch: dispatchMock as (command: Command) => Promise<unknown> }
})

afterEach(() => {
  cleanup()
  delete window.__HBOT__
})

describe('BotLiveTrial', () => {
  it('Bot 没跑时不发命令，只提示先启动', () => {
    useRunStore.setState({ bots: [bot('stopped')], status: 'stopped' })
    render(<BotLiveTrial botId="bot-1" />)

    fireEvent.click(screen.getByRole('button', { name: '开始联调' }))

    expect(screen.getByRole('alert').textContent).toContain('先在页头启动 Bot')
    expect(dispatchMock).not.toHaveBeenCalled()
  })

  it('读会话后注入模拟入站消息，并从运行日志显示回复', async () => {
    act(() => {
      useRunStore.setState({
        logs: [{ level: 'info', source: 'bot-1', message: '[reply] 上次的回复', at: 1 }],
      })
    })
    dispatchMock.mockImplementation(async (command: Command) => {
      if (command.type === 'bot_conversations') {
        return [{ conversationId: 'conv-1', externalId: 'local:default', kind: 'private' }]
      }
      if (command.type === 'bot_inject') return null
      throw new Error(`unexpected command: ${command.type}`)
    })
    render(<BotLiveTrial botId="bot-1" />)

    fireEvent.click(screen.getByRole('button', { name: '开始联调' }))
    expect(await screen.findByText(/local:default/)).toBeTruthy()
    expect(screen.queryByText('上次的回复')).toBeNull()

    fireEvent.change(screen.getByLabelText('模拟入站消息'), { target: { value: '你好' } })
    fireEvent.click(screen.getByRole('button', { name: '注入消息' }))

    await waitFor(() =>
      expect(dispatchMock).toHaveBeenLastCalledWith({
        type: 'bot_inject',
        botId: 'bot-1',
        conversationId: 'conv-1',
        text: '你好',
      }),
    )

    act(() => {
      useRunStore.setState({
        logs: [
          { level: 'info', source: 'bot-1', message: '[reply] 上次的回复', at: 1 },
          { level: 'info', source: 'bot-1', message: '[reply] 收到', at: 2 },
        ],
      })
    })
    expect(await screen.findByText('收到')).toBeTruthy()
    expect(screen.queryByText('上次的回复')).toBeNull()
  })

  it('多个会话时可以选择注入目标', async () => {
    dispatchMock.mockImplementation(async (command: Command) => {
      if (command.type === 'bot_conversations') {
        return [
          { conversationId: 'conv-1', externalId: 'local:default', kind: 'private' },
          { conversationId: 'conv-2', externalId: 'feishu:group-1', kind: 'group' },
        ]
      }
      if (command.type === 'bot_inject') return null
      throw new Error(`unexpected command: ${command.type}`)
    })
    render(<BotLiveTrial botId="bot-1" />)

    fireEvent.click(screen.getByRole('button', { name: '开始联调' }))
    const select = await screen.findByRole('combobox', { name: '联调会话' })
    fireEvent.change(select, { target: { value: 'conv-2' } })
    fireEvent.change(screen.getByLabelText('模拟入站消息'), { target: { value: '在吗' } })
    fireEvent.click(screen.getByRole('button', { name: '注入消息' }))

    await waitFor(() =>
      expect(dispatchMock).toHaveBeenLastCalledWith({
        type: 'bot_inject',
        botId: 'bot-1',
        conversationId: 'conv-2',
        text: '在吗',
      }),
    )
  })

  it('注入失败时保留输入，不显示假回复', async () => {
    dispatchMock.mockImplementation(async (command: Command) => {
      if (command.type === 'bot_conversations') {
        return [{ conversationId: 'conv-1', externalId: 'local:default', kind: 'private' }]
      }
      throw new Error('runtime 没接住')
    })
    render(<BotLiveTrial botId="bot-1" />)

    fireEvent.click(screen.getByRole('button', { name: '开始联调' }))
    await screen.findByText(/local:default/)
    const input = screen.getByLabelText('模拟入站消息') as HTMLTextAreaElement
    fireEvent.change(input, { target: { value: '再试一次' } })
    fireEvent.click(screen.getByRole('button', { name: '注入消息' }))

    expect((await screen.findByRole('alert')).textContent).toContain('runtime 没接住')
    expect(input.value).toBe('再试一次')
    expect(screen.queryByText('收到')).toBeNull()
  })
})
