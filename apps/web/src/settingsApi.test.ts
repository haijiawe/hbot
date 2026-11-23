import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fetchSettingsStatus } from './settingsApi'

interface InvokeCall {
  cmd: string
  args?: Record<string, unknown>
}

let calls: InvokeCall[] = []
let response: unknown = { type: 'ok', data: null }

const status = {
  dataDir: 'C:/data/hbot',
  configPath: 'C:/data/hbot/agent.json',
  configFileExists: true,
  modelConfigured: true,
  provider: 'openai',
  baseUrl: 'http://127.0.0.1:9/v1',
  model: 'local-model',
  maxSteps: 8,
  apiKeySet: true,
  envOverrides: ['HBOT_LLM_MODEL'],
  modelError: null,
  sandboxMode: 'workspace_write',
  allowedPrograms: ['cargo'],
  sandboxError: null,
}

beforeEach(() => {
  calls = []
  response = { type: 'ok', data: status }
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

describe('settingsApi', () => {
  it('reads settings_get through dispatch', async () => {
    const next = await fetchSettingsStatus()
    expect(next).toEqual(status)
    expect(calls).toEqual([{ cmd: 'dispatch', args: { command: { type: 'settings_get' } } }])
  })

  it('rejects a successful response whose data has the wrong shape', async () => {
    response = { type: 'ok', data: { ...status, sandboxMode: 'unknown' } }
    await expect(fetchSettingsStatus()).rejects.toThrow('settings_get 返回的形状不符合 SettingsStatus')
  })
})
