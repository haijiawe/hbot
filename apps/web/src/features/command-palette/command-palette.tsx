/**
 * 命令面板 / 快速打开：共用一层 UI，两种模式。
 *
 * 命令表**派生**自 `lib/keybindings.ts`（docs/06-ide.md §10：键位表是唯一真源，命令面板
 * 从同一张表生成）：标题、分类、组合键都从表里来，组件不写键名。只有措辞或启用条件
 * 与表不同的命令才覆盖 `title`/`disabled`；
 * `Record<PaletteBoundId, KeybindingAction>` 让"表里加了一条键位、面板忘了接"变成编译错误。
 *
 * 动作只调用 store / `dispatch()`，不在这里直接碰 DOM 或磁盘。
 */

import { useEffect, useMemo, useRef, useState } from 'react'
import '../../styles/command-palette.css'
import { jumpToProblem } from '../../app/use-global-keybindings'
import { closeActiveTab } from '../../lib/close-tab'
import { requestInlineEdit } from '../../lib/inline-edit'
import {
  KEYBINDINGS,
  formatKeybinding,
  type Keybinding,
  type KeybindingId,
} from '../../lib/keybindings'
import { SIDEBAR_VIEWS, SIDEBAR_VIEW_TITLES } from '../../lib/layout'
import { flattenFiles, fuzzyMatch } from '../../lib/paths'
import { openSearch } from '../search/open-search'
import { useDebugStore } from '../../stores/debug-store'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'

export type PaletteMode = 'commands' | 'files'

interface PaletteItem {
  id: string
  title: string
  hint?: string
  keys?: string
  disabled?: boolean
  /** 执行后不关闭面板（例如从命令切到快速打开）。 */
  keepOpen?: boolean
  run: () => void
}

interface CommandPaletteProps {
  mode: PaletteMode
  onClose: () => void
  onNotice: (message: string) => void
}

/**
 * 会出现在命令面板里的键位。
 *
 * 排除两种：命令面板自己（在面板里再开面板没有意义）与 `scope: 'editor'` 的键位
 * （格式化由 Monaco 执行，全局层与面板都没有执行通道 —— 列出来只会是"点了没反应"）。
 */
type PaletteBoundId = Exclude<KeybindingId, 'command-palette' | 'format-document'>

/** 调试四条命令：标题要走「调试：X」前缀，且没有暂停现场时整组禁用。 */
const DEBUG_BOUND_IDS: ReadonlySet<KeybindingId> = new Set<KeybindingId>([
  'debug-continue',
  'debug-step-over',
  'debug-step-into',
  'debug-step-out',
])

/** 一条命令里"表里没有"的那部分：动作，以及需要覆盖的措辞/启用条件。 */
interface KeybindingAction {
  run: () => void
  title?: string
  hint?: string
  disabled?: boolean
  keepOpen?: boolean
}

function isPaletteBinding(binding: Keybinding): binding is Keybinding & { id: PaletteBoundId } {
  return binding.id !== 'command-palette' && binding.scope !== 'editor'
}

