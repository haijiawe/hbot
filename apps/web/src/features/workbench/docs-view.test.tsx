// @vitest-environment jsdom
/**
 * 文档面（`features/workbench/docs-view.tsx`）：不丢字是第一约束。
 *
 * 每条用例对应一种"字会无声消失"的路径：
 * 1. 有未保存修改时切文档 —— 必须先问，不能直接 `fs.read` 覆盖；
 * 2. 保存失败 —— textarea 不许卸载，内容与可编辑性都在；
 * 3. 读失败 —— 只报一次错，不能因为"路径变了"这个条件还成立就无限重读。
 * 另有一条：按钮恒为「保存」，"已保存"只是状态提示（不再让按钮文字变成「已保存」）。
 */

import { act, cleanup, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Command, FileNode } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { DocsSide, DocsView } from './docs-view'

const FILES: FileNode[] = [
  { name: 'a.md', path: 'a.md', kind: 'file' },
  { name: 'b.md', path: 'b.md', kind: 'file' },
]

let contents: Record<string, string> = {}
let reads: Record<string, number> = {}
let writes: Array<{ path: string; content: string }> = []
let writeFails = false

vi.mock('../../lib/ipc', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/ipc')>()
  const stub = vi.fn(async (command: Command) => {
    if (command.type === 'fs.read') {
      reads[command.path] = (reads[command.path] ?? 0) + 1
      const content = contents[command.path]
      if (content === undefined) throw new Error('读不到 ' + command.path)
      return { path: command.path, content, version: 1 }
    }
    if (command.type === 'fs.write') {
      if (writeFails) throw new Error('磁盘只读')
      writes.push({ path: command.path, content: command.content })
      contents[command.path] = command.content
      return { path: command.path, version: 2 }
    }
    return null
  })
  return { ...actual, dispatch: stub }
})

beforeEach(() => {
  contents = { 'a.md': '# A', 'b.md': '# B' }
  reads = {}
  writes = []
  writeFails = false
  vi.mocked(dispatch).mockClear()
  useWorkspaceStore.setState({
    projectRoot: '/proj',
    files: FILES,
    docPath: 'a.md',
    error: null,
  })
})

afterEach(cleanup)

/** 打开 a.md 并等到正文装好。 */
async function openA(): Promise<HTMLTextAreaElement> {
  render(<DocsView />)
  const area = (await screen.findByLabelText('文档正文')) as HTMLTextAreaElement
  await waitFor(() => expect(area.value).toBe('# A'))
  return area
}

function editor(): HTMLTextAreaElement {
  return screen.getByLabelText('文档正文') as HTMLTextAreaElement
}

function switchTo(path: string): void {
  act(() => {
    useWorkspaceStore.getState().setDocPath(path)
  })
}

describe('打开文档', () => {
  it('只读一次：不会因为每次渲染新建对象而反复 fs.read', async () => {
    const user = userEvent.setup()
    const area = await openA()

    // 打字会触发多轮渲染；如果 effect 依赖的是"每次渲染新建的对象"，这里会一直重读。
    await user.type(area, 'X')
    await waitFor(() => expect(reads['a.md']).toBe(1))

    expect(editor().value).toBe('# AX')
    expect(reads['a.md']).toBe(1)
  })

  it('嵌进启动台时不再重复 DOCS 小标题', async () => {
    render(<DocsView embedded />)
    await screen.findByLabelText('文档正文')
    expect(screen.queryByText('DOCS')).toBeNull()
  })
})

describe('文档清单', () => {
  it('嵌进启动台时只留清单头，当前项有 aria-current，点击能切文档', async () => {
    const user = userEvent.setup()
    render(<DocsSide embedded />)

    // 启动台页头已经有「设计文档」；清单里不再重复一个大标题。
    expect(screen.queryByRole('heading', { name: '设计文档' })).toBeNull()
    expect(screen.getByText('文档清单')).toBeTruthy()

    const current = screen.getByRole('button', { name: /a\.md/ })
    expect(current.getAttribute('aria-current')).toBe('page')

    await user.click(screen.getByRole('button', { name: /b\.md/ }))
    expect(useWorkspaceStore.getState().docPath).toBe('b.md')
    expect(screen.getByRole('button', { name: /b\.md/ }).getAttribute('aria-current')).toBe('page')
  })
})

