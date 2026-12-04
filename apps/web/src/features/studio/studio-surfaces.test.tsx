// @vitest-environment jsdom
/**
 * 工坊四个工作面（蓝图 / 编排 / 评测 / 发布自检）的渲染测试。
 *
 * 这里只钉“接到真实 store 之后显示什么、不显示什么假动作”；数据源本身由
 * `bot-manifest` / `replay-panel` / `jobs-board-view` 自己的测试覆盖。
 */

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ManifestView } from '../../lib/bot-manifest'
import type { ReleaseView } from '../../lib/ipc'
import { getBotProfile, getStudioProject, listReleases, setBotProfile, setStudioSurface } from '../../lib/hub-api'
import { useAgentStore } from '../../stores/agent-store'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import {
  BlueprintSurface,
  EvaluationSurface,
  OrchestrationSurface,
  ReleaseSurface,
  StudioProjectPage,
  StudioRoleLibrary,
} from './studio-pages'

vi.mock('../../lib/hub-api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/hub-api')>()
  const profile = {
    botId: 'bot-1',
    name: '客服助手',
    platform: 'local',
    status: 'stopped',
    projectRoot: 'C:/work/demo',
    projectName: 'demo',
    entry: 'src/main.ts',
    persona: null,
    personaSource: null,
    profile: null,
    profileError: null,
    capabilities: ['ai'],
    manifestError: null,
    manifestHash: 'hash-1',
    botsHash: 'hash-1',
    apiKeyPresent: false,
    apiKeyStorage: 'missing',
    connection: null,
    autostart: false,
  }
  return {
    ...actual,
    getBotProfile: vi.fn(async () => profile),
    setBotProfile: vi.fn(async (_botId: string, next: unknown) => ({
      ...profile,
      profile: next,
    })),
    getStudioProject: vi.fn(async () => ({
      projectRoot: 'C:/work/demo',
      projectName: 'demo',
      fileCount: 2,
      manifest: {
        name: 'hbot-demo',
        entry: 'src/main.ts',
        platform: 'local',
        manifestHash: 'hash-1',
      },
      manifestError: null,
      bots: [
        {
          summary: {
            botId: 'bot-1',
            name: '客服助手',
            platform: 'local',
            status: 'running',
            updatedAt: 1000,
          },
          runtime: {
            botId: 'bot-1',
            name: '客服助手',
            platform: 'local',
            status: 'running',
            startedAt: null,
            uptimeSec: 12,
            hostPid: 4321,
            isolateMemoryBytes: 4096,
            isolateCount: 1,
            cpuPercent: 3.5,
            queueDepth: 2,
            startupSteps: [],
            consecutiveFailures: 0,
            degraded: false,
            restoredOutbound: 0,
            outboxSent: 0,
            outboxRetried: 0,
            outboxFailed: 0,
          },
        },
      ],
      surface: 'workbench',
      brief: '',
      success: '',
      version: '',
      channels: [],
      limits: [],
      policy: '',
      plan: [],
      artifacts: [],
      checks: [],
      studioHash: 'studio-1',
      studioError: null,
    })),
    setBotPersona: vi.fn(async () => profile),
    setStudioSurface: vi.fn(async (surface: string) => ({
      surface,
      studioHash: `studio-${surface}`,
    })),
    listReleases: vi.fn(async () => []),
  }
})

const MANIFEST: ManifestView = {
  name: 'hbot-demo',
  entry: 'src/main.ts',
  platform: 'local',
  platformWs: '',
  httpHosts: ['api.example.com'],
  device: { sub: ['screen'], apps: [] },
  persona: null,
  limits: { handlerMs: 2000, heapMb: 32, maxPendingJobs: null, quotaMb: 0 },
  capabilities: [
    { id: 'ai', label: '模型调用', declared: true, detail: '', source: 'capabilities.ai' },
    { id: 'state.kv', label: '状态 KV', declared: false, detail: '', source: 'capabilities.state.kv' },
  ],
  declaredCount: 1,
}

