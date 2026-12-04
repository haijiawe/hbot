/**
 * Agent 栏：消息列表 + 实时进度 + 审批卡片 + Diff 卡片 + 输入框。
 *
 * 所有内容都来自核心事件（见 `stores/agent-store.ts`），这里不编任何状态：
 * 没有会话就没有"待审阅改动"占位按钮 —— 空就是空。
 *
 * 2026-11-21 改造：这个栏此前只有"输入框 + 消息"，用户得自己想清楚说什么。现在补三件事：
 * ① **新会话**按钮（此前 `sessionId` 只能靠刷新页面清掉）；
 * ② **上下文条**（当前文件 + 清单名），让用户知道 Agent 这次看的是哪个项目；
 * ③ 会话刚开始时的**建议 chips** —— 由 `lib/agent-suggestions.ts` 按清单健康项生成，
 *    点一下只填进输入框、不自动发送（发不发是用户的决定，钱和副作用都算他的）。
 *
 * 2026-11-22 行为打磨（批次 8，**只改行为不改视觉**）：
 * ① 「新会话」在会被拒绝的状态下**直接禁用**（sending / 有待答复审批 / 有待审阅改动），
 *    理由进 `title`；`agentStore.newSession` 里的拒绝分支**保留**作兜底 ——
 *    点击与渲染之间状态可能变化（例如审批恰好在那一帧落地）。
 * ② 消息流跟随：贴底时新消息自动滚到底；用户上滚后暂停跟随并出现「跳到最新」，
 *    点它回到底部并恢复跟随。判据与 `features/run/run-log.tsx` **同一份**
 *    （`lib/log-window.ts` 的 `isAtBottom`），只是包成 `shouldFollow` 以便直接单测。
 * ③ 删掉恒不可达的**空态分支**：`agentStore.messages` 永远至少有一条开场白
 *    （`welcomeMessage()`），没有路径能把它清成空数组（详见消息列表里的注释）。
 */

import { lazy, Suspense, useCallback, useEffect, useRef, useState } from 'react'
import type { AgentSessionUsage, ToolCall } from '../../generated'
import { agentSuggestions } from '../../lib/agent-suggestions'
import { basename } from '../../lib/paths'
import { formatClock } from '../../lib/format'
import { openProject } from '../../lib/project-actions'
import { isAtBottom } from '../../lib/log-window'
import { useBotHealth } from '../../lib/use-bot-health'
import { useAgentStore } from '../../stores/agent-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { acceptEditInEditor, undoEditInEditor } from './accept-edit'
import { ApprovalCard } from './approval-card'
import { DiffCard } from './diff-card'

/**
 * Agent 栏在首屏入口里，Markdown 渲染器（react-markdown 全家桶）不能静态进来，
 * 否则首屏 JS 会多出一百多 kB。Bot 聊天是懒加载视图，静态引用不受这条约束。
 */
const ChatMarkdown = lazy(() =>
  import('../bot/chat-markdown').then((module) => ({ default: module.ChatMarkdown })),
)

// 入口预算只够面板本体；弹层代码和样式在用户点开时才拉。
const LazySessionPruneDialog = lazy(async () => ({
  default: (await import('./session-prune-dialog')).SessionPruneDialog,
}))

/**
 * 是否继续跟随（"用户还停在底部吗"）。
 *
 * 这是 `features/run/run-log.tsx` 用的**同一份判据**（`lib/log-window.ts` 的 `isAtBottom`：
 * 距底部 `LOG_FOLLOW_THRESHOLD`（4px）以内都算贴底，给亚像素与 `scrollHeight` 取整留余量），
 * 这里只把入参顺序改成 DOM 读数的自然顺序 `scrollTop / clientHeight / scrollHeight`，
 * 好处是组件里可以直接把三个读数原样喂进来，测试也不必构造 DOM。
 */
export function shouldFollow(
  scrollTop: number,
  clientHeight: number,
  scrollHeight: number,
): boolean {
  return isAtBottom(scrollTop, scrollHeight, clientHeight)
}