describe('dirty 时切换文档', () => {
  it('先弹确认（保存并切换 / 丢弃 / 取消），确认前不读新文件', async () => {
    const user = userEvent.setup()
    const area = await openA()
    await user.type(area, 'X')

    switchTo('b.md')

    const dialog = await screen.findByRole('alertdialog')
    expect(dialog.textContent).toContain('未保存')
    expect(screen.getByRole('button', { name: '保存并切换' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '丢弃' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '取消' })).toBeTruthy()
    // 没有确认之前不许读新文件 —— 那就是"没问就覆盖"。
    expect(reads['b.md']).toBeUndefined()
  })

  it('「丢弃」：不写盘，直接装新文档', async () => {
    const user = userEvent.setup()
    const area = await openA()
    await user.type(area, 'X')
    switchTo('b.md')

    await user.click(await screen.findByRole('button', { name: '丢弃' }))

    await waitFor(() => expect(editor().value).toBe('# B'))
    expect(writes).toHaveLength(0)
    expect(useWorkspaceStore.getState().docPath).toBe('b.md')
    expect(screen.queryByRole('alertdialog')).toBeNull()
  })

  it('「取消」：选中退回原文档，正文与修改都还在', async () => {
    const user = userEvent.setup()
    const area = await openA()
    await user.type(area, 'X')
    switchTo('b.md')

    await user.click(await screen.findByRole('button', { name: '取消' }))

    expect(useWorkspaceStore.getState().docPath).toBe('a.md')
    expect(editor().value).toBe('# AX')
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(reads['b.md']).toBeUndefined()
  })

  it('「保存并切换」：先写回原文档，再装新文档', async () => {
    const user = userEvent.setup()
    const area = await openA()
    await user.type(area, 'X')
    switchTo('b.md')

    await user.click(await screen.findByRole('button', { name: '保存并切换' }))

    await waitFor(() => expect(writes).toHaveLength(1))
    expect(writes[0]).toEqual({ path: 'a.md', content: '# AX' })
    await waitFor(() => expect(editor().value).toBe('# B'))
    expect(useWorkspaceStore.getState().docPath).toBe('b.md')
  })
})

describe('保存失败不丢字', () => {
  it('textarea 仍在、内容保留、可继续编辑，错误单独一条 role=alert', async () => {
    writeFails = true
    const user = userEvent.setup()
    const area = await openA()
    await user.type(area, 'X')

    await user.click(screen.getByRole('button', { name: '保存' }))

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('保存失败')

    const stillThere = editor()
    expect(stillThere.value).toBe('# AX')
    expect(stillThere.readOnly).toBe(false)
    // 还有脏改动，所以可以重试 —— 不能因为一次失败就把保存按钮锁死。
    expect((screen.getByRole('button', { name: '保存' }) as HTMLButtonElement).disabled).toBe(false)

    await user.type(stillThere, 'Y')
    expect(editor().value).toBe('# AXY')
  })
})

describe('保存按钮', () => {
  it('恒为「保存」；未改动时禁用，保存成功后回禁用并另给状态提示', async () => {
    const user = userEvent.setup()
    const area = await openA()
    const button = (): HTMLButtonElement =>
      screen.getByRole('button', { name: '保存' }) as HTMLButtonElement

    expect(button().textContent).toBe('保存')
    expect(button().disabled).toBe(true)

    await user.type(area, 'X')
    expect(button().disabled).toBe(false)

    await user.click(button())
    await waitFor(() => expect(button().disabled).toBe(true))
    // 按钮文字不变（以前会变成「已保存」，看起来像一个已经点过的动作）。
    expect(button().textContent).toBe('保存')
    expect(screen.getByText(/已保存/)).toBeTruthy()
  })
})

describe('读取失败', () => {
  it('报一次错，不无限重读', async () => {
    delete contents['b.md']
    const user = userEvent.setup()
    const area = await openA()
    await user.type(area, 'X')
    switchTo('b.md')

    await user.click(await screen.findByRole('button', { name: '丢弃' }))

    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('读取失败'))
    await waitFor(() => expect(reads['b.md']).toBe(1))
    // 再给几轮机会：读失败后 loadedPath 已更新，effect 不该再触发。
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(reads['b.md']).toBe(1)
  })
})
