// @vitest-environment jsdom
/**
 * Bot 详情的最小验收：进页即选中该 bot、运行摘要只显示 runtime 真值、返回列表可退。
 *
 * 不在 jsdom 里渲染能力 / 作业 / 日志三个真实面：它们各自已有独立的 store/命令测试，
 * 这里重复 mock 只会把“页面结构”和“数据链路”混成一条脆断言。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { BotProfileView, BotRuntimeView, BotSummary, Command } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { BotConfig, BotDetail } from './bot-detail'

const bot: BotSummary = {
  botId: 'bot-1',
  name: '客服助手',
  platform: 'local',
  status: 'running',
  updatedAt: Date.now(),
}

const runtime: BotRuntimeView = {
  botId: 'bot-1',
  name: '客服助手',
  platform: 'local',
  status: 'running',
  startedAt: Date.now(),
  uptimeSec: 65,
  queueDepth: 2,
  startupSteps: ['读取清单', '编译入口'],
  consecutiveFailures: 0,
  degraded: false,
  restoredOutbound: 1,
  outboxSent: 7,
  outboxRetried: 1,
  outboxFailed: 0,
  lastError: null,
  lastErrorAt: null,
  recentEvents: [{ kind: 'started', at: Date.now(), message: 'Bot 已启动' }],
}

const configProfile: BotProfileView = {
  botId: 'bot-1',
  name: '客服助手',
  platform: 'local',
  status: 'running',
  projectRoot: null,
  projectName: null,
  entry: null,
  persona: null,
  personaSource: null,
  profile: null,
  profileError: null,
  capabilities: [],
  manifestError: null,
  manifestHash: null,
  botsHash: 'bots-hash-1',
  apiKeyPresent: false,
  apiKeyStorage: 'missing',
  connection: {
    account: 'old-account',
    port: 3001,
    groups: [],
    appId: null,
    selfId: null,
    url: null,
    agentId: null,
    apiBase: null,
    customBot: null,
  },
  autostart: false,
}

beforeEach(() => {
  useRunStore.setState({
    bots: [bot],
    botId: '',
    status: 'running',
    logs: [],
    runtimes: { 'bot-1': runtime },
    busy: false,
    error: null,
    hydrated: true,
    live: false,
    selectBot: () => undefined,
  })
})

afterEach(() => {
  cleanup()
  delete window.__HBOT__
})

describe('BotDetail', () => {
  it('运行摘要显示 runtime 真值，缺省字段不填零', () => {
    render(<BotDetail bot={{ ...bot, status: 'stopped' }} onBack={() => undefined} />)

    expect(screen.getByRole('heading', { name: '客服助手' })).toBeTruthy()
    expect(screen.getByText('1 分')).toBeTruthy()
    expect(screen.getByText('读取清单')).toBeTruthy()
    expect(screen.getByText('7')).toBeTruthy()
  })

  it('返回列表走调用方传入的 onBack', () => {
    const onBack = vi.fn()
    render(<BotDetail bot={bot} onBack={onBack} />)

    screen.getByRole('button', { name: /返回列表/ }).click()
    expect(onBack).toHaveBeenCalledTimes(1)
  })

  it('页签齐全，作业与等待共用一个真实快照面', () => {
    render(<BotDetail bot={bot} onBack={() => undefined} />)

    for (const label of ['概览', '配置', '对话', '插件', '能力', '作业 / 等待', '会话', '日志']) {
      expect(screen.getByRole('tab', { name: label })).toBeTruthy()
    }
  })

  it('对话页签发消息后按 mock 后端回一条 Bot 回复', async () => {
    render(<BotDetail bot={{ ...bot, botId: 'demo-bot' }} onBack={() => undefined} />)

    screen.getByRole('tab', { name: '对话' }).click()
    const input = await screen.findByPlaceholderText(/问它一句/)
    fireEvent.change(input, { target: { value: '今天有几单？' } })
    screen.getByRole('button', { name: '发送' }).click()

    expect(await screen.findByText(/收到：今天有几单？/)).toBeTruthy()
    expect(screen.getByText(/mock-chat/)).toBeTruthy()
  })

  it('插件页签读项目级安装目录与启停入口', async () => {
    render(<BotDetail bot={bot} onBack={() => undefined} />)

    screen.getByRole('tab', { name: '插件' }).click()
    expect(await screen.findByRole('heading', { name: '已安装插件' })).toBeTruthy()
    expect(await screen.findByRole('heading', { name: '可安装目录' })).toBeTruthy()
    expect(screen.getAllByText('知识回答').length).toBeGreaterThan(0)
    expect(screen.getByRole('button', { name: '停用' })).toBeTruthy()
  })

  it('配置页签可写独立端点与只写密钥，并能测试连接 / 清除', async () => {
    render(<BotDetail bot={{ ...bot, botId: 'demo-bot' }} onBack={() => undefined} />)

    screen.getByRole('tab', { name: '配置' }).click()
    expect(await screen.findByRole('heading', { name: '每 Bot 配置' })).toBeTruthy()

    fireEvent.change(screen.getByPlaceholderText('https://api.example.com/v1'), {
      target: { value: ' https://bot.example.com/v1/ ' },
    })
    const modelInput = screen.getByLabelText('Bot 模型')
    expect(modelInput.getAttribute('list')).toBe('bot-model-options-demo-bot')
    const modelOptions = Array.from(
      document.querySelectorAll<HTMLOptionElement>('#bot-model-options-demo-bot option'),
    ).map((option) => option.value)
    expect(modelOptions).toEqual(
      expect.arrayContaining(['gpt-4.1-mini', 'deepseek-chat', 'doubao-seed-1.6']),
    )
    fireEvent.change(modelInput, { target: { value: 'bot-model' } })
    screen.getByRole('button', { name: '保存配置' }).click()
    expect(await screen.findByText('已写入 bots.json')).toBeTruthy()

    const keyInput = screen.getByLabelText('Bot API Key')
    fireEvent.change(keyInput, { target: { value: 'sk-ui-test' } })
    screen.getByRole('button', { name: '保存密钥' }).click()
    expect(await screen.findByText(/已保存 API key/)).toBeTruthy()
    expect((keyInput as HTMLInputElement).value).toBe('')
    expect(screen.getByText('独立端点生效')).toBeTruthy()

    screen.getByRole('button', { name: '测试连接' }).click()
    expect(await screen.findByText(/连通：bot-model · Bot 独立端点/)).toBeTruthy()

    screen.getByRole('button', { name: '清除' }).click()
    expect(await screen.findByText(/已清除这个 Bot 的 API key/)).toBeTruthy()
    expect(screen.getByText('端点 / Key 跟随宿主')).toBeTruthy()
  })

  it('配置页签回填账号 / 端口 / 分组，并能切换自动启动', async () => {
    render(<BotDetail bot={{ ...bot, botId: 'demo-bot' }} onBack={() => undefined} />)

    screen.getByRole('tab', { name: '配置' }).click()
    expect(await screen.findByText('接入元数据')).toBeTruthy()
    expect(screen.getByDisplayValue('10001')).toBeTruthy()
    expect(screen.getByDisplayValue('3001')).toBeTruthy()
    expect(screen.getByText('手动启动')).toBeTruthy()

    fireEvent.change(screen.getByDisplayValue('10001'), { target: { value: '20002' } })
    fireEvent.change(screen.getByDisplayValue('3001'), { target: { value: '3002' } })
    screen.getByRole('button', { name: '保存配置' }).click()
    expect(await screen.findByText('已写入 bots.json')).toBeTruthy()
    expect(screen.getByDisplayValue('20002')).toBeTruthy()
    expect(screen.getByDisplayValue('3002')).toBeTruthy()

    screen.getByRole('button', { name: '随项目自动启动' }).click()
    await waitFor(() => expect(screen.getByRole('button', { name: '关闭自动启动' })).toBeTruthy())
    expect(screen.getByText('随项目自动启动')).toBeTruthy()
    expect(screen.getByText('已开启：下次打开项目会自动启动这个 Bot。')).toBeTruthy()
  })

  it('设置面嵌入时保存只写 profile，不提交旧的渠道 connection', async () => {
    const commands: Command[] = []
    window.__HBOT__ = {
      dispatch: vi.fn(async (command: Command) => {
        commands.push(command)
        if (command.type === 'platform_catalog') return []
        if (command.type === 'bot.update') return configProfile
        return null
      }),
    }
    useRunStore.setState({ refresh: async () => undefined })

    // 隐藏的渠道端口就算脏了，也不能挡住设置面保存 profile。
    const profile = {
      ...configProfile,
      connection: { ...configProfile.connection!, port: 70000 },
    }
    const { rerender } = render(<BotConfig profile={profile} onSaved={() => undefined} embedded />)
    // 模拟设置面打开期间渠道面改了连接：旧表单不能把 old-account 写回去。
    rerender(
      <BotConfig
        profile={{ ...profile, connection: { ...profile.connection, account: 'changed-after-open' } }}
        onSaved={() => undefined}
        embedded
      />,
    )
    fireEvent.click(screen.getByRole('button', { name: '保存配置' }))

    await waitFor(() => expect(commands.some((item) => item.type === 'bot.update')).toBe(true))
    const update = commands.find((item) => item.type === 'bot.update')
    expect(update).not.toBeUndefined()
    expect(update).not.toHaveProperty('connection')
  })
})
