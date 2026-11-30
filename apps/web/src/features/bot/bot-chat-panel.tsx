/**
 * 当前 Bot 的正式会话面板。
 *
 * 启动页、Bot 详情、角色扮演驾驶舱共用同一套 `bot_session_*` 链路：
 * - 会话写在当前项目的 `.hbot/bot_sessions/<bot>/`，刷新/重启后还能继续；
 * - 首次打开自动选最近会话，没有会话就新建一份；
 * - 有角色卡时开场白由后端按真实 first_mes 写入，刷新不会重复插入；
 * - 不接工具、不经过 Agent 会话，历史也不只活在这个组件里。
 */

import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { errorMessage } from '../../lib/format'
import {
  chatBotSession,
  createBotSession,
  deleteBotSession,
  getBotSession,
  listBotSessions,
  regenerateBotSession,
  renameBotSession,
} from '../../lib/hub-api'
import type {
  BotChatContextView,
  BotSessionSummary,
  BotSessionView,
} from '../../lib/ipc'
import '../../styles/bot-chat.css'

// 运行时联调只在用户切到该页签时才加载；首屏仍只付本地试聊的成本。
const BotLiveTrial = lazy(() => import('./bot-live-trial'))

export function BotChatPanel({
  botId,
  botName,
  title = '和这个 Bot 试聊',
  compact = false,
}: {
  botId: string
  botName?: string
  title?: string
  compact?: boolean
}) {
  const [sessions, setSessions] = useState<BotSessionSummary[]>([])
  const [activeId, setActiveId] = useState<string | null>(null)
  const [session, setSession] = useState<BotSessionView | null>(null)
  const [input, setInput] = useState('')
  const [mode, setMode] = useState<'trial' | 'live'>('trial')
  const [loading, setLoading] = useState(true)
  const [sending, setSending] = useState(false)
  const [renaming, setRenaming] = useState(false)
  const [titleDraft, setTitleDraft] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [replyContext, setReplyContext] = useState<BotChatContextView | null>(null)
  const logRef = useRef<HTMLDivElement>(null)

  const busy = loading || sending
  const lastTurnAt = session?.turns.at(-1)?.at

  useEffect(() => {
    const log = logRef.current
    if (!log) return
    log.scrollTop = log.scrollHeight
  }, [activeId, lastTurnAt, sending])

  useEffect(() => {
    let cancelled = false
    setLoading(true)
    setError(null)
    setSession(null)
    setSessions([])
    setActiveId(null)
    setReplyContext(null)
    setRenaming(false)
    void (async () => {
      try {
        const list = await listBotSessions(botId)
        if (cancelled) return
        if (list.length === 0) {
          const created = await createBotSession(botId)
          if (cancelled) return
          setSessions([summaryOf(created)])
          setSession(created)
          setActiveId(created.id)
          return
        }
        setSessions(list)
        const first = list[0]
        if (!first) return
        setActiveId(first.id)
        const view = await getBotSession(botId, first.id)
        if (cancelled) return
        setSession(view)
        setReplyContext(null)
      } catch (cause) {
        if (!cancelled) setError(errorMessage(cause))
      } finally {
        if (!cancelled) setLoading(false)
      }
    })()
    return () => {
      cancelled = true
    }
  }, [botId])

  async function selectSession(sessionId: string): Promise<void> {
    if (busy || sessionId === activeId) return
    setActiveId(sessionId)
    setSession(null)
    setLoading(true)
    setError(null)
    setRenaming(false)
    setReplyContext(null)
    try {
      const view = await getBotSession(botId, sessionId)
      setSession(view)
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }

  async function newSession(): Promise<void> {
    if (busy) return
    setLoading(true)
    setError(null)
    setRenaming(false)
    setReplyContext(null)
    try {
      const created = await createBotSession(botId)
      setSession(created)
      setActiveId(created.id)
      setSessions((current) => upsertSummary(current, summaryOf(created)))
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }

  async function send(): Promise<void> {
    if (busy || activeId === null) return
    const text = input.trim()
    if (text === '') return
    setSending(true)
    setError(null)
    try {
      const result = await chatBotSession(botId, activeId, text)
      setSession(result.session)
      setSessions((current) => upsertSummary(current, summaryOf(result.session)))
      setReplyContext(result.reply.context ?? null)
      setInput('')
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setSending(false)
    }
  }

  // 只重生成最后一条回复：保留它之前的 user 消息，不引入分支或 swipe。
  async function regenerate(): Promise<void> {
    if (activeId === null || !canRegenerate) return
    setSending(true)
    setError(null)
    try {
      const result = await regenerateBotSession(botId, activeId)
      setSession(result.session)
      setSessions((current) => upsertSummary(current, summaryOf(result.session)))
      setReplyContext(result.reply.context ?? null)
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setSending(false)
    }
  }

  async function submitRename(): Promise<void> {
    if (busy || activeId === null) return
    const title = titleDraft.trim()
    if (title === '') {
      setError('对话标题不能为空。')
      return
    }
    setSending(true)
    setError(null)
    try {
      const summary = await renameBotSession(botId, activeId, title)
      setSession((current) => (current ? { ...current, title: summary.title, updatedAt: summary.updatedAt } : current))
      setSessions((current) => upsertSummary(current, summary))
      setRenaming(false)
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setSending(false)
    }
  }

  async function removeSession(): Promise<void> {
    if (busy || activeId === null || session === null) return
    if (!window.confirm(`删除对话“${session.title}”？对话文件会从项目里移除，不能恢复。`)) return
    setLoading(true)
    setError(null)
    setRenaming(false)
    setReplyContext(null)
    try {
      await deleteBotSession(botId, activeId)
      const remaining = sessions.filter((item) => item.id !== activeId)
      setSessions(remaining)
      setSession(null)
      setActiveId(null)
      if (remaining.length > 0) {
        const next = remaining[0]
        if (next) {
          setActiveId(next.id)
          const view = await getBotSession(botId, next.id)
          setSession(view)
          return
        }
      }
      // 删除最后一份（或文件已不存在）时补一份新会话；失败就等用户手动重试。
      const created = await createBotSession(botId)
      setSession(created)
      setActiveId(created.id)
      setSessions((current) => upsertSummary(current, summaryOf(created)))
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }

  const turns = session?.turns ?? []
  const lastTurn = turns.at(-1)
  const canRegenerate = !busy && lastTurn?.role === 'assistant' && turns.at(-2)?.role === 'user'
  const sessionOptions = sessions.length > 0 ? sessions : session ? [summaryOf(session)] : []

  return (
    <section className={'bd-card bd-chat-card' + (compact ? ' bd-chat-card--compact' : '')}>
      <header className="bd-card__head">
        <div>
          <h2>{mode === 'live' ? '和这个 Bot 运行时联调' : title}</h2>
          <p>
            {botName ? `当前 Bot：${botName}。` : null}
            {mode === 'live'
              ? '注入一条模拟入站消息，走 runtime 的真实消息链路；不代表外部平台已连通。'
              : '本地试聊写入项目 .hbot/bot_sessions，按角色卡或 bots.json 人设编译；不接工具、不经过 Agent 会话。'}
          </p>
        </div>
        <div className="bd-chat-card__actions">
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            disabled={!canRegenerate}
            onClick={() => void regenerate()}
          >
            <BotDeckIcon name="replay" size={12} />
            重新生成
          </button>
        </div>
      </header>

      <div className="bd-chat-modes" role="tablist" aria-label="对话方式">
        <button
          type="button"
          role="tab"
          aria-selected={mode === 'trial'}
          className={'bd-chat-mode' + (mode === 'trial' ? ' is-active' : '')}
          onClick={() => setMode('trial')}
        >
          本地试聊
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={mode === 'live'}
          className={'bd-chat-mode' + (mode === 'live' ? ' is-active' : '')}
          onClick={() => setMode('live')}
        >
          运行时联调
        </button>
      </div>

      {mode === 'live' ? (
        <Suspense fallback={<p className="bd-note">正在加载运行时联调…</p>}>
          <BotLiveTrial botId={botId} />
        </Suspense>
      ) : (
        <>
      <div className="bd-chat-sessions">
        <label className="bd-chat-sessions__select">
          <span>对话</span>
          <select
            value={activeId ?? ''}
            disabled={busy || sessionOptions.length === 0}
            aria-label="选择 Bot 对话"
            onChange={(event) => void selectSession(event.target.value)}
          >
            {sessionOptions.map((item) => (
              <option key={item.id} value={item.id}>
                {item.title}
              </option>
            ))}
          </select>
        </label>
        <div className="bd-chat-sessions__actions">
          <button type="button" className="bd-btn bd-btn--sm" disabled={busy} onClick={() => void newSession()}>
            <BotDeckIcon name="plus" size={12} />
            新对话
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            disabled={busy || session === null}
            onClick={() => {
              if (!session) return
              setTitleDraft(session.title)
              setRenaming(true)
              setError(null)
            }}
          >
            <BotDeckIcon name="edit" size={12} />
            重命名
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--sm bd-btn--danger"
            disabled={busy || session === null}
            onClick={() => void removeSession()}
          >
            <BotDeckIcon name="x" size={12} />
            删除
          </button>
        </div>
      </div>

      {renaming ? (
        <form
          className="bd-chat-rename"
          onSubmit={(event) => {
            event.preventDefault()
            void submitRename()
          }}
        >
          <input
            autoFocus
            maxLength={60}
            value={titleDraft}
            aria-label="对话标题"
            onChange={(event) => setTitleDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Escape') {
                event.preventDefault()
                setRenaming(false)
              }
            }}
          />
          <button type="submit" className="bd-btn bd-btn--sm bd-btn--primary" disabled={sending || titleDraft.trim() === ''}>
            保存
          </button>
          <button type="button" className="bd-btn bd-btn--sm" disabled={sending} onClick={() => setRenaming(false)}>
            取消
          </button>
        </form>
      ) : null}

      <div className="bd-chat-log" role="log" aria-label="Bot 对话记录" ref={logRef}>
        {loading && session === null ? (
          <p className="bd-note">正在读取对话…</p>
        ) : turns.length === 0 ? (
          <p className="bd-inline-empty">
            这个对话还没有消息。发一句开始；配置了角色卡时，真实开场白会由后端写入。
          </p>
        ) : (
          turns.map((turn, index) => (
            <div key={`${turn.role}-${index}-${turn.at}`} className={'bd-chat-turn bd-chat-turn--' + turn.role}>
              <span className="bd-chat-role">{turn.role === 'user' ? '你' : 'Bot'}</span>
              <p>{turn.content}</p>
              {turn.role === 'assistant' && turn.model ? (
                <small>
                  {turn.model} · 输入 {turn.promptTokens} / 输出 {turn.completionTokens} tokens
                  {turn.source === 'first_mes' ? ' · 角色卡开场白' : ''}
                </small>
              ) : null}
              {index === turns.length - 1 && replyContext ? <ChatContextDetails context={replyContext} /> : null}
            </div>
          ))
        )}
        {sending ? <p className="bd-note">正在等模型回复…</p> : null}
      </div>
      {error !== null ? <p className="inline-error" role="alert">{error}</p> : null}
      {session !== null ? (
        <div className="bd-chat-compose">
          <textarea
            rows={compact ? 2 : 3}
            value={input}
            disabled={busy}
            placeholder="问它一句；Enter 发送，Shift+Enter 换行"
            onChange={(event) => setInput(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && !event.shiftKey) {
                event.preventDefault()
                void send()
              }
            }}
          />
          <button
            type="button"
            className="bd-btn bd-btn--primary"
            disabled={busy || input.trim() === ''}
            onClick={() => void send()}
          >
            {sending ? '发送中…' : '发送'}
          </button>
        </div>
      ) : (
        <p className="bd-note">{loading ? '正在准备对话…' : '没有可用的对话；点“新对话”重试。'}</p>
      )}
        </>
      )}
    </section>
  )
}

