/**
 * 文档面：左侧是文档清单（侧栏那份），右侧是就地编辑的正文。
 *
 * 用 `fs.read` / `fs.write` 直接读写项目里的 Markdown / 纯文本 / JSON —— 不另建"文档库"：
 * 代码是唯一真源（AGENTS.md §0.9），把笔记存进第二个地方就等于让用户读两份互不相干的真相。
 * 所以这里没有"新建文档"按钮：要新文档就在资源管理器里建文件，这里只负责改。
 *
 * **不丢字**是这一面的第一约束（文档丢了比排版难看严重得多）：
 * 1. 切换文档前若有未保存修改，先问（保存并切换 / 丢弃 / 取消），不直接 `fs.read` 覆盖；
 * 2. 保存失败时 textarea **不卸载**，内容与光标都还在，错误单独占一条 role=alert；
 * 3. 「正在读取」只换掉正文，不换掉用户还没处理的决定（确认条是独立的）。
 */

import { useCallback, useEffect, useMemo, useState } from 'react'
import '../../styles/command-palette.css'
import { pickDocs } from '../../lib/doc-list'
import { errorMessage } from '../../lib/format'
import { dispatch } from '../../lib/ipc'
import { useWorkspaceStore } from '../../stores/workspace-store'

/**
 * 文档清单：侧栏版保留完整标题，嵌入启动台版只留一行清单头。
 *
 * 嵌入时不能再来一个「设计文档」大标题：启动台页头已经有一次，重复只会把
 * 真正要选的文档往下压。
 */
