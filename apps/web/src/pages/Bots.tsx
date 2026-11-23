import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import { fetchRustProjects, rustProjectLibraryAvailable, type RustProject } from '../projectsApi'
import {
  fetchBotConversations,
  fetchBotJobs,
  fetchBotLogs,
  fetchBotWaits,
  fetchBots,
  injectBotMessage,
  openBotsProject,
  startBot,
  stopBot,
} from '../botsApi'
import type { BotSummary, ConversationSummary, JobView, RunLog, WaitView } from '../generated'
import { activeProjectPath, displayProjectPath, isProjectOpen } from '../projectContext'
import { useUIStore } from '../uiStore'

const clockFormat = new Intl.DateTimeFormat('zh-CN', {
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
})
const dateFormat = new Intl.DateTimeFormat('zh-CN', {
  month: '2-digit',
  day: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
})

const STATUS_LABEL: Record<string, string> = {
  stopped: '离线',
  starting: '启动中',
  running: '运行中',
  stopping: '停止中',
  degraded: '降级',
}

function statusLabel(status: string): string {
  return STATUS_LABEL[status] ?? status
}

function statusTone(status: string): 'ok' | 'wait' | 'danger' | 'off' {
  if (status === 'running') return 'ok'
  if (status === 'starting' || status === 'stopping') return 'wait'
  if (status === 'degraded') return 'danger'
  return 'off'
}

function formatDate(value: number): string {
  return value > 0 ? dateFormat.format(new Date(value)) : '未落库'
}

function formatClock(value: number): string {
  return value > 0 ? clockFormat.format(new Date(value)) : '—'
}

function reasonOf(result: PromiseSettledResult<unknown>): string {
  if (result.status === 'rejected') {
    return result.reason instanceof Error ? result.reason.message : String(result.reason)
  }
  return ''
}

