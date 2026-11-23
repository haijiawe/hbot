import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from './Icon'
import { fetchRustProjects, type RustProject } from '../projectsApi'
import {
  applyNativeEdit,
  approveNativeAgent,
  cancelNativeAgent,
  drainNativeAgentEvents,
  openNativeProject,
  rejectNativeEdit,
  sendNativeAgent,
  type NativeAgentEvent,
  type NativeEditFile,
  type NativeToolCall,
} from '../nativeAgentApi'
import { useUIStore } from '../uiStore'

type ChatMessage = {
  id: string
  role: 'user' | 'assistant'
  text: string
  streaming?: boolean
}

type PendingApproval = {
  id: string
  tool: string
  args: unknown
  risk: string
}

type PendingDiff = {
  id: string
  files: NativeEditFile[]
}

let nextId = 0
const messageId = (prefix: string) => `${prefix}-${Date.now()}-${nextId++}`

/** Windows 的 `Workspace::open` 会返回 `\\?\E:\…` 规范化路径；只去掉展示前缀。 */
function displayPath(path: string): string {
  return path.startsWith('\\\\?\\') ? path.slice(4) : path
}

function preview(value: unknown, max = 600): string {
  try {
    const text = typeof value === 'string' ? value : (JSON.stringify(value) ?? String(value))
    return text.length > max ? `${text.slice(0, max)}…` : text
  } catch {
    return String(value)
  }
}

function toolTone(status: string): 'pass' | 'wait' | 'fail' {
  if (status === 'done' || status === 'succeeded') return 'pass'
  if (status === 'failed' || status === 'error') return 'fail'
  return 'wait'
}

