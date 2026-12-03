/**
 * 渠道会话：读真实会话账本，并在本地平台保留 `bot_inject` 入口。
 *
 * 它不是第二套会话，也不写 `.hbot/bot_sessions`：
 * - 会话来自 `bot_conversations`；
 * - 消息来自 `bot_history`（`inbound` + `outbound` 的平台账本），每 2 秒刷新；
 * - 出站送达状态来自 `bot_runtime` 的 `outboxSent` / `outboxFailed`；
 * - 只有 `local` 平台能从面板注入模拟入站；QQ 官方只允许被动回复，必须在 QQ 里发消息。
 *
 * 本地面板刻意不替用户启动/停止 Bot：启停仍由页头唯一主按钮负责。
 */

import { useEffect, useRef, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { isRunning } from '../../lib/bot-action'
import { errorMessage } from '../../lib/format'
import type {
  BotHistoryMessage,
  BotRuntimeView,
  ConversationSummary,
} from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'

const HISTORY_LIMIT = 50
const POLL_MS = 2_000

function clockOf(at: number): string {
  return new Date(at).toLocaleTimeString('zh-CN', { hour12: false })
}

function deliveryOf(state: string): string {
  if (state === 'sent') return '已发送'
  if (state === 'failed') return '发送失败'
  if (state === 'pending') return '待发送'
  return state
}

/** 会话标题只描述会话本身；私聊的 externalId 不一定是玩家 ID（飞书 p2p 是 chat_id）。 */
function conversationLabel(item: ConversationSummary): string {
  const kind = item.kind === 'private' ? '私聊' : item.kind === 'group' ? '群聊' : item.kind
  return `${kind} · ${item.externalId}`
}

/** 从真实入站账本里归纳参与者；没有发送者 ID 的旧行不计入。 */
function sendersOf(messages: BotHistoryMessage[]): string[] {
  const seen = new Set<string>()
  for (const message of messages) {
    if (message.direction === 'inbound' && message.senderId) seen.add(message.senderId)
  }
  return [...seen]
}

/** 一个会话里的参与者摘要；单人是“玩家 <id>”，多人只报人数，避免把一排 ID 塞进标题。 */
function participantsOf(senders: string[]): string {
  if (senders.length === 0) return '发送者未记录'
  if (senders.length === 1) return `玩家 ${senders[0]}`
  return `发送者 ${senders.length} 人`
}

export function BotLiveTrial({ botId }: { botId: string }) {
  const bot = useRunStore((state) => state.bots.find((item) => item.botId === botId))
  const status = bot?.status ?? 'stopped'
  const platform = bot?.platform ?? 'local'
  const running = isRunning(status)
  const [conversation, setConversation] = useState<ConversationSummary | null>(null)
  const [conversations, setConversations] = useState<ConversationSummary[]>([])
  const [messages, setMessages] = useState<BotHistoryMessage[]>([])
  const [runtime, setRuntime] = useState<BotRuntimeView | null>(null)
  const [starting, setStarting] = useState(false)
  const [sending, setSending] = useState(false)
  const [waiting, setWaiting] = useState(false)
  const [waitingSince, setWaitingSince] = useState(0)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [historyError, setHistoryError] = useState<string | null>(null)
  const [text, setText] = useState('')
  const autoOpened = useRef(false)
  const senders = sendersOf(messages)

  useEffect(() => {
    if (running) return
    autoOpened.current = false
    setConversation(null)
    setConversations([])
    setMessages([])
    setRuntime(null)
    setWaiting(false)
    setNotice(null)
    setError(null)
    setHistoryError(null)
  }, [running])

  useEffect(() => {
    if (!waiting) return
    if (messages.length > waitingSince) {
      setWaiting(false)
      setNotice(null)
      return
    }
    const timer = window.setTimeout(() => {
      setWaiting(false)
      setNotice('20 秒内没有看到新的收发记录。看运行日志、模型配置或渠道状态。')
    }, 20_000)
    return () => window.clearTimeout(timer)
  }, [messages.length, waiting, waitingSince])

  // 打开渠道会话后自动读一次会话；用户仍可手动重新读取。
  useEffect(() => {
    if (!running || autoOpened.current) return
    autoOpened.current = true
    void openConversation()
  }, [running, botId])

  // 选中会话后轮询真实账本。读取失败保留上一批真值，只挂一行错误。
  useEffect(() => {
    if (conversation === null) return
    let cancelled = false
    const load = async (): Promise<void> => {
      try {
        const [rows, view] = await Promise.all([
          dispatch({
            type: 'bot_history',
            botId,
            conversationId: conversation.conversationId,
            limit: HISTORY_LIMIT,
          }),
          dispatch({ type: 'bot.runtime', botId }),
        ])
        if (cancelled) return
        setMessages(rows)
        setRuntime(view)
        setHistoryError(null)
      } catch (cause) {
        if (!cancelled) setHistoryError('读取真实收发记录失败：' + errorMessage(cause))
      }
    }
    void load()
    const timer = window.setInterval(() => void load(), POLL_MS)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [botId, conversation?.conversationId])

  async function openConversation(): Promise<void> {
    if (!running) {
      setError('先在页头启动 Bot，再打开渠道会话。')
      return
    }
    setStarting(true)
    setError(null)
    setHistoryError(null)
    setNotice(null)
    try {
      const rows = await dispatch({ type: 'bot_conversations', botId })
      const first = rows[0]
      if (!first) {
        setConversations([])
        setConversation(null)
        setMessages([])
        setNotice('这个 Bot 还没有会话。先在页头停止再启动，让 local 平台重新建会话。')
        return
      }
      setConversations(rows)
      setConversation(first)
      setMessages([])
      setWaiting(false)
      setNotice(`已连接 ${first.kind} 会话；账本每 ${POLL_MS / 1000} 秒刷新。`)
    } catch (cause) {
      setError('读取会话失败：' + errorMessage(cause))
    } finally {
      setStarting(false)
    }
  }

  async function inject(): Promise<void> {
    if (conversation === null || sending || platform !== 'local') return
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
      setWaitingSince(messages.length)
      setWaiting(true)
      setNotice('已注入模拟入站消息，等待 runtime 写入回复…')
    } catch (cause) {
      setError('注入失败：' + errorMessage(cause))
    } finally {
      setSending(false)
    }
  }

  return (
    <div className="bd-live">
      <div className="bd-live__bar">
        <span className="bd-chip bd-chip--ok">运行时账本</span>
        <small>{platform} 平台</small>
        <button
          type="button"
          className="bd-btn bd-btn--sm"
          disabled={starting || sending}
          onClick={() => void openConversation()}
        >
          <BotDeckIcon name="plug" size={12} />
          {starting ? '读取中…' : conversation === null ? '读取会话' : '重新读取会话'}
        </button>
      </div>
      <p className="bd-note">
        这里读的是 runtime 的 <code>inbound</code> / <code>outbound</code> 账本，不是本地试聊文件。它只包含发给
        这个 Bot 的消息，不读取平台之外的聊天；
        {platform === 'qq_official'
          ? ' QQ 官方只给 openid（平台假名），不是 QQ 号。'
          : ' 发送者 ID 是平台侧用户 ID，不是登录账号。'}
        出站行只代表已入队；是否送达看下面的发送/失败计数和运行日志。
        {platform === 'local'
          ? ' local 平台可以从下面注入模拟入站。'
          : ' 当前平台不能从面板注入模拟入站；请在对应平台里给 Bot 发消息。'}
      </p>
      {runtime !== null ? (
        <p className="bd-live__delivery" aria-label="出站送达计数">
          出站：已发送 <b>{runtime.outboxSent}</b> · 失败 <b>{runtime.outboxFailed}</b> · 重试{' '}
          <b>{runtime.outboxRetried}</b>
          {runtime.queueDepth !== null && runtime.queueDepth > 0 ? ` · 队列 ${runtime.queueDepth}` : ''}
        </p>
      ) : null}
      {error !== null ? <p className="inline-error" role="alert">{error}</p> : null}
      {historyError !== null ? <p className="inline-error" role="alert">{historyError}</p> : null}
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
              setMessages([])
              setWaiting(false)
              setNotice(null)
            }}
          >
            {conversations.map((item) => (
              <option key={item.conversationId} value={item.conversationId}>
                {conversationLabel(item)}
              </option>
            ))}
          </select>
        </label>
      ) : null}
      {conversation !== null ? (
        <p className="bd-live__session">
          {`会话：${conversationLabel(conversation)}`}
          {`\u3000·\u3000${participantsOf(senders)}`}
        </p>
      ) : null}
      <div className="bd-live__log" aria-label="会话真实收发" role="log">
        {conversation === null ? (
          <p className="bd-inline-empty">先点“读取会话”，再读取真实收发记录。</p>
        ) : messages.length === 0 ? (
          <p className="bd-inline-empty">
            还没有收发记录。{platform === 'local' ? '可以注入一条模拟消息。' : '去平台里发一条消息。'}
          </p>
        ) : (
          <ol className="bd-live__replies">
            {messages.map((message) => (
              <li
                key={`${message.direction}-${message.messageId}`}
                className={
                  message.direction === 'inbound'
                    ? 'bd-live__message bd-live__message--in'
                    : 'bd-live__message bd-live__message--out'
                }
              >
                <span className="bd-live__meta">
                  {message.direction === 'inbound' ? '收到' : '出站'} · {clockOf(message.at)}
                  {message.senderId
                    ? `玩家 ${message.senderId}`
                    : message.direction === 'inbound'
                      ? '发送者未记录'
                      : ''}
                  {message.direction === 'outbound' && message.state
                    ? ` · ${deliveryOf(message.state)}`
                    : ''}
                </span>
                <span className="bd-live__text">{message.text}</span>
              </li>
            ))}
          </ol>
        )}
        {waiting ? <p className="bd-note">已发出，正在等 runtime 写入回复…</p> : null}
      </div>
      {platform === 'local' ? (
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
      ) : (
        <p className="bd-note">
          {platform === 'qq_official'
            ? 'QQ 官方机器人只允许被动回复，面板注入没有平台 msg_id，会被适配器拒绝。请直接在 QQ 里给 Bot 发消息。'
            : '当前平台只读真实账本；面板不伪造入站消息。'}
        </p>
      )}
    </div>
  )
}

export default BotLiveTrial
