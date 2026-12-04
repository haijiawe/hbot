/**
 * 当前 Bot 的正式会话面板。
 *
 * 启动页、Bot 详情、角色扮演驾驶舱共用同一套 `bot_session_*` 链路：
 * - 会话写在当前项目的 `.hbot/bot_sessions/<bot>/`，刷新/重启后还能继续；
 * - 首次打开自动选最近会话，没有会话就新建一份；
 * - 有角色卡时开场白由后端按真实 first_mes 或选中的备选开场白写入；
 * - 不经过 Agent 会话；角色扮演工具是否启用看 Bot 的 profile.tools。
 */

import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { ReactNode, RefObject } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { Button, EmptyState, InlineError } from '../../components/ui'
import { copyText } from '../../lib/clipboard'
import { errorMessage } from '../../lib/format'
import {
  chatBotSession,
  createBotSession,
  deleteBotSession,
  getBotRoleplay,
  getBotSession,
  listBotSessions,
  regenerateBotSession,
  renameBotSession,
} from '../../lib/hub-api'
import { onEvent } from '../../lib/ipc'
import type {
  BotChatContextView,
  BotSessionOrigin,
  BotSessionSummary,
  BotSessionView,
} from '../../lib/ipc'
import '../../styles/bot-chat.css'
import { ChatMarkdown } from './chat-markdown'

// 渠道会话只在用户切到该页签时才加载；首屏仍只付本地试聊的成本。
const BotLiveTrial = lazy(() => import('./bot-live-trial'))

/** 一次渲染的最近消息数；更早的历史按需往前翻，避免长会话把 DOM 无限撑大。 */
const CHAT_PAGE_SIZE = 80

/** 空对话先给一句能直接发的话，降低“第一句说什么”的门槛；只填入，不自动发送。 */
const STARTER_PROMPTS = ['介绍一下你自己', '你现在能做什么？', '用一句话说明设定'] as const

/** 流式预览；它不是后端轮次，命令返回后立刻被权威 `session` 替换。 */
interface ChatStream {
  mode: 'send' | 'regenerate'
  user: string
  text: string
  at: number
}

/** 新对话可选的角色卡开场白；`text` 原样交给后端校验。 */
interface GreetingChoice {
  label: string
  text: string
}

interface VirtualWindow {
  start: number
  end: number
  topPad: number
  bottomPad: number
  measure: (index: number, height: number) => void
  onScroll: () => void
}

/**
 * 动态高度窗口化。
 *
 * 只渲染视口附近（含 480px overscan）的轮次，未渲染部分用上下占位撑住滚动高度；
 * 每轮通过 ResizeObserver 回报真实高度，Markdown 展开、字体变化和流式文本变长都
 * 会自动重算，不依赖固定行高。`follow` 为真时窗口直接贴住内容底部，避免“新消息
 * 已到但虚拟窗口还停在旧位置”。
 */