/** 本会话用量的短文案：没有价格时明说“未配置单价”，不拿 0 冒充免费。 */
export function sessionCostText(
  usage: AgentSessionUsage,
  promptPricePerMillion: number | null,
  completionPricePerMillion: number | null,
): string {
  const hasPrompt = promptPricePerMillion != null && promptPricePerMillion > 0
  const hasCompletion = completionPricePerMillion != null && completionPricePerMillion > 0
  if (!hasPrompt && !hasCompletion) return '未配置单价'
  const cost =
    (usage.promptTokens / 1_000_000) * (hasPrompt ? promptPricePerMillion : 0) +
    (usage.completionTokens / 1_000_000) * (hasCompletion ? completionPricePerMillion : 0)
  // 单价可能是用户自定义货币；只给数字，不强行加 ¥/$。
  const text = cost.toFixed(6)
  const trimmed = text.includes('.') ? text.replace(/0+$/, '').replace(/\.$/, '') : text
  return `估算 ${trimmed}`
}

/** 工具卡里参数的短摘要：完整 JSON 只在展开时看，列表不被一页参数撑爆。 */
function toolPreview(value: unknown, max = 220): string {
  if (value === null || value === undefined) return '—'
  const text =
    typeof value === 'string'
      ? value
      : (() => {
          try {
            return JSON.stringify(value)
          } catch {
            return String(value)
          }
        })()
  return text.length > max ? `${text.slice(0, max)}…` : text
}

function ToolCard({ call }: { call: ToolCall }) {
  const duration =
    call.finishedAt === null ? '进行中' : `${call.finishedAt - call.createdAt} ms`
  return (
    <li className="tool-card">
      <details>
        <summary>
          <span className="tool-card__name">{call.name}</span>
          <span className="tool-card__meta">
            {call.status} · {duration}
          </span>
        </summary>
        <div className="tool-card__body">
          <p className="tool-card__label">参数</p>
          <pre>{toolPreview(call.args)}</pre>
          <p className="tool-card__label">结果</p>
          <pre>{toolPreview(call.result)}</pre>
        </div>
      </details>
    </li>
  )
}

