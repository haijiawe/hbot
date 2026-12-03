// @vitest-environment jsdom
/**
 * 当前 Bot 启动页与开发工作台的边界：
 * - 启动页只服务当前项目，不再渲染全局 Bot 目录；
 * - 启动/停止按钮仍走 runStore 的唯一动作；
 * - 开发页是同一个项目文件夹的编辑室，入口能到真实工作面。
 */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { getBotProfile, getBotRoleplay, getHostSettings, listAdapters, setBotAutostart } from '../../lib/hub-api'
import {
  revealProjectFolder,
  type BotProfileConfig,
  type BotProfileView,
  type BotRoleplayView,
  type BotSummary,
  type HostSettingsView,
} from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { BotDevHome } from './bot-dev-home'
import { BotRunHome } from './bot-run-home'

vi.mock('../../lib/hub-api', () => ({
  chatBot: vi.fn(async () => ({
    text: '',
    source: 'none',
    model: 'mock',
    promptTokens: 0,
    completionTokens: 0,
    context: null,
  })),
  getBotRoleplay: vi.fn(async () => ({
    cardHash: null,
    configHash: null,
    variablesHash: null,
    memoryHash: null,
  })),
  getBotProfile: vi.fn(async () => ({
    botId: 'bot-1',
    name: '客服助手',
    platform: 'local',
    status: 'stopped',
    projectRoot: 'C:/work/demo',
    projectName: 'demo',
    entry: null,
    persona: null,
    personaSource: null,
    profile: null,
    profileError: null,
    capabilities: [],
    manifestError: null,
    manifestHash: null,
    botsHash: null,
    apiKeyPresent: false,
    apiKeyStorage: null,
    connection: null,
    autostart: false,
  })),
  getHostSettings: vi.fn(),
  listAdapters: vi.fn(async () => []),
  setBotAutostart: vi.fn(),
}))

vi.mock('../../lib/ipc', () => ({
  listProjectRuntimes: vi.fn(async () => []),
  onEvent: vi.fn(() => () => {}),
  revealProjectFolder: vi.fn(async () => true),
  stopProjectRuntime: vi.fn(async () => undefined),
}))

vi.mock('../../lib/use-bot-health', () => ({
  useBotHealth: () => ({
    health: [],
    counts: { ok: 0, warn: 0, fail: 0, unknown: 0 },
    worst: 'unknown',
    manifest: null,
    manifestError: null,
    entryPath: null,
  }),
}))

const bot: BotSummary = {
  botId: 'bot-1',
  name: '客服助手',
  platform: 'local',
  status: 'stopped',
  updatedAt: Date.now(),
}

const PROFILE: BotProfileView = {
  botId: 'bot-1',
  name: '客服助手',
  platform: 'local',
  status: 'stopped',
  projectRoot: 'C:/work/demo',
  projectName: 'demo',
  entry: null,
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
  connection: null,
  autostart: false,
}

const HOST_SETTINGS: HostSettingsView = {
  agentConfigPath: 'C:/work/.hbot/agent.json',
  baseUrl: 'http://127.0.0.1:3425/v1',
  model: 'auto/deepseek-v4.1-flash',
  provider: 'openai',
  maxSteps: 6,
  promptPricePerMillion: null,
  completionPricePerMillion: null,
  sandbox: 'workspace_write',
  allowedPrograms: [],
  apiKeyPresent: true,
  apiKeyStorage: 'dpapi',
  envOverrides: [],
  warnings: [],
}

const initialRun = useRunStore.getState()

beforeEach(() => {
  localStorage.clear()
  vi.mocked(getHostSettings).mockResolvedValue(HOST_SETTINGS)
  useRunStore.setState(initialRun, true)
  useRunStore.setState({
    bots: [],
    botId: '',
    status: 'stopped',
    runtimes: {},
    logs: [],
    busy: false,
    error: null,
    hydrated: true,
    live: false,
  })
  useWorkspaceStore.setState({
    projectRoot: null,
    rootName: '',
    files: [],
    showProjectDialog: vi.fn(),
  })
})

afterEach(cleanup)