function summaryOf(view: BotSessionView): BotSessionSummary {
  return {
    id: view.id,
    botId: view.botId,
    title: view.title,
    createdAt: view.createdAt,
    updatedAt: view.updatedAt,
    turnCount: view.turnCount,
    lastRole: view.lastRole,
    lastPreview: view.lastPreview,
  }
}

function upsertSummary(current: BotSessionSummary[], next: BotSessionSummary): BotSessionSummary[] {
  const without = current.filter((item) => item.id !== next.id)
  return [...without, next].sort((left, right) => right.updatedAt - left.updatedAt)
}

function ChatContextDetails({ context }: { context: BotChatContextView }) {
  const stats = [
    `${context.worldEntries} 条世界书`,
    `${context.memoryEntries} 条记忆`,
    `${context.depthEntries} 条深度注入`,
    `${context.variables.length} 个变量`,
    `system ${context.systemTokens} / 历史 ${context.historyTokens} / 深度 ${context.depthTokens} tokens`,
  ]
  return (
    <details className="bd-chat-context">
      <summary>
        本轮上下文 · {context.kind === 'roleplay' ? context.origin ?? 'roleplay' : 'profile'} ·{' '}
        {context.messages.length} 条消息
      </summary>
      <div className="bd-chat-context__body">
        <p className="bd-chat-context__stats">
          {stats.join(' · ')}
          {context.overflow ? ' · 超出预算' : ''}
        </p>
        {context.cardPath ? <p className="bd-chat-context__path">角色卡：{context.cardPath}</p> : null}
        {context.worldHits.length > 0 ? (
          <p className="bd-chat-context__stats">世界书命中：{context.worldHits.join('、')}</p>
        ) : null}
        {context.memoryHits.length > 0 ? (
          <ul className="bd-chat-context__memories">
            {context.memoryHits.map((memory, index) => (
              <li key={`${index}-${memory.slice(0, 12)}`}>{memory}</li>
            ))}
          </ul>
        ) : null}
        {context.variables.length > 0 ? (
          <ul className="bd-chat-context__vars">
            {context.variables.map((variable) => (
              <li key={`${variable.scope}.${variable.key}`}>
                <code>{variable.scope}.{variable.key}</code>
                <span>{variable.value}</span>
              </li>
            ))}
          </ul>
        ) : null}
        <ol className="bd-chat-context__messages">
          {context.messages.map((message, index) => (
            <li key={`${message.role}-${index}`} className="bd-chat-context__message">
              <span>{message.role}</span>
              <pre>{message.content}</pre>
            </li>
          ))}
        </ol>
      </div>
    </details>
  )
}
