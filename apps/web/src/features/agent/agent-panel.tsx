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

import { useCallback, useEffect, useRef, useState } from 'react'
import { agentSuggestions } from '../../lib/agent-suggestions'
import { basename } from '../../lib/paths'
import { formatClock } from '../../lib/format'
import { isAtBottom } from '../../lib/log-window'
import { useBotHealth } from '../../lib/use-bot-health'
import { useAgentStore } from '../../stores/agent-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { acceptEditInEditor, undoEditInEditor } from './accept-edit'
import { ApprovalCard } from './approval-card'
import { DiffCard } from './diff-card'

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

export function AgentPanel() {
  const sessionId = useAgentStore((state) => state.sessionId)
  const messages = useAgentStore((state) => state.messages)
  const draft = useAgentStore((state) => state.draft)
  const sending = useAgentStore((state) => state.sending)
  const step = useAgentStore((state) => state.step)
  const tool = useAgentStore((state) => state.tool)
  const edit = useAgentStore((state) => state.edit)
  const approval = useAgentStore((state) => state.approval)
  const error = useAgentStore((state) => state.error)
  const setDraft = useAgentStore((state) => state.setDraft)
  const send = useAgentStore((state) => state.send)
  const newSession = useAgentStore((state) => state.newSession)
  const answerApproval = useAgentStore((state) => state.answerApproval)
  const rejectEdit = useAgentStore((state) => state.rejectEdit)
  const dismissError = useAgentStore((state) => state.dismissError)
  const toggleAgent = useWorkspaceStore((state) => state.toggleAgent)
  const tabs = useWorkspaceStore((state) => state.tabs)
  const activePath = useWorkspaceStore((state) => state.activePath)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const { health, manifest, entryPath } = useBotHealth()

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

  // 「新会话」在会被拒绝的状态下**直接禁用**：一轮还在跑、有审批等着答复、或有待审阅改动。
  // 理由进 title —— 禁用而不说为什么，用户只会以为界面坏了。
  // ⚠️ 这里只是提前拦截；`newSession` 内部同名判据必须留着（点击与渲染之间状态会变）。
  const newSessionBlocked = sending || approval !== null || edit?.status === 'pending'
  const newSessionReason = sending
    ? '这一轮还没结束，结束才能开新会话'
    : approval !== null
      ? '还有待答复的审批：先批准或拒绝，才能开新会话'
      : edit?.status === 'pending'
        ? '还有待审阅的改动：先接受或拒绝，才能开新会话'
        : '开始新会话（当前对话会从界面上清掉，核心那边的会话仍保留）'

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
              <p className="message__text">{message.text}</p>
            </li>
          ))}
          {sending ? (
            <li className="message message--agent message--pending" role="status">
              <p className="message__text">Agent 正在处理…</p>
            </li>
          ) : null}
        </ul>
      </div>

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
          <button
            type="submit"
            className="button button--primary"
            disabled={sending || draft.trim().length === 0}
            aria-label="发送消息"
          >
            {sending ? '发送中…' : '发送'}
          </button>
        </div>
      </form>
    </section>
  )
}
