// @vitest-environment jsdom
/**
 * 能力面目录 tab：四张表都必须标来源、失败时报原文，不能把“读不到”画成“没有”。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  getPlatformCatalog,
  listAgentTools,
  listBotFeatureDefaults,
  listPlugins,
  listProjectFeatures,
  setBotFeatureDefault,
} from '../../lib/hub-api'
import { CapabilitiesCatalog } from './capabilities-catalog'

vi.mock('../../lib/hub-api', () => ({
  listPlugins: vi.fn(),
  getPlatformCatalog: vi.fn(),
  listAgentTools: vi.fn(),
  listProjectFeatures: vi.fn(),
  listBotFeatureDefaults: vi.fn(),
  setBotFeatureDefault: vi.fn(),
  resetBotFeatureDefault: vi.fn(),
}))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

describe('CapabilitiesCatalog', () => {
  it('运行时插件表显示启停、工具与目录来源', async () => {
    vi.mocked(listPlugins).mockResolvedValue([
      {
        id: 'kb-answer',
        name: '知识回答',
        version: '1.0.0',
        description: '示例插件',
        enabled: true,
        valid: true,
        error: null,
        tools: [
          {
            id: 'ask',
            label: '问答',
            description: '输入问题',
            risk: 'read',
            transport: 'command',
            timeoutMs: 5000,
            hasSchema: true,
          },
        ],
        dir: '.hbot/plugins/kb-answer',
      },
    ])

    render(<CapabilitiesCatalog tab="plugins" botId="bot-1" />)
    await waitFor(() => expect(screen.getByText('知识回答')).toBeTruthy())
    expect(screen.getByText('已启用')).toBeTruthy()
    expect(screen.getByText('问答（read/command）')).toBeTruthy()
    expect(screen.getByText('.hbot/plugins/kb-answer')).toBeTruthy()
  })

  it('平台目录原样显示“仅目录”与 note，不画成可用', async () => {
    vi.mocked(getPlatformCatalog).mockResolvedValue([
      {
        id: 'qq',
        name: 'QQ',
        status: 'catalog',
        adapter: null,
        connectionFields: ['token'],
        capabilities: [],
        note: '目录可见、运行时不可用',
      },
    ])

    render(<CapabilitiesCatalog tab="platforms" botId="bot-1" />)
    await waitFor(() => expect(screen.getAllByText('QQ').length).toBeGreaterThan(0))
    expect(screen.getByText('仅目录')).toBeTruthy()
    expect(screen.getAllByText(/目录可见、运行时不可用/).length).toBeGreaterThan(0)
  })

  it('平台目录把通用能力放共享区，平台行只显示专属与群管', async () => {
    vi.mocked(getPlatformCatalog).mockResolvedValue([
      {
        id: 'onebot11',
        name: 'OneBot 11',
        status: 'native',
        adapter: 'OneBot 11 正向 WebSocket',
        connectionFields: ['url'],
        capabilities: ['receive', 'send', 'health', 'ws-ping', 'group:mute', 'group:kick'],
        note: '演示适配器',
      },
      {
        id: 'feishu',
        name: '飞书',
        status: 'native',
        adapter: '飞书事件订阅 v1',
        connectionFields: [],
        capabilities: ['receive', 'send', 'health', 'attachment'],
        note: '演示适配器',
      },
    ])

    render(<CapabilitiesCatalog tab="platforms" botId="bot-1" />)
    await waitFor(() => expect(screen.getAllByText('OneBot 11').length).toBeGreaterThan(0))
    expect(screen.getByText('通用能力（native 平台共享）')).toBeTruthy()
    expect(screen.getByText(/接收消息 \/ 发送消息/)).toBeTruthy()
    expect(screen.getByText('WS 心跳')).toBeTruthy()
    expect(screen.getByText('群管：禁言、踢人')).toBeTruthy()
    expect(screen.getByText('群管：不支持（HBOT_GROUP_UNSUPPORTED）')).toBeTruthy()
    expect(screen.getByText('附件')).toBeTruthy()
  })

  it('Agent 工具表区分内置与插件，并保留后端说明', async () => {
    vi.mocked(listAgentTools).mockResolvedValue({
      tools: [
        { name: 'read_file', source: 'builtin', description: '读文件', risk: 'read' },
        {
          name: 'plugin__kb__ask',
          source: 'plugin',
          description: '问知识库',
          risk: 'read',
        },
      ],
      note: '只列本轮会装配的工具',
    })

    render(<CapabilitiesCatalog tab="tools" botId="bot-1" />)
    await waitFor(() => expect(screen.getByText('read_file')).toBeTruthy())
    expect(screen.getByText('内置')).toBeTruthy()
    expect(screen.getByText('插件')).toBeTruthy()
    expect(screen.getByText('只列本轮会装配的工具')).toBeTruthy()
  })

  it('项目功能包目录显示默认、命令、能力与源路径，并支持搜索', async () => {
    vi.mocked(listProjectFeatures).mockResolvedValue([
      {
        id: 'checkin',
        name: '每日签到',
        description: '每天签到领积分',
        defaultEnabled: true,
        commands: ['签到'],
        capabilities: ['state.kv'],
        manifestPath: 'src/features/checkin/feature.json',
        sourcePath: 'src/features/checkin/index.ts',
      },
    ])

    render(<CapabilitiesCatalog tab="features" botId="bot-1" />)
    await waitFor(() => expect(screen.getByText('每日签到')).toBeTruthy())
    expect(screen.getByText('默认启用')).toBeTruthy()
    expect(screen.getByText(/\/签到/)).toBeTruthy()
    expect(screen.getByText('state.kv')).toBeTruthy()
    expect(screen.getByText('src/features/checkin/index.ts')).toBeTruthy()
    expect(screen.getByText('src/features/checkin/feature.json')).toBeTruthy()

    fireEvent.change(screen.getByLabelText('搜索项目功能包'), {
      target: { value: '不存在' },
    })
    expect(screen.getByText('没有匹配的功能包。')).toBeTruthy()
  })

  it('Bot 默认页签区分已改默认与跟随清单，并保存开关', async () => {
    const checkin = {
      id: 'checkin',
      name: '每日签到',
      description: '每天签到领积分',
      defaultEnabled: true,
      commands: ['签到'],
      capabilities: ['state.kv'],
      enabled: false,
      config: { pointsPerDay: 3 },
      updatedAt: 1_700_000_000_000,
    }
    const rules = {
      id: 'rules',
      name: '群规',
      description: '入群自动发规则',
      defaultEnabled: true,
      commands: [],
      capabilities: [],
      enabled: true,
      config: {},
      updatedAt: null,
    }
    vi.mocked(listBotFeatureDefaults).mockResolvedValue([checkin, rules])
    vi.mocked(setBotFeatureDefault).mockResolvedValue([
      checkin,
      { ...rules, enabled: false, updatedAt: 1_700_000_100_000 },
    ])

    render(<CapabilitiesCatalog tab="defaults" botId="bot-1" />)
    await waitFor(() => expect(screen.getByText('每日签到')).toBeTruthy())
    expect(screen.getByText('Bot 默认')).toBeTruthy()
    expect(screen.getByText('跟随清单')).toBeTruthy()
    expect(screen.getByText('已改默认 1 个', { exact: false })).toBeTruthy()

    fireEvent.click(screen.getByRole('switch', { name: '关闭 群规 的 Bot 默认' }))
    await waitFor(() => expect(setBotFeatureDefault).toHaveBeenCalledWith('bot-1', 'rules', false, null))
    expect(screen.getByRole('switch', { name: '开启 群规 的 Bot 默认' })).toBeTruthy()
  })

  it('读取失败时报错误原文，不显示空表', async () => {
    vi.mocked(listPlugins).mockRejectedValue(new Error('没有打开的项目'))
    render(<CapabilitiesCatalog tab="plugins" botId="bot-1" />)
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('没有打开的项目'))
    expect(screen.queryByText(/没有已安装的运行时插件/)).toBeNull()
  })

  it('刷新令牌变化时重新读取当前目录', async () => {
    vi.mocked(listPlugins).mockResolvedValue([])
    const { rerender } = render(<CapabilitiesCatalog tab="plugins" botId="bot-1" refreshToken={0} />)
    await waitFor(() => expect(listPlugins).toHaveBeenCalledTimes(1))

    rerender(<CapabilitiesCatalog tab="plugins" botId="bot-1" refreshToken={1} />)
    await waitFor(() => expect(listPlugins).toHaveBeenCalledTimes(2))
  })
})