function useVirtualTurns(
  turns: BotSessionView['turns'],
  logRef: RefObject<HTMLDivElement | null>,
  follow: boolean,
  resetKey: string | null,
): VirtualWindow {
  const [scrollTop, setScrollTop] = useState(0)
  const [viewport, setViewport] = useState(600)
  const [heights, setHeights] = useState<Record<number, number>>({})

  useEffect(() => {
    setScrollTop(0)
    setHeights({})
  }, [resetKey])

  useEffect(() => {
    const node = logRef.current
    if (!node) return
    const sync = (): void => setViewport(node.clientHeight > 0 ? node.clientHeight : 600)
    sync()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(sync)
    observer.observe(node)
    return () => observer.disconnect()
  }, [logRef])

  const measure = useCallback((index: number, height: number) => {
    const next = Math.max(48, height)
    setHeights((current) => {
      if (Math.abs((current[index] ?? 0) - next) < 1) return current
      return { ...current, [index]: next }
    })
  }, [])

  const onScroll = useCallback(() => {
    const node = logRef.current
    if (node) setScrollTop(node.scrollTop)
  }, [logRef])

  const estimate = 96
  const offsets: number[] = []
  let total = 0
  for (let index = 0; index < turns.length; index += 1) {
    offsets.push(total)
    total += heights[index] ?? estimate
  }

  const viewTop = follow
    ? Math.max(0, total - viewport)
    : Math.min(Math.max(0, scrollTop), Math.max(0, total - viewport))
  const overscan = 480

  let start = 0
  while (start < turns.length && (offsets[start] ?? 0) + (heights[start] ?? estimate) < viewTop - overscan) {
    start += 1
  }
  let end = start
  while (end < turns.length && (offsets[end] ?? 0) < viewTop + viewport + overscan) {
    end += 1
  }
  if (end === start && turns.length > 0) end = Math.min(turns.length, start + 1)

  const endOffset = end < turns.length ? (offsets[end] ?? total) : total
  return {
    start,
    end,
    topPad: offsets[start] ?? 0,
    bottomPad: Math.max(0, total - endOffset),
    measure,
    onScroll,
  }
}

