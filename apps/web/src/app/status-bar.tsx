/** 状态栏：文件、脏标记、bot 启停、运行时后端、错误提示。 */

import { BOT_STATUS_LABEL, primaryAction, statusDotClass } from '../lib/bot-action'
import { runtimeMode } from '../lib/ipc'
import { basename } from '../lib/paths'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'

interface StatusBarProps {
  notice: string | null
}

export function StatusBar({ notice }: StatusBarProps) {
  const activePath = useWorkspaceStore((state) => state.activePath)
  const activeTab = useWorkspaceStore((state) =>
    state.tabs.find((tab) => tab.path === state.activePath),
  )
  const workspaceError = useWorkspaceStore((state) => state.error)
  const dismissWorkspaceError = useWorkspaceStore((state) => state.dismissError)
  const tabCount = useWorkspaceStore((state) => state.tabs.length)
  const botStatus = useRunStore((state) => state.status)
  const botId = useRunStore((state) => state.botId)
  const botCount = useRunStore((state) => state.bots.length)
  const busy = useRunStore((state) => state.busy)
  const runError = useRunStore((state) => state.error)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const dismissRunError = useRunStore((state) => state.dismissError)

  // 状态栏是**第二个启停入口**（第一个是首页大按钮），而不是展示项：
  // 用户在任何一面都能启停，不用先回首页。判据只来自 `lib/bot-action.ts` ——
  // 同一状态在首页与这里给出相反动作，是以前最刺眼的一类 bug（degraded 时首页说"启动"，
  // 这里说"停止"；按下去核心回 -32003）。两个入口指向同一份状态机与同一组 store 动作。
  //
  // 过渡态（starting / stopping）两处都禁用：再点一次会让 start/stop 互相打架，
  // 最终落成哪个状态取决于核心哪条先到，界面上就成了"按钮按了没反应"。
  // degraded 算在跑：它是"跑着但不健康"，主动作是**停止**，用户要能把它停掉。
  const action = primaryAction(botStatus)
  // 没有声明 bot 时没有可启动的对象：这不是状态问题，是项目缺 bots.json 条目。
  const noBot = botCount === 0
  const disabled = action.disabled || busy || noBot
  const botLabel = 'bot ' + BOT_STATUS_LABEL[botStatus]
  const ariaLabel = noBot
    ? '这个项目还没有可启动的 bot'
    : disabled
      ? botLabel + '（处理中，暂不可操作）'
      : botLabel + '，点击' + action.label
  const title = noBot
    ? '这个项目还没有可启动的 bot'
    : disabled
      ? '处理中：等状态落定再操作'
      : action.label + ' ' + (botId.length > 0 ? botId : 'bot')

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
          disabled={disabled}
          onClick={() => {
            if (action.kind === 'stop') void stop()
            else void start()
          }}
          aria-label={ariaLabel}
          title={title}
        >
          <span className={statusDotClass(botStatus)} aria-hidden="true" />
          {botLabel}
          {botId.length > 0 ? '（' + botId + '）' : ''}
          {noBot ? null : (
            <span className="status-bar__bot-action" aria-hidden="true">
              {action.label}
            </span>
          )}
        </button>
        {/*
         * 运行态错误必须在这里有一处渲染：底部面板收起时（首页整页最常见），
         * 启动失败曾经唯一显示在 RunControls 里，收起后就成了"点了没反应"。
         * 状态栏只读两个 store、不写（合规）：dismiss 调的是 store 自己的动作。
         */}
        {runError ? (
          <span className="status-bar__item status-bar__error" role="alert">
            {runError}
            <button
              type="button"
              className="status-bar__dismiss"
              onClick={dismissRunError}
              aria-label="关闭运行错误提示"
            >
              ×
            </button>
          </span>
        ) : null}
        {notice ? (
          <span className="status-bar__item status-bar__notice" role="status">
            {notice}
          </span>
        ) : null}
        {workspaceError ? (
          <span className="status-bar__item status-bar__error" role="alert">
            {workspaceError}
            <button
              type="button"
              className="status-bar__dismiss"
              onClick={dismissWorkspaceError}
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
