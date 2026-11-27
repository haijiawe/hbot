// @vitest-environment jsdom
/**
 * 单壳挂载即恢复：模拟“关掉应用再打开”。
 *
 * `session-journal.test.ts` 验的是恢复函数本身；这里验的是 `BotDeckShell` 的
 * `useEffect` 真的把它接上了——没有这条，函数再对也不会在启动时跑。
 */

import { cleanup, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { BotDeckShell } from './botdeck-shell'
import { DEFAULT_LAYOUT } from '../lib/layout'
import { createMemoryJournalStore, type SessionSnapshot } from '../lib/session-journal'
import { stopSessionPersistence } from '../lib/session-persistence'
import { useWorkspaceStore } from '../stores/workspace-store'

const { dispatchMock } = vi.hoisted(() => ({ dispatchMock: vi.fn() }))

vi.mock('../lib/project-actions', () => ({ openProject: vi.fn(async () => {}) }))
vi.mock('../lib/recent-projects', () => ({ readRecentProjects: () => [] }))
vi.mock('../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/ipc')>()
  return { ...actual, dispatch: dispatchMock }
})

const PROJECT_ROOT = 'C:/work/project-a'

function snapshot(): SessionSnapshot {
  return {
    version: 1,
    savedAt: 1,
    projectRoot: PROJECT_ROOT,
    activePath: 'src/main.ts',
    tabs: [
      {
        path: 'src/main.ts',
        dirty: true,
        cursor: { line: 2, column: 3 },
        content: '未保存的正文',
      },
    ],
  }
}

beforeEach(() => {
  window.history.replaceState({}, '', '/?view=code')
  dispatchMock.mockReset()
  dispatchMock.mockImplementation(async (command: { type: string }) => {
    if (command.type === 'workspace.tree') return []
    if (command.type === 'fs.read') {
      return { path: 'src/main.ts', content: '磁盘上的正文', version: 7 }
    }
    if (command.type === 'bot.list') return []
    if (command.type === 'logs.tail') return []
    return null
  })
  useWorkspaceStore.setState({
    projectRoot: PROJECT_ROOT,
    rootName: 'project-a',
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
})

afterEach(() => {
  cleanup()
  stopSessionPersistence()
  window.history.replaceState({}, '', '/')
})

describe('BotDeckShell 启动恢复', () => {
  it('挂载后把上次的标签/正文/光标/活动标签写回编辑器', async () => {
    render(<BotDeckShell journalStore={createMemoryJournalStore(snapshot())} />)

    await waitFor(() => expect(useWorkspaceStore.getState().tabs).toHaveLength(1))
    const state = useWorkspaceStore.getState()
    expect(state.tabs).toEqual([{ path: 'src/main.ts', dirty: true, version: 7 }])
    expect(state.contents['src/main.ts']).toBe('未保存的正文')
    expect(state.saved['src/main.ts']).toBe('磁盘上的正文')
    expect(state.cursors['src/main.ts']).toEqual({ line: 2, column: 3 })
    expect(state.activePath).toBe('src/main.ts')

    const tab = await screen.findByRole('tab', {
      name: /文件标签 src\/main\.ts（未保存）/,
    })
    expect(tab.getAttribute('aria-selected')).toBe('true')
  })
})
