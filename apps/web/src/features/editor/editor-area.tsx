/** 编辑区：标签栏 + 懒加载的 Monaco + 空状态。 */

import { lazy, Suspense, useEffect, useMemo, useState } from 'react'
import type { FileNode } from '../../lib/ipc'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { EditorTabs } from './editor-tabs'

// Monaco 是首屏最重的依赖：必须懒加载（AGENTS.md §6）。
const EditorSurface = lazy(() => import('./editor-surface'))

const RECENT_LIMIT = 5
const ENTRY_CANDIDATES = ['hbot.json', 'bots.json', 'src/main.ts', 'README.md']

function recentKey(projectRoot: string): string {
  return `hbot.recentFiles:${projectRoot}`
}

function readRecentFiles(projectRoot: string): string[] {
  try {
    const raw = localStorage.getItem(recentKey(projectRoot))
    if (!raw) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed.filter((item): item is string => typeof item === 'string').slice(0, RECENT_LIMIT)
  } catch {
    return []
  }
}

function writeRecentFiles(projectRoot: string, paths: string[]): void {
  try {
    localStorage.setItem(recentKey(projectRoot), JSON.stringify(paths))
  } catch {
    // 隐私模式或配额满：最近文件只是便捷入口，不能因此打断编辑器。
  }
}

function flattenFiles(nodes: FileNode[]): string[] {
  const paths: string[] = []
  for (const node of nodes) {
    if (node.kind === 'file') paths.push(node.path)
    if (node.children) paths.push(...flattenFiles(node.children))
  }
  return paths
}

function baseName(path: string): string {
  return path.split('/').pop() || path
}

export interface EditorAreaProps {
  onQuickOpen: () => void
}

export function EditorArea({ onQuickOpen }: EditorAreaProps) {
  const tabCount = useWorkspaceStore((state) => state.tabs.length)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const files = useWorkspaceStore((state) => state.files)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const [recentFiles, setRecentFiles] = useState<string[]>([])

  useEffect(() => {
    const stored = projectRoot ? readRecentFiles(projectRoot) : []
    if (!activePath || !projectRoot) {
      setRecentFiles(stored)
      return
    }
    const next = [activePath, ...stored.filter((path) => path !== activePath)].slice(0, RECENT_LIMIT)
    writeRecentFiles(projectRoot, next)
    setRecentFiles(next)
  }, [projectRoot, activePath])

  const availablePaths = useMemo(() => new Set(flattenFiles(files)), [files])
  const visibleRecent = useMemo(
    () => (availablePaths.size === 0 ? recentFiles : recentFiles.filter((path) => availablePaths.has(path))),
    [recentFiles, availablePaths],
  )
  const entryFiles = useMemo(
    () => (availablePaths.size === 0 ? [] : ENTRY_CANDIDATES.filter((path) => availablePaths.has(path))),
    [availablePaths],
  )
  const quickFiles = visibleRecent.length > 0 ? visibleRecent : entryFiles
  const quickTitle = visibleRecent.length > 0 ? '最近文件' : '项目入口'

  return (
    <section className="editor-area" aria-label="编辑器">
      <EditorTabs />
      <div className="editor-area__body">
        {tabCount === 0 ? (
          // 空状态照 Mino 的 topbar + content 形态：eyebrow 小标题、大标题、说明、卡片。
          <div className="wb-page wb-page--center" role="status">
            <div className="wb-hero">
              <span className="wb-eyebrow">CODE</span>
              <h2 className="wb-title">还没有打开文件</h2>
              <p className="wb-sub">从左侧资源管理器选一个文件，或者直接打开快速选择。</p>
              <div className="bd-editor-empty__actions">
                <button type="button" className="wb-btn wb-btn--primary" onClick={onQuickOpen}>
                  打开文件
                  <span className="bd-editor-empty__kbd">Ctrl+P</span>
                </button>
              </div>
              {quickFiles.length > 0 ? (
                <div className="wb-card">
                  <div className="wb-card__title">{quickTitle}</div>
                  <div className="bd-editor-empty__files">
                    {quickFiles.map((path) => (
                      <button
                        key={path}
                        type="button"
                        className="wb-item wb-item--button"
                        title={path}
                        onClick={() => void openFile(path)}
                      >
                        <span className="wb-item__main">
                          <span className="wb-item__name">{baseName(path)}</span>
                          <span className="wb-item__meta">{path}</span>
                        </span>
                        <span className="wb-tag">打开</span>
                      </button>
                    ))}
                  </div>
                </div>
              ) : null}
              <div className="wb-card">
                <div className="wb-card__title">快捷键</div>
                <ul className="wb-keys">
                  <li>
                    <span className="wb-kbd">Ctrl+P</span>快速打开文件
                  </li>
                  <li>
                    <span className="wb-kbd">Ctrl+Shift+P</span>命令面板
                  </li>
                  <li>
                    <span className="wb-kbd">Ctrl+Shift+A</span>显示 / 隐藏 Agent 栏
                  </li>
                </ul>
              </div>
              <p className="wb-note">
                打开文件后会在这里看到代码；保存即写盘，热重载由核心负责。
              </p>
            </div>
          </div>
        ) : (
          <Suspense
            fallback={
              <p className="editor-loading" role="status">
                正在加载编辑器…
              </p>
            }
          >
            <EditorSurface />
          </Suspense>
        )}
      </div>
    </section>
  )
}
