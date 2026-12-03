// @vitest-environment jsdom
/**
 * 编辑器空态（`features/editor/editor-area.tsx`）。
 *
 * 空态不该只有一句说明：用户要能直接打开文件，也要能回到刚看过的文件。
 * 这两条都靠按钮真实接进 store / 回调，而不是只改文案。
 */

import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import type { FileNode } from '../../lib/ipc'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { EditorArea } from './editor-area'

const INITIAL_STORE = useWorkspaceStore.getState()

const FILES: FileNode[] = [
  { name: 'hbot.json', path: 'hbot.json', kind: 'file' },
  {
    name: 'src',
    path: 'src',
    kind: 'dir',
    children: [{ name: 'main.ts', path: 'src/main.ts', kind: 'file' }],
  },
]

beforeEach(() => {
  localStorage.clear()
  useWorkspaceStore.setState(INITIAL_STORE, true)
})

afterEach(() => {
  cleanup()
  localStorage.clear()
  useWorkspaceStore.setState(INITIAL_STORE, true)
})

describe('编辑器空态', () => {
  it('主按钮直接打开快速选择', () => {
    const onQuickOpen = vi.fn()
    useWorkspaceStore.setState({ projectRoot: '/p', files: FILES, tabs: [], activePath: null })
    render(<EditorArea onQuickOpen={onQuickOpen} />)

    fireEvent.click(screen.getByRole('button', { name: /打开文件/ }))

    expect(onQuickOpen).toHaveBeenCalledTimes(1)
  })

  it('列出当前项目的最近文件，点击后交给 openFile', () => {
    const openFile = vi.fn()
    useWorkspaceStore.setState({
      projectRoot: '/p',
      files: FILES,
      tabs: [],
      activePath: null,
      openFile,
    })
    localStorage.setItem('hbot.recentFiles:/p', JSON.stringify(['src/main.ts', 'hbot.json']))
    render(<EditorArea onQuickOpen={vi.fn()} />)

    expect(screen.getByText('最近文件')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: /src\/main\.ts/ }))

    expect(openFile).toHaveBeenCalledWith('src/main.ts')
  })
})
