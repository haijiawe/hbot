// @vitest-environment jsdom
/**
 * 「打开项目…」/「新建项目…」的完整交互路径：
 * 命令面板 → `projectDialog` 状态 → 对话框 → `lib/project-actions.ts` →
 * `switchProject` 门闩 → `dispatch` → store。
 *
 * 刻意**不 mock `project-actions`**：这条链上最容易断的正是中间那几跳的接线
 * （store 里的 `projectDialog` 谁写谁读、门闩有没有被绕开、成功后有没有清标签），
 * 只 mock 最外层的 `lib/ipc`（wire 协议已在 `ipc-tauri.project-open.test.ts` 里钉住）。
 */

import { act, cleanup, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Command, FileNode } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { createMemoryJournalStore } from '../../lib/session-journal'
import { startSessionPersistence, stopSessionPersistence } from '../../lib/session-persistence'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { CommandPalette } from './command-palette'
import { ProjectDialog } from './project-dialog'

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  const tree: FileNode[] = [
    { name: 'hbot.json', path: 'hbot.json', kind: 'file' },
    { name: 'src', path: 'src', kind: 'dir', children: [{ name: 'main.ts', path: 'src/main.ts', kind: 'file' }] },
  ]
  const stub = vi.fn(async (command: Command) => {
    switch (command.type) {
      case 'project.open':
        return { path: command.path.replace(/\\/g, '/') }
      case 'project.create':
        return { path: command.path.replace(/\\/g, '/'), name: command.name, entry: 'src/main.ts' }
      case 'project.connect_remote':
        return { path: `remote://${command.url.trim()}` }
      case 'dir.list': {
        // 一层假目录：`C:/work` 下有演示项目，演示项目下有 src。
        if (command.path === null) {
          return { path: '', parent: null, entries: [{ name: 'C:/work', path: 'C:/work', isDir: true }] }
        }
        if (command.path === 'C:/work') {
          return {
            path: 'C:/work',
            parent: null,
            entries: [{ name: 'demo', path: 'C:/work/demo', isDir: true }],
          }
        }
        return { path: command.path, parent: 'C:/work', entries: [] }
      }
      case 'workspace.tree':
        return tree
      default:
        return null
    }
  })
  return { ...actual, dispatch: stub }
})

function commandsOf<T extends Command['type']>(type: T): Record<string, unknown>[] {
  return vi
    .mocked(dispatch)
    .mock.calls.map(([command]) => command)
    .filter((command) => command.type === type)
    .map(({ type: _type, ...rest }) => rest)
}

/** 与单壳相同的组合：面板 + 对话框同时挂载，靠 store 里的状态切换。 */
function renderShell() {
  const onClose = vi.fn()
  const onNotice = vi.fn()
  render(
    <>
      <CommandPalette mode="commands" onClose={onClose} onNotice={onNotice} />
      <ProjectDialog onNotice={onNotice} />
    </>,
  )
  return { onClose, onNotice }
}

beforeEach(() => {
  useWorkspaceStore.setState({
    projectRoot: null,
    files: [],
    treeLoaded: false,
    contents: {},
    saved: {},
    tabs: [],
    activePath: null,
    reveal: null,
    error: null,
    diagnostics: [],
    projectDialog: null,
  })
  vi.mocked(dispatch).mockClear()
  startSessionPersistence({ store: createMemoryJournalStore() })
})

afterEach(() => {
  stopSessionPersistence()
  cleanup()
})

