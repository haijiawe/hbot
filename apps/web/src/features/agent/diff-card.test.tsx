// @vitest-environment jsdom
/**
 * Diff 卡片的界面侧证据（parity #16）：有未保存改动时警告**必须点名到文件**。
 *
 * 只断言"渲染了角色 note"是不够的 —— 用户看到警告却不知道是哪个文件，
 * 仍然可能把卡片点掉、以为自己的字丢了。所以这里钉住无障碍名与汇总提示里都带路径。
 */

import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { PendingEdit } from '../../stores/agent-store'
import { DIFF_PREVIEW_LINES, DiffCard } from './diff-card'

afterEach(cleanup)

function makeEdit(
  paths: readonly string[],
  status: PendingEdit['status'] = 'pending',
): PendingEdit {
  return {
    editId: 'edit-1',
    status,
    files: paths.map((path, index) => ({
      path,
      hunks: [
        {
          index,
          oldStart: 1,
          oldLines: 1,
          newStart: 1,
          newLines: 1,
          lines: ['-a', '+b'],
        },
      ],
    })),
  }
}

const noop = (): void => {}

describe('DiffCard：未保存改动的提示', () => {
  it('脏文件有 role=note，且无障碍名带文件名', () => {
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts'])}
        dirtyPaths={['src/a.ts']}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    // 按无障碍名找：说明警告本身就能告诉"哪个文件"。
    expect(screen.getByRole('note', { name: 'src/a.ts 有未保存改动' })).toBeTruthy()
  })

  it('汇总提示里列出脏文件名，并说明不会覆盖未保存的字', () => {
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts'])}
        dirtyPaths={['src/a.ts']}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    const note = screen.getByText(/标了「有未保存改动」的文件（src\/a\.ts）/)
    expect(note.textContent).toContain('不会覆盖你没存的字')
  })

  it('同一张卡片里只标注真正脏的文件，干净文件不带警告', () => {
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts', 'src/b.ts'])}
        dirtyPaths={['src/b.ts']}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    expect(screen.getAllByRole('note')).toHaveLength(1)
    expect(screen.getByRole('note', { name: 'src/b.ts 有未保存改动' })).toBeTruthy()
    expect(screen.queryByRole('note', { name: /src\/a\.ts/ })).toBeNull()
    expect(screen.getByText(/标了「有未保存改动」的文件（src\/b\.ts）/)).toBeTruthy()
  })

  it('没有脏文件时不渲染警告，提示回到"核心按块落盘"的口径', () => {
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts'])}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    expect(screen.queryAllByRole('note')).toHaveLength(0)
    expect(screen.getByText(/接受后由核心按块落盘/)).toBeTruthy()
  })
})

describe('DiffCard：逐块接受', () => {
  /** 单文件、两块；用来钉“取消勾选的块不交给核心”。 */
  function makeTwoHunkEdit(): PendingEdit {
    return {
      editId: 'edit-two',
      status: 'pending',
      files: [
        {
          path: 'src/a.ts',
          hunks: [
            { index: 0, oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, lines: ['-a', '+A'] },
            { index: 1, oldStart: 3, oldLines: 1, newStart: 3, newLines: 1, lines: ['-c', '+C'] },
          ],
        },
      ],
    }
  }

  it('默认全选；取消一块后只把剩下的块交给 onAccept', () => {
    const onAccept = vi.fn()
    render(
      <DiffCard
        edit={makeTwoHunkEdit()}
        dirtyPaths={[]}
        onAccept={onAccept}
        onReject={noop}
        onUndo={noop}
      />,
    )

    expect((screen.getByLabelText('接受第 1 块：src/a.ts') as HTMLInputElement).checked).toBe(true)
    expect((screen.getByLabelText('接受第 2 块：src/a.ts') as HTMLInputElement).checked).toBe(true)

    fireEvent.click(screen.getByLabelText('接受第 1 块：src/a.ts'))
    fireEvent.click(screen.getByRole('button', { name: '接受对 src/a.ts 的改动' }))

    expect(onAccept).toHaveBeenCalledWith([1])
    expect(screen.getByText('接受（1/2 块）')).toBeTruthy()
  })

  it('一块都不勾时接受按钮禁用：不能把“全拒绝”伪装成一次成功应用', () => {
    render(
      <DiffCard
        edit={makeTwoHunkEdit()}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    fireEvent.click(screen.getByLabelText('接受第 1 块：src/a.ts'))
    fireEvent.click(screen.getByLabelText('接受第 2 块：src/a.ts'))

    const button = screen.getByRole('button', {
      name: '接受对 src/a.ts 的改动',
    }) as HTMLButtonElement
    expect(button.disabled).toBe(true)
  })

  it('两个文件各一块时也能逐块取消：勾选按总块数渲染，不是按单文件块数', () => {
    const onAccept = vi.fn()
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts', 'src/b.ts'])}
        dirtyPaths={[]}
        onAccept={onAccept}
        onReject={noop}
        onUndo={noop}
      />,
    )

    fireEvent.click(screen.getByLabelText('接受第 2 块：src/b.ts'))
    fireEvent.click(screen.getByRole('button', { name: '接受对 src/a.ts、src/b.ts 的改动' }))

    expect(onAccept).toHaveBeenCalledWith([0])
    expect(screen.getByText('接受（1/2 块）')).toBeTruthy()
  })

  it('单块卡片不渲染逐块勾选（整张接受就是唯一那块）', () => {
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts'])}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )
    expect(screen.queryByLabelText('接受第 1 块：src/a.ts')).toBeNull()
    expect(screen.queryByLabelText('src/a.ts 的改动块')).toBeNull()
  })
})

