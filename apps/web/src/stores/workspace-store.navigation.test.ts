/**
 * 导航不变量：**跳转必须保证目标可见**（`stores/workspace-store.ts`，任务书 §3.1）。
 *
 * 首页 / 看板 / 文档是整页面，会把编辑区整块占掉。用户在首页点「打开文件」、
 * 在搜索结果上点一条命中、在调试面板点一个栈帧、在 Agent Diff 点「打开文件」，
 * 走的都是 `openFile`/`openAt` —— 如果它们只改 `activePath` 不切面，
 * 用户看到的就是"点了完全没反应"（编辑区根本没在屏幕上）。
 *
 * 这里钉住三件事：
 * 1. 整页面态跳转后 `sidebarView` 一定是 `explorer`，且文件真的打开了；
 * 2. 侧栏面（能力/渠道/会话/设置）不动视图 —— 那些面编辑区本来就在，不该被抢走；
 * 3. **打开失败不动视图**：没有目标就别把用户从他刚才那一页里踢出去。
 *
 * 另外钉住"保存后重算派生视图"：磁盘变了，清单与诊断都必须重读，
 * 否则界面还按旧 `hbot.json` 说话（坑 60：核心已热重载，Web 要跟上）。
 */

import { beforeEach, describe, expect, it, vi } from 'vitest'

const { dispatchMock } = vi.hoisted(() => ({ dispatchMock: vi.fn() }))

vi.mock('../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/ipc')>()
  return { ...actual, dispatch: dispatchMock }
})

import { isFullPageView, useWorkspaceStore } from './workspace-store'

const SOURCE = 'const a = 1'

/** 只认读盘 / 写盘 / 诊断这三类命令，别的类型直接爆：多打一条命令就该被看见。 */
function installDispatch(seen?: string[]): void {
  dispatchMock.mockImplementation(
    async (command: { type: string; path?: string | null }) => {
      const label =
        command.type === 'fs.read' ? `fs.read:${command.path ?? ''}` : command.type
      seen?.push(label)
      if (command.type === 'fs.write') return { version: 2 }
      if (command.type === 'fs.read') return { content: SOURCE, version: 1 }
      if (command.type === 'diagnostics') return []
      throw new Error(`unexpected command: ${command.type}`)
    },
  )
}

beforeEach(() => {
  dispatchMock.mockReset()
  useWorkspaceStore.setState({
    tabs: [],
    contents: {},
    saved: {},
    cursors: {},
    activePath: null,
    reveal: null,
    error: null,
    sidebarView: 'home',
    projectRoot: null,
    diagnostics: [],
    manifest: null,
    manifestError: null,
  })
})

describe('跳转必须让目标可见', () => {
  it('首页上 openAt：切回 explorer，文件打开，跳行意图发出', async () => {
    installDispatch()

    await useWorkspaceStore.getState().openAt('src/a.ts', 7)

    const state = useWorkspaceStore.getState()
    expect(state.sidebarView).toBe('explorer')
    expect(state.activePath).toBe('src/a.ts')
    expect(state.reveal).toMatchObject({ path: 'src/a.ts', line: 7 })
  })

  it('openAt 带列：reveal 记录精确列，不传列时保持旧行为', async () => {
    installDispatch()

    await useWorkspaceStore.getState().openAt('src/a.ts', 7, 12)
    expect(useWorkspaceStore.getState().reveal).toMatchObject({
      path: 'src/a.ts',
      line: 7,
      column: 12,
    })

    await useWorkspaceStore.getState().openAt('src/a.ts', 8)
    const reveal = useWorkspaceStore.getState().reveal
    expect(reveal).toMatchObject({ path: 'src/a.ts', line: 8 })
    expect(reveal).not.toHaveProperty('column')
  })

  it('看板 / 文档同样是整页面：openFile 后切回 explorer', async () => {
    for (const view of ['board', 'docs'] as const) {
      dispatchMock.mockReset()
      useWorkspaceStore.setState({ sidebarView: view, tabs: [], contents: {}, saved: {} })
      installDispatch()

      await useWorkspaceStore.getState().openFile('src/b.ts')

      expect(useWorkspaceStore.getState().sidebarView).toBe('explorer')
      expect(useWorkspaceStore.getState().activePath).toBe('src/b.ts')
    }
  })

  it('侧栏面（能力/渠道/会话/设置）不动视图：编辑区本来就在屏幕上', async () => {
    for (const view of ['capabilities', 'channels', 'conversations', 'settings'] as const) {
      dispatchMock.mockReset()
      useWorkspaceStore.setState({ sidebarView: view, tabs: [], contents: {}, saved: {} })
      installDispatch()

      await useWorkspaceStore.getState().openFile('src/c.ts')

      expect(useWorkspaceStore.getState().sidebarView).toBe(view)
      expect(useWorkspaceStore.getState().activePath).toBe('src/c.ts')
    }
  })

  it('已经在 explorer 时不重复设置视图（不产生无谓的偏好写入）', async () => {
    useWorkspaceStore.setState({ sidebarView: 'explorer' })
    installDispatch()

    await useWorkspaceStore.getState().openFile('src/d.ts')

    expect(useWorkspaceStore.getState().sidebarView).toBe('explorer')
  })

  it('打开失败不切面：还留在用户刚才那一页，并说清原因', async () => {
    useWorkspaceStore.setState({ sidebarView: 'home' })
    dispatchMock.mockRejectedValue(new Error('文件不存在'))

    await useWorkspaceStore.getState().openFile('src/missing.ts')

    const state = useWorkspaceStore.getState()
    expect(state.sidebarView).toBe('home')
    expect(state.activePath).toBeNull()
    expect(state.error).toContain('文件不存在')
  })

  it('打开失败的 openAt 也不发跳行意图', async () => {
    dispatchMock.mockRejectedValue(new Error('文件不存在'))

    await useWorkspaceStore.getState().openAt('src/missing.ts', 3)

    expect(useWorkspaceStore.getState().reveal).toBeNull()
  })

  it('isFullPageView 是这个集合的唯一判据（App.tsx 的 renderPage 也用它）', () => {
    expect(isFullPageView('home')).toBe(true)
    expect(isFullPageView('board')).toBe(true)
    expect(isFullPageView('docs')).toBe(true)
    expect(isFullPageView('explorer')).toBe(false)
    expect(isFullPageView('capabilities')).toBe(false)
    expect(isFullPageView('settings')).toBe(false)
  })
})

