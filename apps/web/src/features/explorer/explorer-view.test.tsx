/** Explorer 的三个写操作：新建、重命名、删除（回收站/永久）。 */
// @vitest-environment jsdom

import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { FileNode } from '../../lib/ipc'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { ExplorerView } from './explorer-view'

const fileApi = vi.hoisted(() => ({
  createFile: vi.fn(),
  renameFile: vi.fn(),
  deleteFile: vi.fn(),
}))

vi.mock('../../lib/file-api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/file-api')>()
  return { ...actual, ...fileApi }
})

const TREE: FileNode[] = [
  {
    name: 'src',
    path: 'src',
    kind: 'dir',
    children: [{ name: 'main.ts', path: 'src/main.ts', kind: 'file' }],
  },
]

const loadTree = vi.fn(async () => {})
const openFile = vi.fn(async () => {})
const closeTab = vi.fn()
const renameTab = vi.fn()

beforeEach(() => {
  vi.clearAllMocks()
  useWorkspaceStore.setState({
    files: TREE,
    treeLoaded: true,
    rootName: 'demo',
    activePath: 'src/main.ts',
    tabs: [{ path: 'src/main.ts', dirty: false, version: 0 }],
    loadTree,
    openFile,
    closeTab,
    renameTab,
  })
})

afterEach(() => {
  cleanup()
})

describe('ExplorerView 写操作', () => {
  it('新建文件：默认落在当前文件目录，成功后才刷新树并打开新文件', async () => {
    fileApi.createFile.mockResolvedValue({ path: 'src/new.ts', content: '', version: 1 })
    const user = userEvent.setup()
    render(<ExplorerView />)

    await user.click(screen.getByRole('button', { name: '新建文件' }))
    const input = screen.getByRole('textbox') as HTMLInputElement
    expect(input.value).toBe('src/')
    await user.clear(input)
    await user.type(input, 'src/new.ts')
    await user.click(screen.getByRole('button', { name: '确定' }))

    expect(fileApi.createFile).toHaveBeenCalledWith('src/new.ts')
    expect(loadTree).toHaveBeenCalledOnce()
    expect(openFile).toHaveBeenCalledWith('src/new.ts')
  })

  it('重命名：先校验目标标签冲突，成功后同步标签，不重新读盘', async () => {
    fileApi.renameFile.mockResolvedValue(undefined)
    const user = userEvent.setup()
    render(<ExplorerView />)

    await user.click(screen.getByRole('button', { name: '打开文件 src/main.ts' }))
    await user.click(screen.getByRole('button', { name: '重命名文件' }))
    const input = screen.getByRole('textbox')
    await user.clear(input)
    await user.type(input, 'src/next.ts')
    await user.click(screen.getByRole('button', { name: '确定' }))

    expect(fileApi.renameFile).toHaveBeenCalledWith('src/main.ts', 'src/next.ts')
    expect(renameTab).toHaveBeenCalledWith('src/main.ts', 'src/next.ts')
    expect(loadTree).toHaveBeenCalledOnce()
  })

  it('删除默认只发 toTrash=true，成功后关闭标签并刷新树', async () => {
    fileApi.deleteFile.mockResolvedValue(undefined)
    const user = userEvent.setup()
    render(<ExplorerView />)

    await user.click(screen.getByRole('button', { name: '打开文件 src/main.ts' }))
    await user.click(screen.getByRole('button', { name: '删除文件' }))
    expect(screen.getByRole('dialog', { name: '删除文件' })).toBeTruthy()
    await user.click(screen.getByRole('button', { name: '移入回收站' }))

    expect(fileApi.deleteFile).toHaveBeenCalledWith('src/main.ts', false)
    expect(closeTab).toHaveBeenCalledWith('src/main.ts')
    expect(loadTree).toHaveBeenCalledOnce()
  })

  it('永久删除需要二次确认，确认后才发 toTrash=false', async () => {
    fileApi.deleteFile.mockResolvedValue(undefined)
    const user = userEvent.setup()
    render(<ExplorerView />)

    await user.click(screen.getByRole('button', { name: '打开文件 src/main.ts' }))
    await user.click(screen.getByRole('button', { name: '删除文件' }))
    await user.click(screen.getByRole('button', { name: '永久删除' }))
    expect(fileApi.deleteFile).not.toHaveBeenCalled()

    await user.click(screen.getByRole('button', { name: '确认永久删除' }))
    expect(fileApi.deleteFile).toHaveBeenCalledWith('src/main.ts', true)
    expect(closeTab).toHaveBeenCalledWith('src/main.ts')
    expect(loadTree).toHaveBeenCalledOnce()
  })
})