describe('命令面板 → 项目对话框', () => {
  it('「打开项目…」弹对话框，粘贴路径后 store 真的切到新项目', async () => {
    const user = userEvent.setup()
    const { onClose, onNotice } = renderShell()

    await user.type(screen.getByLabelText('输入命令'), '项目')
    await user.keyboard('{Enter}')

    // 面板关掉、对话框起来（面板只负责发起，渲染在 App 层）。
    expect(onClose).toHaveBeenCalledTimes(1)
    expect(screen.getByRole('dialog', { name: '打开项目' })).toBeTruthy()

    await user.type(screen.getByLabelText('项目路径'), 'C:\\work\\demo')
    await user.click(screen.getByRole('button', { name: '打开' }))

    await waitFor(() => expect(useWorkspaceStore.getState().projectRoot).toBe('C:/work/demo'))
    const state = useWorkspaceStore.getState()
    expect(state.projectDialog).toBeNull()
    expect(state.tabs).toEqual([])
    expect(state.treeLoaded).toBe(true)
    expect(commandsOf('project.open')).toEqual([{ path: 'C:\\work\\demo' }])
    expect(onNotice).toHaveBeenCalledWith('已打开项目：C:/work/demo')
    expect(screen.queryByRole('dialog', { name: '打开项目' })).toBeNull()
  })

  it('「新建项目…」弹的对话框多一个名称输入框，创建后带 path+name 发命令', async () => {
    const user = userEvent.setup()
    const { onNotice } = renderShell()

    await user.type(screen.getByLabelText('输入命令'), '项目')
    await user.keyboard('{ArrowDown}{Enter}')

    expect(screen.getByRole('dialog', { name: '新建项目' })).toBeTruthy()
    // 打开模式的对话框没有名称框 —— 这也是"两条命令真的走两个模式"的证据。
    expect(screen.queryByLabelText('项目名称')).not.toBeNull()

    await user.type(screen.getByLabelText('项目路径'), 'C:\\work\\new-bot')
    await user.type(screen.getByLabelText('项目名称'), 'new-bot')
    await user.click(screen.getByRole('button', { name: '创建' }))

    await waitFor(() => expect(useWorkspaceStore.getState().projectRoot).toBe('C:/work/new-bot'))
    expect(commandsOf('project.create')).toEqual([{ path: 'C:\\work\\new-bot', name: 'new-bot' }])
    expect(onNotice).toHaveBeenCalledWith('已新建项目：C:/work/new-bot')
  })

  it('「连接远程 runtime…」只收地址 + token，成功后 active 是 remote:// 连接键', async () => {
    const user = userEvent.setup()
    const { onNotice } = renderShell()

    await user.type(screen.getByLabelText('输入命令'), '远程')
    await user.keyboard('{Enter}')

    expect(screen.getByRole('dialog', { name: '连接远程 runtime' })).toBeTruthy()
    // 远程模式没有本地路径/名称/模板，避免用户以为还能在本地建目录。
    expect(screen.queryByLabelText('项目路径')).toBeNull()
    expect(screen.queryByLabelText('项目名称')).toBeNull()

    await user.type(screen.getByLabelText('Runtime 地址'), 'wss://bot.example.com/ws')
    await user.type(screen.getByLabelText('Runtime Token'), 'secret-token')
    await user.click(screen.getByRole('button', { name: '连接' }))

    await waitFor(() =>
      expect(useWorkspaceStore.getState().projectRoot).toBe('remote://wss://bot.example.com/ws'),
    )
    expect(commandsOf('project.connect_remote')).toEqual([
      { url: 'wss://bot.example.com/ws', token: 'secret-token' },
    ])
    expect(onNotice).toHaveBeenCalledWith('已连接远程 runtime：wss://bot.example.com/ws')
  })

  it('远程地址或 token 为空就地报错，不发命令', async () => {
    const user = userEvent.setup()
    renderShell()
    act(() => useWorkspaceStore.setState({ projectDialog: 'remote' }))

    await user.click(screen.getByRole('button', { name: '连接' }))
    expect(screen.getByRole('alert').textContent).toContain('请填写远程 runtime 地址')

    await user.type(screen.getByLabelText('Runtime 地址'), 'wss://bot.example.com/ws')
    await user.click(screen.getByRole('button', { name: '连接' }))
    expect(screen.getByRole('alert').textContent).toContain('请填写远程 runtime 的 token')
    expect(commandsOf('project.connect_remote')).toEqual([])
  })

  it('路径为空就地报错、对话框留在原地、一个命令都不发', async () => {
    const user = userEvent.setup()
    const { onNotice } = renderShell()

    await user.type(screen.getByLabelText('输入命令'), '打开项目')
    await user.keyboard('{Enter}')
    await user.click(screen.getByRole('button', { name: '打开' }))

    expect(screen.getByRole('alert').textContent).toContain('请粘贴项目绝对路径')
    expect(useWorkspaceStore.getState().projectDialog).toBe('open')
    expect(commandsOf('project.open')).toEqual([])
    expect(onNotice).not.toHaveBeenCalled()
  })

  it('取消按钮关掉对话框（不开项目、不报错）', async () => {
    const user = userEvent.setup()
    renderShell()

    await user.type(screen.getByLabelText('输入命令'), '打开项目')
    await user.keyboard('{Enter}')
    await user.click(screen.getByRole('button', { name: '取消' }))

    expect(useWorkspaceStore.getState().projectDialog).toBeNull()
    expect(screen.queryByRole('dialog', { name: '打开项目' })).toBeNull()
    expect(commandsOf('project.open')).toEqual([])
  })

  it('「浏览…」展开目录列表，逐层进到演示项目后「选择此目录」把路径填上', async () => {
    const user = userEvent.setup()
    renderShell()

    act(() => useWorkspaceStore.setState({ projectDialog: 'open' }))

    await user.click(screen.getByRole('button', { name: '浏览…' }))
    // 起点列表：核心给家目录 / 当前工作目录，这里 mock 成一条 `C:/work`。
    const start = await screen.findByRole('button', { name: 'C:/work' })
    await user.click(start)

    // 进入 `C:/work` 之后才有的「上一级」是真能用的（此时 parent 为 null 才禁用）。
    await user.click(await screen.findByRole('button', { name: 'demo' }))

    await user.click(screen.getByRole('button', { name: '选择此目录' }))

    const pathInput = screen.getByLabelText('项目路径') as HTMLInputElement
    expect(pathInput.value).toBe('C:/work/demo')
    // 选完自动收起，路径留在输入框里等用户点「打开」。
    expect(screen.queryByRole('group', { name: '选择目录' })).toBeNull()
    expect(commandsOf('project.open')).toEqual([])
  })

  it('Esc 在浏览器展开时只收起它，对话框与已填路径都还在', async () => {
    const user = userEvent.setup()
    renderShell()

    act(() => useWorkspaceStore.setState({ projectDialog: 'open' }))
    await user.type(screen.getByLabelText('项目路径'), 'C:\\work\\typed')
    await user.click(screen.getByRole('button', { name: '浏览…' }))
    await screen.findByRole('button', { name: 'C:/work' })

    await user.keyboard('{Escape}')

    expect(screen.queryByRole('group', { name: '选择目录' })).toBeNull()
    expect(screen.getByRole('dialog', { name: '打开项目' })).toBeTruthy()
    expect((screen.getByLabelText('项目路径') as HTMLInputElement).value).toBe('C:\\work\\typed')

    // 再按一次才关对话框。
    await user.keyboard('{Escape}')
    expect(useWorkspaceStore.getState().projectDialog).toBeNull()
  })
})
describe('项目对话框：焦点陷阱（批次 8 ④）', () => {
  /** 只挂对话框、不挂命令面板：焦点测试关心的是对话框自己的键盘行为。 */
  function renderDialog() {
    const onNotice = vi.fn()
    render(<ProjectDialog onNotice={onNotice} />)
    return { onNotice }
  }

  it('打开时焦点进项目路径输入框；Tab / Shift+Tab 在对话框内循环', async () => {
    const user = userEvent.setup()
    renderDialog()

    act(() => useWorkspaceStore.setState({ projectDialog: 'open' }))

    const pathInput = screen.getByLabelText('项目路径')
    expect(document.activeElement).toBe(pathInput)

    // 打开模式下四个可聚焦控件：路径框 → 浏览… → 取消 → 打开 → 回到路径框。
    await user.tab()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: '浏览…' }))
    await user.tab()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: '取消' }))
    await user.tab()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: '打开' }))
    await user.tab()
    expect(document.activeElement).toBe(pathInput)

    // 反向：从第一个 Shift+Tab 去最后一个，不跑到对话框外面的 body 上。
    await user.keyboard('{Shift>}{Tab}{/Shift}')
    expect(document.activeElement).toBe(screen.getByRole('button', { name: '打开' }))
  })

  it('Esc 关闭对话框，并把焦点还给打开它的元素', async () => {
    const user = userEvent.setup()
    const opener = document.createElement('button')
    opener.type = 'button'
    opener.textContent = '打开项目的入口'
    document.body.append(opener)
    opener.focus()

    renderDialog()
    act(() => useWorkspaceStore.setState({ projectDialog: 'open' }))
    expect(document.activeElement).toBe(screen.getByLabelText('项目路径'))

    await user.keyboard('{Escape}')

    expect(useWorkspaceStore.getState().projectDialog).toBeNull()
    expect(screen.queryByRole('dialog', { name: '打开项目' })).toBeNull()
    expect(document.activeElement).toBe(opener)
    expect(commandsOf('project.open')).toEqual([])
  })

  it('Tab 不会把焦点送出对话框（外面还有一个按钮也不会被走到）', async () => {
    const user = userEvent.setup()
    const outside = document.createElement('button')
    outside.type = 'button'
    outside.textContent = '对话框外'
    document.body.append(outside)

    renderDialog()
    act(() => useWorkspaceStore.setState({ projectDialog: 'create' }))

    // 新建模式七个控件（路径、浏览…、名称、模板、preset、取消、创建）：连按 10 次 Tab，焦点必须一直在这七个里。
    const inside = new Set<Element>([
      screen.getByLabelText('项目路径'),
      screen.getByRole('button', { name: '浏览…' }),
      screen.getByLabelText('项目名称'),
      screen.getByLabelText('起始模板'),
      screen.getByLabelText('Bot 类型 preset'),
      screen.getByRole('button', { name: '取消' }),
      screen.getByRole('button', { name: '创建' }),
    ])
    for (let index = 0; index < 10; index += 1) {
      await user.tab()
      if (document.activeElement === null) throw new Error('焦点落到 null')
      expect(inside.has(document.activeElement)).toBe(true)
    }
    expect(document.activeElement).not.toBe(outside)
  })
})
