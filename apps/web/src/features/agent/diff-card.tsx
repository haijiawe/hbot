/** Diff 卡片：逐文件展示待审阅编辑；接受/拒绝都由核心执行（AGENTS.md §0.10）。 */

import { useState } from 'react'
import type { PendingEdit } from '../../stores/agent-store'
import { editStats } from '../../stores/agent-store'

const STATUS_LABEL: Record<PendingEdit['status'], string> = {
  pending: '待审阅',
  accepted: '已接受',
  rejected: '已拒绝',
  undone: '已撤销',
}

/**
 * 折叠预览默认显示多少行。
 *
 * 取 24：这张卡片贴在 Agent 栏底部（输入框上面），一次能看见十来行；24 行足够判断
 * "这是不是我要的改动"，又不至于把输入框顶出屏幕。行号不做窗口化 —— 预览只渲染前 N 行
 * 或全部（展开后由用户自己决定看多久），没有 10k 行那种规模。
 */
export const DIFF_PREVIEW_LINES = 24

/** 行首的 `+` / `-` 决定颜色；其余（上下文行、`\ No newline` 之类）按上下文处理。 */
function lineKind(line: string): 'add' | 'del' | 'context' {
  if (line.startsWith('+')) return 'add'
  if (line.startsWith('-')) return 'del'
  return 'context'
}

/** 这张卡片里所有块序号（核心的 `accept_hunks` 只认序号，不认文件）。 */
function allHunkIndices(edit: PendingEdit): number[] {
  return [...new Set(edit.files.flatMap((file) => file.hunks.map((hunk) => hunk.index)))].sort(
    (left, right) => left - right,
  )
}

interface DiffCardProps {
  edit: PendingEdit
  /**
   * 这些路径在编辑器里**有未保存改动**（缓冲区 ≠ 磁盘）。
   *
   * 不是拒绝理由，是提示理由：文档 §06-ide「未保存缓冲区默认参与 Diff 并标注」
   * —— 用户必须知道"我手上还有没存的字"，否则接受之后会以为自己刚才的编辑丢了。
   */
  dirtyPaths: readonly string[]
  onAccept: (acceptHunks: number[]) => void
  onReject: () => void
  /**
   * 撤销这张卡片已经应用过的改动（回到应用前）。
   *
   * 只在 `accepted` 时可点：`pending` 该点拒绝（核心还没写盘），`undone` / `rejected`
   * 没有可退的东西。效果与 Ctrl+Z 一致，但范围是这次应用碰过的全部文件。
   */
  onUndo: () => void
}