describe('BotRunHome', () => {
  it('没有项目时只给打开入口，不渲染全局 Bot 列表', () => {
    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)

    expect(screen.getByRole('status', { name: '还没有打开项目' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '打开项目…' })).toBeTruthy()
    expect(screen.queryByRole('region', { name: '项目进程' })).toBeNull()
  })

  it('当前 Bot 是主角：显示状态与路径，启动按钮走 runStore.start', () => {
    const start = vi.fn(async () => undefined)
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({
      bots: [bot],
      botId: bot.botId,
      status: 'stopped',
      start,
      hydrated: true,
    })

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)

    expect(screen.getByRole('heading', { level: 1, name: '客服助手' })).toBeTruthy()
    expect(screen.getByText('已停止')).toBeTruthy()
    expect(screen.getByText('demo')).toBeTruthy()
    expect(screen.getByTitle('在文件管理器中打开 C:/work/demo')).toBeTruthy()
    const summary = screen.getByRole('list', { name: '当前 Bot 摘要' })
    expect(within(summary).getAllByRole('listitem')).toHaveLength(4)
    expect(within(summary).getByText('运行状态')).toBeTruthy()
    expect(within(summary).getByText('未运行')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '启动' }))
    expect(start).toHaveBeenCalledTimes(1)
  })

  it('Bot 没有独立模型时，摘要显示生效的宿主模型与 key 状态', async () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })
    vi.mocked(getBotProfile).mockResolvedValueOnce(PROFILE)

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)

    const summary = screen.getByRole('list', { name: '当前 Bot 摘要' })
    expect(await within(summary).findByText('auto/deepseek-v4.1-flash')).toBeTruthy()
    expect(within(summary).getByText('openai · 跟随宿主 · key 已配置')).toBeTruthy()
    expect(within(summary).queryByText('未配置，可能跟随宿主')).toBeNull()
  })

  it('Bot 自己配了模型时，摘要显示 Bot 模型而不是宿主模型', async () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })
    const botProfile: BotProfileConfig = {
      persona: null,
      systemPrompt: '',
      model: { provider: 'openai', model: 'bot-model', temperature: null, baseUrl: null },
      knowledge: [],
      tools: [],
      permissions: { allow: [], deny: [] },
    }
    vi.mocked(getBotProfile).mockResolvedValueOnce({ ...PROFILE, profile: botProfile })

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)

    const summary = screen.getByRole('list', { name: '当前 Bot 摘要' })
    expect(await within(summary).findByText('bot-model')).toBeTruthy()
    expect(within(summary).queryByText('auto/deepseek-v4.1-flash')).toBeNull()
  })

  it('运行位置区分本机子进程与远程 runtime，远程显示真实 ws 地址', () => {
    useWorkspaceStore.setState({
      projectRoot: 'remote://ws://127.0.0.1:8790/ws',
      rootName: '',
    })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)

    expect(screen.getByText('远程')).toBeTruthy()
    expect(screen.getAllByText('ws://127.0.0.1:8790/ws').length).toBeGreaterThan(0)
    expect(screen.queryByText('本机子进程 · hbot serve --project')).toBeNull()
  })

  it('项目路径是“在文件管理器中打开”，不是切换项目', () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })
    vi.mocked(revealProjectFolder).mockClear()

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)
    fireEvent.click(screen.getByTitle('在文件管理器中打开 C:/work/demo'))

    expect(revealProjectFolder).toHaveBeenCalledTimes(1)
  })

  it('开发入口只切到同一个 Bot 的开发页', () => {
    const onOpenDev = vi.fn()
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })

    render(<BotRunHome onOpenDev={onOpenDev} onNavigate={() => undefined} />)
    fireEvent.click(screen.getByRole('button', { name: '开发这个 Bot' }))
    expect(onOpenDev).toHaveBeenCalledTimes(1)
  })

  it('运行诊断显示停止后仍然保留的最后错误与事件流', () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({
      bots: [bot],
      botId: bot.botId,
      status: 'stopped',
      runtimes: {
        'bot-1': {
          botId: 'bot-1',
          name: '客服助手',
          platform: 'local',
          status: 'stopped',
          startedAt: null,
          uptimeSec: null,
          hostPid: null,
          isolateMemoryBytes: null,
          isolateCount: null,
          cpuPercent: null,
          queueDepth: null,
          startupSteps: [],
          consecutiveFailures: null,
          degraded: null,
          restoredOutbound: null,
          outboxSent: null,
          outboxRetried: null,
          outboxFailed: null,
          lastError: '读循环意外结束（adapter subscription closed）',
          lastErrorAt: Date.now() - 5_000,
          recentEvents: [
            { kind: 'adapter_error', at: Date.now() - 5_000, message: '读循环意外结束' },
            { kind: 'started', at: Date.now() - 60_000, message: 'Bot 已启动' },
          ],
        },
      },
      hydrated: true,
    })

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)

    expect(screen.getByRole('heading', { name: '最近运行事件' })).toBeTruthy()
    const alerts = screen.getAllByRole('alert').map((node) => node.textContent ?? '')
    expect(alerts.some((text) => text.includes('adapter subscription closed'))).toBe(true)
    expect(screen.getByText('读循环意外结束')).toBeTruthy()
    expect(screen.getByText('Bot 已启动')).toBeTruthy()
  })

  it('配置入口进新设置面，不再进旧 Bot 实例列表', () => {
    const onOpenSettings = vi.fn()
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })

    render(
      <BotRunHome
        onOpenDev={() => undefined}
        onOpenSettings={onOpenSettings}
        onNavigate={() => undefined}
      />,
    )
    fireEvent.click(screen.getByRole('button', { name: '配置' }))

    expect(onOpenSettings).toHaveBeenCalledTimes(1)
    expect(screen.queryByRole('heading', { name: 'Bot 实例' })).toBeNull()
  })

  it('平台状态读适配器读模型；自动启动写当前 Bot 的 bots.json', async () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })
    vi.mocked(getBotProfile).mockResolvedValueOnce(PROFILE)
    vi.mocked(listAdapters).mockResolvedValueOnce([
      {
        botId: bot.botId,
        name: bot.name,
        platform: 'local',
        connected: null,
        detail: '本机进程',
        endpoint: null,
        connections: null,
        lastActivityAgeSec: null,
        connectLatencyMs: null,
        heartbeatRttMs: null,
      },
    ])
    vi.mocked(setBotAutostart).mockResolvedValueOnce({ ...PROFILE, autostart: true })

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)

    expect(await screen.findByText(/本机适配器 · 本机进程/)).toBeTruthy()
    fireEvent.click(await screen.findByRole('button', { name: /随项目自动启动/ }))
    await waitFor(() => expect(setBotAutostart).toHaveBeenCalledWith('bot-1', true, 'bots-hash'))
    expect(await screen.findByText(/已开启：下次打开项目会自动启动/)).toBeTruthy()
  })

  it('运行中给重启动作：先停成功再启动，不并发', async () => {
    const start = vi.fn(async () => undefined)
    const stop = vi.fn(async () => undefined)
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({
      bots: [{ ...bot, status: 'running' }],
      botId: bot.botId,
      status: 'running',
      start,
      stop,
      hydrated: true,
    })

    render(<BotRunHome onOpenDev={() => undefined} onNavigate={() => undefined} />)
    fireEvent.click(screen.getByRole('button', { name: '重启' }))

    await waitFor(() => expect(stop).toHaveBeenCalledTimes(1))
    await waitFor(() => expect(start).toHaveBeenCalledTimes(1))
  })
})