export function AgentPanel() {
  const sessionId = useAgentStore((state) => state.sessionId)
  const sessions = useAgentStore((state) => state.sessions)
  const messages = useAgentStore((state) => state.messages)
  const usage = useAgentStore((state) => state.usage)
  const draft = useAgentStore((state) => state.draft)
  const sending = useAgentStore((state) => state.sending)
  const cancelling = useAgentStore((state) => state.cancelling)
  const step = useAgentStore((state) => state.step)
  const tool = useAgentStore((state) => state.tool)
  const tools = useAgentStore((state) => state.tools)
  const edit = useAgentStore((state) => state.edit)
  const approval = useAgentStore((state) => state.approval)
  const error = useAgentStore((state) => state.error)
  const setDraft = useAgentStore((state) => state.setDraft)
  const send = useAgentStore((state) => state.send)
  const cancelTurn = useAgentStore((state) => state.cancelTurn)
  const newSession = useAgentStore((state) => state.newSession)
  const loadSessions = useAgentStore((state) => state.loadSessions)
  const loadMoreSessions = useAgentStore((state) => state.loadMoreSessions)
  const sessionsHasMore = useAgentStore((state) => state.sessionsHasMore)
  const sessionsLoadingMore = useAgentStore((state) => state.sessionsLoadingMore)
  const openSession = useAgentStore((state) => state.openSession)
  const deleteSession = useAgentStore((state) => state.deleteSession)
  const answerApproval = useAgentStore((state) => state.answerApproval)
  const rejectEdit = useAgentStore((state) => state.rejectEdit)
  const dismissError = useAgentStore((state) => state.dismissError)
  const toggleAgent = useWorkspaceStore((state) => state.toggleAgent)
  const tabs = useWorkspaceStore((state) => state.tabs)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const createdProject = useWorkspaceStore((state) => state.createdProject)
  const dismissCreatedProject = useWorkspaceStore((state) => state.dismissCreatedProject)
  const { health, manifest, entryPath } = useBotHealth()
  const [prices, setPrices] = useState<{
    prompt: number | null
    completion: number | null
  }>({ prompt: null, completion: null })
  const [pruneOpen, setPruneOpen] = useState(false)
  const [openingCreated, setOpeningCreated] = useState(false)

  useEffect(() => {
    let alive = true
    // 入口块预算只够壳与 Agent 面板；hub-api 是首屏 lazy chunk，单价按需拉。
    void import('../../lib/hub-api')
      .then(({ getHostSettings }) => getHostSettings())
      .then((settings) => {
        if (!alive || !settings) return
        setPrices({
          prompt: settings.promptPricePerMillion,
          completion: settings.completionPricePerMillion,
        })
      })
      .catch(() => {
        // 价格只是用量卡的附加信息；设置读不到时继续显示 token，不把面板弄红。
      })
    return () => {
      alive = false
    }
  }, [])

  useEffect(() => {
    // 面板可能先于项目挂载（启动台还没打开项目时没有项目库，`agent_sessions`
    // 会以 -32002 失败）。打开项目后必须重新读一次，否则下拉永远停在
    // “当前会话（未落盘）”，直到下一轮回合结束才刷新。
    void loadSessions()
  }, [loadSessions, projectRoot])

  /** Diff 里要标"未保存"的文件：目标文件在编辑器里有未保存改动。 */
  const dirtyPaths = edit
    ? edit.files
        .map((file) => file.path)
        .filter((path) => tabs.find((tab) => tab.path === path)?.dirty === true)
    : []

  const listRef = useRef<HTMLDivElement | null>(null)
  /** 是否跟随（贴底）。用户上滚 → false，出现「跳到最新」；回到底部或点它 → true。 */
  const [follow, setFollow] = useState(true)

  const scrollToLatest = useCallback(() => {
    const list = listRef.current
    if (list === null) return
    list.scrollTop = Math.max(0, list.scrollHeight - list.clientHeight)
  }, [])

  // 新消息 / 进度 / 卡片到达：**只在跟随态**贴底。用户上滚之后就别再把他拽下去
  // （他正往回读东西，自动滚动等于抢走阅读位置）。
  useEffect(() => {
    if (follow) scrollToLatest()
  }, [messages, sending, approval, edit, follow, scrollToLatest])

  const handleScroll = useCallback(() => {
    const list = listRef.current
    if (list === null) return
    // 滚回底部就自动恢复跟随（不必再点按钮）——与 run-log 的判据一致。
    setFollow(shouldFollow(list.scrollTop, list.clientHeight, list.scrollHeight))
  }, [])

  const jumpToLatest = useCallback(() => {
    setFollow(true)
    scrollToLatest()
  }, [scrollToLatest])

  /** 用户点击「打开项目」：走 `openProject`（先 flush 未保存缓冲区，失败不切）。 */
  async function openCreatedProject(): Promise<void> {
    if (createdProject === null || openingCreated) return
    setOpeningCreated(true)
    try {
      await openProject(createdProject.path)
      dismissCreatedProject()
    } catch {
      // `openProject` 已经把原因写进状态栏；卡片留着，用户可以改完手动重试。
    } finally {
      setOpeningCreated(false)
    }
  }

  // 建议只在"这一轮还没开始"时出现：已经聊起来之后，建议条只会占地方。
  // 判据用"有没有用户消息"而不是 `sessionId === null` —— 会话建立后用户清空了草稿依然不该再被推荐。
  const started = messages.some((message) => message.role === 'user')
  const suggestions = started
    ? []
    : agentSuggestions({
        entryPath,
        health,
        // 只把**已声明**的能力名给建议：未声明的列进去，Agent 会建议你检查用法，
        // 而代码里本来就不该出现它们。
        capabilities: (manifest?.capabilities ?? [])
          .filter((row) => row.declared)
          .map((row) => row.label),
      })

  /** 上下文条：Agent 能看到的"这个项目"是什么。读不到清单时如实说，不要假装。 */
  const contextName = manifest?.name ?? null
  const contextFile = activePath !== null ? basename(activePath) : null
  const hasContext = projectRoot !== null && (contextName !== null || contextFile !== null)
  const hasCurrentSession =
    sessionId !== null && sessions.some((item) => item.sessionId === sessionId)

  // 「新会话」在会被拒绝的状态下**直接禁用**：一轮还在跑、有审批等着答复、或有待审阅改动。
  // 理由进 title —— 禁用而不说为什么，用户只会以为界面坏了。
  // ⚠️ 这里只是提前拦截；`newSession` 内部同名判据必须留着（点击与渲染之间状态会变）。
  const newSessionBlocked = sending || cancelling || approval !== null || edit?.status === 'pending'
  const newSessionReason = sending
    ? '这一轮还没结束，结束才能开新会话'
    : cancelling
      ? '正在停止当前回合，等核心收口后才能开新会话'
      : approval !== null
        ? '还有待答复的审批：先批准或拒绝，才能开新会话'
        : edit?.status === 'pending'
          ? '还有待审阅的改动：先接受或拒绝，才能开新会话'
          : '开始新会话（当前对话会从界面上清掉，核心那边的会话仍保留）'

  // 打开新项目会切 workspace、停掉当前项目运行中的 Bot；Agent 还在跑时更会取消本轮。
  // 卡片可以出现，但按钮必须等本轮/审批/Diff 收口，和「新会话」同一套门闩。
  const openCreatedBlocked = newSessionBlocked
  const openCreatedReason = sending
    ? '这一轮还没结束：结束再打开，避免取消 Agent 回合'
    : cancelling
      ? '正在停止当前回合，等核心收口后再打开'
      : approval !== null
        ? '还有待答复的审批：先处理审批再打开'
        : edit?.status === 'pending'
          ? '还有待审阅的改动：先接受或拒绝再打开'
          : '打开后会切换项目；未保存的缓冲区会先 flush，失败则不切换'

  return (
    <section className="agent" aria-label="Agent">
      <header className="panel-header">
        <h2 className="panel-header__title">Agent</h2>
        <span className="panel-header__hint" title={sessionId ?? '还没有会话'}>
          {sessionId ? `会话 ${sessionId.slice(0, 8)}` : '新会话'}
        </span>
        <button
          type="button"
          className="icon-button"
          onClick={newSession}
          disabled={newSessionBlocked}
          aria-label="开始新会话"
          title={newSessionReason}
        >
          ＋
        </button>
        <button
          type="button"
          className="icon-button"
          onClick={() => toggleAgent(true)}
          aria-label="隐藏 Agent 栏"
          title="隐藏 Agent 栏（Ctrl+Shift+A）"
        >
          ›
        </button>
      </header>

      {hasContext ? (
        <p className="agent__context" title={activePath ?? ''}>
          <span className="agent__context-label">上下文</span>
          {contextName !== null ? <span className="agent__context-item">{contextName}</span> : null}
          {contextFile !== null ? (
            <span className="agent__context-item agent__context-item--muted">{contextFile}</span>
          ) : (
            <span className="agent__context-item agent__context-item--muted">没有打开文件</span>
          )}
        </p>
      ) : null}

      {usage !== null ? (
        <p className="agent__usage" title="本会话累计；旧会话没有记录时显示 0">
          <span className="agent__usage-label">本会话</span>
          <span>{usage.promptTokens.toLocaleString()} 输入</span>
          <span>{usage.completionTokens.toLocaleString()} 输出</span>
          <span>{usage.turns} 回合</span>
          <span className="agent__usage-cost">
            {sessionCostText(usage, prices.prompt, prices.completion)}
          </span>
        </p>
      ) : null}

      <div className="agent__sessions">
        <label className="agent__session-label">
          <span>历史会话</span>
          <select
            aria-label="历史会话"
            value={sessionId ?? ''}
            disabled={sending || cancelling}
            onChange={(event) => {
              const next = event.target.value
              if (next === '') {
                newSession()
                return
              }
              void openSession(next)
            }}
          >
            <option value="">当前新会话</option>
            {!hasCurrentSession && sessionId !== null ? (
              <option value={sessionId}>当前会话（未落盘）</option>
            ) : null}
            {sessions.map((item) => (
              <option
                key={item.sessionId}
                value={item.sessionId}
                disabled={item.busy}
              >
                {item.title}
                {item.busy ? '（运行中）' : ''}
              </option>
            ))}
          </select>
        </label>
        {hasCurrentSession ? (
          <button
            type="button"
            className="button button--ghost agent__session-delete"
            aria-label="删除当前会话"
            title="删除当前会话的持久化文件；正在跑的会话会先取消"
            onClick={() => {
              if (sessionId !== null) void deleteSession(sessionId)
            }}
          >
            删除
          </button>
        ) : null}
        {sessionsHasMore ? (
          <button
            type="button"
            className="button button--ghost agent__session-more"
            aria-label="加载更多会话"
            disabled={sessionsLoadingMore}
            onClick={() => void loadMoreSessions()}
          >
            {sessionsLoadingMore ? '加载中…' : '更多'}
          </button>
        ) : null}
        <button
          type="button"
          className="button button--ghost agent__session-prune"
          aria-label="清理历史会话"
          title="按条数/天数清理已落盘会话；先预演再删除"
          disabled={sending || cancelling}
          onClick={() => setPruneOpen(true)}
        >
          清理…
        </button>
      </div>

      <div
        className="agent__messages"
        ref={listRef}
        aria-live="polite"
        aria-label="Agent 消息"
        onScroll={handleScroll}
      >
        {/* 没有"空态"分支：`agentStore.messages` 初始就是 `[welcomeMessage()]`，`newSession`
            也重置成一条开场白，`send` / `agent.delta` 只追加或改写 —— 没有任何路径把它清成
            空数组。此前那个"还没有对话。输入一句话开始。"的条件恒为 false，已删除（批次 8 ③）。 */}
        <ul className="messages">
          {messages.map((message) => (
            <li key={message.id} className={`message message--${message.role}`}>
              <header className="message__meta">
                <span className="message__role">
                  {message.role === 'user' ? '你' : message.role === 'agent' ? 'Agent' : '系统'}
                </span>
                <time className="message__time" dateTime={new Date(message.at).toISOString()}>
                  {formatClock(message.at)}
                </time>
              </header>
              {message.role === 'agent' ? (
                <div className="message__text">
                  <Suspense fallback={<span>{message.text}</span>}>
                    <ChatMarkdown content={message.text} />
                  </Suspense>
                </div>
              ) : (
                <p className="message__text">{message.text}</p>
              )}
            </li>
          ))}
          {sending ? (
            <li className="message message--agent message--pending" role="status">
              <p className="message__text">Agent 正在处理…</p>
            </li>
          ) : null}
        </ul>
      </div>

      {tools.length > 0 ? (
        <details className="agent__tools">
          <summary>工具调用历史（{tools.length}）</summary>
          <ul className="tool-cards">
            {tools.map((call) => (
              <ToolCard key={call.id} call={call} />
            ))}
          </ul>
        </details>
      ) : null}

      {/* 「跳到最新」浮标：只在暂停跟随时出现。样式沿用 icon-button（Agent 栏视觉不动，
          不新增样式表规则）；位置就在消息流下方，点一下回到底部并恢复跟随。 */}
      {follow ? null : (
        <button
          type="button"
          className="icon-button agent__jump"
          onClick={jumpToLatest}
          aria-label="跳到最新消息"
          title="跳到最新消息并恢复跟随"
        >
          ↓ 跳到最新
        </button>
      )}

      {error ? (
        <div className="inline-error" role="alert">
          <span>{error}</span>
          <button
            type="button"
            className="icon-button"
            onClick={dismissError}
            aria-label="关闭错误提示"
          >
            ×
          </button>
        </div>
      ) : null}

      {createdProject !== null ? (
        <div className="agent__created" aria-label="Agent 已创建项目">
          <div className="agent__created-text">
            <strong>项目已创建：{createdProject.name}</strong>
            <span className="agent__created-path" title={createdProject.path}>
              {createdProject.path}
            </span>
          </div>
          <div className="agent__created-actions">
            <button
              type="button"
              className="button button--primary"
              disabled={openCreatedBlocked || openingCreated}
              title={openCreatedReason}
              onClick={() => void openCreatedProject()}
            >
              {openingCreated ? '打开中…' : '打开项目'}
            </button>
            <button
              type="button"
              className="icon-button"
              onClick={dismissCreatedProject}
              aria-label="关闭项目提示"
              title="先不打开；项目仍保留在磁盘上"
            >
              ×
            </button>
          </div>
        </div>
      ) : null}

      {approval ? <ApprovalCard approval={approval} onAnswer={(decision, always) => void answerApproval(decision, always)} /> : null}

      {edit ? (
        <DiffCard
          edit={edit}
          dirtyPaths={dirtyPaths}
          onAccept={(selectedHunks) => void acceptEditInEditor(selectedHunks)}
          onReject={() => void rejectEdit()}
          onUndo={() => void undoEditInEditor()}
        />
      ) : null}

      {step > 0 || tool ? (
        <p className="agent__status" role="status">
          {step > 0 ? `第 ${step} 步` : ''}
          {step > 0 && tool ? ' · ' : ''}
          {tool ? `工具 ${tool.name}（${tool.status}）` : ''}
        </p>
      ) : null}

      {suggestions.length > 0 ? (
        <ul className="agent__suggest" aria-label="可以这样问">
          {suggestions.map((suggestion) => (
            <li key={suggestion.id}>
              <button
                type="button"
                className="agent__chip"
                onClick={() => setDraft(suggestion.prompt)}
                title={suggestion.prompt}
              >
                {suggestion.label}
              </button>
            </li>
          ))}
        </ul>
      ) : null}

      <form
        className="composer"
        onSubmit={(event) => {
          event.preventDefault()
          void send(draft)
        }}
      >
        <textarea
          className="composer__input"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey) {
              event.preventDefault()
              void send(draft)
            }
          }}
          placeholder="描述你想让 Agent 做的事（Enter 发送，Shift+Enter 换行）"
          aria-label="给 Agent 的消息"
          rows={3}
        />
        <div className="composer__actions">
          {sending ? (
            <button
              type="button"
              className="button button--danger"
              onClick={() => void cancelTurn()}
              disabled={cancelling}
              aria-label="停止当前回合"
              title={
                sessionId === null
                  ? '会话 ID 还没返回；等“运行中”出现后再停止'
                  : '取消这一轮：核心用取消令牌贯穿 provider 与工具调用'
              }
            >
              {cancelling ? '停止中…' : '停止'}
            </button>
          ) : null}
          <button
            type="submit"
            className="button button--primary"
            disabled={sending || draft.trim().length === 0}
            aria-label="发送消息"
          >
            {sending ? '运行中…' : '发送'}
          </button>
        </div>
      </form>
      {pruneOpen ? (
        <Suspense fallback={null}>
          <LazySessionPruneDialog
            onClose={() => setPruneOpen(false)}
            onDone={(result) => {
              if (sessionId !== null && result.removed.includes(sessionId)) newSession()
              void loadSessions()
            }}
          />
        </Suspense>
      ) : null}
    </section>
  )
}
