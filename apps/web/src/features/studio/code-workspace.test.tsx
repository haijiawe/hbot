// @vitest-environment jsdom
/**
 * 代码工作区空项目态（`features/studio/code-workspace.tsx`）。
 *
 * 没有项目时不能只告诉用户“先打开项目”：入口按钮必须真的接到打开项目对话框。
 */

import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { useWorkspaceStore } from '../../stores/workspace-store'
import { CodeWorkspace } from './code-workspace'

const INITIAL_STORE = useWorkspaceStore.getState()

beforeEach(() => {
  useWorkspaceStore.setState(INITIAL_STORE, true)
  useWorkspaceStore.setState({ projectRoot: null, tabs: [], activePath: null })
})

afterEach(() => {
  cleanup()
  useWorkspaceStore.setState(INITIAL_STORE, true)
})

describe('代码工作区空项目态', () => {
  it('“打开项目”按钮调用外部入口', () => {
    const onOpenProject = vi.fn()
    render(
      <CodeWorkspace
        bottomPanelVisible={false}
        onQuickOpen={vi.fn()}
        onOpenProject={onOpenProject}
      />,
    )

    fireEvent.click(screen.getByRole('button', { name: '打开项目…' }))

    expect(onOpenProject).toHaveBeenCalledTimes(1)
  })
})
