/**
 * 启动台的嵌入页面：能力 / 设置 / 作业看板 / 文档。
 *
 * 这些页面本身是懒加载的；这一层只负责页头与卡片壳，体积很小。
 */

import { Suspense, lazy } from 'react'
import '../../styles/hub-pages.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { LoadingRows } from './loading-rows'

const CapabilitiesView = lazy(() =>
  import('../workbench/capabilities-view').then((m) => ({ default: m.CapabilitiesView })),
)
const DocsView = lazy(() => import('../workbench/docs-view').then((m) => ({ default: m.DocsView })))
const JobsBoardView = lazy(() =>
  import('../workbench/jobs-board-view').then((m) => ({ default: m.JobsBoardView })),
)
const SettingsView = lazy(() =>
  import('../settings/settings-view').then((m) => ({ default: m.SettingsView })),
)

export function HubCapabilitiesPage({ onOpenDev }: { onOpenDev?: () => void }) {
  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="layers" size={13} />
            CAPABILITIES
          </span>
          <h1 className="bd-title">能力中心</h1>
          <p className="bd-sub">
            声明、功能包、Bot 默认与运行时目录。能力不等于 Bot 本体；人设、提示词、模型和入口代码在开发页。
          </p>
        </div>
        {onOpenDev ? (
          <div className="bd-page__actions">
            <button type="button" className="bd-btn" onClick={onOpenDev}>
              <BotDeckIcon name="bot" size={14} />
              去开发 · Bot 本体
            </button>
          </div>
        ) : null}
      </div>
      <section className="bd-card bd-card--embed">
        <Suspense fallback={<LoadingRows rows={4} label="正在载入能力清单" />}>
          <CapabilitiesView />
        </Suspense>
      </section>
    </div>
  )
}

export function HubSettingsPage() {
  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="settings" size={13} />
            SETTINGS
          </span>
          <h1 className="bd-title">设置</h1>
          <p className="bd-sub">运行模式、主题、布局与设备设置。</p>
        </div>
      </div>
      <section className="bd-card bd-card--embed">
        <Suspense fallback={<LoadingRows rows={4} label="正在载入设置" />}>
          <SettingsView />
        </Suspense>
      </section>
    </div>
  )
}

export function HubBoardPage() {
  return (
    <div className="bd-page">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="board" size={13} />
            JOBS & WAITS
          </span>
          <h1 className="bd-title">作业看板</h1>
          <p className="bd-sub">定时器、等待与运行中的任务，来自作业快照。</p>
        </div>
      </div>
      <Suspense fallback={<LoadingRows rows={4} label="正在载入作业看板" />}>
        <JobsBoardView />
      </Suspense>
    </div>
  )
}

export function HubDocsPage() {
  return (
    <div className="bd-page bd-page--docs">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="docs" size={13} />
            PROJECT DOCS
          </span>
          <h1 className="bd-title">设计文档</h1>
          <p className="bd-sub">项目 docs 目录下的 Markdown；与磁盘同一份内容。</p>
        </div>
      </div>
      <Suspense fallback={<LoadingRows rows={4} label="正在载入文档" />}>
        <DocsView />
      </Suspense>
    </div>
  )
}
