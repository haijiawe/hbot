// @vitest-environment jsdom
/**
 * 单壳路由的可见契约：
 * - 默认落地启动台，不存在第二个编辑器壳；
 * - 顶层只显示「启动 / 开发」两个模式；
 * - 点「开发」进入工坊（空项目时给可执行的下一步），而不是把开发替换成代码编辑器。
 */

import { cleanup, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import axe from 'axe-core'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { BotDeckShell } from './botdeck-shell'
import { DEFAULT_LAYOUT } from '../lib/layout'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'

const { dispatchMock, openProjectMock, recentProjectsMock } = vi.hoisted(() => ({
  dispatchMock: vi.fn(),
  openProjectMock: vi.fn(async () => {}),
  recentProjectsMock: vi.fn(() => [] as { path: string; name: string; at: number }[]),
}))

vi.mock('../lib/project-actions', () => ({ openProject: openProjectMock }))
vi.mock('../lib/recent-projects', () => ({ readRecentProjects: recentProjectsMock }))

vi.mock('../lib/session-persistence', () => ({
  startSessionPersistence: () => () => {},
  restoreSessionIfSameProject: async () => 'empty',
}))

vi.mock('../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/ipc')>()
  return { ...actual, dispatch: dispatchMock }
})

beforeEach(() => {
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1440 })
  window.history.replaceState({}, '', '/')
  dispatchMock.mockReset()
  openProjectMock.mockClear()
  recentProjectsMock.mockReset()
  recentProjectsMock.mockReturnValue([])
  dispatchMock.mockImplementation(async (command: { type: string }) => {
    if (command.type === 'workspace.tree') return []
    if (command.type === 'bot.list') {
      return [{ botId: 'bot-1', name: '演示 Bot', platform: 'local', status: 'stopped', updatedAt: 1 }]
    }
    if (command.type === 'logs.tail') return []
    return null
  })
  useWorkspaceStore.setState({
    projectRoot: null,
    projectDialog: null,
    files: [],
    treeLoaded: false,
    tabs: [],
    contents: {},
    saved: {},
    cursors: {},
    activePath: null,
    error: null,
    diagnostics: [],
    layout: DEFAULT_LAYOUT,
    autoReopenLastProject: false,
  })
  useRunStore.setState({
    bots: [],
    botId: '',
    inspectionNotice: null,
    status: 'stopped',
    logs: [],
    busy: false,
    error: null,
    hydrated: false,
    live: false,
  })
})

afterEach(cleanup)

