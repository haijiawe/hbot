// @vitest-environment jsdom
/**
 * 渠道编辑器：只写连接块、空密钥不覆盖、外部哈希随保存带上。
 */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { getBotProfile, getPlatformCatalog, updateBot } from '../../lib/hub-api'
import type { BotProfileView } from '../../lib/ipc'
import { ChannelEditor } from './channel-editor'

vi.mock('../../lib/hub-api', () => ({
  getBotProfile: vi.fn(),
  getPlatformCatalog: vi.fn(),
  updateBot: vi.fn(),
}))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

const PROFILE: BotProfileView = {
  botId: 'bot-1',
  name: '验收 Bot',
  platform: 'onebot11',
  status: 'stopped',
  projectRoot: 'E:/project',
  projectName: '验收项目',
  entry: 'src/main.ts',
  persona: null,
  personaSource: null,
  profile: null,
  profileError: null,
  capabilities: [],
  manifestError: null,
  manifestHash: null,
  botsHash: 'bots-hash',
  apiKeyPresent: false,
  apiKeyStorage: 'missing',
  connection: {
    account: '小号',
    port: 18080,
    groups: ['1001'],
    appId: null,
    selfId: null,
    url: 'ws://127.0.0.1:3001',
    agentId: null,
    apiBase: null,
    customBot: null,
  },
  autostart: false,
}