export function DocsSide({ embedded = false }: { embedded?: boolean }) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const files = useWorkspaceStore((state) => state.files)
  const docPath = useWorkspaceStore((state) => state.docPath)
  const setDocPath = useWorkspaceStore((state) => state.setDocPath)
  const docs = pickDocs(files)

  return (
    <div className={embedded ? 'wb-page wb-page--doc-list' : 'wb-page'}>
      {embedded ? (
        <div className="wb-doc-list-head">
          <span>文档清单</span>
          <span>{docs.length} 份</span>
        </div>
      ) : (
        <header className="wb-head">
          <div className="wb-eyebrow">DOCS</div>
          <h2 className="wb-title">设计文档</h2>
          <span className="wb-pill">{docs.length} 份</span>
        </header>
      )}
      {projectRoot === null ? (
        <p className="wb-empty">先打开一个项目。</p>
      ) : docs.length === 0 ? (
        <p className="wb-empty">项目里没有 Markdown / 纯文本 / JSON 文件。</p>
      ) : (
        <ul className="wb-list" aria-label="文档清单">
          {docs.map((doc) => (
            <li key={doc.path}>
              <button
                type="button"
                className={'wb-item wb-item--button' + (doc.path === docPath ? ' wb-item--active' : '')}
                onClick={() => setDocPath(doc.path)}
                title={doc.path}
                aria-current={doc.path === docPath ? 'page' : undefined}
              >
                <span className="wb-item__main">
                  <span className="wb-item__name">{doc.name}</span>
                  <span className="wb-item__meta">{doc.dir.length === 0 ? '项目根' : doc.dir}</span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <p className="wb-note">这里只列 Markdown / 纯文本 / JSON；源码在资源管理器里改。</p>
    </div>
  )
}

/** 主区域：一个 textarea + 保存 + 切换前的确认。 */
export function DocsView({ embedded = false }: { embedded?: boolean }) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const files = useWorkspaceStore((state) => state.files)
  const docPath = useWorkspaceStore((state) => state.docPath)
  const setDocPath = useWorkspaceStore((state) => state.setDocPath)
  const [text, setText] = useState('')
  /**
   * textarea 里现在装的是**哪一份**文件的内容（`null` = 还没装载过）。
   * 不能拿 `docPath` 代替：用户点了另一份文档时 `docPath` 已经变了，
   * 但正文还是旧的、修改也还在 —— 那正是"没确认就覆盖"的窗口。
   */
  const [loadedPath, setLoadedPath] = useState<string | null>(null)
  const [dirty, setDirty] = useState(false)
  const [loading, setLoading] = useState(false)
  const [saved, setSaved] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  // memo 一次：`pickDocs` 每次返回新数组/新对象，直接进依赖数组会让 effect 反复触发。
  const docs = useMemo(() => pickDocs(files), [files])
  const current = docs.find((doc) => doc.path === docPath) ?? docs[0]
  const currentPath = current === undefined ? null : current.path

  // 选中的路径不存在了（换了项目 / 文件被删）：回落到第一份，别让主区域空着。
  useEffect(() => {
    if (currentPath !== null && currentPath !== docPath) setDocPath(currentPath)
  }, [currentPath, docPath, setDocPath])

  const load = useCallback(async (path: string) => {
    setLoading(true)
    setError(null)
    try {
      const result = await dispatch({ type: 'fs.read', path })
      setText(result.content)
      setDirty(false)
      setSaved(null)
      setLoadedPath(path)
    } catch (cause) {
      setError('读取失败：' + errorMessage(cause))
      // 读失败也要记下路径：否则"路径变了"这个条件仍然成立，effect 会立刻再读一次、变成死循环。
      setText('')
      setDirty(false)
      setSaved(null)
      setLoadedPath(path)
    } finally {
      setLoading(false)
    }
  }, [])

  // 只在"要换到另一份文件"时装一次。还有未保存修改就先不动 —— 等确认条里的选择。
  useEffect(() => {
    if (currentPath === null) return
    if (currentPath === loadedPath) return
    if (dirty) return
    void load(currentPath)
  }, [currentPath, loadedPath, dirty, load])

  const save = useCallback(async (): Promise<boolean> => {
    if (loadedPath === null) return false
    try {
      // 写的是 textarea 里真正装着的那份，不是 docPath：确认条还没处理完时两者可能不同。
      await dispatch({ type: 'fs.write', path: loadedPath, content: text })
      setDirty(false)
      setSaved(loadedPath)
      setError(null)
      return true
    } catch (cause) {
      // 保存失败**不卸载** textarea：用户刚改的内容还在，可以再试或复制出去。
      setError('保存失败：' + errorMessage(cause))
      return false
    }
  }, [loadedPath, text])

  const pending = currentPath !== null && loadedPath !== null && currentPath !== loadedPath && dirty

  const saveAndSwitch = useCallback(async () => {
    if (currentPath === null) return
    if (await save()) await load(currentPath)
  }, [currentPath, save, load])

  const discardAndSwitch = useCallback(async () => {
    if (currentPath === null) return
    await load(currentPath)
  }, [currentPath, load])

  const cancelSwitch = useCallback(() => {
    // 取消 = 把选中项退回正在编辑的那一份，正文与修改都不动。
    if (loadedPath !== null) setDocPath(loadedPath)
  }, [loadedPath, setDocPath])

  const targetName = current === undefined ? '' : current.name
  const pathLabel = current === undefined ? '' : current.dir.length === 0 ? '项目根' : current.dir
  const saveState = dirty ? '未保存' : saved !== null ? '已保存' : pathLabel

  return (
    <div className="wb-page wb-page--editor">
      <header className="wb-head">
        {embedded ? null : <div className="wb-eyebrow">DOCS</div>}
        <h2 className="wb-title">{current ? current.name : '设计文档'}</h2>
        {current ? (
          <span className="wb-pill" title={current.path}>
            {saveState}
          </span>
        ) : null}
        <div className="wb-actions">
          <button
            className="wb-btn wb-btn--primary"
            type="button"
            onClick={() => void save()}
            disabled={!dirty}
          >
            保存
          </button>
        </div>
      </header>
      {projectRoot === null ? (
        <p className="wb-empty">先打开一个项目。</p>
      ) : current === undefined ? (
        <p className="wb-empty">项目里没有可编辑的文档。</p>
      ) : (
        <>
          {error !== null ? (
            <p className="wb-error" role="alert">
              {error}
            </p>
          ) : null}
          {loading ? (
            <p className="wb-empty" role="status">
              正在读取 {current.name}…
            </p>
          ) : (
            <textarea
              className="wb-textarea"
              aria-label="文档正文"
              value={text}
              onChange={(event) => {
                setText(event.target.value)
                setDirty(true)
                setSaved(null)
              }}
            />
          )}
        </>
      )}

      {/*
       * 切换前的确认：复用命令面板的 project-dialog 外壳（遮罩 + 卡片 + 按钮行），
       * 不新增样式。三个选项是"丢掉 / 保住 / 不换"，没有默认动作 —— 点遮罩不关，
       * 必须明确选一个（丢字不可撤销）。
       */}
      {pending ? (
        <div className="palette-backdrop">
          <div
            className="palette project-dialog"
            role="alertdialog"
            aria-modal="true"
            aria-label="切换文档前确认"
            onKeyDown={(event) => {
              if (event.key === 'Escape') {
                event.stopPropagation()
                cancelSwitch()
              }
            }}
          >
            <h2 className="project-dialog__title">这份文档有未保存的修改</h2>
            <p className="project-dialog__hint">
              切换到「{targetName}」前先处理当前这一份；直接切走会丢掉已经写下的修改。
            </p>
            <div className="project-dialog__actions">
              <button type="button" className="button" onClick={cancelSwitch}>
                取消
              </button>
              <button type="button" className="button" onClick={() => void discardAndSwitch()}>
                丢弃
              </button>
              <button
                type="button"
                className="button button--primary"
                onClick={() => void saveAndSwitch()}
              >
                保存并切换
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  )
}
