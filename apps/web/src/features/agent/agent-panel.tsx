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
 */

import { useEffect, useRef } from 'react'
import { agentSuggestions } from '../../lib/agent-suggestions'
import { basename } from '../../lib/paths'
import { formatClock } from '../../lib/format'
import { useBotHealth } from '../../lib/use-bot-health'
import { useAgentStore } from '../../stores/agent-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { acceptEditInEditor, undoEditInEditor } from './accept-edit'
import { ApprovalCard } from './approval-card'
import { DiffCard } from './diff-card'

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

  useEffect(() => {
    const list = listRef.current
    if (list) list.scrollTop = list.scrollHeight
  }, [messages, sending, approval, edit])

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
          disabled={sending}
          aria-label="开始新会话"
          title={
            sending
              ? '这一轮还没结束，结束才能开新会话'
              : '开始新会话（当前对话会从界面上清掉，核心那边的会话仍保留）'
          }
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

      <div className="agent__messages" ref={listRef} aria-live="polite" aria-label="Agent 消息">
        {messages.length === 0 ? (
          <p className="panel-empty">还没有对话。输入一句话开始。</p>
        ) : (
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
        )}
      </div>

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
          onAccept={() => void acceptEditInEditor()}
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