beforeEach(() => {
  localStorage.clear()
  useWorkspaceStore.setState({
    projectRoot: 'C:/work/demo',
    rootName: 'demo',
    manifest: MANIFEST,
    manifestError: null,
    botsFile: null,
    files: [
      {
        name: 'src',
        path: 'src',
        kind: 'dir',
        children: [{ name: 'main.ts', path: 'src/main.ts', kind: 'file' }],
      },
      { name: 'hbot.json', path: 'hbot.json', kind: 'file' },
    ],
    // `useBotHealth` 会重读清单；测试里固定住清单，别让 mock 的示例 JSON 覆盖它。
    refreshManifest: async () => undefined,
    refreshBotsFile: async () => undefined,
  })
  useRunStore.setState({
    bots: [{ botId: 'bot-1', name: '客服助手', platform: 'local', status: 'stopped', updatedAt: 1000 }],
    runtimes: {},
    botId: 'bot-1',
    status: 'stopped',
    logs: [],
    busy: false,
    error: null,
    hydrated: true,
    live: false,
  })
  useAgentStore.setState({ draft: '' })
})

afterEach(cleanup)

describe('工坊工作面', () => {
  it('蓝图从清单、权限、预算与 Bot 列表推导，不画流程图', async () => {
    const snapshot = await vi.mocked(getStudioProject)()
    render(<BlueprintSurface onOpenCode={() => undefined} snapshot={snapshot} onReload={async () => {}} />)

    expect(screen.getByText('蓝图摘要')).toBeTruthy()
    expect(screen.getByText(/只读推导/)).toBeTruthy()
    expect(screen.getByText('模型调用')).toBeTruthy()
    expect(screen.getByText('api.example.com')).toBeTruthy()
    expect(screen.getByText('客服助手')).toBeTruthy()
    expect(screen.getByText('项目元数据')).toBeTruthy()
    expect(screen.queryByText(/拖拽节点|流程画布/)).toBeNull()

    fireEvent.click(screen.getByRole('button', { name: '编辑项目说明' }))
    expect(document.activeElement).toBe(screen.getByLabelText(/项目简述/))
  })

  it('编排是真实的作业队列，不是节点画布', () => {
    render(<OrchestrationSurface />)

    expect(screen.getByText('作业与等待')).toBeTruthy()
    expect(screen.getByText(/不是节点画布/)).toBeTruthy()
  })

  it('评测接的是回放/夹具，不是空面板', () => {
    render(<EvaluationSurface />)

    expect(screen.getByText('回放与夹具')).toBeTruthy()
    expect(screen.getByText(/用当前代码重跑历史入站/)).toBeTruthy()
  })

  it('发布面有真实本地版本按钮，并明确不推送远端', () => {
    render(<ReleaseSurface onOpenCode={() => undefined} />)

    expect(screen.getByText('发布与本地版本')).toBeTruthy()
    expect(screen.getByText('本地版本库')).toBeTruthy()
    expect(screen.getByText(/不推送远端/)).toBeTruthy()
    expect(screen.getByRole('button', { name: '发布到本地版本库' })).toBeTruthy()
    expect(screen.queryByText(/没有发布 command\/DTO/)).toBeNull()
    expect(screen.getByText('还没有本地版本。先停 Bot，再点上面的“发布到本地版本库”。')).toBeTruthy()
  })

  it('发布面显示 Bot 配置条数与指纹，旧记录显式无指纹', async () => {
    const release: ReleaseView = {
      version: 'v1',
      createdAt: 1_000,
      artifactHash: 'a'.repeat(64),
      manifestHash: 'm'.repeat(64),
      fileCount: 3,
      sizeBytes: 120,
      botsHash: 'b'.repeat(64),
      botsCount: 1,
    }
    vi.mocked(listReleases).mockResolvedValueOnce([release])
    render(<ReleaseSurface onOpenCode={() => undefined} />)
    expect(await screen.findByText(/Bot 配置 1 个 · 指纹 bbbbbbbbbbbb/)).toBeTruthy()

    cleanup()
    vi.mocked(listReleases).mockResolvedValueOnce([{ ...release, botsHash: '', botsCount: 0 }])
    render(<ReleaseSurface onOpenCode={() => undefined} />)
    expect(await screen.findByText(/Bot 配置：旧记录无指纹/)).toBeTruthy()
    expect(screen.getByText(/Bot 配置 —/)).toBeTruthy()
  })

  it('角色卡把角色说明填进 Agent 草稿，而不是伪造“已应用”', () => {
    render(<StudioRoleLibrary onBack={() => undefined} />)

    const buttons = screen.getAllByRole('button', { name: '填入 Agent 草稿' })
    const first = buttons[0]
    expect(first).toBeTruthy()
    if (!first) return
    fireEvent.click(first)

    expect(screen.getByRole('button', { name: '已填入 Agent' })).toBeTruthy()
    const draft = useAgentStore.getState().draft
    expect(draft.startsWith('你是「')).toBe(true)
    expect(draft).toContain('不要引入 Node 运行时')
  })

  it('选中另一张角色卡后，操作栏只作用于当前角色', () => {
    render(<StudioRoleLibrary onBack={() => undefined} />)

    fireEvent.click(screen.getByRole('button', { name: '选择角色 阿巡' }))
    const actions = screen.getByRole('region', { name: '当前角色操作' })
    expect(within(actions).getByText('阿巡')).toBeTruthy()
    expect(screen.getByRole('button', { name: '选择角色 阿巡' }).getAttribute('aria-pressed')).toBe('true')
    expect(screen.getByRole('button', { name: '选择角色 小退' }).getAttribute('aria-pressed')).toBe('false')

    fireEvent.click(within(actions).getByRole('button', { name: '填入 Agent 草稿' }))
    const draft = useAgentStore.getState().draft
    expect(draft).toContain('你是「阿巡」')
    expect(draft).toContain('不公开羞辱成员')
  })

  it('项目页把 studio_project 的 Bot 运行态快照渲染进 Bot 登记', async () => {
    useRunStore.setState((state) => ({
      bots: state.bots.map((bot) => (bot.botId === 'bot-1' ? { ...bot, status: 'running' } : bot)),
      status: 'running',
    }))
    render(
      <StudioProjectPage
        surface="workbench"
        onSurface={() => undefined}
        onOpenCode={() => undefined}
        onStudioHome={() => undefined}
      />,
    )

    await waitFor(() => expect(screen.getByText('宿主 PID')).toBeTruthy())
    expect(screen.getByLabelText('工坊流程进度（只读）')).toBeTruthy()
    expect(getStudioProject).toHaveBeenCalledOnce()
    expect(screen.getByText('4321')).toBeTruthy()
    expect(screen.getByText('4.0 kB')).toBeTruthy()
    expect(screen.getByText('3.5%')).toBeTruthy()
    expect(screen.getByText('队列')).toBeTruthy()
    expect(screen.getAllByText(/运行中/).length).toBeGreaterThan(0)
  })

  it('工作窗口首屏给出健康异常与下一步，并把长滚动拆成三个分区', async () => {
    const onSurface = vi.fn()
    render(
      <StudioProjectPage
        surface="workbench"
        onSurface={onSurface}
        onOpenCode={() => undefined}
        onStudioHome={() => undefined}
      />,
    )

    await waitFor(() => expect(screen.getByText('宿主 PID')).toBeTruthy())
    await waitFor(() => expect(screen.getByRole('heading', { name: '先看：渠道没核对' })).toBeTruthy())
    expect(screen.getByRole('navigation', { name: '工作窗口分区' })).toBeTruthy()
    expect(screen.getByRole('heading', { name: '运行' })).toBeTruthy()
    expect(screen.getByRole('heading', { name: '交付' })).toBeTruthy()
    expect(screen.getByRole('heading', { name: '工程' })).toBeTruthy()
    // 项目状态卡已经并进首屏摘要，不再作为第 11 张卡重复一遍。
    expect(screen.queryByRole('heading', { name: '项目状态' })).toBeNull()

    fireEvent.click(screen.getByRole('button', { name: '去渠道' }))
    expect(onSurface).toHaveBeenCalledWith('channels')
  })

  it('Bot 本体面承接每 Bot 配置，渠道连接明确留在渠道面', async () => {
    const onSurface = vi.fn()
    const onOpenCode = vi.fn()
    const view = (surface: 'workbench' | 'settings') => (
      <StudioProjectPage
        surface={surface}
        onSurface={onSurface}
        onOpenCode={onOpenCode}
        onStudioHome={() => undefined}
      />
    )
    const { rerender } = render(view('workbench'))

    await waitFor(() => expect(screen.getByText('宿主 PID')).toBeTruthy())
    fireEvent.click(screen.getByRole('button', { name: /^Bot 本体/ }))
    expect(onSurface).toHaveBeenCalledWith('settings')

    // 真实外壳由 onSurface 更新顶层 surface；这里重渲染模拟父级接管。
    rerender(view('settings'))

    expect(await screen.findByRole('heading', { name: 'Bot 本体' })).toBeTruthy()
    expect(screen.getByText(/渠道连接在「渠道」面单独编辑/)).toBeTruthy()
    expect(screen.getByLabelText('配置归属与优先级')).toBeTruthy()
    expect(screen.getByText(/模型跟随宿主|Bot 覆盖模型/)).toBeTruthy()
    expect(screen.getByRole('button', { name: '随项目自动启动' })).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '打开入口代码' }))
    expect(onOpenCode).toHaveBeenCalledWith('src/main.ts')
  })

  it('Bot 本体面只有换 Bot 才重读配置，刷新同一条 Bot 不会重置保存反馈', async () => {
    vi.mocked(getBotProfile).mockClear()
    render(
      <StudioProjectPage
        surface="settings"
        onSurface={() => undefined}
        onOpenCode={() => undefined}
        onStudioHome={() => undefined}
      />,
    )

    expect(await screen.findByRole('heading', { name: 'Bot 本体' })).toBeTruthy()
    await waitFor(() => expect(vi.mocked(getBotProfile)).toHaveBeenCalledTimes(1))

    // 保存成功后 refresh 会换掉 bots 数组里的对象；id 没变时不能把整份表单
    // 卸掉重读，否则“已写入 bots.json”一闪就没了。
    act(() => {
      useRunStore.setState({
        bots: [{ botId: 'bot-1', name: '客服助手', platform: 'local', status: 'stopped', updatedAt: 2000 }],
      })
    })
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(vi.mocked(getBotProfile)).toHaveBeenCalledTimes(1)
  })

  it('切工作面时把选择写回项目，而不是只留在本地 state', async () => {
    vi.mocked(setStudioSurface).mockClear()
    const onSurface = vi.fn()
    render(
      <StudioProjectPage
        surface="workbench"
        onSurface={onSurface}
        onOpenCode={() => undefined}
        onStudioHome={() => undefined}
      />,
    )

    await waitFor(() => expect(screen.getByText('宿主 PID')).toBeTruthy())
    fireEvent.click(screen.getByRole('button', { name: /发布/ }))

    expect(onSurface).toHaveBeenCalledWith('release')
    await waitFor(() => expect(vi.mocked(setStudioSurface)).toHaveBeenCalledOnce())
    expect(vi.mocked(setStudioSurface).mock.calls[0]).toEqual(['release', 'studio-1'])
  })

  it('窄屏“更多工作面”仍能切到非置顶面', async () => {
    const onSurface = vi.fn()
    render(
      <StudioProjectPage
        surface="workbench"
        onSurface={onSurface}
        onOpenCode={() => undefined}
        onStudioHome={() => undefined}
      />,
    )

    await waitFor(() => expect(screen.getByText('宿主 PID')).toBeTruthy())
    const nav = screen.getByRole('navigation', { name: '工坊工作面' })
    expect(within(nav).getAllByRole('button')).toHaveLength(13)

    fireEvent.change(screen.getByRole('combobox', { name: '更多工坊工作面' }), {
      target: { value: 'release' },
    })
    expect(onSurface).toHaveBeenCalledWith('release')
  })

  it('用户先切工作面时，晚到的 studio_project 不能把选择改回旧面', async () => {
    const snapshot = await getStudioProject()
    vi.mocked(getStudioProject).mockClear()
    let resolveProject: (value: typeof snapshot) => void = () => undefined
    vi.mocked(getStudioProject).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveProject = resolve
        }),
    )
    const onSurface = vi.fn()
    render(
      <StudioProjectPage
        surface="workbench"
        onSurface={onSurface}
        onOpenCode={() => undefined}
        onStudioHome={() => undefined}
      />,
    )

    fireEvent.click(screen.getByRole('button', { name: /发布/ }))
    expect(onSurface).toHaveBeenCalledWith('release')

    await act(async () => {
      resolveProject({ ...snapshot, surface: 'blueprint' })
    })
    expect(onSurface.mock.calls.map(([surface]) => surface)).toEqual(['release'])
  })

  it('角色卡可以编辑成当前 Bot 的自定义人设', async () => {
    vi.mocked(getBotProfile).mockClear()
    vi.mocked(setBotProfile).mockClear()
    render(<StudioRoleLibrary onBack={() => undefined} />)

    const editButtons = screen.getAllByRole('button', { name: '编辑人设' })
    const first = editButtons[0]
    expect(first).toBeTruthy()
    if (!first) return
    fireEvent.click(first)
    expect(screen.getByRole('dialog', { name: '编辑 Bot 人设' })).toBeTruthy()

    fireEvent.change(screen.getByLabelText('人设名'), { target: { value: '小退（定制）' } })
    fireEvent.change(screen.getByLabelText('人设边界'), {
      target: { value: '不承诺到账时间\n不索要验证码' },
    })
    fireEvent.click(within(screen.getByRole('group', { name: '人设渠道' })).getByRole('button', { name: 'QQ' }))
    fireEvent.click(screen.getByRole('button', { name: '保存到 Bot' }))

    await waitFor(() => expect(screen.getByRole('status').textContent).toContain('已保存'))
    expect(getBotProfile).toHaveBeenCalledWith('bot-1')
    const call = vi.mocked(setBotProfile).mock.calls.at(-1)
    expect(call?.[0]).toBe('bot-1')
    expect(call?.[1].persona).toMatchObject({
      name: '小退（定制）',
      boundaries: ['不承诺到账时间', '不索要验证码'],
      channels: ['Telegram', '飞书', 'QQ'],
      source: 'role-after-sales',
    })
    expect(call?.[2]).toBe('hash-1')
  })

  it('写回人设读取当前清单哈希，并把角色真实字段交给命令', async () => {
    vi.mocked(getBotProfile).mockClear()
    vi.mocked(setBotProfile).mockClear()
    render(<StudioRoleLibrary onBack={() => undefined} />)

    const buttons = screen.getAllByRole('button', { name: '写回 Bot 人设' })
    const first = buttons[0]
    expect(first).toBeTruthy()
    if (!first) return
    fireEvent.click(first)
    fireEvent.click(await screen.findByRole('button', { name: '确认写回' }))

    await waitFor(() => expect(screen.getByRole('button', { name: '已写回人设' })).toBeTruthy())
    expect(getBotProfile).toHaveBeenCalledWith('bot-1')
    const call = vi.mocked(setBotProfile).mock.calls[0]
    expect(call?.[0]).toBe('bot-1')
    expect(call?.[1].persona).toMatchObject({ source: expect.any(String) })
    expect(Array.isArray(call?.[1].persona?.boundaries)).toBe(true)
    expect(call?.[2]).toBe('hash-1')
    expect(screen.getByRole('status').textContent).toContain('已写回')
  })

  it('写回人设前先确认，取消不触发 bots.json 写入', async () => {
    vi.mocked(setBotProfile).mockClear()
    render(<StudioRoleLibrary onBack={() => undefined} />)

    fireEvent.click(screen.getAllByRole('button', { name: '写回 Bot 人设' })[0]!)
    expect(await screen.findByRole('dialog', { name: '确认写回 Bot 人设' })).toBeTruthy()
    expect(vi.mocked(setBotProfile)).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: '取消' }))
    expect(screen.queryByRole('dialog', { name: '确认写回 Bot 人设' })).toBeNull()
    expect(vi.mocked(setBotProfile)).not.toHaveBeenCalled()
    expect(screen.getByRole('button', { name: '写回 Bot 人设' })).toBeTruthy()
  })

  it('切换目标 Bot 后清掉上一个目标的写回状态', async () => {
    useRunStore.setState((state) => ({
      bots: [
        ...state.bots,
        { botId: 'bot-2', name: '另一个 Bot', platform: 'local', status: 'stopped', updatedAt: 1001 },
      ],
    }))
    render(<StudioRoleLibrary onBack={() => undefined} />)

    fireEvent.click(screen.getAllByRole('button', { name: '写回 Bot 人设' })[0]!)
    fireEvent.click(await screen.findByRole('button', { name: '确认写回' }))
    await waitFor(() => expect(screen.getByRole('button', { name: '已写回人设' })).toBeTruthy())

    fireEvent.change(screen.getByLabelText('目标 Bot'), { target: { value: 'bot-2' } })

    expect(screen.getByRole('button', { name: '写回 Bot 人设' })).toBeTruthy()
    expect(screen.queryByText(/已写回「/)).toBeNull()
  })

  it('启动台角色库用运行侧口径，并把返回动作落在启动台', () => {
    render(<StudioRoleLibrary surface="hub" onBack={() => undefined} />)

    expect(screen.getByText('BOT RUNTIME · ROLE LIBRARY')).toBeTruthy()
    expect(screen.getByText(/运行侧角色卡/)).toBeTruthy()
    expect(screen.getByRole('button', { name: '返回启动台' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: '返回工坊总览' })).toBeNull()
  })
})
