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

  return (
    <details className="bd-bot-background">
      <summary>
        <span className="bd-bot-background__dot" aria-hidden="true" />
        后台运行 {others.length} 个项目
        <span className="bd-bot-background__hint">只是运行入口，不是 Bot 目录</span>
      </summary>
      <div className="bd-bot-background__body">
        {error !== null ? <p className="inline-error" role="alert">{error}</p> : null}
        <ul className="bd-bot-background__list">
          {others.map((runtime) => (
            <li key={runtime.root}>
              <div className="bd-bot-background__row">
                <span className={runtime.alive ? 'status-dot status-dot--running' : 'status-dot status-dot--stopped'} />
                <div>
                  <b>{runtime.remote_url ? '远程 runtime' : projectName('', runtime.root)}</b>
                  <p>{runtime.remote_url ?? projectPath(runtime.root)}</p>
                  {runtime.last_error ? <p className="inline-error">{runtime.last_error}</p> : null}
                </div>
                <div className="bd-bot-background__actions">
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm"
                    onClick={() => void openProject(runtime.root).catch(() => undefined)}
                  >
                    切到
                  </button>
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm bd-btn--danger"
                    title={
                      runtime.remote_url
                        ? '只断开本机连接；不会停止服务器上的进程'
                        : undefined
                    }
                    disabled={busyRoot === runtime.root || !runtime.alive}
                    onClick={() => {
                      setBusyRoot(runtime.root)
                      void stopProjectRuntime(runtime.root)
                        .then(() => {
                          setRuntimes((current) =>
                            current.map((row) =>
                              row.root === runtime.root ? { ...row, alive: false } : row,
                            ),
                          )
                        })
                        .catch((cause) => setError(errorMessage(cause)))
                        .finally(() => setBusyRoot(null))
                    }}
                  >
                    {runtime.remote_url ? '断开' : '停止'}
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