describe('ChannelEditor', () => {
  it('保存地址与端口时保留空密钥为不修改', async () => {
    vi.mocked(getBotProfile).mockResolvedValue(PROFILE)
    vi.mocked(getPlatformCatalog).mockResolvedValue([
      {
        id: 'onebot11',
        name: 'OneBot 11',
        status: 'native',
        adapter: 'onebot11',
        connectionFields: ['url', 'token', 'port'],
        capabilities: [],
        note: '',
      },
    ])
    vi.mocked(updateBot).mockResolvedValue({ ...PROFILE, botsHash: 'new-hash' })
    const onSaved = vi.fn()

    render(<ChannelEditor botId="bot-1" onSaved={onSaved} onCancel={() => {}} />)
    await waitFor(() => expect(screen.getByLabelText(/回调地址/)).toBeTruthy())

    fireEvent.change(screen.getByLabelText(/回调地址/), {
      target: { value: 'ws://127.0.0.1:4001' },
    })
    fireEvent.change(screen.getByLabelText(/本机监听端口/), { target: { value: '19090' } })
    fireEvent.click(screen.getByRole('button', { name: '保存渠道' }))

    await waitFor(() => expect(onSaved).toHaveBeenCalled())
    expect(updateBot).toHaveBeenCalledTimes(1)
    const call = vi.mocked(updateBot).mock.calls[0]![0]
    expect(call.botId).toBe('bot-1')
    expect(call.name).toBe('验收 Bot')
    expect(call.platform).toBe('onebot11')
    expect(call.baseHash).toBe('bots-hash')
    expect(call.profile).toBeUndefined()
    expect(call.connection?.url).toBe('ws://127.0.0.1:4001')
    expect(call.connection?.port).toBe(19090)
    expect(call.connection?.token).toBeUndefined()
    expect(call.connection?.account).toBe('小号')
    expect(call.connection?.groups).toEqual(['1001'])
  })

  it('换平台时清掉旧平台连接键，不把 OneBot 地址留在新平台条目里', async () => {
    vi.mocked(getBotProfile).mockResolvedValue(PROFILE)
    vi.mocked(getPlatformCatalog).mockResolvedValue([
      {
        id: 'onebot11',
        name: 'OneBot 11',
        status: 'native',
        adapter: 'onebot11',
        connectionFields: ['url', 'token', 'port'],
        capabilities: [],
        note: '',
      },
      {
        id: 'qq_official',
        name: 'QQ 官方',
        status: 'native',
        adapter: 'qq_official',
        connectionFields: ['appId', 'clientSecret'],
        capabilities: [],
        note: '',
      },
    ])
    vi.mocked(updateBot).mockResolvedValue({ ...PROFILE, platform: 'qq_official' })

    render(<ChannelEditor botId="bot-1" onSaved={() => {}} onCancel={() => {}} />)
    await waitFor(() => expect(screen.getByLabelText(/回调地址/)).toBeTruthy())

    fireEvent.change(screen.getByLabelText(/^平台$/), { target: { value: 'qq_official' } })
    fireEvent.change(screen.getByLabelText(/AppID/), { target: { value: 'app-1' } })
    fireEvent.change(screen.getByLabelText(/ClientSecret/), { target: { value: 'secret-1' } })
    fireEvent.click(screen.getByRole('button', { name: '保存渠道' }))

    await waitFor(() => expect(updateBot).toHaveBeenCalled())
    const call = vi.mocked(updateBot).mock.calls[0]![0]
    expect(call.platform).toBe('qq_official')
    expect(call.connection?.appId).toBe('app-1')
    expect(call.connection?.clientSecret).toBe('secret-1')
    expect(call.connection?.url).toBe('')
    expect(call.connection?.token).toBe('')
  })

  it('平台目录读不到时仍可编辑当前平台，不硬编造新平台', async () => {
    vi.mocked(getBotProfile).mockResolvedValue(PROFILE)
    vi.mocked(getPlatformCatalog).mockRejectedValue(new Error('目录不可用'))

    render(<ChannelEditor botId="bot-1" onSaved={() => {}} onCancel={() => {}} />)
    await waitFor(() => expect(screen.getByLabelText(/回调地址/)).toBeTruthy())
    expect(screen.getByRole('option', { name: /onebot11/ })).toBeTruthy()
  })

  it('把连接参数、密钥、账号与范围分成三段', async () => {
    vi.mocked(getBotProfile).mockResolvedValue(PROFILE)
    vi.mocked(getPlatformCatalog).mockResolvedValue([
      {
        id: 'onebot11',
        name: 'OneBot 11',
        status: 'native',
        adapter: 'onebot11',
        connectionFields: ['url', 'token', 'port'],
        capabilities: [],
        note: '',
      },
    ])

    render(<ChannelEditor botId="bot-1" onSaved={() => {}} onCancel={() => {}} />)
    await waitFor(() => expect(screen.getByRole('region', { name: '连接参数' })).toBeTruthy())

    const connection = screen.getByRole('region', { name: '连接参数' })
    expect(within(connection).getByLabelText(/回调地址/)).toBeTruthy()
    expect(within(connection).getByLabelText(/本机监听端口/)).toBeTruthy()

    const secret = screen.getByRole('region', { name: '密钥' })
    expect(within(secret).getByLabelText(/Token/)).toBeTruthy()
    expect(within(secret).queryByLabelText(/回调地址/)).toBeNull()

    const scope = screen.getByRole('region', { name: '账号与范围' })
    expect(within(scope).getByLabelText('平台账号')).toBeTruthy()
    expect(within(scope).getByLabelText('分组 / 群号')).toBeTruthy()
  })

  it('端口越界就地标错并聚焦，不提交', async () => {
    vi.mocked(getBotProfile).mockResolvedValue(PROFILE)
    vi.mocked(getPlatformCatalog).mockResolvedValue([
      {
        id: 'onebot11',
        name: 'OneBot 11',
        status: 'native',
        adapter: 'onebot11',
        connectionFields: ['url', 'token', 'port'],
        capabilities: [],
        note: '',
      },
    ])

    render(<ChannelEditor botId="bot-1" onSaved={() => {}} onCancel={() => {}} />)
    await waitFor(() => expect(screen.getByLabelText(/本机监听端口/)).toBeTruthy())

    const port = screen.getByLabelText(/本机监听端口/)
    fireEvent.change(port, { target: { value: '70000' } })
    expect(port.getAttribute('aria-invalid')).toBe('true')
    fireEvent.click(screen.getByRole('button', { name: '保存渠道' }))

    expect(await screen.findByText('端口必须是 1..65535 的整数，留空表示不设')).toBeTruthy()
    expect(updateBot).not.toHaveBeenCalled()
    expect(document.activeElement).toBe(port)
  })
})
