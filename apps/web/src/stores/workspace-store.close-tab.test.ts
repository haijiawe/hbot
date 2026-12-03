import { beforeEach, describe, expect, it, vi } from 'vitest'

const { dispatchMock } = vi.hoisted(() => ({ dispatchMock: vi.fn() }))

vi.mock('../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/ipc')>()
  return { ...actual, dispatch: dispatchMock }
})

import { useWorkspaceStore } from './workspace-store'

function resetStore(): void {
  useWorkspaceStore.setState({
    tabs: [],
    contents: {},
    saved: {},
    cursors: {},
    activePath: null,
    closedTabs: [],
    error: null,
  })
}

function openTabs(): void {
  useWorkspaceStore.setState({
    tabs: [
      { path: 'a.ts', dirty: false, version: 1 },
      { path: 'b.ts', dirty: true, version: 2 },
    ],
    contents: { 'a.ts': 'a', 'b.ts': 'b edited' },
    saved: { 'a.ts': 'a', 'b.ts': 'b' },
    cursors: { 'a.ts': { line: 3, column: 1 }, 'b.ts': { line: 1, column: 1 } },
    activePath: 'b.ts',
  })
}

describe('关闭标签与撤销关闭', () => {
  beforeEach(() => {
    dispatchMock.mockReset()
    resetStore()
  })

  it('关闭标签记下现场；重开脏标签保留未保存内容，并把 saved 对齐当前磁盘', async () => {
    openTabs()
    dispatchMock.mockResolvedValue({ content: 'b changed on disk', version: 9 })

    useWorkspaceStore.getState().closeTab('b.ts')
    expect(useWorkspaceStore.getState().closedTabs).toHaveLength(1)
    expect(useWorkspaceStore.getState().activePath).toBe('a.ts')

    await useWorkspaceStore.getState().reopenClosedTab()

    const state = useWorkspaceStore.getState()
    expect(state.tabs.map((tab) => tab.path)).toEqual(['a.ts', 'b.ts'])
    expect(state.activePath).toBe('b.ts')
    expect(state.contents['b.ts']).toBe('b edited')
    expect(state.saved['b.ts']).toBe('b changed on disk')
    expect(state.tabs[1]).toMatchObject({ path: 'b.ts', dirty: true, version: 9 })
    expect(state.cursors['b.ts']).toEqual({ line: 1, column: 1 })
    expect(state.closedTabs).toHaveLength(0)
  })

  it('重开干净标签以磁盘为准，不把关闭前的旧文本带回来', async () => {
    useWorkspaceStore.setState({
      tabs: [{ path: 'a.ts', dirty: false, version: 1 }],
      contents: { 'a.ts': 'old' },
      saved: { 'a.ts': 'old' },
      activePath: 'a.ts',
    })
    dispatchMock.mockResolvedValue({ content: 'new from disk', version: 4 })

    useWorkspaceStore.getState().closeTab('a.ts')
    await useWorkspaceStore.getState().reopenClosedTab()

    const state = useWorkspaceStore.getState()
    expect(state.contents['a.ts']).toBe('new from disk')
    expect(state.tabs[0]).toMatchObject({ path: 'a.ts', dirty: false, version: 4 })
  })

  it('磁盘文件已删除时仍恢复未保存缓冲区，并给出明确错误', async () => {
    useWorkspaceStore.setState({
      tabs: [{ path: 'a.ts', dirty: true, version: 1 }],
      contents: { 'a.ts': 'unsaved' },
      saved: { 'a.ts': 'saved' },
      activePath: 'a.ts',
    })
    dispatchMock.mockRejectedValue(new Error('not found'))

    useWorkspaceStore.getState().closeTab('a.ts')
    await useWorkspaceStore.getState().reopenClosedTab()

    const state = useWorkspaceStore.getState()
    expect(state.contents['a.ts']).toBe('unsaved')
    expect(state.tabs[0]).toMatchObject({ path: 'a.ts', dirty: true })
    expect(state.error).toContain('磁盘上的文件已不存在')
  })

  it('cycleTab 在标签间循环，没有活动标签时从首/尾开始', () => {
    openTabs()
    useWorkspaceStore.getState().cycleTab(1)
    expect(useWorkspaceStore.getState().activePath).toBe('a.ts')
    useWorkspaceStore.getState().cycleTab(1)
    expect(useWorkspaceStore.getState().activePath).toBe('b.ts')
    useWorkspaceStore.getState().cycleTab(-1)
    expect(useWorkspaceStore.getState().activePath).toBe('a.ts')

    useWorkspaceStore.setState({ activePath: null })
    useWorkspaceStore.getState().cycleTab(-1)
    expect(useWorkspaceStore.getState().activePath).toBe('b.ts')
  })
})
