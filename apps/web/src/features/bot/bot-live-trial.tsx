/**
 * 运行时联调：走 `bot_inject` 的真实消息链路。
 *
 * 它不是第二套会话，也不写 `.hbot/bot_sessions`：目标是 runtime 已经登记的平台会话，
 * 注入一条模拟入站消息后，回复由 runtime 写进运行日志（`[reply] `），这里只做投影。
 * 本地面板刻意不替用户启动/停止 Bot：启停仍由页头唯一主按钮负责。
 */

import { useEffect, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { isRunning } from '../../lib/bot-action'
import { errorMessage } from '../../lib/format'
import { dispatch, type ConversationSummary } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { repliesOfBot } from '../tryrun/replies'

export function BotLiveTrial({ botId }: { botId: string }) {
  const bot = useRunStore((state) => state.bots.find((item) => item.botId === botId))
  const logs = useRunStore((state) => state.logs)
  const status = bot?.status ?? 'stopped'
  const platform = bot?.platform ?? 'local'
  const running = isRunning(status)
  const [conversation, setConversation] = useState<ConversationSummary | null>(null)
  const [conversations, setConversations] = useState<ConversationSummary[]>([])
  const [starting, setStarting] = useState(false)
  const [sending, setSending] = useState(false)
  const [waiting, setWaiting] = useState(false)
  const [replySince, setReplySince] = useState(0)
  const [waitingSince, setWaitingSince] = useState(0)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [text, setText] = useState('')
  const replies = repliesOfBot(logs, botId)
  const shown = replies.slice(replySince).slice(-8)

  useEffect(() => {
    if (running) return
    setConversation(null)
    setConversations([])
    setWaiting(false)
    setNotice(null)
    setError(null)
  }, [running])

  useEffect(() => {
    if (!waiting) return
    if (replies.length > waitingSince) {
      setWaiting(false)
      setNotice(null)
      return
    }
    const timer = window.setTimeout(() => {
      setWaiting(false)
      setNotice('20 秒内没有看到回复。看运行日志、模型配置或渠道状态。')
    }, 20_000)
    return () => window.clearTimeout(timer)
  }, [replies.length, waiting, waitingSince])

  async function openConversation(): Promise<void> {
    if (!running) {
      setError('先在页头启动 Bot，再开始运行时联调。')
      return
    }
    setStarting(true)
    setError(null)
    setNotice(null)
    setConversation(null)
    setConversations([])
    try {
      const rows = await dispatch({ type: 'bot_conversations', botId })
      const first = rows[0]
      if (!first) {
        setNotice('这个 Bot 还没有会话。先在页头停止再启动，让 local 平台重新建会话。')
        return
      }
      setConversations(rows)
      setConversation(first)
      setReplySince(replies.length)
      setWaitingSince(replies.length)
      setNotice(`已连接 ${first.kind} 会话；注入的消息会走 runtime 的真实链路。`)
    } catch (cause) {
      setError('读取会话失败：' + errorMessage(cause))
    } finally {
      setStarting(false)
    }
  }

  async function inject(): Promise<void> {
    if (conversation === null || sending) return
    const message = text.trim()
    if (message === '') return
    setSending(true)
    setError(null)
    setNotice(null)
    try {
      await dispatch({
        type: 'bot_inject',
        botId,
        conversationId: conversation.conversationId,
        text: message,
      })
      setText('')
      setWaitingSince(replies.length)
      setWaiting(true)
      setNotice('已注入模拟入站消息，等待 Bot 回复…')
    } catch (cause) {
      setError('注入失败：' + errorMessage(cause))
    } finally {
      setSending(false)
    }
  }

  return (
    <div className="bd-live">
      <div className="bd-live__bar">
        <span className="bd-chip bd-chip--ok">真实链路</span>
        <small>{platform} 平台</small>
        <button
          type="button"
          className="bd-btn bd-btn--sm"
          disabled={starting || sending}
          onClick={() => void openConversation()}
        >
          <BotDeckIcon name="plug" size={12} />
          {starting ? '读取中…' : conversation === null ? '开始联调' : '重新读取会话'}
        </button>
      </div>
      <p className="bd-note">
        模拟入站消息走 Bot runtime 的真实消息链路；它不代表外部平台已经连通，回复来自运行日志。
        {platform !== 'local' ? ' 当前不是 local 平台，回复可能只走外部渠道，这里不保证显示。' : ''}
      </p>
      {error !== null ? <p className="inline-error" role="alert">{error}</p> : null}
      {notice !== null ? <p className="bd-note" role="status">{notice}</p> : null}
      {conversations.length > 1 ? (
        <label className="bd-chat-sessions__select bd-live__session-pick">
          <span>目标会话</span>
          <select
            aria-label="联调会话"
            value={conversation?.conversationId ?? ''}
            onChange={(event) => {
              const next = conversations.find((item) => item.conversationId === event.target.value)
              setConversation(next ?? null)
              setReplySince(replies.length)
              setWaitingSince(replies.length)
              setWaiting(false)
              setNotice(null)
            }}
          >
            {conversations.map((item) => (
              <option key={item.conversationId} value={item.conversationId}>
                {item.kind} · {item.externalId}
              </option>
            ))}
          </select>
        </label>
      ) : null}
      {conversation !== null ? (
        <p className="bd-live__session">
          会话：{conversation.kind} · {conversation.externalId}
        </p>
      ) : null}
      <div className="bd-live__log" aria-label="运行时联调回复" role="log">
        {conversation === null ? (
          <p className="bd-inline-empty">先点“开始联调”，再注入一条消息。</p>
        ) : shown.length === 0 ? (
          <p className="bd-inline-empty">还没有回复。</p>
        ) : (
          <ol className="bd-live__replies">
            {shown.map((reply, index) => (
              <li key={`${index}-${reply.slice(0, 12)}`}>{reply}</li>
            ))}
          </ol>
        )}
        {waiting ? <p className="bd-note">已发出，正在等 runtime 回复…</p> : null}
      </div>
      <div className="bd-live__compose">
        <textarea
          rows={2}
          value={text}
          disabled={conversation === null || sending}
          placeholder="模拟一条用户消息；Enter 注入，Shift+Enter 换行"
          aria-label="模拟入站消息"
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey) {
              event.preventDefault()
              void inject()
            }
          }}
        />
        <button
          type="button"
          className="bd-btn bd-btn--primary"
          disabled={conversation === null || sending || text.trim() === ''}
          onClick={() => void inject()}
        >
          {sending ? '注入中…' : '注入消息'}
        </button>
      </div>
    </div>
  )
}

export default BotLiveTrial
