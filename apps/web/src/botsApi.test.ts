import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fetchBots, fetchBotLogs, startBot } from './botsApi'

interface InvokeCall {
  cmd: string
  args?: Record<string, unknown>
}

let calls: InvokeCall[] = []
let response: unknown = { type: 'ok', data: [] }

beforeEach(() => {
  calls = []
  response = { type: 'ok', data: [] }
  vi.stubGlobal('window', {
    __TAURI_INTERNALS__: {
      invoke: async (cmd: string, args?: Record<string, unknown>) => {
        calls.push({ cmd, args })
        return response
      },
    },
  })
})

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('botsApi', () => {
  it('reads bot_list through dispatch and guards the array shape', async () => {
    response = {
      type: 'ok',
      data: [
        {
          botId: 'bot-1',
          name: 'demo',
          platform: 'local',
          status: 'running',
          updatedAt: 1_700_000_000_000,
        },
      ],
    }
    const bots = await fetchBots()
    expect(bots).toHaveLength(1)
    expect(bots[0]?.botId).toBe('bot-1')
    expect(calls).toEqual([{ cmd: 'dispatch', args: { command: { type: 'bot_list' } } }])
  })

  it('rejects a successful response whose data is not an array', async () => {
    response = { type: 'ok', data: { bots: [] } }
    await expect(fetchBots()).rejects.toThrow('bot_list 返回的不是数组')
  })

  it('sends start and log-tail commands with their arguments', async () => {
    await startBot('bot-1')
    await fetchBotLogs('bot-1', 42)
    expect(calls).toEqual([
      { cmd: 'dispatch', args: { command: { type: 'bot_start', botId: 'bot-1' } } },
      {
        cmd: 'dispatch',
        args: { command: { type: 'logs_tail', botId: 'bot-1', limit: 42 } },
      },
    ])
  })
})