function VirtualTurn({
  index,
  measure,
  children,
}: {
  index: number
  measure: (index: number, height: number) => void
  children: ReactNode
}) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const node = ref.current
    if (!node) return
    const report = (): void => measure(index, node.offsetHeight > 0 ? node.offsetHeight : 96)
    report()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(report)
    observer.observe(node)
    return () => observer.disconnect()
  }, [index, measure])
  return (
    <div ref={ref} className="bd-chat-virtual__item">
      {children}
    </div>
  )
}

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
  const lastMode = useRef<'trial' | 'live'>('trial')
  const [loading, setLoading] = useState(true)
  const [sending, setSending] = useState(false)
  const [renaming, setRenaming] = useState(false)
  const [titleDraft, setTitleDraft] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [replyContext, setReplyContext] = useState<BotChatContextView | null>(null)
  const [follow, setFollow] = useState(true)
  const [copiedTurn, setCopiedTurn] = useState<number | null>(null)
  const [visibleCount, setVisibleCount] = useState(CHAT_PAGE_SIZE)
  const [stream, setStream] = useState<ChatStream | null>(null)
  const [greetingChoices, setGreetingChoices] = useState<GreetingChoice[] | null>(null)
  const [greetingLoading, setGreetingLoading] = useState(false)
  const logRef = useRef<HTMLDivElement>(null)
  const composeRef = useRef<HTMLTextAreaElement>(null)
  const copyTimer = useRef<number | null>(null)

  const busy = loading || sending
  const lastTurnAt = session?.turns.at(-1)?.at
  const streamText = stream?.text ?? ''

  useEffect(() => {
    if (!follow) return
    const log = logRef.current
    if (!log) return
    log.scrollTop = log.scrollHeight
  }, [activeId, lastTurnAt, sending, follow, streamText])

  // 流式增量只认当前 Bot / 当前会话；切走后旧回调即使晚到也不会污染新对话。
  useEffect(() => {
    return onEvent((event) => {
      if (event.type !== 'bot.chat.delta') return
      if (event.botId !== botId || event.sessionId !== activeId) return
      setStream((current) =>
        current === null ? current : { ...current, text: current.text + event.text },
      )
    })
  }, [activeId, botId])

  // 切会话时重新贴底；上一个会话里用户滚到哪里，不该带到新会话。
  useEffect(() => {
    setFollow(true)
    setVisibleCount(CHAT_PAGE_SIZE)
  }, [activeId])

  useEffect(() => {
    return () => {
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current)
    }
  }, [])

  function handleLogScroll(): void {
    const log = logRef.current
    if (!log) return
    const atBottom = log.scrollHeight - log.scrollTop - log.clientHeight <= 32
    setFollow(atBottom)
  }

  function jumpToLatest(): void {
    setFollow(true)
    const log = logRef.current
    if (log) log.scrollTop = log.scrollHeight
  }

  function showEarlier(): void {
    const log = logRef.current
    setVisibleCount((count) => count + CHAT_PAGE_SIZE)
    // 明确“看更早”：加载后把视口移到新加载段顶部，而不是留在底部看不见。
    setFollow(false)
    window.requestAnimationFrame(() => {
      if (log) log.scrollTop = 0
    })
  }

  async function copyTurnText(index: number, content: string): Promise<void> {
    try {
      await copyText(content)
      setCopiedTurn(index)
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current)
      copyTimer.current = window.setTimeout(() => setCopiedTurn(null), 1600)
    } catch (cause) {
      setError(`复制失败：${errorMessage(cause)}`)
    }
  }

  useEffect(() => {
    let cancelled = false
    setLoading(true)
    setError(null)
    setSession(null)
    setSessions([])
    setActiveId(null)
    setReplyContext(null)
    setRenaming(false)
    setStream(null)
    setGreetingChoices(null)
    setGreetingLoading(false)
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

  // 平台消息会在运行中新建正式会话；从渠道会话切回时重读列表，避免只看到打开面板时的旧快照。
  useEffect(() => {
    if (lastMode.current === mode) return
    lastMode.current = mode
    if (mode !== 'trial') return
    let cancelled = false
    void listBotSessions(botId)
      .then((list) => {
        if (!cancelled) {
          setSessions((current) => (list.length === 0 && current.length > 0 ? current : list))
        }
      })
      .catch(() => {
        // 初始加载已经会显示真实错误；这里的补充刷新失败不额外打断对话。
      })
    return () => {
      cancelled = true
    }
  }, [botId, mode])

  async function selectSession(sessionId: string): Promise<void> {
    if (busy || sessionId === activeId) return
    setActiveId(sessionId)
    setSession(null)
    setLoading(true)
    setError(null)
    setRenaming(false)
    setReplyContext(null)
    setStream(null)
    try {
      const view = await getBotSession(botId, sessionId)
      setSession(view)
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }

  async function createSessionWithGreeting(greeting?: string): Promise<void> {
    if (busy) return
    setGreetingChoices(null)
    setLoading(true)
    setError(null)
    setRenaming(false)
    setReplyContext(null)
    setStream(null)
    try {
      const created = await createBotSession(botId, null, greeting)
      setSession(created)
      setActiveId(created.id)
      setSessions((current) => upsertSummary(current, summaryOf(created)))
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }

  /**
   * 新对话先看角色卡有没有备选开场白。
   *
   * 没有备选时保持一键新建；有备选才展开选择器，避免每次新对话都多一步。
   * `bot_roleplay` 读失败时不偷偷建默认会话，先让用户看到错误。
   */
  async function newSession(): Promise<void> {
    if (busy || greetingLoading) return
    setGreetingLoading(true)
    setError(null)
    try {
      const roleplay = await getBotRoleplay(botId)
      const card = roleplay.cardEdit
      const choices: GreetingChoice[] = []
      if (card) {
        const first = card.firstMes.trim()
        if (first !== '') choices.push({ label: '默认开场白', text: card.firstMes })
        card.alternateGreetings.forEach((text, index) => {
          if (text.trim() === '') return
          choices.push({ label: `备选开场白 ${index + 1}`, text })
        })
      }
      if (choices.length <= 1) {
        await createSessionWithGreeting(choices[0]?.text ?? '')
        return
      }
      setGreetingChoices(choices)
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setGreetingLoading(false)
    }
  }

  async function send(): Promise<void> {
    if (busy || activeId === null) return
    const text = input.trim()
    if (text === '') return
    setSending(true)
    setError(null)
    setStream({ mode: 'send', user: text, text: '', at: Date.now() })
    // 先清空输入：乐观气泡已经把这句话显示出来了，输入框再留一份会像“没发出去”。
    // 失败时在 catch 里把正文还回去，不丢用户写的内容。
    setInput('')
    try {
      const result = await chatBotSession(botId, activeId, text)
      setSession(result.session)
      setSessions((current) => upsertSummary(current, summaryOf(result.session)))
      setReplyContext(result.reply.context ?? null)
      setStream(null)
    } catch (cause) {
      // 后端失败不会写 user 轮次；把输入还给用户，避免“发出去又消失”。
      setError(errorMessage(cause))
      setInput(text)
      setStream(null)
    } finally {
      setSending(false)
    }
  }

  // 只重生成最后一条回复：保留它之前的 user 消息，不引入分支或 swipe。
  async function regenerate(): Promise<void> {
    if (activeId === null || !canRegenerate) return
    setSending(true)
    setError(null)
    setStream({ mode: 'regenerate', user: '', text: '', at: Date.now() })
    try {
      const result = await regenerateBotSession(botId, activeId)
      setSession(result.session)
      setSessions((current) => upsertSummary(current, summaryOf(result.session)))
      setReplyContext(result.reply.context ?? null)
      setStream(null)
    } catch (cause) {
      setError(errorMessage(cause))
      setStream(null)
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
    setStream(null)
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

  const committedTurns = session?.turns ?? []
  const streamUserTurn: BotSessionView['turns'][number] = {
    role: 'user',
    content: stream?.user ?? '',
    at: stream?.at ?? 0,
    model: null,
    promptTokens: 0,
    completionTokens: 0,
    source: null,
    senderId: null,
  }
  const streamAssistantTurn: BotSessionView['turns'][number] = {
    role: 'assistant',
    content: stream?.text ?? '',
    at: stream?.at ?? 0,
    model: null,
    promptTokens: 0,
    completionTokens: 0,
    source: null,
    senderId: null,
  }
  const turns: BotSessionView['turns'] =
    stream === null
      ? committedTurns
      : stream.mode === 'regenerate'
        ? [...committedTurns.slice(0, -1), streamAssistantTurn]
        : [...committedTurns, streamUserTurn, streamAssistantTurn]
  const firstVisible = Math.max(0, turns.length - visibleCount)
  const visibleTurns = turns.slice(firstVisible)
  const hiddenTurns = firstVisible
  const virtual = useVirtualTurns(visibleTurns, logRef, follow, `${activeId ?? 'none'}:${firstVisible}`)
  const renderedTurns = visibleTurns.slice(virtual.start, virtual.end)
  const lastTurn = turns.at(-1)
  const platformSession = session?.origin != null
  const canRegenerate = !busy && lastTurn?.role === 'assistant' && turns.at(-2)?.role === 'user'
  const sessionOptions = sessions.length > 0 ? sessions : session ? [summaryOf(session)] : []

  return (
    <section className={'bd-card bd-chat-card' + (compact ? ' bd-chat-card--compact' : '')}>
      <header className="bd-card__head">
        <div>
          <h2>{mode === 'live' ? '这个 Bot 的渠道会话' : title}</h2>
          <p>
            {botName ? `当前 Bot：${botName}。` : null}
            {mode === 'live'
              ? '读取 runtime 的 inbound / outbound 账本；这是平台真实收发记录，不是本地试聊，也不代表平台一定已连通。'
              : platformSession && session?.origin
                ? `平台会话：${originLabel(session.origin)}（${session.origin.conversationId}）。记录入站与已发送出站；每条入站消息保留平台发送者 ID。`
                : '本地试聊写入项目 .hbot/bot_sessions，按角色卡或 bots.json 人设编译；不接工具、不经过 Agent 会话。'}
          </p>
        </div>
        <div className="bd-chat-card__actions">
          <Button
            size="sm"
            disabled={!canRegenerate || platformSession}
            onClick={() => void regenerate()}
          >
            <BotDeckIcon name="replay" size={12} />
            重新生成
          </Button>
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
          渠道会话
        </button>
      </div>

      {mode === 'live' ? (
        <Suspense fallback={<p className="bd-note">正在加载渠道会话…</p>}>
          {/* 按 bot 重新挂载：渠道会话的自动读取与轮询都带 botId，换 Bot 时不能复用旧状态。 */}
          <BotLiveTrial key={botId} botId={botId} />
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
                {item.origin ? ` · ${kindLabel(item.origin)}` : ''}
              </option>
            ))}
          </select>
        </label>
        <div className="bd-chat-sessions__actions">
          <Button
            size="sm"
            disabled={busy || greetingLoading}
            onClick={() => void newSession()}
          >
            <BotDeckIcon name="plus" size={12} />
            {greetingLoading ? '读取开场白…' : '新对话'}
          </Button>
          <Button
            size="sm"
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
          </Button>
          <Button
            size="sm"
            variant="danger"
            disabled={busy || session === null}
            onClick={() => void removeSession()}
          >
            <BotDeckIcon name="x" size={12} />
            删除
          </Button>
        </div>
      </div>

      {greetingChoices ? (
        <div className="bd-chat-greetings" role="group" aria-label="选择开场白">
          <div className="bd-chat-greetings__head">
            <strong>选择开场白</strong>
            <span>只影响这份新对话，不改角色卡。</span>
          </div>
          <div className="bd-chat-greetings__list">
            {greetingChoices.map((choice, index) => (
              <button
                key={`${choice.label}-${index}`}
                type="button"
                className="bd-chat-greeting"
                onClick={() => void createSessionWithGreeting(choice.text)}
              >
                <span>{choice.label}</span>
                <small>{choice.text}</small>
              </button>
            ))}
          </div>
          <div className="bd-chat-greetings__actions">
            <Button size="sm" onClick={() => void createSessionWithGreeting('')}>
              空白对话
            </Button>
            <Button size="sm" onClick={() => setGreetingChoices(null)}>
              取消
            </Button>
          </div>
        </div>
      ) : null}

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
          <Button type="submit" size="sm" variant="primary" disabled={sending || titleDraft.trim() === ''}>
            保存
          </Button>
          <Button size="sm" disabled={sending} onClick={() => setRenaming(false)}>
            取消
          </Button>
        </form>
      ) : null}

      <div className="bd-chat-log-wrap">
        <div
          className={
            'bd-chat-log' +
            (!loading && session !== null && turns.length === 0 ? ' bd-chat-log--empty' : '')
          }
          role="log"
          aria-label="Bot 对话记录"
          tabIndex={0}
          ref={logRef}
          onScroll={() => {
            handleLogScroll()
            virtual.onScroll()
          }}
        >
          {loading && session === null ? (
            <p className="bd-note">正在读取对话…</p>
          ) : turns.length === 0 ? (
            <EmptyState
              className="bd-chat-empty"
              icon={
                <span className="bd-chat-empty__icon">
                  <BotDeckIcon name="bot" size={20} />
                </span>
              }
              title="从一句话开始"
              actions={
                <div className="bd-chat-starters">
                  {STARTER_PROMPTS.map((prompt) => (
                    <button
                      key={prompt}
                      type="button"
                      className="bd-chat-starter"
                      onClick={() => {
                        setInput(prompt)
                        composeRef.current?.focus({ preventScroll: true })
                      }}
                    >
                      {prompt}
                    </button>
                  ))}
                </div>
              }
            >
              这个对话还没有消息。选一句开始，或直接输入；配置了角色卡时，开场白由后端写入。
            </EmptyState>
          ) : (
            <>
              {hiddenTurns > 0 ? (
                <button type="button" className="bd-chat-earlier" onClick={showEarlier}>
                  显示更早的 {hiddenTurns} 条
                </button>
              ) : null}
              <div className="bd-chat-virtual">
                {virtual.topPad > 0 ? <div aria-hidden style={{ height: virtual.topPad }} /> : null}
                {renderedTurns.map((turn, offset) => {
                  const localIndex = virtual.start + offset
                  const index = firstVisible + localIndex
                  return (
                    <VirtualTurn key={`${turn.role}-${index}-${turn.at}`} index={localIndex} measure={virtual.measure}>
                      <div className={'bd-chat-turn bd-chat-turn--' + turn.role}>
                        <div className="bd-chat-turn__head">
                          <span className="bd-chat-turn__who">
                            <span className="bd-chat-role">
                              {turn.role === 'user'
                                ? turn.senderId
                                  ? '玩家'
                                  : '你'
                                : 'Bot'}
                            </span>
                            {turn.role === 'user' && turn.senderId ? (
                              <small className="bd-chat-sender" title={turn.senderId}>
                                平台用户 {turn.senderId}
                              </small>
                            ) : null}
                            {turn.role === 'assistant' && !turn.model && platformSession ? (
                              <small className="bd-chat-sender">平台回复</small>
                            ) : null}
                          </span>
                          <button
                            type="button"
                            className="bd-chat-copy"
                            aria-label={copiedTurn === index ? '已复制这条消息' : '复制这条消息'}
                            title="复制这条消息"
                            onClick={() => void copyTurnText(index, turn.content)}
                          >
                            <BotDeckIcon name={copiedTurn === index ? 'check' : 'copy'} size={11} />
                            {copiedTurn === index ? '已复制' : '复制'}
                          </button>
                        </div>
                        <ChatMarkdown content={turn.content} />
                        {stream !== null && index === turns.length - 1 ? (
                          <span className="bd-chat-streaming" role="status">
                            {stream.text === '' ? '正在生成…' : '生成中…'}
                          </span>
                        ) : null}
                        {turn.role === 'assistant' && turn.model ? (
                          <small>
                            {turn.model} · 输入 {turn.promptTokens} / 输出 {turn.completionTokens} tokens
                            {turn.source === 'first_mes'
                              ? ' · 角色卡开场白'
                              : turn.source === 'alternate_greeting'
                                ? ' · 角色卡备选开场白'
                                : ''}
                          </small>
                        ) : null}
                        {stream === null && index === turns.length - 1 && replyContext ? (
                          <ChatContextDetails context={replyContext} />
                        ) : null}
                      </div>
                    </VirtualTurn>
                  )
                })}
                {virtual.bottomPad > 0 ? <div aria-hidden style={{ height: virtual.bottomPad }} /> : null}
              </div>
            </>
          )}
          {sending && stream === null ? <p className="bd-note">正在等模型回复…</p> : null}
        </div>
        {!follow && turns.length > 0 ? (
          <button type="button" className="bd-chat-jump" onClick={jumpToLatest}>
            回到底部
          </button>
        ) : null}
      </div>
      {error !== null ? <InlineError>{error}</InlineError> : null}
      {session !== null && !platformSession ? (
        <div className="bd-chat-compose">
          <textarea
            ref={composeRef}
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
          <Button
            variant="primary"
            disabled={busy || input.trim() === ''}
            onClick={() => void send()}
          >
            {sending ? '发送中…' : '发送'}
          </Button>
        </div>
      ) : session !== null ? (
        <p className="bd-note">
          这是平台会话：只读展示 runtime 记录的入站与已发送出站。回复请到平台或“渠道会话”，不能从这里发。
        </p>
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
    origin: view.origin ?? null,
  }
}

function kindLabel(origin: BotSessionOrigin): string {
  return origin.kind === 'group'
    ? '群聊'
    : origin.kind === 'private'
      ? '私聊'
      : origin.kind === 'channel'
        ? '频道'
        : '平台'
}

function originLabel(origin: BotSessionOrigin): string {
  return `${origin.platform} · ${kindLabel(origin)}`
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
