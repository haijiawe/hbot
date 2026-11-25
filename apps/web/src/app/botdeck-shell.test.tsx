// @vitest-environment jsdom
/**
 * 单壳路由的可见契约：
 * - 默认落地启动台，不存在第二个编辑器壳；
 * - 顶层只显示「启动 / 开发」两个模式；
 * - 点「开发」进入工坊（空项目时给可执行的下一步），而不是把开发替换成代码编辑器。
 */

import { cleanup, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { BotDeckShell } from './botdeck-shell'
import { DEFAULT_LAYOUT } from '../lib/layout'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'

const { dispatchMock } = vi.hoisted(() => ({ dispatchMock: vi.fn() }))

vi.mock('../lib/session-persistence', () => ({
  startSessionPersistence: () => () => {},
  restoreSessionIfSameProject: async () => 'empty',
}))

vi.mock('../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/ipc')>()
  return { ...actual, dispatch: dispatchMock }
})

beforeEach(() => {
  window.history.replaceState({}, '', '/')
  dispatchMock.mockReset()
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
  })
  useRunStore.setState({
    bots: [],
    botId: '',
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
    const empty = await screen.findByLabelText('还没有打开项目')
    expect(empty.getAttribute('role')).toBe('status')
    expect(document.querySelector('.editor-area')).toBeNull()
  })

  it('点「开发」进入 Bot 工坊，不是第三个 IDE 模式', async () => {
    const user = userEvent.setup()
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

  it('模板库只读、角色库可填入 Agent，都留在开发模式内', async () => {
    const user = userEvent.setup()
    render(<BotDeckShell />)

    await user.click(screen.getByRole('tab', { name: /开发/ }))
    const sidebar = screen.getByLabelText('BotDeck 导航')
    await user.click(within(sidebar).getByRole('button', { name: /模板库/ }))
    expect(await screen.findByText('11 个模板 · 只读')).toBeTruthy()
    expect(screen.getAllByText('创建未接入').length).toBeGreaterThan(0)

    await user.click(within(sidebar).getByRole('button', { name: /角色库/ }))
    expect(await screen.findByText('6 个角色 · 可填入 Agent')).toBeTruthy()
    expect(screen.getAllByRole('button', { name: '填入 Agent 草稿' }).length).toBeGreaterThan(0)
    expect(document.querySelector('.editor-area')).toBeNull()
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
    await user.click(screen.getByRole('button', { name: /返回工坊项目/ }))
    await user.click(screen.getByRole('tab', { name: /启动/ }))

    const state = useWorkspaceStore.getState()
    expect(state.activePath).toBe('src/main.ts')
    expect(state.contents['src/main.ts']).toBe('草稿内容')
    expect(state.saved['src/main.ts']).toBe('磁盘内容')
    expect(state.tabs.find((tab) => tab.path === 'src/main.ts')?.dirty).toBe(true)
  })
})