describe('保存后重算派生视图', () => {
  const TAB = { path: 'src/a.ts', dirty: true, version: 1 }

  function seedOneDirty(): void {
    useWorkspaceStore.setState({
      tabs: [TAB],
      contents: { 'src/a.ts': SOURCE },
      saved: { 'src/a.ts': 'old' },
      activePath: 'src/a.ts',
      projectRoot: '/proj',
    })
  }

  it('saveActive 成功后重读清单与诊断', async () => {
    seedOneDirty()
    const seen: string[] = []
    installDispatch(seen)

    await useWorkspaceStore.getState().saveActive()

    expect(seen).toEqual(['fs.write', 'fs.read:hbot.json', 'diagnostics'])
    expect(useWorkspaceStore.getState().tabs[0]?.dirty).toBe(false)
  })

  it('saveActive 失败不重算（磁盘没变，别白读一遍）', async () => {
    seedOneDirty()
    const seen: string[] = []
    dispatchMock.mockImplementation(async (command: { type: string }) => {
      seen.push(command.type)
      throw new Error('磁盘满')
    })

    await useWorkspaceStore.getState().saveActive()

    expect(seen).toEqual(['fs.write'])
    expect(useWorkspaceStore.getState().error).toContain('磁盘满')
  })

  it('saveAll 保存多个文件只重算一次（清单与诊断都是项目级的）', async () => {
    useWorkspaceStore.setState({
      tabs: [
        { path: 'src/a.ts', dirty: true, version: 1 },
        { path: 'src/b.ts', dirty: true, version: 1 },
      ],
      contents: { 'src/a.ts': SOURCE, 'src/b.ts': SOURCE },
      saved: { 'src/a.ts': 'old', 'src/b.ts': 'old' },
      activePath: 'src/a.ts',
      projectRoot: '/proj',
    })
    const seen: string[] = []
    installDispatch(seen)

    await useWorkspaceStore.getState().saveAll()

    expect(seen).toEqual(['fs.write', 'fs.write', 'fs.read:hbot.json', 'diagnostics'])
  })

  it('没有脏标签时 saveAll 什么也不做', async () => {
    useWorkspaceStore.setState({ tabs: [{ path: 'src/a.ts', dirty: false, version: 1 }] })
    const seen: string[] = []
    installDispatch(seen)

    await useWorkspaceStore.getState().saveAll()

    expect(seen).toEqual([])
  })
})

describe('项目身份', () => {
  beforeEach(() => {
    useWorkspaceStore.setState({ projectRoot: null, rootName: 'hbot-project' })
  })

  it('打开 Windows 项目后，显示名取根目录最后一段而不是初始 hbot-project', () => {
    useWorkspaceStore.getState().setProjectRoot('\\\\?\\E:\\GitHub\\我的项目\\hbot-master\\examples\\chat')
    expect(useWorkspaceStore.getState().rootName).toBe('chat')
    expect(useWorkspaceStore.getState().projectRoot).toContain('examples\\chat')
  })

  it('POSIX 项目根同样取最后一段', () => {
    useWorkspaceStore.getState().setProjectRoot('/home/user/bots/support')
    expect(useWorkspaceStore.getState().rootName).toBe('support')
  })

  it('mock:// 项目保持显示名，不把演示项目叫 project', () => {
    useWorkspaceStore.getState().setProjectRoot('mock://project')
    expect(useWorkspaceStore.getState().rootName).toBe('hbot-project')
  })
})
