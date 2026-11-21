/** 状态栏：文件、脏标记、bot 启停、运行时后端、错误提示。 */

import { basename } from '../lib/paths'
import { runtimeMode } from '../lib/ipc'
import type { BotStatus } from '../lib/ipc'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'

const BOT_TEXT: Record<BotStatus, string> = {
  stopped: 'bot 已停止',
  starting: 'bot 启动中',
  running: 'bot 运行中',
  stopping: 'bot 停止中',
  degraded: 'bot 降级',
}

interface StatusBarProps {
  notice: string | null
}

export function StatusBar({ notice }: StatusBarProps) {
  const activePath = useWorkspaceStore((state) => state.activePath)
  const activeTab = useWorkspaceStore((state) =>
    state.tabs.find((tab) => tab.path === state.activePath),
  )
  const error = useWorkspaceStore((state) => state.error)
  const dismissError = useWorkspaceStore((state) => state.dismissError)
  const tabCount = useWorkspaceStore((state) => state.tabs.length)
  const botStatus = useRunStore((state) => state.status)
  const botId = useRunStore((state) => state.botId)
  const botCount = useRunStore((state) => state.bots.length)
  const busy = useRunStore((state) => state.busy)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)

  // 状态栏是**第二个启停入口**，而不是展示项（2026-11-21 首页改造）：
  // 用户在任何一面都能启停，不用先回首页。两个入口指向同一个 store 动作，
  // 所以不存在"两处状态"的问题（AGENTS.md §0.11：跨域走命令，不互相改 state）。
  //
  // 三个过渡态一律禁用：`starting` / `stopping` 期间再点，两个命令会互相打架，
  // 最终落成哪个状态取决于核心哪条先到 —— 界面上就成了"按钮按了没反应"。
  // `degraded` 算在跑：它是"跑着但不健康"，用户要能停掉它。
  const active = botStatus === 'running' || botStatus === 'starting' || botStatus === 'degraded'
  const canToggle = !busy && botCount > 0 && (botStatus === 'running' || botStatus === 'degraded' || botStatus === 'stopped')

  return (
    <footer className="status-bar" aria-label="状态栏">
      <div className="status-bar__left">
        {activePath ? (
          <span className="status-bar__item" title={activePath}>
            {basename(activePath)}
            {activeTab?.dirty ? ' ●' : ''}
          </span>
        ) : (
          <span className="status-bar__item status-bar__item--muted">未打开文件</span>
        )}
        <button
          type="button"
          className={'status-bar__item status-bar__bot status-bar__bot--' + botStatus + ' status-bar__bot--action'}
          disabled={!canToggle}
          onClick={() => {
            if (active) void stop()
            else void start()
          }}
          aria-label={BOT_TEXT[botStatus] + '，点击' + (active ? '停止' : '启动')}
          title={
            botCount === 0
              ? '这个项目还没有可启动的 bot'
              : (active ? '停止 ' : '启动 ') + (botId.length > 0 ? botId : 'bot')
          }
        >
          <span className={'status-dot status-dot--' + botStatus} aria-hidden="true" />
          {BOT_TEXT[botStatus]}
          {botId.length > 0 ? '（' + botId + '）' : ''}
          {botCount > 0 ? (
            <span className="status-bar__bot-action" aria-hidden="true">
              {active ? '停止' : '启动'}
            </span>
          ) : null}
        </button>
        {notice ? (
          <span className="status-bar__item status-bar__notice" role="status">
            {notice}
          </span>
        ) : null}
        {error ? (
          <span className="status-bar__item status-bar__error" role="alert">
            {error}
            <button
              type="button"
              className="status-bar__dismiss"
              onClick={dismissError}
              aria-label="关闭错误提示"
            >
              ×
            </button>
          </span>
        ) : null}
      </div>
      <div className="status-bar__right">
        <span className="status-bar__item status-bar__item--muted">{tabCount} 个标签</span>
        <span className="status-bar__item status-bar__item--muted">
          {runtimeMode() === 'tauri' ? 'Tauri' : '浏览器 mock'}
        </span>
      </div>
    </footer>
  )
}