export function NativeAgentPanel() {
  const setAgentOpen = useUIStore((s) => s.setAgentOpen)
  const [projects, setProjects] = useState<RustProject[]>([])
  const [selectedId, setSelectedId] = useState('')
  const [openedPath, setOpenedPath] = useState('')
  const [ready, setReady] = useState(false)
  const [opening, setOpening] = useState(false)
  const [messages, setMessages] = useState<ChatMessage[]>([])
  const [tools, setTools] = useState<NativeToolCall[]>([])
  const [approvals, setApprovals] = useState<PendingApproval[]>([])
  const [diffs, setDiffs] = useState<PendingDiff[]>([])
  const [busy, setBusy] = useState(false)
  const [step, setStep] = useState(0)
  const [draft, setDraft] = useState('')
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [sessionId, setSessionId] = useState<string | null>(null)
  const bodyRef = useRef<HTMLDivElement | null>(null)
  const idleTimer = useRef<number | null>(null)

  const selected = useMemo(() => projects.find((p) => p.id === selectedId), [projects, selectedId])

  useEffect(() => {
    let alive = true
    void fetchRustProjects()
      .then((items) => {
        if (!alive) return
        setProjects(items)
        setSelectedId((current) => current || items[0]?.id || '')
      })
      .catch((err: unknown) => {
        if (alive) setError((err as Error).message)
      })
    return () => {
      alive = false
    }
  }, [])

  useEffect(() => {
    bodyRef.current?.scrollTo({ top: bodyRef.current.scrollHeight })
  }, [messages, tools, approvals, diffs])

  useEffect(() => {
    return () => {
      if (idleTimer.current !== null) window.clearTimeout(idleTimer.current)
    }
  }, [])

  // 兜底：`agent.done` 丢了（队列溢出/事件订阅落后）时不要让“执行中”永久卡住。
  // 正常路径只认 `agent.done`，不再用 1.5 秒无事件猜回合结束。
  const markActivity = () => {
    if (idleTimer.current !== null) window.clearTimeout(idleTimer.current)
    idleTimer.current = window.setTimeout(() => setBusy(false), 60_000)
  }

  const settle = (doneError?: string | null) => {
    if (idleTimer.current !== null) {
      window.clearTimeout(idleTimer.current)
      idleTimer.current = null
    }
    setBusy(false)
    setMessages((prev) => {
      const last = prev[prev.length - 1]
      return last?.role === 'assistant' && last.streaming
        ? [...prev.slice(0, -1), { ...last, streaming: false }]
        : prev
    })
    if (doneError && !doneError.includes('已取消')) setError(doneError)
  }

  useEffect(() => {
    if (!ready) return
    let disposed = false

    const apply = (event: NativeAgentEvent) => {
      markActivity()
      if (event.type === 'agent.done') {
        settle(event.error)
        return
      }
      if (event.type === 'agent.delta') {
        setMessages((prev) => {
          const last = prev[prev.length - 1]
          if (last?.role === 'assistant' && last.streaming) {
            return [...prev.slice(0, -1), { ...last, text: last.text + event.text }]
          }
          return [
            ...prev,
            { id: messageId('assistant'), role: 'assistant' as const, text: event.text, streaming: true },
          ]
        })
        return
      }
      if (event.type === 'agent.step') {
        setStep(event.step)
        return
      }
      if (event.type === 'agent.tool') {
        setTools((prev) => {
          const index = prev.findIndex((call) => call.id === event.call.id)
          if (index < 0) return [...prev, event.call]
          return [...prev.slice(0, index), event.call, ...prev.slice(index + 1)]
        })
        return
      }
      if (event.type === 'approval.request') {
        setBusy(false)
        setApprovals((prev) =>
          prev.some((item) => item.id === event.approvalId)
            ? prev
            : [...prev, { id: event.approvalId, tool: event.tool, args: event.args, risk: event.risk }],
        )
        return
      }
      if (event.type === 'agent.diff') {
        setBusy(false)
        setDiffs((prev) =>
          prev.some((item) => item.id === event.editId) ? prev : [...prev, { id: event.editId, files: event.files }],
        )
      }
    }

    const tick = async () => {
      try {
        const events = await drainNativeAgentEvents()
        if (disposed) return
        for (const event of events) apply(event)
      } catch (err) {
        if (!disposed) setError((err as Error).message)
      }
    }

    void tick()
    const timer = window.setInterval(() => void tick(), 220)
    return () => {
      disposed = true
      window.clearInterval(timer)
    }
  }, [ready])

  const open = async () => {
    if (!selected || opening) return
    if (openedPath && openedPath === selected.path) {
      setReady(true)
      return
    }
    setOpening(true)
    setError('')
    setNotice('')
    setSessionId(null)
    setMessages([])
    setTools([])
    setApprovals([])
    setDiffs([])
    setBusy(false)
    setStep(0)
    try {
      const root = await openNativeProject(selected.path)
      setOpenedPath(displayPath(root))
      setReady(true)
      // 丢掉打开项目前残留的旧事件。
      void drainNativeAgentEvents().catch(() => undefined)
    } catch (err) {
      setReady(false)
      setError((err as Error).message)
    } finally {
      setOpening(false)
    }
  }

  const send = async () => {
    const text = draft.trim()
    if (!text || !ready || busy) return
    setDraft('')
    setError('')
    setNotice('')
    setBusy(true)
    markActivity()
    setStep(0)
    setMessages((prev) => [...prev, { id: messageId('user'), role: 'user' as const, text }])
    try {
      const nextSession = await sendNativeAgent(text, sessionId)
      if (nextSession) setSessionId(nextSession)
    } catch (err) {
      setBusy(false)
      setError((err as Error).message)
    }
  }

  const stop = async () => {
    if (!sessionId) return
    try {
      await cancelNativeAgent(sessionId)
    } catch (err) {
      setError((err as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const decide = async (approval: PendingApproval, approve: boolean) => {
    try {
      await approveNativeAgent(approval.id, approve)
      setApprovals((prev) => prev.filter((item) => item.id !== approval.id))
      setBusy(approve)
    } catch (err) {
      setError((err as Error).message)
    }
  }

  const acceptDiff = async (diff: PendingDiff) => {
    const hunks = diff.files.flatMap((file) => file.hunks.map((hunk) => hunk.index))
    try {
      await applyNativeEdit(diff.id, hunks)
      setDiffs((prev) => prev.filter((item) => item.id !== diff.id))
      setNotice(`已应用 ${diff.files.map((file) => file.path).join('、')}`)
      setError('')
    } catch (err) {
      setError((err as Error).message)
    }
  }

  const rejectDiff = async (diff: PendingDiff) => {
    try {
      await rejectNativeEdit(diff.id)
      setDiffs((prev) => prev.filter((item) => item.id !== diff.id))
      setNotice(`已拒绝 ${diff.files.map((file) => file.path).join('、')}，磁盘未改动`)
      setError('')
    } catch (err) {
      setError((err as Error).message)
    }
  }

  return (
    <aside className="agent native-agent">
      <div className="agent-head">
        <span className="dot dot--pulse" />
        <span className="agent-title">项目 Agent</span>
        <span className="chip">Rust</span>
        <button type="button" className="agent-close" onClick={() => setAgentOpen(false)} aria-label="关闭 Agent">
          ×
        </button>
      </div>

      <div className="agent-context">
        <Icon name="sparkle" size={13} />
        <span>
          当前上下文：<b>{ready ? openedPath : selected?.name ?? '未选择项目'}</b>
        </span>
      </div>

      <div className="native-agent-setup">
        <select
          value={selectedId}
          onChange={(e) => {
            setSelectedId(e.target.value)
            setReady(false)
            setOpenedPath('')
          }}
          aria-label="选择 Rust 项目"
        >
          {projects.map((project) => (
            <option key={project.id} value={project.id}>
              {project.name} · {project.language}
            </option>
          ))}
        </select>
        <button className="btn" type="button" onClick={() => void open()} disabled={!selected || opening}>
          {opening ? '打开中…' : ready && openedPath === selected?.path ? '已打开' : '打开项目'}
        </button>
      </div>

      {!ready ? (
        <div className="native-agent-empty">
          <b>Agent 直接跑在 Rust 进程里</b>
          <span>选择一个 projects/ 下的项目并打开。Agent 读写的是该项目 workspace；写盘会先出 Diff，等你接受。</span>
          <span>模型配置来自 `HBOT_LLM_*` 或 `agent.json`；没配时发送会明确报错，不会假装已执行。</span>
        </div>
      ) : (
        <div className="agent-body" ref={bodyRef}>
          {messages.length === 0 && !busy && (
            <div className="native-agent-empty">
              <b>已打开 {openedPath}</b>
              <span>让 Agent 读代码、改文件或解释项目；需要审批的动作会停在这里。</span>
            </div>
          )}
          {messages.map((message) => (
            <div key={message.id} className="msg" data-role={message.role}>
              <div className="msg-bubble">{message.text || (message.streaming ? '…' : '')}</div>
            </div>
          ))}
          {tools.length > 0 && (
            <div className="native-agent-tools">
              {tools.slice(-6).map((call) => (
                <div key={call.id} className="native-agent-tool">
                  <div>
                    <b>{call.name}</b>
                    <span className="chip" data-tone={toolTone(call.status)}>
                      {call.status}
                    </span>
                  </div>
                  {call.result !== undefined && <small>{preview(call.result, 220)}</small>}
                </div>
              ))}
            </div>
          )}
          {busy && (
            <div className="thinking">
              <i />
              <i />
              <i />
              {step > 0 ? `Agent 第 ${step} 步…` : 'Agent 执行中…'}
            </div>
          )}
        </div>
      )}

      {error && <div className="native-agent-error">{error}</div>}
      {notice && <div className="native-agent-note">{notice}</div>}

      {approvals.map((approval) => (
        <div key={approval.id} className="agent-approval">
          <div>
            <b>需要确认：{approval.tool}</b>
            <small>风险 {approval.risk} · 参数 {preview(approval.args, 300)}</small>
          </div>
          <div className="agent-approval-actions">
            <button className="btn btn--primary" onClick={() => void decide(approval, true)}>
              允许一次
            </button>
            <button className="btn" onClick={() => void decide(approval, false)}>
              拒绝
            </button>
          </div>
        </div>
      ))}

      {diffs.map((diff) => (
        <div key={diff.id} className="native-agent-diff">
          <div className="native-agent-diff-head">
            <b>待审 Diff</b>
            <span>{diff.files.length} 个文件</span>
          </div>
          {diff.files.slice(0, 3).map((file) => (
            <div key={file.path} className="native-agent-diff-file">
              <b>{file.path}</b>
              <pre>{file.hunks.map((hunk) => hunk.lines.join('\n')).join('\n…\n').slice(0, 900)}</pre>
            </div>
          ))}
          <div className="agent-approval-actions">
            <button className="btn btn--primary" onClick={() => void acceptDiff(diff)}>
              接受全部
            </button>
            <button className="btn" onClick={() => void rejectDiff(diff)}>
              拒绝
            </button>
          </div>
        </div>
      ))}

      <div className="agent-composer">
        <textarea
          value={draft}
          placeholder={ready ? '让 Agent 读代码、改文件或解释项目…' : '先选择并打开一个项目'}
          disabled={!ready}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault()
              void send()
            }
          }}
        />
        <div className="composer-foot">
          <span>{busy ? '执行中 · 可取消' : '⌘↵ 发送 · Rust Agent'}</span>
          {busy ? (
            <button className="send" type="button" onClick={() => void stop()}>
              停止
            </button>
          ) : (
            <button className="send" type="button" onClick={() => void send()} disabled={!ready || !draft.trim()}>
              <Icon name="send" size={12} />
              发送
            </button>
          )}
        </div>
      </div>
    </aside>
  )
}
