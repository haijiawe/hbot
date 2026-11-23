import { useEffect, useRef, useState } from 'react'
import { Icon } from './Icon'
import { useStore } from '../store'
import type { Bot, BotMessageResult } from '../types'

interface Message {
  id: string
  role: 'user' | 'bot'
  text: string
  result?: BotMessageResult
  at: string
}

const clock = () => new Date().toLocaleTimeString('zh-CN', { hour12: false, hour: '2-digit', minute: '2-digit' })

const QUICK = ['你好，介绍一下你能做什么', '退款多久到账', '/help', '转人工']

export function BotChatPanel({ bot }: { bot: Bot }) {
  const sendBotMessage = useStore((s) => s.sendBotMessage)
  const live = useStore((s) => s.live)
  const [input, setInput] = useState('')
  const [busy, setBusy] = useState(false)
  const [messages, setMessages] = useState<Message[]>([])
  const logRef = useRef<HTMLDivElement>(null)
  const profile = bot.profile

  useEffect(() => {
    setMessages([
      {
        id: 'welcome',
        role: 'bot',
        at: clock(),
        text: profile?.persona.welcome || `你好，我是 ${bot.name}。可以直接发一条消息测试。`,
      },
    ])
  }, [bot.id, profile?.persona.welcome])

  useEffect(() => {
    const el = logRef.current
    if (el) el.scrollTop = el.scrollHeight
  }, [messages.length, busy])

  const send = async (text = input) => {
    const clean = text.trim()
    if (!clean || busy) return
    const user: Message = { id: `u-${Date.now()}`, role: 'user', text: clean, at: clock() }
    setMessages((m) => [...m, user])
    setInput('')
    setBusy(true)
    const result = await sendBotMessage(bot.id, clean)
    setMessages((m) => [
      ...m,
      {
        id: `b-${Date.now()}`,
        role: 'bot',
        at: clock(),
        text: result.ok ? result.reply || '（空回复）' : result.error || '试跑失败',
        result,
      },
    ])
    setBusy(false)
  }

  return (
    <div className="chat-test card">
      <div className="chat-test-head">
        <div>
          <div className="panel-title">消息试跑</div>
          <div className="panel-sub">
            {live ? '走真实运行进程 /message：人设、模型、知识检索、脱敏、限流都会生效' : '当前离线演示，启动统一入口后走真实进程'}
          </div>
        </div>
        <div className="chat-test-facts">
          <span className="chip">{profile?.persona.role || bot.role || '未设置角色'}</span>
          <span className="chip mono">{profile?.model.model || '未设置模型'}</span>
          <span className="chip">{profile?.capability.knowledgeBase || '未绑定知识库'}</span>
        </div>
      </div>

      <div className="chat-test-log" ref={logRef}>
        {messages.map((m) => (
          <div key={m.id} className="chat-msg" data-role={m.role}>
            <span className="chat-avatar">{m.role === 'user' ? '你' : 'B'}</span>
            <div className="chat-bubble">
              <div className="chat-bubble-head">
                <b>{m.role === 'user' ? '测试用户' : bot.name}</b>
                <small>{m.at}</small>
                {m.result?.handoff && <span className="chat-tag chat-tag--warn">转人工</span>}
                {m.result?.source && <span className="chat-tag">{m.result.source}</span>}
              </div>
              <div className="chat-text">{m.text}</div>
              {!!m.result?.citations?.length && (
                <div className="chat-citations">
                  {m.result.citations.map((c, i) => (
                    <div key={`${c.chunk}-${i}`} className="chat-citation">
                      <b>{c.chunk}</b>
                      <span>{c.text}</span>
                      <em>{Math.round(c.score * 100)}%</em>
                    </div>
                  ))}
                </div>
              )}
              {!!m.result && (
                <div className="chat-meta">
                  <span>{(m.result.trace || []).join(' → ')}</span>
                  {m.result.latencyMs !== undefined && <span>{m.result.latencyMs}ms</span>}
                  {m.result.usage && <span>{m.result.usage.model}</span>}
                </div>
              )}
            </div>
          </div>
        ))}
        {busy && (
          <div className="chat-msg" data-role="bot">
            <span className="chat-avatar">B</span>
            <div className="chat-bubble"><div className="chat-typing">正在检索并生成回复…</div></div>
          </div>
        )}
      </div>

      <div className="chat-quick">
        {QUICK.map((q) => (
          <button key={q} type="button" className="chat-quick-chip" disabled={busy || bot.status === 'offline'} onClick={() => void send(q)}>
            {q}
          </button>
        ))}
      </div>

      <div className="chat-input">
        <textarea
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault()
              void send()
            }
          }}
          placeholder={bot.status === 'offline' ? '实例未运行，先启动再试跑' : '输入一条测试消息，Enter 发送，Shift+Enter 换行'}
          rows={2}
          disabled={bot.status === 'offline'}
        />
        <button className="btn btn--primary" disabled={busy || bot.status === 'offline' || !input.trim()} onClick={() => void send()}>
          <Icon name="arrow" size={12} />
          发送
        </button>
      </div>
    </div>
  )
}
