/**
 * 单壳里的代码工作区。
 *
 * 从旧 `App.tsx` 抽出来的只有「编辑器 + 底部面板」这一块：活动栏、侧栏、Agent 栏、
 * 状态栏、命令面板与项目对话框全部上提到 `BotDeckShell`，这里不再渲染第二套外壳。
 * 代码工作区默认打开 `ExplorerView` 文件树；切工具只换底部页签，不再造第二个侧栏。
 */

import { lazy, Suspense } from 'react'
import '../../styles/hub-pages.css'
import {
  BOTTOM_PANEL_MAX_HEIGHT,
  BOTTOM_PANEL_MIN_HEIGHT,
} from '../../lib/layout'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { EditorArea } from '../editor/editor-area'
import { ErrorBoundary } from '../../app/error-boundary'
import { Splitter } from '../../components/splitter'

const BottomPanel = lazy(() => import('../run/bottom-panel'))

export interface CodeWorkspaceProps {
  bottomPanelVisible: boolean
}

export function CodeWorkspace({ bottomPanelVisible }: CodeWorkspaceProps) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const bottomPanelHeight = useWorkspaceStore((state) => state.layout.bottomPanelHeight)
  const setBottomPanelHeight = useWorkspaceStore((state) => state.setBottomPanelHeight)

  if (projectRoot === null) {
    return (
      <div className="bd-code-empty" role="status" aria-label="还没有打开项目">
        <h2>还没有打开项目</h2>
        <p>代码编辑器需要一个项目根。先打开项目，再从工坊项目页进入代码编辑。</p>
      </div>
    )
  }

  return (
    <div className="bd-code-workspace">
      <div className="bd-code-editor">
        <ErrorBoundary name="编辑器">
          <EditorArea />
        </ErrorBoundary>
      </div>

      {bottomPanelVisible ? (
        <>
          <Splitter
            orientation="horizontal"
            value={bottomPanelHeight}
            min={BOTTOM_PANEL_MIN_HEIGHT}
            max={BOTTOM_PANEL_MAX_HEIGHT}
            direction={-1}
            label="调整底部面板高度"
            onChange={setBottomPanelHeight}
          />
          <ErrorBoundary name="底部面板">
            <Suspense
              fallback={
                <p className="panel-empty" role="status">
                  正在加载底部面板…
                </p>
              }
            >
              <BottomPanel />
            </Suspense>
          </ErrorBoundary>
        </>
      ) : null}
    </div>
  )
}