export function CommandPalette({ mode: initialMode, onClose, onNotice }: CommandPaletteProps) {
  const [mode, setMode] = useState<PaletteMode>(initialMode)
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const inputRef = useRef<HTMLInputElement | null>(null)

  const files = useWorkspaceStore((state) => state.files)
  const tabs = useWorkspaceStore((state) => state.tabs)
  const agentCollapsed = useWorkspaceStore((state) => state.layout.agentCollapsed)
  const bottomPanelCollapsed = useWorkspaceStore((state) => state.layout.bottomPanelCollapsed)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const saveActive = useWorkspaceStore((state) => state.saveActive)
  const saveAll = useWorkspaceStore((state) => state.saveAll)
  const toggleAgent = useWorkspaceStore((state) => state.toggleAgent)
  const toggleBottomPanel = useWorkspaceStore((state) => state.toggleBottomPanel)
  const setBottomPanelTab = useWorkspaceStore((state) => state.setBottomPanelTab)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const closedTabs = useWorkspaceStore((state) => state.closedTabs)
  const reopenClosedTab = useWorkspaceStore((state) => state.reopenClosedTab)
  const cycleTab = useWorkspaceStore((state) => state.cycleTab)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const debugPaused = useDebugStore((state) => state.paused !== null)
  const debugResume = useDebugStore((state) => state.resume)
  const debugStep = useDebugStore((state) => state.step)

  useEffect(() => {
    inputRef.current?.focus()
  }, [])

  const commands = useMemo<PaletteItem[]>(() => {
    // 每个键位对应的动作。类型是 Record：表里新增一条而这里漏写，直接编译失败。
    const actions: Record<PaletteBoundId, KeybindingAction> = {
      'quick-open': {
        title: '快速打开文件…',
        keepOpen: true,
        run: () => setMode('files'),
      },
      'global-search': { run: () => openSearch() },
      save: { run: () => void saveActive() },
      'save-all': { run: () => void saveAll() },
      'close-tab': {
        title: '关闭当前标签',
        disabled: activePath === null,
        run: () => closeActiveTab(),
      },
      'reopen-tab': {
        title: '重新打开关闭的标签',
        disabled: closedTabs.length === 0,
        run: () => void reopenClosedTab(),
      },
      'next-tab': {
        title: '下一个标签',
        disabled: tabs.length < 2,
        run: () => cycleTab(1),
      },
      'previous-tab': {
        title: '上一个标签',
        disabled: tabs.length < 2,
        run: () => cycleTab(-1),
      },
      'inline-edit': {
        run: () => {
          // 快捷键层不判有没有选区，命令面板也一样：没有可编辑的编辑器时给一句提示，
          // 而不是"点了没反应"。
          if (!requestInlineEdit()) onNotice('行内编辑：先把光标放进编辑器')
        },
      },
      'run-bot': { title: '启动 bot', run: () => void start() },
      'stop-bot': { title: '停止 bot', run: () => void stop() },
      'toggle-agent': {
        title: agentCollapsed ? '显示 Agent 栏' : '隐藏 Agent 栏',
        run: () => toggleAgent(),
      },
      'toggle-bottom-panel': {
        title: bottomPanelCollapsed ? '显示底部面板' : '隐藏底部面板',
        run: () => toggleBottomPanel(),
      },
      'problems-panel': {
        title: '打开问题面板',
        run: () => setBottomPanelTab('problems'),
      },
      // F8 / Shift+F8 与快捷键走同一个函数（问题导航只有一份实现）。
      'next-problem': { run: () => jumpToProblem(1) },
      'previous-problem': { run: () => jumpToProblem(-1) },
      'debug-continue': {
        title: '调试：继续',
        disabled: !debugPaused,
        run: () => void debugResume(),
      },
      'debug-step-over': {
        title: '调试：单步跳过',
        disabled: !debugPaused,
        run: () => void debugStep('over'),
      },
      'debug-step-into': {
        title: '调试：单步进入',
        disabled: !debugPaused,
        run: () => void debugStep('into'),
      },
      'debug-step-out': {
        title: '调试：单步跳出',
        disabled: !debugPaused,
        run: () => void debugStep('out'),
      },
    }

    const bindings = KEYBINDINGS.filter(isPaletteBinding)
    const toItem = (binding: Keybinding & { id: PaletteBoundId }): PaletteItem => {
      const action = actions[binding.id]
      return {
        id: `key:${binding.id}`,
        title: action.title ?? binding.title,
        hint: action.hint,
        keys: formatKeybinding(binding),
        disabled: action.disabled,
        keepOpen: action.keepOpen,
        run: action.run,
      }
    }

    const quickOpen = bindings.filter((binding) => binding.id === 'quick-open')
    const regular = bindings.filter(
      (binding) => binding.id !== 'quick-open' && !DEBUG_BOUND_IDS.has(binding.id),
    )
    const debug = bindings.filter((binding) => DEBUG_BOUND_IDS.has(binding.id))

    return [
      // 「快速打开文件…」固定在首项：它是这一层的第二模式，不是普通命令。
      ...quickOpen.map(toItem),
      ...regular.map(toItem),
      // 调试段：面板入口在前，四条单步命令在后（没有暂停现场时它们整组是禁用的）。
      { id: 'debug.panel', title: '打开调试面板', run: () => setBottomPanelTab('debug') },
      ...debug.map(toItem),
      // 侧栏八面：标题与顺序都来自 `lib/layout.ts`，面板不另抄一份面枚举。
      ...SIDEBAR_VIEWS.map((view) => ({
        id: `view.${view}`,
        title: `打开${SIDEBAR_VIEW_TITLES[view]}`,
        run: () => setSidebarView(view),
      })),
      // 项目两条放在末尾：它们没有快捷键，也不抢首项。
      {
        id: 'project.open',
        title: '打开项目…',
        hint: '浏览或粘贴路径',
        run: () => showProjectDialog('open'),
      },
      {
        id: 'project.create',
        title: '新建项目…',
        hint: '浏览或粘贴路径',
        run: () => showProjectDialog('create'),
      },
      {
        id: 'project.remote',
        title: '连接远程 runtime…',
        hint: 'ws(s):// 地址 + token',
        run: () => showProjectDialog('remote'),
      },
    ]
  }, [
    agentCollapsed,
    activePath,
    bottomPanelCollapsed,
    closedTabs,
    cycleTab,
    debugPaused,
    debugResume,
    debugStep,
    onNotice,
    reopenClosedTab,
    saveActive,
    saveAll,
    setBottomPanelTab,
    setSidebarView,
    showProjectDialog,
    start,
    stop,
    tabs,
    toggleAgent,
    toggleBottomPanel,
  ])

  const fileItems = useMemo<PaletteItem[]>(() => {
    const openPaths = new Set(tabs.map((tab) => tab.path))
    return flattenFiles(files).map((path) => ({
      id: `file:${path}`,
      title: path,
      hint: openPaths.has(path) ? '已打开' : undefined,
      run: () => void openFile(path),
    }))
  }, [files, tabs, openFile])

  const items = useMemo(() => {
    const source = mode === 'commands' ? commands : fileItems
    return source.filter((item) => fuzzyMatch(item.title, query))
  }, [commands, fileItems, mode, query])

  // 换模式就清空查询：命令的查询串（"快速打开"）在文件列表里一个都匹配不上，
  // 不清的话用户切过去看到的是「没有匹配项」，还得自己删一串字——看起来就像快速打开坏了。
  useEffect(() => {
    setQuery('')
  }, [mode])

  useEffect(() => {
    setIndex(0)
  }, [mode, query])

  function execute(item: PaletteItem | undefined): void {
    if (!item || item.disabled) return
    item.run()
    if (!item.keepOpen) onClose()
  }

  const activeId = items.length > 0 ? `palette-option-${index}` : undefined
  const title = mode === 'commands' ? '命令面板' : '快速打开文件'

  return (
    <div className="palette-backdrop" onMouseDown={onClose}>
      <div
        className="palette"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="palette__search">
          <span className="palette__prompt" aria-hidden="true">
            {mode === 'commands' ? '>' : '⌕'}
          </span>
          <input
            ref={inputRef}
            className="palette__input"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'ArrowDown') {
                event.preventDefault()
                setIndex((current) => (items.length === 0 ? 0 : (current + 1) % items.length))
              } else if (event.key === 'ArrowUp') {
                event.preventDefault()
                setIndex((current) =>
                  items.length === 0 ? 0 : (current - 1 + items.length) % items.length,
                )
              } else if (event.key === 'Enter') {
                event.preventDefault()
                execute(items[index])
              } else if (event.key === 'Escape') {
                event.preventDefault()
                if (mode === 'files' && initialMode === 'commands') setMode('commands')
                else onClose()
              } else if (event.key === 'Backspace' && query.length === 0 && mode === 'files') {
                event.preventDefault()
                setMode('commands')
              }
            }}
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-list"
            aria-autocomplete="list"
            aria-activedescendant={activeId}
            aria-label={mode === 'commands' ? '输入命令' : '输入文件名'}
            placeholder={mode === 'commands' ? '输入命令…' : '按路径模糊搜索…'}
            autoComplete="off"
            spellCheck={false}
          />
        </div>

        {items.length === 0 ? (
          <p className="panel-empty" role="status">
            没有匹配项。
          </p>
        ) : (
          <ul className="palette__list" id="palette-list" role="listbox" aria-label="结果">
            {items.map((item, itemIndex) => (
              <li
                key={item.id}
                id={`palette-option-${itemIndex}`}
                role="option"
                aria-selected={itemIndex === index}
                aria-disabled={item.disabled}
                className={`palette__item${itemIndex === index ? ' palette__item--active' : ''}${
                  item.disabled ? ' palette__item--disabled' : ''
                }`}
                onMouseEnter={() => setIndex(itemIndex)}
                onClick={() => execute(item)}
              >
                <span className="palette__title">{item.title}</span>
                {item.hint ? <span className="palette__hint">{item.hint}</span> : null}
                {item.keys ? <kbd className="palette__keys">{item.keys}</kbd> : null}
              </li>
            ))}
          </ul>
        )}

        <footer className="palette__footer">
          <span>↑↓ 选择</span>
          <span>Enter 执行</span>
          <span>Esc {mode === 'files' && initialMode === 'commands' ? '返回命令' : '关闭'}</span>
        </footer>
      </div>
    </div>
  )
}
