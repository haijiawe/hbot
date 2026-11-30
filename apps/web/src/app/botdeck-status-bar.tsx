/**
 * BotDeck 状态栏：26px 全宽条。
 *
 * 只展示当前壳层的上下文与两个 store 的真实错误；启停放在 header / 页面主按钮，
 * 状态栏不再抢第三个启停入口，避免同一状态出现互相矛盾的动作。
 */

import { BotDeckIcon } from './botdeck-icons'
import type { ShellView } from './botdeck-sidebar'
import type { StudioPage } from '../features/studio/studio-pages'
import { BOT_STATUS_LABEL, statusDotClass } from '../lib/bot-action'
import { runtimeMode } from '../lib/ipc'
import { basename } from '../lib/paths'
import { projectName } from '../lib/project-facts'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'

export interface BotDeckStatusBarProps {
  view: ShellView
  studioPage: StudioPage
  notice: string | null
}

const STUDIO_LABEL: Record<StudioPage, string> = {
  overview: 'Bot 工作台',
  templates: '模板库',
  roles: '角色库',
}

export function BotDeckStatusBar({ view, studioPage, notice }: BotDeckStatusBarProps) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const activeTab = useWorkspaceStore((state) =>
    state.tabs.find((tab) => tab.path === state.activePath),
  )
  const workspaceError = useWorkspaceStore((state) => state.error)
  const dismissWorkspaceError = useWorkspaceStore((state) => state.dismissError)
  const botStatus = useRunStore((state) => state.status)
  const botId = useRunStore((state) => state.botId)
  const bots = useRunStore((state) => state.bots)
  const runError = useRunStore((state) => state.error)
  const dismissRunError = useRunStore((state) => state.dismissError)

  const currentBot = bots.find((bot) => bot.botId === botId) ?? bots[0] ?? null
  const currentStatus = currentBot?.status ?? botStatus
  const shortBotId = botId.length > 8 ? botId.slice(0, 8) : botId
  const projectFolder = projectName('', projectRoot)
  const projectLabel = projectFolder === '未打开项目' ? '当前项目' : projectFolder
  const pageLabel =
    view === 'studio' ? STUDIO_LABEL[studioPage] : view === 'project' ? 'Bot 工作面' : '代码编辑'

  const left =
    view === 'code'
      ? activePath === null
        ? '未打开文件'
        : `${basename(activePath)}${activeTab?.dirty ? ' ●' : ''}`
      : view === 'hub'
        ? currentBot
          ? `当前 Bot · ${currentBot.name}`
          : '当前 Bot'
        : currentBot
          ? `${currentBot.name} · ${pageLabel}`
          : `${projectLabel} · ${pageLabel}`

  return (
    <footer className="bd-statusbar" aria-label="状态栏">
      <div className="bd-statusbar__left">
        <span className="bd-statusbar__item bd-statusbar__item--strong" title={projectRoot ?? ''}>
          {left}
        </span>
        <span className="bd-statusbar__sep" />
        <span className="bd-statusbar__item" title={botId}>
          <span className={statusDotClass(currentStatus)} aria-hidden="true" />
          {BOT_STATUS_LABEL[currentStatus]}
          {shortBotId.length > 0 ? ` · ${shortBotId}` : ''}
        </span>
        {runError ? (
          <span className="bd-statusbar__error" role="alert">
            {runError}
            <button type="button" onClick={dismissRunError} aria-label="关闭运行错误">
              ×
            </button>
          </span>
        ) : null}
        {workspaceError ? (
          <span className="bd-statusbar__error" role="alert">
            {workspaceError}
            <button type="button" onClick={dismissWorkspaceError} aria-label="关闭工作区错误">
              ×
            </button>
          </span>
        ) : null}
        {notice ? (
          <span className="bd-statusbar__notice" role="status">
            {notice}
          </span>
        ) : null}
      </div>
      <div className="bd-statusbar__right">
        <span className="bd-statusbar__item">{runtimeMode()}</span>
        <span className="bd-statusbar__sep" />
        <span className="bd-statusbar__item">
          <BotDeckIcon name="shield" size={12} />
          单壳 · Rust/Tauri
        </span>
      </div>
    </footer>
  )
}
