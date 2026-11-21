/**
 * 底部面板（lazy chunk）：日志 / 问题 / 搜索 / 调试 / 试跑 / 设备 / 回放 七个页签。
 *
 * 这里**不再有启停按钮**：启停只有两个入口（首页大按钮 + 状态栏药丸），判据在
 * `lib/bot-action.ts`。底部面板常驻在 7 个页签上，再放一对启停按钮等于第三个入口，
 * 而且它的状态机与另外两处不一致（degraded 时一处说启动、一处说停止）。
 *
 * 七个页签共用同一块区域，高度只来自 `lib/layout.ts` 的 `--bottom-panel-height`，
 * 不另起第二套布局常量。默认导出是 React.lazy 的要求；试跑、设备与回放面板同样 **lazy**，
 * 别改成静态 import（首屏预算被钉住了，见 AGENTS.md §5.6）。
 */

import { lazy, Suspense } from 'react'
import { formatKeybinding, keybindingById } from '../../lib/keybindings'
import { useDebugStore } from '../../stores/debug-store'
import { useRunStore } from '../../stores/run-store'
import { useSearchStore } from '../../stores/search-store'
import { useWorkspaceStore, type BottomPanelTab } from '../../stores/workspace-store'
import { DebugPanel } from '../debug/debug-panel'
import { ProblemsPanel } from '../problems/problems-panel'
import { SearchPanel } from '../search/search-panel'
import { RunLog } from '../run/run-log'

/** 试跑面板：底部面板的第五个页签，按既有惯例 lazy（不静态 import）。 */
const TryRunPanel = lazy(() =>
  import('../tryrun/tryrun-panel').then((module) => ({ default: module.TryRunPanel })),
)

/** 设备面板：第六个页签，同样 lazy —— 设备能力只有真机才用得上，别进首屏。 */
const DevicePanel = lazy(() =>
  import('../device/device-panel').then((module) => ({ default: module.DevicePanel })),
)

/** 回放面板：第七个页签，lazy —— 回放是排查工具，首屏用不到它。 */
const ReplayPanel = lazy(() =>
  import('../replay/replay-panel').then((module) => ({ default: module.ReplayPanel })),
)


const TABS: readonly BottomPanelTab[] = [
  'logs',
  'problems',
  'search',
  'debug',
  'tryrun',
  'device',
  'replay',
]
const TAB_LABEL: Record<BottomPanelTab, string> = {
  logs: '日志',
  problems: '问题',
  search: '搜索',
  debug: '调试',
  tryrun: '试跑',
  device: '设备',
  replay: '回放',
}
const TAB_ID: Record<BottomPanelTab, string> = {
  logs: 'bottom-tab-logs',
  problems: 'bottom-tab-problems',
  search: 'bottom-tab-search',
  debug: 'bottom-tab-debug',
  tryrun: 'bottom-tab-tryrun',
  device: 'bottom-tab-device',
  replay: 'bottom-tab-replay',
}

/** 页签上的计数（`null` = 不显示徽标）。 */
function tabCount(
  tab: BottomPanelTab,
  logCount: number,
  searchCount: number,
  problemCount: number,
): number | null {
  switch (tab) {
    case 'logs':
      return logCount
    case 'search':
      return searchCount
    case 'problems':
      // 诊断条数是"有几条问题"的唯一可见指标，别让它只活在面板里。
      return problemCount
    case 'debug':
      return null
    case 'tryrun':
      // 试跑没有"条数"可看（回复区自带计数语义），挂徽标只会误导。
      return null
    case 'device':
      // 设备页签的"条数"是会话能力数，不是待处理事项，别挂在页签上。
      return null
    case 'replay':
      // 回放没有"待办条数"：报告是用户点出来的，挂徽标会把结果说成积压。
      return null
    default: {
      const exhaustive: never = tab
      return exhaustive
    }
  }
}

function countLabel(tab: BottomPanelTab, count: number): string {
  if (tab === 'logs') return `${count} 行`
  if (tab === 'search') return `${count} 处匹配`
  return `${count} 项`
}

function panelBody(tab: BottomPanelTab) {
  switch (tab) {
    case 'logs':
      return <RunLog />
    case 'problems':
      return <ProblemsPanel />
    case 'search':
      return <SearchPanel />
    case 'debug':
      return <DebugPanel />
    case 'tryrun':
      return (
        <Suspense fallback={<p className="panel-empty">正在加载试跑面板…</p>}>
          <TryRunPanel />
        </Suspense>
      )
    case 'device':
      return (
        <Suspense fallback={<p className="panel-empty">正在加载设备面板…</p>}>
          <DevicePanel />
        </Suspense>
      )
    case 'replay':
      return (
        <Suspense fallback={<p className="panel-empty">正在加载回放面板…</p>}>
          <ReplayPanel />
        </Suspense>
      )
    default: {
      const exhaustive: never = tab
      return exhaustive
    }
  }
}

export default function BottomPanel() {
  const tab = useWorkspaceStore((state) => state.bottomPanelTab)
  const setTab = useWorkspaceStore((state) => state.setBottomPanelTab)
  const toggleBottomPanel = useWorkspaceStore((state) => state.toggleBottomPanel)
  const logCount = useRunStore((state) => state.logs.length)
  const clearLogs = useRunStore((state) => state.clearLogs)
  const searchCount = useSearchStore((state) => state.totalMatches)
  const problemCount = useWorkspaceStore((state) => state.diagnostics.length)
  // 暂停时页签上挂一个点点提示（不改变计数语义，只是让"别的页签里有暂停"看得见）。
  const paused = useDebugStore((state) => state.paused !== null)

  return (
    <section className="bottom-panel" aria-label="底部面板">
      <header className="bottom-panel__header">
        <div className="bottom-panel__tabs" role="tablist" aria-label="底部面板页签">
          {TABS.map((item) => {
            const count = tabCount(item, logCount, searchCount, problemCount)
            return (
              <button
                key={item}
                type="button"
                role="tab"
                id={TAB_ID[item]}
                aria-label={TAB_LABEL[item]}
                aria-selected={tab === item}
                aria-controls="bottom-panel-body"
                className={`panel-tab${tab === item ? ' panel-tab--active' : ''}`}
                onClick={() => setTab(item)}
              >
                {TAB_LABEL[item]}
                {item === 'debug' && paused ? (
                  <span className="panel-tab__dot" aria-label="已暂停" />
                ) : null}
                {count === null ? null : (
                  <span className="panel-tab__count" aria-label={countLabel(item, count)}>
                    {count}
                  </span>
                )}
              </button>
            )
          })}
        </div>

        <div className="bottom-panel__actions">
          {tab === 'logs' ? (
            <button
              type="button"
              className="icon-button"
              onClick={clearLogs}
              aria-label="清空日志"
              title="清空日志"
            >
              清
            </button>
          ) : null}
          <button
            type="button"
            className="icon-button"
            onClick={() => toggleBottomPanel(true)}
            aria-label="隐藏底部面板"
            title={`隐藏底部面板（${formatKeybinding(keybindingById('toggle-bottom-panel'))}）`}
          >
            ▾
          </button>
        </div>
      </header>

      <div
        className="bottom-panel__body"
        id="bottom-panel-body"
        role="tabpanel"
        aria-labelledby={TAB_ID[tab]}
      >
        {panelBody(tab)}
      </div>
    </section>
  )
}