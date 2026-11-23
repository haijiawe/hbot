import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import {
  createRustProject,
  fetchProjectLog,
  fetchRustProjects,
  rustProjectLibraryAvailable,
  startRustProject,
  stopRustProject,
  type ProcessLanguage,
  type ProjectKind,
  type RustProject,
} from '../projectsApi'

const LANGUAGE_TEXT: Record<RustProject['language'], string> = {
  python: 'Python',
  node: 'Node / TS',
  go: 'Go',
  rust: 'Rust',
  typescript: 'TypeScript',
  other: '其他',
  unknown: '未知',
}

const errorText = (err: unknown) => (err instanceof Error ? err.message : String(err))

export function Projects() {
  const [projects, setProjects] = useState<RustProject[]>([])
  const [loading, setLoading] = useState(true)
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [logFor, setLogFor] = useState<string | null>(null)
  const [logText, setLogText] = useState('')
  const [logError, setLogError] = useState<string | null>(null)
  const [logLoading, setLogLoading] = useState(false)
  const [createOpen, setCreateOpen] = useState(false)
  const [createBusy, setCreateBusy] = useState(false)
  const [createError, setCreateError] = useState('')
  const [newName, setNewName] = useState('')
  const [newKind, setNewKind] = useState<ProjectKind>('process')
  const [newLanguage, setNewLanguage] = useState<ProcessLanguage>('python')
  const logRef = useRef<HTMLPreElement>(null)

  const available = rustProjectLibraryAvailable()

  const refresh = async (quiet = false) => {
    if (!available) {
      setLoading(false)
      return
    }
    if (!quiet) setLoading(true)
    if (!quiet) setError(null)
    try {
      setProjects(await fetchRustProjects())
    } catch (err) {
      setError(errorText(err))
    } finally {
      if (!quiet) setLoading(false)
    }
  }

  useEffect(() => {
    void refresh()
    const timer = window.setInterval(() => void refresh(true), 3_000)
    const onRefresh = () => void refresh()
    const onNewProject = () => {
      setCreateError('')
      setCreateOpen(true)
    }
    window.addEventListener('botdeck:refresh-projects', onRefresh)
    window.addEventListener('botdeck:new-project', onNewProject)
    return () => {
      window.clearInterval(timer)
      window.removeEventListener('botdeck:refresh-projects', onRefresh)
      window.removeEventListener('botdeck:new-project', onNewProject)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    if (!logFor || !available) return
    let cancelled = false
    const load = async () => {
      if (!cancelled) setLogLoading(true)
      try {
        const text = await fetchProjectLog(logFor, 300)
        if (!cancelled) {
          setLogText(text)
          setLogError(null)
        }
      } catch (err) {
        if (!cancelled) setLogError(errorText(err))
      } finally {
        if (!cancelled) setLogLoading(false)
      }
    }
    void load()
    const timer = window.setInterval(() => void load(), 2_000)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [available, logFor])

  useEffect(() => {
    const element = logRef.current
    if (element) element.scrollTop = element.scrollHeight
  }, [logText])

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return projects
    return projects.filter((project) =>
      `${project.id} ${project.name} ${project.platform ?? ''} ${project.path}`.toLowerCase().includes(q),
    )
  }, [projects, query])

  const online = projects.filter((project) => project.status === 'online').length
  const processCount = projects.filter((project) => project.runtime === 'process').length

  const control = async (project: RustProject) => {
    const start = project.status !== 'online'
    setBusy(project.id)
    setError(null)
    try {
      const next = start ? await startRustProject(project.id) : await stopRustProject(project.id)
      setProjects((current) => current.map((item) => (item.id === next.id ? next : item)))
    } catch (err) {
      setError(errorText(err))
    } finally {
      setBusy(null)
    }
  }

  const toggleLog = (project: RustProject) => {
    setLogFor((current) => (current === project.id ? null : project.id))
    setLogText('')
    setLogError(null)
  }

  const create = async () => {
    const name = newName.trim()
    if (!name) {
      setCreateError('先填一个项目名')
      return
    }
    setCreateBusy(true)
    setCreateError('')
    try {
      const project = await createRustProject({
        name,
        kind: newKind,
        ...(newKind === 'process' ? { language: newLanguage } : {}),
      })
      setProjects((current) => [...current.filter((item) => item.id !== project.id), project])
      setCreateOpen(false)
      setNewName('')
      setQuery('')
    } catch (err) {
      setCreateError(err instanceof Error ? err.message : String(err))
    } finally {
      setCreateBusy(false)
    }
  }

  return (
    <div className="content-inner">
      <div className="toolbar toolbar--wrap">
        <span className="table-meta">
          <span>
            项目 <b>{projects.length}</b>
          </span>
          <span>
            在线 <b>{online}</b>
          </span>
          <span>
            进程型 <b>{processCount}</b>
          </span>
        </span>
        <div className="spacer" />
        <label className="table-search">
          <Icon name="search" size={12} />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索项目名 / 文件夹 / 平台"
            aria-label="搜索项目"
          />
        </label>
        <button className="btn btn--sm" onClick={() => void refresh()} disabled={loading}>
          <Icon name="refresh" size={12} />
          {loading ? '扫描中' : '刷新项目库'}
        </button>
        <button
          className="btn btn--sm btn--primary"
          onClick={() => {
            setCreateError('')
            setCreateOpen(true)
          }}
          disabled={!available}
          title={available ? '在 projects/ 下生成一个真实项目' : '需要 Rust 桌面端'}
        >
          <Icon name="plus" size={12} />
          新建项目
        </button>
      </div>

      {!available && (
        <div className="panel rust-project-empty">
          <div className="panel-title">项目库只在 Rust 桌面端可用</div>
          <div className="panel-sub">
            当前是浏览器开发页，没有 Tauri IPC。启动桌面端后，这里会扫描 <code>projects/</code> 下的真实项目。
          </div>
        </div>
      )}

      {error && <div className="rust-project-error">{error}</div>}

      {available && !loading && visible.length === 0 && (
        <div className="panel rust-project-empty">
          <div className="panel-title">没有匹配的项目</div>
          <div className="panel-sub">
            项目来源是 <code>projects/&lt;文件夹&gt;/hbot.json</code>。每个文件夹就是一个项目，代码放在自己的
            <code>src/</code> 或由 <code>runtime.command</code> 启动。
          </div>
        </div>
      )}

      <div className="rust-project-grid">
        {visible.map((project) => {
          const running = project.status === 'online'
          const canRun = project.runtime === 'process' || project.runtime === 'quickjs'
          return (
            <article className="rust-project" key={project.id}>
              <div className="rust-project-head">
                <div>
                  <h3>{project.name}</h3>
                  <span className="rust-project-id">{project.id}</span>
                </div>
                <span className="rust-project-status" data-online={running}>
                  {running ? '在线' : '离线'}
                </span>
              </div>
              <p className="rust-project-path" title={project.path}>
                {project.path}
              </p>
              <div className="rust-project-meta">
                <span>运行时 <b>{project.runtime}</b></span>
                <span>语言 <b>{LANGUAGE_TEXT[project.language] ?? project.language}</b></span>
                <span>平台 <b>{project.platform ?? '未声明'}</b></span>
                <span>Bot <b>{project.bots}</b></span>
                {project.pid !== null && (
                  <span>
                    PID <b>{project.pid}</b>
                  </span>
                )}
              </div>
              {project.command && <p className="rust-project-command">{project.command}</p>}
              {project.logPath && <p className="rust-project-log">日志：{project.logPath}</p>}
              <div className="rust-project-actions">
                <button
                  className="btn btn--sm"
                  disabled={!canRun || busy === project.id}
                  onClick={() => void control(project)}
                  title={
                    canRun
                      ? project.runtime === 'quickjs'
                        ? 'QuickJS 项目由 Rust 宿主内运行；缺 bots.json 会明确报错'
                        : undefined
                      : '未知运行时，项目库不猜启动方式'
                  }
                >
                  <Icon name={running ? 'pause' : 'play'} size={12} />
                  {busy === project.id ? '处理中' : running ? '停止' : '启动'}
                </button>
                {project.logPath && (
                  <button
                    className="btn btn--sm"
                    data-active={logFor === project.id}
                    onClick={() => toggleLog(project)}
                    aria-expanded={logFor === project.id}
                  >
                    <Icon name="logs" size={12} />
                    日志
                  </button>
                )}
                {project.runtime === 'quickjs' && (
                  <span className="rust-project-hint">
                    Rust 宿主内运行
                    {project.bots === 0 ? ' · 需要 bots.json 配置平台' : ''}
                  </span>
                )}
                {!canRun && <span className="rust-project-hint">未知运行时，项目库不猜启动方式</span>}
              </div>
              {project.logPath && logFor === project.id && (
                <div className="rust-project-log-panel">
                  <div className="rust-project-log-head">
                    <span>最近 300 行 · 每 2 秒刷新</span>
                    <span>{logLoading ? '读取中' : logText ? '实时' : '暂无日志'}</span>
                  </div>
                  {logError ? (
                    <div className="rust-project-error">{logError}</div>
                  ) : (
                    <pre ref={logRef} className="rust-project-log-pre">
                      {logText || '进程还没有输出，或这个项目还没有日志文件。'}
                    </pre>
                  )}
                </div>
              )}
            </article>
          )
        })}
      </div>

      {createOpen && (
        <div
          className="native-modal-scrim"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !createBusy) setCreateOpen(false)
          }}
        >
          <div className="native-modal" role="dialog" aria-modal="true" aria-labelledby="create-project-title">
            <div className="native-modal-head">
              <div>
                <b id="create-project-title">新建项目</b>
                <small>在 projects/ 下生成真实文件，不是前端占位。</small>
              </div>
              <button
                className="agent-close"
                type="button"
                onClick={() => setCreateOpen(false)}
                disabled={createBusy}
                aria-label="关闭"
              >
                ×
              </button>
            </div>

            <label className="native-field">
              <span>项目名</span>
              <input
                value={newName}
                onChange={(event) => setNewName(event.target.value)}
                placeholder="例如 客服 Bot / faq-desk"
                autoFocus
                onKeyDown={(event) => {
                  if (event.key === 'Enter' && !createBusy) void create()
                }}
              />
              <small>文件夹名由项目名生成：保留文字 / 数字，空格转 `-`。</small>
            </label>

            <label className="native-field">
              <span>类型</span>
              <select value={newKind} onChange={(event) => setNewKind(event.target.value as ProjectKind)}>
                <option value="process">进程型 —— 任意语言，Rust 拉起 runtime.command</option>
                <option value="quickjs">QuickJS —— TypeScript，在 Rust 宿主内运行</option>
              </select>
            </label>

            {newKind === 'process' ? (
              <label className="native-field">
                <span>语言骨架</span>
                <select
                  value={newLanguage}
                  onChange={(event) => setNewLanguage(event.target.value as ProcessLanguage)}
                >
                  <option value="python">Python · python bot.py</option>
                  <option value="node">Node · node bot.mjs</option>
                  <option value="go">Go · go run main.go</option>
                </select>
                <small>生成心跳骨架；平台连接由这个 Bot 自己负责，不假装已经接上平台。</small>
              </label>
            ) : (
              <div className="native-field-note">
                Rust 脚手架会写 <code>hbot.json</code>、<code>src/main.ts</code>、<code>hbot.d.ts</code>、
                <code>AGENTS.md</code>。默认 OneBot 11 占位连接，可在项目里改。
              </div>
            )}

            {createError && <div className="native-agent-error">{createError}</div>}

            <div className="native-modal-actions">
              <button className="btn" type="button" onClick={() => setCreateOpen(false)} disabled={createBusy}>
                取消
              </button>
              <button className="btn btn--primary" type="button" onClick={() => void create()} disabled={createBusy}>
                {createBusy ? '生成中…' : '生成项目'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

