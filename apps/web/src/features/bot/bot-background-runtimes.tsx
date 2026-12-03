/**
 * 启动页页尾的“后台运行项目”轻量入口。
 *
 * 它只回答“还有谁在跑”和“停掉”，不提供 Bot 列表/扫描/编辑；这些仍属于项目文件夹。
 * 单独懒加载：首屏没有后台项目时不必把这段轮询和项目切换代码算进启动页 chunk。
 */

import { useEffect, useState } from 'react'
import { errorMessage } from '../../lib/format'
import {
  listProjectRuntimes,
  stopProjectRuntime,
  type ProjectRuntimeView,
} from '../../lib/ipc'
import { openProject } from '../../lib/project-actions'
import { projectName, projectPath } from '../../lib/project-facts'

const RUNTIME_POLL_MS = 8_000

function sameRoot(a: string, b: string | null): boolean {
  if (b === null) return false
  const normalize = (value: string) =>
    projectPath(value).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase()
  return normalize(a) === normalize(b)
}

export default function BackgroundRuntimes({ projectRoot }: { projectRoot: string | null }) {
  const [runtimes, setRuntimes] = useState<ProjectRuntimeView[]>([])
  const [error, setError] = useState<string | null>(null)
  const [busyRoot, setBusyRoot] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    async function load(): Promise<void> {
      try {
        const rows = await listProjectRuntimes()
        if (!cancelled) {
          setRuntimes(rows)
          setError(null)
        }
      } catch (cause) {
        if (!cancelled) setError(errorMessage(cause))
      }
    }
    void load()
    const timer = window.setInterval(() => void load(), RUNTIME_POLL_MS)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [])

  const others = runtimes.filter((runtime) => !sameRoot(runtime.root, projectRoot))
  if (others.length === 0) return null
  const running = others.filter((runtime) => runtime.alive).length
  const saved = others.filter((runtime) => runtime.saved && !runtime.alive).length

  return (
    <details className="bd-bot-background">
      <summary>
        <span className="bd-bot-background__dot" aria-hidden="true" />
        项目连接 {others.length} 个
        <span className="bd-bot-background__hint">
          {running} 个运行中{saved > 0 ? ` · ${saved} 个已保存` : ''}
        </span>
      </summary>
      <div className="bd-bot-background__body">
        {error !== null ? <p className="inline-error" role="alert">{error}</p> : null}
        <ul className="bd-bot-background__list">
          {others.map((runtime) => (
            <li key={runtime.root}>
              <div className="bd-bot-background__row">
                <span className={runtime.alive ? 'status-dot status-dot--running' : 'status-dot status-dot--stopped'} />
                <div>
                  <b>
                    {runtime.saved && !runtime.alive
                      ? '已保存远程连接'
                      : runtime.remote_url
                        ? '远程 runtime'
                        : projectName('', runtime.root)}
                  </b>
                  <p>{runtime.remote_url ?? projectPath(runtime.root)}</p>
                  {runtime.last_error && !runtime.saved ? <p className="inline-error">{runtime.last_error}</p> : null}
                  {runtime.saved && !runtime.alive ? (
                    <p className="bd-bot-background__muted">凭据已加密保存；点「连接」自动重连</p>
                  ) : null}
                </div>
                <div className="bd-bot-background__actions">
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm"
                    onClick={() => void openProject(runtime.root).catch(() => undefined)}
                  >
                    {runtime.saved && !runtime.alive ? '连接' : '切到'}
                  </button>
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm bd-btn--danger"
                    title={
                      runtime.remote_url
                        ? runtime.saved && !runtime.alive
                          ? '删除本机保存的地址与 token；不影响服务器'
                          : '只断开本机连接并忘记凭据；不会停止服务器上的进程'
                        : undefined
                    }
                    disabled={busyRoot === runtime.root || (!runtime.alive && !runtime.remote_url)}
                    onClick={() => {
                      setBusyRoot(runtime.root)
                      void stopProjectRuntime(runtime.root)
                        .then((stopped) => {
                          if (!stopped) return
                          setRuntimes((current) =>
                            runtime.remote_url
                              ? current.filter((row) => row.root !== runtime.root)
                              : current.map((row) =>
                                  row.root === runtime.root ? { ...row, alive: false } : row,
                                ),
                          )
                        })
                        .catch((cause) => setError(errorMessage(cause)))
                        .finally(() => setBusyRoot(null))
                    }}
                  >
                    {runtime.saved && !runtime.alive ? '忘记' : runtime.remote_url ? '断开' : '停止'}
                  </button>
                </div>
              </div>
            </li>
          ))}
        </ul>
      </div>
    </details>
  )
}