describe('BotDevHome', () => {
  it('没有项目时仍显示开发空态和两个项目入口', () => {
    render(
      <BotDevHome
        onOpenRun={() => undefined}
        onOpenProjectPage={() => undefined}
        onOpenCode={() => undefined}
        onSurface={() => undefined}
        onPage={() => undefined}
        onNewProject={() => undefined}
      />,
    )

    expect(screen.getByRole('heading', { name: '从一句话，到一个能跑的 Bot。' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '新建 Bot 项目' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '打开已有项目' })).toBeTruthy()
  })

  it('内容卡进入真实工作面；项目切换只留在全局顶栏，不在页内重复', () => {
    const onSurface = vi.fn()
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })

    render(
      <BotDevHome
        onOpenRun={() => undefined}
        onOpenProjectPage={() => undefined}
        onOpenCode={() => undefined}
        onSurface={onSurface}
        onPage={() => undefined}
        onNewProject={() => undefined}
      />,
    )

    expect(screen.getByRole('heading', { name: '这个 Bot 的编辑室' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: '打开项目…' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: /^Bot 本体/ }))
    expect(onSurface).toHaveBeenCalledWith('settings')
    fireEvent.click(screen.getByRole('button', { name: /^角色扮演/ }))
    expect(onSurface).toHaveBeenCalledWith('roleplay')
    fireEvent.click(screen.getByRole('button', { name: /^渠道与适配器/ }))
    expect(onSurface).toHaveBeenCalledWith('channels')
  })

  it('角色卡入口用读模型哈希判断存在性，.hbot 不在文件树也能进编辑驾驶舱', async () => {
    vi.mocked(getBotRoleplay).mockResolvedValueOnce({
      cardHash: 'card-hash',
      configHash: 'config-hash',
      variablesHash: 'vars-hash',
      memoryHash: 'memory-hash',
    } as unknown as BotRoleplayView)
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo', files: [] })
    useRunStore.setState({ bots: [bot], botId: bot.botId, status: 'stopped', hydrated: true })

    render(
      <BotDevHome
        onOpenRun={() => undefined}
        onOpenProjectPage={() => undefined}
        onOpenCode={() => undefined}
        onSurface={() => undefined}
        onPage={() => undefined}
        onNewProject={() => undefined}
      />,
    )

    expect((await screen.findAllByText('进入编辑驾驶舱')).length).toBe(3)
    const configPath = screen.getByText('.hbot/roleplay/bot-1.json')
    expect((configPath.closest('button') as HTMLButtonElement).disabled).toBe(false)
    expect(screen.getByRole('button', { name: /^角色扮演/ }).textContent).toContain('进入编辑驾驶舱')
  })
})