describe('BotDeckShell：启动 / 开发', () => {
  it('默认在启动台；没有项目时给空态，不挂载编辑器', async () => {
    render(<BotDeckShell />)

    const start = screen.getByRole('tab', { name: /启动/ })
    const dev = screen.getByRole('tab', { name: /开发/ })
    expect(start.getAttribute('aria-selected')).toBe('true')
    expect(dev.getAttribute('aria-selected')).toBe('false')
    // 启动台是 lazy chunk；覆盖率插桩 + 107 个测试文件并发时，首次 import 会明显慢于普通跑测。
    const empty = await screen.findByLabelText('还没有打开项目', {}, { timeout: 8000 })
    expect(empty.getAttribute('role')).toBe('status')
    expect(document.querySelector('.editor-area')).toBeNull()
  })

  it('巡检自动恢复事件在任意页面都能从状态栏看到', async () => {
    useRunStore.setState({
      inspectionNotice: {
        id: 1,
        botId: 'bot-1',
        botName: '演示 Bot',
        attempt: 2,
        outcome: 'started',
        error: null,
        at: 1_700_000_000_000,
      },
    })
    render(<BotDeckShell />)

    const notice = await screen.findByText(/巡检自动恢复：演示 Bot 第 2 次已拉起/)
    expect(notice.className).toContain('bd-statusbar__notice')
  })

  it('点「开发」进入 Bot 工坊，不是第三个 IDE 模式', async () => {    const user = userEvent.setup()
    render(<BotDeckShell />)

    await user.click(screen.getByRole('tab', { name: /开发/ }))
    expect(screen.getByRole('tab', { name: /开发/ }).getAttribute('aria-selected')).toBe('true')
    expect(await screen.findByText('从一句话，到一个能跑的 Bot。')).toBeTruthy()
    expect(document.querySelector('.editor-area')).toBeNull()
  })

  it('打开项目后重播种 bot 列表，并显示项目目录名而不是初始 hbot-project', async () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    render(<BotDeckShell />)

    await waitFor(() => expect(useRunStore.getState().bots).toHaveLength(1))
    expect(useWorkspaceStore.getState().projectRoot).toBe('C:/work/demo')
    expect(screen.getAllByText(/demo/).length).toBeGreaterThan(0)
  })

  it('模板库可创建、角色库可写回人设，都留在开发模式内', async () => {
    const user = userEvent.setup()
    render(<BotDeckShell />)

    await user.click(screen.getByRole('tab', { name: /开发/ }))
    const sidebar = screen.getByLabelText('BotDeck 导航')
    await user.click(within(sidebar).getByRole('button', { name: /模板库/ }))
    expect(await screen.findByText('11 个模板 · 可创建', {}, { timeout: 5000 })).toBeTruthy()
    expect(screen.getAllByText('从模板创建').length).toBeGreaterThan(0)
    expect(screen.getAllByRole('button', { name: /^从模板创建：/ })).toHaveLength(11)

    await user.click(within(sidebar).getByRole('button', { name: /角色库/ }))
    expect(await screen.findByText('6 个角色 · 可写回人设', {}, { timeout: 5000 })).toBeTruthy()
    expect(document.querySelector('.bd-page--roles')?.getAttribute('data-surface')).toBe('studio')
    expect(screen.getAllByRole('button', { name: '填入 Agent 草稿' }).length).toBeGreaterThan(0)
    expect(document.querySelector('.editor-area')).toBeNull()
  })

  it('工坊项目工作面入口直接落到对应 surface，并保留当前项', async () => {
    useWorkspaceStore.setState({ projectRoot: 'C:/work/demo', rootName: 'demo' })
    const user = userEvent.setup()
    render(<BotDeckShell />)

    await user.click(screen.getByRole('tab', { name: /开发/ }))
    const sidebar = screen.getByLabelText('BotDeck 导航')
    const targets = [
      ['蓝图', 'blueprint'],
      ['能力', 'capability'],
      ['工程', 'engineering'],
      ['评测', 'evaluation'],
      ['发布', 'release'],
      ['观测', 'observe'],
      ['会话覆盖', 'conversations'],
    ] as const

    for (const [label, surface] of targets) {
      await user.click(within(sidebar).getByRole('button', { name: label }))
      await waitFor(() => expect(window.location.search).toContain(`surface=${surface}`))
      expect(within(sidebar).getByRole('button', { name: label }).getAttribute('aria-current')).toBe('page')
    }
  })

  it('启动 / 开发切换不重置当前文件和未保存缓冲区', async () => {
    useWorkspaceStore.setState({
      projectRoot: 'C:/work/demo',
      rootName: 'demo',
      tabs: [{ path: 'src/main.ts', dirty: true, version: 1 }],
      activePath: 'src/main.ts',
      contents: { 'src/main.ts': '草稿内容' },
      saved: { 'src/main.ts': '磁盘内容' },
    })
    const user = userEvent.setup()
    render(<BotDeckShell />)

    await user.click(screen.getByRole('tab', { name: /开发/ }))
    await user.click(screen.getByRole('button', { name: /代码编辑子工作区/ }))
    expect(screen.getByRole('button', { name: '保存' }).hasAttribute('disabled')).toBe(false)
    await user.click(screen.getByRole('button', { name: /返回 Bot 工作面/ }))
    await user.click(screen.getByRole('tab', { name: /启动/ }))

    const state = useWorkspaceStore.getState()
    expect(state.activePath).toBe('src/main.ts')
    expect(state.contents['src/main.ts']).toBe('草稿内容')
    expect(state.saved['src/main.ts']).toBe('磁盘内容')
    expect(state.tabs.find((tab) => tab.path === 'src/main.ts')?.dirty).toBe(true)
  })

  it('390 窄屏默认收抽屉，菜单打开、遮罩关闭；主区不被侧栏挤掉', async () => {
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 390 })
    const user = userEvent.setup()
    render(<BotDeckShell />)

    expect(screen.queryByLabelText('BotDeck 导航')).toBeNull()
    expect(document.querySelector('.bd-shell')?.getAttribute('data-compact')).toBe('on')

    await user.click(screen.getByLabelText('打开导航抽屉'))
    expect(screen.getByLabelText('BotDeck 导航').getAttribute('data-overlay')).toBe('on')
    expect(screen.getByLabelText('关闭导航抽屉')).toBeTruthy()

    await user.click(screen.getByLabelText('关闭导航抽屉'))
    expect(screen.queryByLabelText('BotDeck 导航')).toBeNull()

    // 窄屏里点导航项要顺手收起抽屉，不能让它盖着刚打开的目标页。
    await user.click(screen.getByLabelText('打开导航抽屉'))
    await user.click(within(screen.getByLabelText('BotDeck 导航')).getByRole('button', { name: /巡检告警/ }))
    expect(screen.queryByLabelText('BotDeck 导航')).toBeNull()
  })

  it('390 下折叠侧栏的桌面偏好不妨碍抽屉：打开有宽度，关闭不改偏好', async () => {
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 390 })
    useWorkspaceStore.setState({ layout: { ...DEFAULT_LAYOUT, sidebarCollapsed: true } })
    const user = userEvent.setup()
    render(<BotDeckShell />)

    await user.click(screen.getByLabelText('打开导航抽屉'))
    expect(screen.getByLabelText('BotDeck 导航').getAttribute('data-overlay')).toBe('on')
    expect(useWorkspaceStore.getState().layout.sidebarWidth).toBeGreaterThan(0)

    await user.click(screen.getByLabelText('关闭导航抽屉'))
    expect(screen.queryByLabelText('BotDeck 导航')).toBeNull()
    expect(useWorkspaceStore.getState().layout.sidebarCollapsed).toBe(true)
  })

  it('390 窄屏 Agent 是底部浮层：能打开、能发消息，遮罩 / Esc 都能收起', async () => {
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 390 })
    const user = userEvent.setup()
    render(<BotDeckShell />)

    expect(screen.queryByLabelText('Agent 栏')).toBeNull()
    await user.click(screen.getByLabelText('打开 Agent 面板'))
    const agent = screen.getByRole('dialog', { name: 'Agent 栏' })
    expect(agent.className).toContain('bd-agent--sheet')
    expect(within(agent).getByLabelText('给 Agent 的消息')).toBeTruthy()
    expect(screen.getByLabelText('关闭 Agent 面板')).toBeTruthy()

    await user.click(screen.getByLabelText('关闭 Agent 面板'))
    expect(screen.queryByLabelText('Agent 栏')).toBeNull()

    await user.click(screen.getByLabelText('打开 Agent 面板'))
    await user.keyboard('{Escape}')
    expect(screen.queryByLabelText('Agent 栏')).toBeNull()
  })

  it('默认不自动打开最近项目：启动台就是启动台', async () => {
    recentProjectsMock.mockReturnValue([{ path: 'C:/work/last', name: 'last', at: 1 }])
    render(<BotDeckShell />)

    await waitFor(() => expect(screen.getByLabelText('还没有打开项目')).toBeTruthy())
    expect(openProjectMock).not.toHaveBeenCalled()
  })

  it('显式打开偏好后只尝试一次最近项目；成功后留下项目根', async () => {
    recentProjectsMock.mockReturnValue([{ path: 'C:/work/last', name: 'last', at: 1 }])
    useWorkspaceStore.setState({ autoReopenLastProject: true })
    openProjectMock.mockImplementation(async () => {
      useWorkspaceStore.setState({ projectRoot: 'C:/work/last', rootName: 'last' })
    })
    render(<BotDeckShell />)

    await waitFor(() => expect(openProjectMock).toHaveBeenCalledTimes(1))
    expect(openProjectMock).toHaveBeenCalledWith('C:/work/last')
    expect(useWorkspaceStore.getState().projectRoot).toBe('C:/work/last')
  })

  it('启动台没有 axe 严重 / 致命可访问性问题', async () => {
    render(<BotDeckShell />)
    await screen.findByLabelText('还没有打开项目', {}, { timeout: 3000 })

    // jsdom 没有布局，color-contrast 无法计算；颜色对比由 Playwright 视觉基线覆盖。
    const report = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    })
    const blocking = report.violations.filter(
      (violation) => violation.impact === 'critical' || violation.impact === 'serious',
    )
    expect(blocking).toEqual([])
  })
})