export function DiffCard({ edit, dirtyPaths, onAccept, onReject, onUndo }: DiffCardProps) {
  const pending = edit.status === 'pending'
  const accepted = edit.status === 'accepted'
  const dirty = new Set(dirtyPaths)
  const stats = editStats(edit.files)
  const title = edit.files.map((file) => file.path).join('、') || '（空编辑）'
  // 提示里必须带文件名：用户看到"有未保存改动"却不知道是哪个文件，就可能直接把
  // 卡片点掉（那正是本条不变量要防的"以为字丢了"）。只列这张卡片里的文件。
  const dirtyFiles = edit.files.filter((file) => dirty.has(file.path)).map((file) => file.path)

  // 预览按"全部文件、全部块"的顺序摊平 —— 用户关心的是"加起来改了什么"，不是按文件翻。
  const lines = edit.files.flatMap((file) => file.hunks.flatMap((hunk) => hunk.lines))
  // 展开态按 editId 存：父组件换了一张卡片可能复用同一个组件实例（没给 key），
  // 裸布尔会让上一张的"展开"漏到下一张 —— 与 approval-card 的 always 同一个坑。
  const [expandedFor, setExpandedFor] = useState<string | null>(null)
  const expanded = expandedFor === edit.editId
  const visible = expanded ? lines : lines.slice(0, DIFF_PREVIEW_LINES)
  const hidden = lines.length - visible.length

  // 逐块选择也按 editId 存：同一组件实例换卡片时必须回到“全选”，
  // 不能把上一张的取消勾选状态带过来。
  const [selectionFor, setSelectionFor] = useState<{ editId: string; excluded: number[] } | null>(
    null,
  )
  const excluded =
    selectionFor?.editId === edit.editId ? new Set(selectionFor.excluded) : new Set<number>()
  const hunkIndices = allHunkIndices(edit)
  const selectedIndices = hunkIndices.filter((index) => !excluded.has(index))

  function toggleHunk(index: number): void {
    const next = new Set(excluded)
    if (next.has(index)) next.delete(index)
    else next.add(index)
    setSelectionFor({ editId: edit.editId, excluded: [...next] })
  }

  return (
    <article className={`diff-card diff-card--${edit.status}`} aria-label={`改动待审阅：${title}`}>
      <header className="diff-card__header">
        <span className="diff-card__path" title={title}>
          {title}
        </span>
        <span className="diff-card__status">{STATUS_LABEL[edit.status]}</span>
      </header>

      <ul className="diff-card__files" aria-label="改动的文件">
        {edit.files.map((file) => (
          <li key={file.path} className="diff-card__file">
            <div className="diff-card__file-head">
              <span className="diff-card__path" title={file.path}>
                {file.path}
              </span>
              {dirty.has(file.path) ? (
                <span
                  className="diff-card__dirty"
                  role="note"
                  aria-label={`${file.path} 有未保存改动`}
                >
                  有未保存改动
                </span>
              ) : null}
              <span className="diff-card__file-hunks">{file.hunks.length} 块</span>
            </div>
            {/* 逐块勾选：取消的块不会进入 `accept_hunks`，核心就不会把它写进文件。
                单块卡片不渲染这排复选框（只有一块时"全选/全不选"就是整张卡片）。 */}
            {pending && hunkIndices.length > 1 ? (
              <ul className="diff-card__hunks" aria-label={`${file.path} 的改动块`}>
                {file.hunks.map((hunk) => {
                  const checked = !excluded.has(hunk.index)
                  return (
                    <li key={hunk.index}>
                      <label className="diff-card__hunk">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => toggleHunk(hunk.index)}
                          aria-label={`接受第 ${hunk.index + 1} 块：${file.path}`}
                        />
                        <span>
                          第 {hunk.index + 1} 块 · 旧文件第 {hunk.oldStart} 行起 ·{' '}
                          {hunk.lines.length} 行 diff
                        </span>
                      </label>
                    </li>
                  )
                })}
              </ul>
            ) : null}
          </li>
        ))}
      </ul>

      {/* 预览：默认只到 DIFF_PREVIEW_LINES 行，多的收在"展开全部"后面。
          行的首字符（+ / - / 空格）原样保留：屏幕阅读器与复制粘贴都要能看见它，
          颜色只是第二重编码。 */}
      {lines.length > 0 ? (
        <div className="diff-card__preview-wrap">
          <ol className="diff-card__preview" aria-label="改动预览">
            {visible.map((line, index) => (
              <li
                // 预览是静态切片（同一个 edit 内顺序不会变），下标当 key 安全；
                // 不用行内容当 key：重复行（例如两个空上下文行）会撞键。
                key={index}
                className={`diff-card__line diff-card__line--${lineKind(line)}`}
              >
                {line}
              </li>
            ))}
          </ol>
          {lines.length > DIFF_PREVIEW_LINES ? (
            <button
              type="button"
              className="button"
              aria-expanded={expanded}
              aria-label={
                expanded
                  ? `收起预览（共 ${lines.length} 行）`
                  : `展开全部 ${lines.length} 行`
              }
              onClick={() => setExpandedFor(expanded ? null : edit.editId)}
            >
              {expanded ? '收起' : `展开全部（还有 ${hidden} 行）`}
            </button>
          ) : null}
        </div>
      ) : null}

      <p className="diff-card__stats">
        <span className="diff-card__added">+{stats.added}</span>{' '}
        <span className="diff-card__removed">−{stats.removed}</span>
      </p>

      <div className="diff-card__actions">
        <button
          type="button"
          className="button button--primary"
          disabled={!pending || selectedIndices.length === 0}
          onClick={() => onAccept(selectedIndices)}
          aria-label={`接受对 ${title} 的改动`}
        >
          接受
          {hunkIndices.length > 1 ? `（${selectedIndices.length}/${hunkIndices.length} 块）` : ''}
        </button>
        <button
          type="button"
          className="button"
          disabled={!pending}
          onClick={onReject}
          aria-label={`拒绝对 ${title} 的改动`}
        >
          拒绝
        </button>
        <button
          type="button"
          className="button"
          disabled={!accepted}
          onClick={onUndo}
          aria-label={`撤销这次应用：${title}`}
        >
          撤销这次应用
        </button>
      </div>

      <p className="diff-card__note">
        {edit.status === 'undone'
          ? '已撤销这次应用：缓冲区回到应用前的文本。磁盘上仍是应用后的内容 —— 保存一次就能把磁盘也退回；本次新建的文件仍留在磁盘上（编辑器里不会再自动打开它）。'
          : dirtyFiles.length > 0
            ? `标了「有未保存改动」的文件（${dirtyFiles.join('、')}）：接受时会先按你手上的缓冲区校验，冲突的块会被拒并留在这张卡片上，不会覆盖你没存的字。`
            : '接受后由核心按块落盘（`edit_apply`，哈希过期会拒绝并保留这张卡片）；拒绝则丢弃这次编辑。'}
      </p>
    </article>
  )
}