describe('DiffCard：撤销这次应用', () => {
  it('只有已接受的卡片能点「撤销这次应用」，点了就调 onUndo', () => {
    const onUndo = vi.fn()
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts'], 'accepted')}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={onUndo}
      />,
    )

    const button = screen.getByRole('button', { name: '撤销这次应用：src/a.ts' })
    expect((button as HTMLButtonElement).disabled).toBe(false)

    fireEvent.click(button)
    expect(onUndo).toHaveBeenCalledTimes(1)
  })

  it('待审阅时撤销不可点（该点拒绝：核心还没写盘）', () => {
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts'])}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    const button = screen.getByRole('button', { name: '撤销这次应用：src/a.ts' }) as HTMLButtonElement
    expect(button.disabled).toBe(true)
  })

  it('撤销后显示"已撤销"，三种操作全部不可再点', () => {
    render(
      <DiffCard
        edit={makeEdit(['src/a.ts'], 'undone')}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    expect(screen.getByText('已撤销')).toBeTruthy()
    expect(screen.getByText(/已撤销这次应用/)).toBeTruthy()
    for (const name of ['接受对 src/a.ts 的改动', '拒绝对 src/a.ts 的改动', '撤销这次应用：src/a.ts']) {
      const button = screen.getByRole('button', { name }) as HTMLButtonElement
      expect(button.disabled).toBe(true)
    }
  })
})
describe('DiffCard：折叠预览（批次 8 ④）', () => {
  /** 一张只有单个文件、单块、指定行数的卡片（行内容带序号，便于断言顺序）。 */
  function makeLongEdit(lineCount: number, editId = 'edit-1'): PendingEdit {
    return {
      editId,
      status: 'pending',
      files: [
        {
          path: 'src/a.ts',
          hunks: [
            {
              index: 0,
              oldStart: 1,
              oldLines: lineCount,
              newStart: 1,
              newLines: lineCount,
              lines: Array.from({ length: lineCount }, (_, index) => `+第 ${index + 1} 行`),
            },
          ],
        },
      ],
    }
  }

  function previewLines(): string[] {
    return Array.from(screen.getByLabelText('改动预览').querySelectorAll('li')).map(
      (item) => item.textContent ?? '',
    )
  }

  it('超过上限的卡片默认只显示前 DIFF_PREVIEW_LINES 行，按钮说清还有多少行', () => {
    const total = DIFF_PREVIEW_LINES + 6
    render(
      <DiffCard
        edit={makeLongEdit(total)}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    const shown = previewLines()
    expect(shown).toHaveLength(DIFF_PREVIEW_LINES)
    expect(shown[0]).toBe('+第 1 行')
    expect(shown[DIFF_PREVIEW_LINES - 1]).toBe(`+第 ${DIFF_PREVIEW_LINES} 行`)

    const button = screen.getByRole('button', { name: `展开全部 ${total} 行` })
    expect(button.getAttribute('aria-expanded')).toBe('false')
    expect(button.textContent).toContain('还有 6 行')
  })

  it('点「展开全部」显示全部行，再点「收起」回到折叠态', () => {
    const total = DIFF_PREVIEW_LINES + 2
    render(
      <DiffCard
        edit={makeLongEdit(total)}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )

    fireEvent.click(screen.getByRole('button', { name: `展开全部 ${total} 行` }))
    expect(previewLines()).toHaveLength(total)
    expect(previewLines()[total - 1]).toBe(`+第 ${total} 行`)

    const collapse = screen.getByRole('button', { name: `收起预览（共 ${total} 行）` })
    expect(collapse.getAttribute('aria-expanded')).toBe('true')
    fireEvent.click(collapse)
    expect(previewLines()).toHaveLength(DIFF_PREVIEW_LINES)
  })

  it('行数没超过上限时不渲染展开按钮；只有空行集合时连预览区都不渲染', () => {
    render(
      <DiffCard
        edit={makeLongEdit(DIFF_PREVIEW_LINES)}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )
    expect(previewLines()).toHaveLength(DIFF_PREVIEW_LINES)
    expect(screen.queryByRole('button', { name: /展开全部/ })).toBeNull()

    const empty: PendingEdit = {
      editId: 'edit-empty',
      status: 'pending',
      files: [{ path: 'src/b.ts', hunks: [] }],
    }
    cleanup()
    render(
      <DiffCard edit={empty} dirtyPaths={[]} onAccept={noop} onReject={noop} onUndo={noop} />,
    )
    expect(screen.queryByLabelText('改动预览')).toBeNull()
  })

  it('换一张卡片时展开态不泄漏（按 editId 存）', () => {
    const total = DIFF_PREVIEW_LINES + 3
    const view = render(
      <DiffCard
        edit={makeLongEdit(total, 'edit-a')}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )
    fireEvent.click(screen.getByRole('button', { name: `展开全部 ${total} 行` }))
    expect(previewLines()).toHaveLength(total)

    // 同一组件实例换成另一张卡片（父组件没给 key）：新卡片必须回到折叠态。
    view.rerender(
      <DiffCard
        edit={makeLongEdit(total, 'edit-b')}
        dirtyPaths={[]}
        onAccept={noop}
        onReject={noop}
        onUndo={noop}
      />,
    )
    expect(previewLines()).toHaveLength(DIFF_PREVIEW_LINES)
  })
})