export function Bots() {
  const native = rustProjectLibraryAvailable()
  const setPage = useUIStore((s) => s.setPage)
  const [projects, setProjects] = useState<RustProject[]>([])
  const [selectedProjectId, setSelectedProjectId] = useState('')
  const [loadedPath, setLoadedPath] = useState('')
  const loadedPathRef = useRef('')
  const [syncSelectionAfterReset, setSyncSelectionAfterReset] = useState(false)
  const [bots, setBots] = useState<BotSummary[]>([])
  const [selectedBotId, setSelectedBotId] = useState('')
  const [conversations, setConversations] = useState<ConversationSummary[]>([])
  const [selectedConversationId, setSelectedConversationId] = useState('')
  const [jobs, setJobs] = useState<JobView[]>([])
  const [waits, setWaits] = useState<WaitView[]>([])
  const [logs, setLogs] = useState<RunLog[]>([])
  const [loading, setLoading] = useState(false)
  const [detailsLoading, setDetailsLoading] = useState(false)
  const [busyBot, setBusyBot] = useState('')
  const [injecting, setInjecting] = useState(false)
  const [injectText, setInjectText] = useState('')
  const [error, setError] = useState('')
  const [detailError, setDetailError] = useState('')
  const [notice, setNotice] = useState('')

  useEffect(() => {
    loadedPathRef.current = loadedPath
  }, [loadedPath])

  const selectedProject = useMemo(
    () => projects.find((project) => project.id === selectedProjectId),
    [projects, selectedProjectId],
  )
  const selectedBot = useMemo(
    () => bots.find((bot) => bot.botId === selectedBotId),
    [bots, selectedBotId],
  )
  const selectedConversation = useMemo(
    () => conversations.find((conversation) => conversation.conversationId === selectedConversationId),
    [conversations, selectedConversationId],
  )
  const running = bots.filter((bot) => bot.status === 'running').length
  const switchPending =
    native &&
    selectedProject !== undefined &&
    activeProjectPath() !== null &&
    !isProjectOpen(selectedProject.path)

  const clearBots = useCallback(() => {
    setLoadedPath('')
    setBots([])
    setSelectedBotId('')
    setConversations([])
    setSelectedConversationId('')
    setJobs([])
    setWaits([])
    setLogs([])
    setDetailError('')
    setError('')
  }, [])

  const loadProject = useCallback(async (project: RustProject) => {
    setLoading(true)
    setError('')
    setNotice('')
    try {
      const switching = activeProjectPath() !== null && !isProjectOpen(project.path)
      if (!isProjectOpen(project.path)) {
        const root = await openBotsProject(project.path)
        setLoadedPath(root)
        if (switching) setNotice('已切换项目；上一个项目的 Bot 已停止，Agent 上下文已重置')
      } else {
        setLoadedPath(displayProjectPath(project.path))
      }
      const list = await fetchBots()
      setBots(list)
      setSelectedBotId((current) =>
        current && list.some((bot) => bot.botId === current) ? current : list[0]?.botId ?? '',
      )
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setLoading(false)
    }
  }, [])

  const refreshBots = useCallback(
    async (quiet = false) => {
      if (!loadedPath) return
      try {
        const list = await fetchBots()
        setBots(list)
        setSelectedBotId((current) =>
          current && list.some((bot) => bot.botId === current) ? current : list[0]?.botId ?? '',
        )
      } catch (err) {
        if (!quiet) setError(err instanceof Error ? err.message : String(err))
      }
    },
    [loadedPath],
  )

  useEffect(() => {
    if (!native) return
    let alive = true
    void fetchRustProjects()
      .then((items) => {
        if (!alive) return
        setProjects(items)
        const active = items.find((project) => isProjectOpen(project.path))
        const initial = active ?? items[0]
        if (initial) setSelectedProjectId(initial.id)
        if (active) void loadProject(active)
      })
      .catch((err: unknown) => {
        if (alive) setError(err instanceof Error ? err.message : String(err))
      })
    return () => {
      alive = false
    }
  }, [loadProject, native])

  useEffect(() => {
    if (!loadedPath) return
    const timer = window.setInterval(() => void refreshBots(true), 3_000)
    return () => window.clearInterval(timer)
  }, [loadedPath, refreshBots])

  const selectedBotUpdatedAt = selectedBot?.updatedAt ?? 0

  useEffect(() => {
    if (!loadedPath || !selectedBotId || !selectedBot) {
      setDetailsLoading(false)
      setConversations([])
      setSelectedConversationId('')
      setJobs([])
      setWaits([])
      setLogs([])
      setDetailError('')
      return
    }
    if (selectedBot.updatedAt <= 0) {
      setDetailsLoading(false)
      setConversations([])
      setSelectedConversationId('')
      setJobs([])
      setWaits([])
      setLogs([])
      setDetailError('')
      return
    }

    let alive = true
    const tick = async () => {
      setDetailsLoading(true)
      const results = await Promise.allSettled([
        fetchBotConversations(selectedBot.botId),
        fetchBotJobs(selectedBot.botId),
        fetchBotWaits(selectedBot.botId),
        fetchBotLogs(selectedBot.botId),
      ])
      if (!alive) return

      const [conversationResult, jobResult, waitResult, logResult] = results
      if (conversationResult.status === 'fulfilled') {
        const list = conversationResult.value
        setConversations(list)
        setSelectedConversationId((current) =>
          current && list.some((item) => item.conversationId === current)
            ? current
            : list[0]?.conversationId ?? '',
        )
      } else {
        setConversations([])
      }
      setJobs(jobResult.status === 'fulfilled' ? jobResult.value : [])
      setWaits(waitResult.status === 'fulfilled' ? waitResult.value : [])
      setLogs(logResult.status === 'fulfilled' ? logResult.value : [])

      const failures = results.filter((result) => result.status === 'rejected')
      setDetailError(failures.length === results.length ? reasonOf(failures[0]) : '')
      setDetailsLoading(false)
    }

    void tick()
    const timer = window.setInterval(() => void tick(), 5_000)
    return () => {
      alive = false
      window.clearInterval(timer)
    }
  }, [loadedPath, selectedBotId, selectedBotUpdatedAt])

  useEffect(() => {
    const onProjectChanged = () => {
      setSyncSelectionAfterReset(true)
      const current = loadedPathRef.current
      if (!current || isProjectOpen(current)) return
      clearBots()
      setNotice('Rust 项目上下文已切换；请重新加载当前项目的 Bot')
    }
    window.addEventListener('botdeck:project-opened', onProjectChanged)
    return () => window.removeEventListener('botdeck:project-opened', onProjectChanged)
  }, [clearBots])

  useEffect(() => {
    if (!syncSelectionAfterReset) return
    if (loadedPath) {
      setSyncSelectionAfterReset(false)
      return
    }
    const active = projects.find((project) => isProjectOpen(project.path))
    if (active) setSelectedProjectId(active.id)
    setSyncSelectionAfterReset(false)
  }, [loadedPath, projects, syncSelectionAfterReset])

  const toggleBot = async (bot: BotSummary) => {
    if (!loadedPath || busyBot) return
    setBusyBot(bot.botId)
    setError('')
    setNotice('')
    try {
      if (bot.status === 'running' || bot.status === 'degraded') {
        await stopBot(bot.botId)
        setNotice(`已停止 ${bot.name}`)
      } else {
        await startBot(bot.botId)
        setNotice(`已启动 ${bot.name}`)
      }
      await refreshBots(true)
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusyBot('')
    }
  }

  const inject = async () => {
    if (!selectedBot || !selectedConversation || !injectText.trim() || injecting) return
    setInjecting(true)
    setError('')
    setNotice('')
    try {
      await injectBotMessage(selectedBot.botId, selectedConversation.conversationId, injectText.trim())
      setInjectText('')
      setNotice('测试消息已注入，走真实入站队列；结果看日志与会话计数')
      await refreshBots(true)
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setInjecting(false)
    }
  }

  if (!native) {
    return (
      <div className="content-inner">
        <div className="panel rust-project-empty">
          <div className="panel-title">Bots 来自 Rust 桌面端</div>
          <div className="panel-sub">浏览器开发页没有 Tauri IPC。启动桌面端后，这里会列出项目 bots.json 声明的 Bot 与真实运行状态。</div>
        </div>
      </div>
    )
  }

  return (
    <div className="content-inner bots-page">
      <div className="toolbar toolbar--wrap">
        <span className="table-meta">
          <span>
            Bot <b>{bots.length}</b>
          </span>
          <span>
            运行 <b>{running}</b>
          </span>
          {selectedProject && <span className="crumb">{selectedProject.name}</span>}
        </span>
        <div className="spacer" />
        <select
          className="bots-project-select"
          value={selectedProjectId}
          onChange={(event) => {
            setSelectedProjectId(event.target.value)
            clearBots()
            setNotice('')
          }}
          aria-label="选择项目"
        >
          {projects.map((project) => (
            <option key={project.id} value={project.id}>
              {project.name} · {project.runtime}
            </option>
          ))}
        </select>
        <button
          className="btn btn--sm btn--primary"
          type="button"
          disabled={!selectedProject || loading}
          onClick={() => selectedProject && void loadProject(selectedProject)}
        >
          <Icon name="play" size={12} />
          {loading ? '加载中…' : switchPending ? '切换并加载' : loadedPath ? '刷新 Bot' : '加载 Bot'}
        </button>
        <button className="btn btn--sm" type="button" onClick={() => void refreshBots()} disabled={!loadedPath}>
          <Icon name="refresh" size={12} />
          刷新
        </button>
      </div>

      {switchPending && (
        <div className="bots-switch-hint">
          切换项目会先停掉当前项目运行中的 Bot，并清空 Agent 回合与待审 Diff；确认后再加载。
        </div>
      )}

      {error && <div className="rust-project-error">{error}</div>}
      {notice && <div className="native-agent-note">{notice}</div>}

      {!loadedPath ? (
        <div className="panel bots-empty">
          <div className="panel-title">先加载一个项目</div>
          <div className="panel-sub">
            Bot 列表是 Rust 当前项目 workspace 的只读快照。加载会发真实 `project_open`，不会伪造 Bot 或状态。
          </div>
          <div className="bots-empty-actions">
            <button className="btn btn--primary" type="button" onClick={() => setPage('projects')}>
              去项目库
            </button>
            {selectedProject && (
              <button className="btn" type="button" onClick={() => void loadProject(selectedProject)} disabled={loading}>
                加载 {selectedProject.name}
              </button>
            )}
          </div>
        </div>
      ) : (
        <>
          <div className="bots-context-line">
            <Icon name="projects" size={13} />
            <b>{selectedProject?.name ?? '当前项目'}</b>
            <span className="bots-path">{loadedPath}</span>
          </div>

          {bots.length === 0 ? (
            <div className="panel bots-empty">
              <div className="panel-title">这个项目还没有 Bot</div>
              <div className="panel-sub">
                Bot 来自项目根的 <code>bots.json</code>。先在项目里声明至少一个 Bot；没有声明时不会补建，也不会编造。
              </div>
            </div>
          ) : (
            <div className="bots-grid">
              {bots.map((bot) => {
                const active = bot.status === 'running' || bot.status === 'degraded'
                const busy = busyBot === bot.botId
                return (
                  <article className="card bot-card" data-selected={bot.botId === selectedBotId} key={bot.botId}>
                    <button className="bot-card-select" type="button" onClick={() => setSelectedBotId(bot.botId)}>
                      <div className="bot-card-head">
                        <div>
                          <h3>{bot.name}</h3>
                          <span className="bot-id">{bot.botId}</span>
                        </div>
                        <span className="bot-status" data-tone={statusTone(bot.status)}>
                          <i />
                          {statusLabel(bot.status)}
                        </span>
                      </div>
                      <div className="bot-card-meta">
                        <span>平台 <b>{bot.platform}</b></span>
                        <span>状态更新 <b>{formatDate(bot.updatedAt)}</b></span>
                      </div>
                    </button>
                    <div className="bot-card-actions">
                      <button
                        className="btn btn--sm"
                        type="button"
                        onClick={() => void toggleBot(bot)}
                        disabled={busy || bot.status === 'starting' || bot.status === 'stopping'}
                      >
                        <Icon name={active ? 'pause' : 'play'} size={12} />
                        {busy ? '处理中…' : active ? '停止' : '启动'}
                      </button>
                      {bot.status === 'degraded' && <span className="bot-action-hint">可停止后重新启动</span>}
                    </div>
                  </article>
                )
              })}
            </div>
          )}

          {selectedBot && (
            <div className="bot-detail">
              <section className="card bot-detail-panel">
                <div className="bot-panel-head">
                  <div>
                    <h3>{selectedBot.name}</h3>
                    <span className="bot-panel-sub">Bot 详情 · 当前项目快照</span>
                  </div>
                  <span className="bot-status" data-tone={statusTone(selectedBot.status)}>
                    <i />
                    {statusLabel(selectedBot.status)}
                  </span>
                </div>

                <div className="bot-kv">
                  <div>
                    <span>Bot ID</span>
                    <b className="mono">{selectedBot.botId}</b>
                  </div>
                  <div>
                    <span>平台</span>
                    <b>{selectedBot.platform}</b>
                  </div>
                  <div>
                    <span>状态更新时间</span>
                    <b>{formatDate(selectedBot.updatedAt)}</b>
                  </div>
                  <div>
                    <span>数据源</span>
                    <b>bot_list · bot_status</b>
                  </div>
                </div>

                {selectedBot.updatedAt <= 0 ? (
                  <div className="bot-detail-empty">
                    这个 Bot 还只在 <code>bots.json</code> 里声明，没有落库。点“启动”后会建 Bot 行，随后才会产生会话、作业与日志。
                  </div>
                ) : (
                  <>
                    <div className="bot-section-head">
                      <b>会话</b>
                      <span>{conversations.length} 个已登记会话</span>
                    </div>
                    {detailsLoading && conversations.length === 0 ? (
                      <div className="bot-detail-empty">读取会话…</div>
                    ) : conversations.length === 0 ? (
                      <div className="bot-detail-empty">还没有会话。平台收到第一条消息后，这里才会出现真实会话。</div>
                    ) : (
                      <div className="bot-conversations">
                        {conversations.map((conversation) => (
                          <button
                            className="bot-conversation"
                            data-active={conversation.conversationId === selectedConversationId}
                            key={conversation.conversationId}
                            type="button"
                            onClick={() => setSelectedConversationId(conversation.conversationId)}
                          >
                            <span className="bot-conversation-main">
                              <b>{conversation.kind}</b>
                              <span>{conversation.externalId}</span>
                            </span>
                            <span className="bot-conversation-counts">
                              入 {conversation.inboundCount} · 出 {conversation.outboundCount}
                            </span>
                            <small>
                              {conversation.pendingWait
                                ? `等待：${conversation.pendingWait.prompt}`
                                : `最后入站 ${formatClock(conversation.lastInboundAt ?? 0)}`}
                            </small>
                          </button>
                        ))}
                      </div>
                    )}

                    {selectedConversation && (
                      <div className="bot-inject">
                        <div className="bot-section-head">
                          <b>注入测试消息</b>
                          <span>{selectedConversation.kind} · {selectedConversation.externalId}</span>
                        </div>
                        <div className="bot-inject-row">
                          <input
                            value={injectText}
                            onChange={(event) => setInjectText(event.target.value)}
                            placeholder="模拟一条入站消息，走真实队列…"
                            aria-label="注入测试消息"
                            onKeyDown={(event) => {
                              if (event.key === 'Enter' && !event.shiftKey) {
                                event.preventDefault()
                                void inject()
                              }
                            }}
                          />
                          <button className="btn btn--sm btn--primary" type="button" onClick={() => void inject()} disabled={!injectText.trim() || injecting}>
                            <Icon name="send" size={12} />
                            {injecting ? '注入中…' : '注入'}
                          </button>
                        </div>
                      </div>
                    )}
                  </>
                )}
              </section>

              <aside className="bot-side">
                <section className="card bot-side-panel">
                  <div className="bot-section-head">
                    <b>后台作业</b>
                    <span>{jobs.length}</span>
                  </div>
                  {jobs.length === 0 ? (
                    <div className="bot-detail-empty">没有作业记录。</div>
                  ) : (
                    <div className="bot-job-list">
                      {jobs.slice(0, 8).map((job) => (
                        <div className="bot-job" key={job.id}>
                          <div>
                            <b>{job.name}</b>
                            <span className="bot-chip" data-tone={job.state === 'failed' ? 'danger' : job.state === 'done' ? 'ok' : 'wait'}>
                              {job.state}
                            </span>
                          </div>
                          <small>
                            尝试 {job.attempts} · {formatClock(job.createdAt)}
                            {job.lastError ? ` · ${job.lastError}` : ''}
                          </small>
                        </div>
                      ))}
                    </div>
                  )}
                </section>

                <section className="card bot-side-panel">
                  <div className="bot-section-head">
                    <b>会话等待</b>
                    <span>{waits.length}</span>
                  </div>
                  {waits.length === 0 ? (
                    <div className="bot-detail-empty">没有等待记录。</div>
                  ) : (
                    <div className="bot-job-list">
                      {waits.slice(0, 8).map((wait) => (
                        <div className="bot-job" key={wait.id}>
                          <div>
                            <b>{wait.key}</b>
                            <span className="bot-chip" data-tone={wait.state === 'pending' ? 'wait' : 'ok'}>
                              {wait.state}
                            </span>
                          </div>
                          <small>
                            {wait.prompt} · {formatClock(wait.deadline)}
                          </small>
                        </div>
                      ))}
                    </div>
                  )}
                </section>
              </aside>
            </div>
          )}

          {selectedBot && (
            <section className="card bot-log-panel">
              <div className="bot-section-head">
                <b>运行日志</b>
                <span>{logs.length} 条 · 每 5 秒刷新</span>
              </div>
              {logs.length === 0 ? (
                <div className="bot-detail-empty">还没有日志。启动 Bot 或注入一条消息后再看这里。</div>
              ) : (
                <div className="bot-log-lines">
                  {logs.map((log, index) => (
                    <div className="bot-log-line" key={`${log.at}-${index}`}>
                      <time>{formatClock(log.at)}</time>
                      <span className="bot-log-level" data-level={log.level}>{log.level}</span>
                      <span>{log.line}</span>
                    </div>
                  ))}
                </div>
              )}
              {detailError && <div className="bot-detail-error">{detailError}</div>}
            </section>
          )}
        </>
      )}
    </div>
  )
}
