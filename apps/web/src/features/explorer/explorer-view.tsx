/** Explorer：侧栏的默认视图。 */

import { useRef, useState } from 'react'
import { createFile, defaultCreatePath, deleteFile, projectPathError, renameFile } from '../../lib/file-api'
import { errorMessage } from '../../lib/format'
import { useFocusTrap } from '../../lib/focus-trap'
import { dirname } from '../../lib/paths'
import '../../styles/command-palette.css'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { FileTree } from './file-tree'

type ExplorerDialog =
  | { mode: 'create'; path: string }
  | { mode: 'rename'; from: string; to: string }
  | { mode: 'delete'; path: string }

interface SelectedNode {
  path: string
  kind: 'file' | 'dir'
}

export function ExplorerView() {
  const files = useWorkspaceStore((state) => state.files)
  const treeLoaded = useWorkspaceStore((state) => state.treeLoaded)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const rootName = useWorkspaceStore((state) => state.rootName)
  const tabs = useWorkspaceStore((state) => state.tabs)
  const loadTree = useWorkspaceStore((state) => state.loadTree)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const closeTab = useWorkspaceStore((state) => state.closeTab)
  const renameTab = useWorkspaceStore((state) => state.renameTab)

  const [selected, setSelected] = useState<SelectedNode | null>(null)
  const [dialog, setDialog] = useState<ExplorerDialog | null>(null)
  const [busy, setBusy] = useState(false)
  const [dialogError, setDialogError] = useState<string | null>(null)
  const [permanentArmed, setPermanentArmed] = useState(false)
  const dialogRef = useRef<HTMLFormElement | null>(null)

  useFocusTrap(dialogRef, {
    active: dialog !== null,
    onClose: () => {
      if (busy) return
      setDialog(null)
      setDialogError(null)
      setPermanentArmed(false)
    },
  })

  // 目录被选中时，重命名/删除不可用：重命名核心只处理文件；删除虽然核心也能删目录，
  // 但 UI 仍只对文件开放，避免选中目录后手滑删掉整棵子树。
  const currentFile = selected === null ? activePath : selected.kind === 'file' ? selected.path : null
  const createFolder = selected?.kind === 'dir' ? selected.path : dirname(activePath ?? '')

  function openCreate(): void {
    setDialogError(null)
    setDialog({ mode: 'create', path: defaultCreatePath(createFolder) })
  }

  function openRename(): void {
    if (currentFile === null) return
    setDialogError(null)
    setDialog({ mode: 'rename', from: currentFile, to: currentFile })
  }

  function openDelete(): void {
    if (currentFile === null) return
    setDialogError(null)
    setPermanentArmed(false)
    setDialog({ mode: 'delete', path: currentFile })
  }

  async function submit(permanent = false): Promise<void> {
    if (dialog === null || busy) return
    if (dialog.mode === 'delete') {
      setBusy(true)
      try {
        await deleteFile(dialog.path, permanent)
        closeTab(dialog.path)
        setSelected(null)
        await loadTree()
        setDialog(null)
        setPermanentArmed(false)
      } catch (error) {
        setDialogError(errorMessage(error))
      } finally {
        setBusy(false)
      }
      return
    }

    const path = dialog.mode === 'create' ? dialog.path : dialog.to
    const pathError = projectPathError(path)
    if (pathError !== null) {
      setDialogError(pathError)
      return
    }
    if (dialog.mode === 'rename' && path === dialog.from) {
      setDialogError('新路径不能和原路径相同')
      return
    }
    if (dialog.mode === 'rename' && tabs.some((tab) => tab.path === path)) {
      setDialogError('这个路径已经有打开的标签；先关掉它再重命名')
      return
    }

    setBusy(true)
    try {
      if (dialog.mode === 'create') {
        const created = await createFile(path)
        await loadTree()
        setSelected({ path: created.path, kind: 'file' })
        await openFile(created.path)
      } else {
        await renameFile(dialog.from, dialog.to)
        renameTab(dialog.from, dialog.to)
        setSelected({ path: dialog.to, kind: 'file' })
        await loadTree()
      }
      setDialog(null)
    } catch (error) {
      setDialogError(errorMessage(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="explorer" aria-label="资源管理器">
      <header className="panel-header">
        <h2 className="panel-header__title" title={rootName}>
          {rootName}
        </h2>
        <div className="explorer__actions">
          <button
            type="button"
            className="icon-button"
            onClick={() => void loadTree()}
            aria-label="刷新文件树"
            title="刷新文件树"
          >
            ↻
          </button>
          <button
            type="button"
            className="icon-button"
            onClick={openCreate}
            aria-label="新建文件"
            title="新建文件"
          >
            ＋
          </button>
          <button
            type="button"
            className="icon-button"
            onClick={openRename}
            disabled={currentFile === null}
            aria-label="重命名文件"
            title="重命名文件"
          >
            ✎
          </button>
          <button
            type="button"
            className="icon-button"
            onClick={openDelete}
            disabled={currentFile === null}
            aria-label="删除文件"
            title="删除文件（移入回收站）"
          >
            🗑
          </button>
        </div>
      </header>

      {!treeLoaded ? (
        <p className="panel-empty" role="status">
          正在读取项目文件…
        </p>
      ) : files.length === 0 ? (
        <p className="panel-empty">没有可显示的文件。检查是否已打开项目。</p>
      ) : (
        <div className="panel-scroll">
          <FileTree
            nodes={files}
            activePath={activePath}
            selectedPath={selected?.path ?? null}
            onSelect={(node) => setSelected({ path: node.path, kind: node.kind })}
            onOpenFile={(path) => {
              setSelected({ path, kind: 'file' })
              void openFile(path)
            }}
          />
        </div>
      )}

      {dialog !== null ? (
        <div className="palette-backdrop">
          <form
            ref={dialogRef}
            className="palette project-dialog explorer-dialog"
            role="dialog"
            aria-modal="true"
            aria-label={
              dialog.mode === 'create' ? '新建文件' : dialog.mode === 'rename' ? '重命名文件' : '删除文件'
            }
            onSubmit={(event) => {
              event.preventDefault()
              void submit()
            }}
          >
            <h2 className="project-dialog__title">
              {dialog.mode === 'create' ? '新建文件' : dialog.mode === 'rename' ? '重命名文件' : '删除文件'}
            </h2>

            {dialog.mode === 'delete' ? (
              <p className="explorer-dialog__note">
                将把 <code>{dialog.path}</code> 移入回收站，之后还能从{' '}
                <code>.hbot/trash</code> 找回；永久删除会直接移除文件或目录，无法恢复。
              </p>
            ) : (
              <label className="project-dialog__field">
                <span className="project-dialog__label">
                  {dialog.mode === 'create' ? '项目内路径' : '新路径'}
                </span>
                <input
                  className="project-dialog__input"
                  value={dialog.mode === 'create' ? dialog.path : dialog.to}
                  spellCheck={false}
                  autoComplete="off"
                  placeholder={dialog.mode === 'create' ? 'src/new-file.ts' : 'src/renamed.ts'}
                  onChange={(event) => {
                    const value = event.target.value
                    setDialog((current) =>
                      current === null || current.mode === 'delete'
                        ? current
                        : current.mode === 'create'
                          ? { ...current, path: value }
                          : { ...current, to: value },
                    )
                  }}
                />
              </label>
            )}

            {dialogError !== null ? (
              <p className="project-dialog__error" role="alert">
                {dialogError}
              </p>
            ) : null}

            <div className="project-dialog__actions">
              <button
                type="button"
                className="button"
                onClick={() => {
                  if (busy) return
                  setDialog(null)
                  setDialogError(null)
                  setPermanentArmed(false)
                }}
                disabled={busy}
              >
                取消
              </button>
              {dialog.mode === 'delete' ? (
                <button
                  type="button"
                  className="button button--danger"
                  onClick={() => {
                    if (busy) return
                    if (!permanentArmed) {
                      setDialogError(null)
                      setPermanentArmed(true)
                      return
                    }
                    void submit(true)
                  }}
                  disabled={busy}
                >
                  {permanentArmed ? '确认永久删除' : '永久删除'}
                </button>
              ) : null}
              <button type="submit" className="button button--primary" disabled={busy}>
                {busy ? '处理中…' : dialog.mode === 'delete' ? '移入回收站' : '确定'}
              </button>
            </div>
          </form>
        </div>
      ) : null}
    </section>
  )
}
