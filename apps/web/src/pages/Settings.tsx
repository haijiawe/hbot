import { useCallback, useEffect, useState } from 'react'
import { Icon } from '../components/Icon'
import { rustRpcAvailable } from '../rustRpc'
import { fetchSettingsStatus } from '../settingsApi'
import type { SandboxMode, SettingsStatus } from '../generated'

const PROVIDER_LABEL: Record<string, string> = {
  openai: 'OpenAI 兼容',
  anthropic: 'Anthropic',
}

const SANDBOX_LABEL: Record<SandboxMode, string> = {
  read_only: '只读',
  workspace_write: '工作区写入',
  danger: '危险档',
}

const SANDBOX_TONE: Record<SandboxMode, 'ok' | 'wait' | 'danger'> = {
  read_only: 'ok',
  workspace_write: 'wait',
  danger: 'danger',
}

function providerLabel(provider: string): string {
  return PROVIDER_LABEL[provider] ?? provider
}

function sandboxLabel(mode: SandboxMode | null): string {
  return mode ? SANDBOX_LABEL[mode] : '无法解析'
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function BoolChip({ value, yes, no }: { value: boolean; yes: string; no: string }) {
  return (
    <span className="settings-chip" data-tone={value ? 'ok' : 'off'}>
      <i />
      {value ? yes : no}
    </span>
  )
}

export function Settings() {
  const native = rustRpcAvailable()
  const [status, setStatus] = useState<SettingsStatus | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  const [updatedAt, setUpdatedAt] = useState<number | null>(null)

  const refresh = useCallback(async () => {
    setLoading(true)
    setError('')
    try {
      const next = await fetchSettingsStatus()
      setStatus(next)
      setUpdatedAt(Date.now())
    } catch (err) {
      setError(errorText(err))
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    if (!native) return
    let alive = true
    setLoading(true)
    setError('')
    void fetchSettingsStatus()
      .then((next) => {
        if (!alive) return
        setStatus(next)
        setUpdatedAt(Date.now())
      })
      .catch((err: unknown) => {
        if (alive) setError(errorText(err))
      })
      .finally(() => {
        if (alive) setLoading(false)
      })
    return () => {
      alive = false
    }
  }, [native])

  if (!native) {
    return (
      <div className="content-inner">
        <div className="panel rust-project-empty">
          <div className="panel-title">设置来自 Rust 桌面端</div>
          <div className="panel-sub">
            浏览器开发页没有 Tauri IPC，读不到宿主的模型与沙箱配置。启动桌面端后，这里会显示
            <code>agent.json</code> 的真实路径、模型配置是否完整，以及 API Key 是否存在。
          </div>
        </div>
      </div>
    )
  }

  return (
    <div className="content-inner settings-page">
      <div className="toolbar toolbar--wrap">
        <span className="table-meta">
          <span>
            模型 <b>{status ? (status.modelConfigured ? '配置完整' : '缺配置') : '—'}</b>
          </span>
          <span>
            沙箱 <b>{status ? sandboxLabel(status.sandboxMode) : '—'}</b>
          </span>
          {updatedAt && (
            <span className="crumb">
              读取于 {new Date(updatedAt).toLocaleString('zh-CN', {
                month: '2-digit',
                day: '2-digit',
                hour: '2-digit',
                minute: '2-digit',
                second: '2-digit',
              })}
            </span>
          )}
        </span>
        <div className="spacer" />
        <button className="btn btn--sm" type="button" onClick={() => void refresh()} disabled={loading}>
          <Icon name="refresh" size={12} />
          {loading ? '读取中…' : '重新读取'}
        </button>
      </div>

      {error && <div className="rust-project-error">{error}</div>}

      {!status && !error ? (
        <div className="panel rust-project-empty">
          <div className="panel-title">正在读取宿主配置</div>
          <div className="panel-sub">设置页只读，不会写入 <code>agent.json</code>。</div>
        </div>
      ) : (
        status && (
          <>
            <div className="settings-grid">
              <section className="card settings-card">
                <div className="settings-card-head">
                  <span className="settings-icon"><Icon name="key" size={15} /></span>
                  <div>
                    <h3>模型与 Agent</h3>
                    <span>下一次请求使用的上游配置</span>
                  </div>
                  <BoolChip value={status.modelConfigured} yes="配置完整" no="缺配置" />
                </div>

                <div className="settings-kv">
                  <div>
                    <span>上游协议</span>
                    <b>{providerLabel(status.provider)}</b>
                  </div>
                  <div>
                    <span>接口地址</span>
                    <b className="mono">{status.baseUrl ?? '未配置'}</b>
                  </div>
                  <div>
                    <span>模型</span>
                    <b className="mono">{status.model ?? '未配置'}</b>
                  </div>
                  <div>
                    <span>最大步数</span>
                    <b>{status.maxSteps ?? '未配置'}</b>
                  </div>
                </div>

                <div className="settings-secret" data-set={status.apiKeySet}>
                  <div>
                    <b>API Key</b>
                    <span>只显示是否存在；密钥值不会返回页面，也不会写进日志。</span>
                  </div>
                  <BoolChip value={status.apiKeySet} yes="已配置" no="未设置" />
                </div>

                {status.modelError && (
                  <div className="settings-diagnostic">
                    <Icon name="alert" size={13} />
                    <span>{status.modelError}</span>
                  </div>
                )}

                <div className="settings-env">
                  <span>相关环境变量</span>
                  {status.envOverrides.length > 0 ? (
                    <div className="settings-tags">
                      {status.envOverrides.map((name) => <code key={name}>{name}</code>)}
                    </div>
                  ) : (
                    <small>没有检测到相关环境变量；当前配置只来自 <code>agent.json</code>。</small>
                  )}
                </div>
              </section>

              <section className="card settings-card">
                <div className="settings-card-head">
                  <span className="settings-icon"><Icon name="server" size={15} /></span>
                  <div>
                    <h3>命令沙箱</h3>
                    <span>命令工具与项目写入的边界</span>
                  </div>
                  {status.sandboxMode ? (
                    <span className="settings-chip" data-tone={SANDBOX_TONE[status.sandboxMode]}>
                      <i />
                      {sandboxLabel(status.sandboxMode)}
                    </span>
                  ) : (
                    <span className="settings-chip" data-tone="danger"><i />配置非法</span>
                  )}
                </div>

                <div className="settings-kv">
                  <div>
                    <span>当前档位</span>
                    <b>{sandboxLabel(status.sandboxMode)}</b>
                  </div>
                  <div>
                    <span>命令白名单</span>
                    <b>{status.allowedPrograms.length} 项</b>
                  </div>
                </div>

                <div className="settings-program-list">
                  {status.allowedPrograms.length > 0 ? (
                    status.allowedPrograms.map((program) => <code key={program}>{program}</code>)
                  ) : (
                    <small>白名单为空：命令工具会拒绝执行。需要时在 <code>agent.json</code> 的 <code>allowedPrograms</code> 里显式列出。</small>
                  )}
                </div>

                {status.sandboxError && (
                  <div className="settings-diagnostic">
                    <Icon name="alert" size={13} />
                    <span>{status.sandboxError}</span>
                  </div>
                )}

                <div className="settings-hint">
                  危险档只应在明确知情时使用；设置页不会替你切换档位。
                </div>
              </section>
            </div>

            <section className="card settings-card settings-card--wide">
              <div className="settings-card-head">
                <span className="settings-icon"><Icon name="projects" size={15} /></span>
                <div>
                  <h3>宿主机与配置文件</h3>
                  <span>配置源是文件与环境变量，不存在第二份 UI 配置</span>
                </div>
                <BoolChip value={status.configFileExists} yes="文件存在" no="文件不存在" />
              </div>

              <div className="settings-paths">
                <div>
                  <span>数据目录</span>
                  <code>{status.dataDir}</code>
                </div>
                <div>
                  <span>agent.json</span>
                  <code>{status.configPath}</code>
                </div>
              </div>

              <div className="settings-hint">
                设置页只读：修改 <code>agent.json</code> 或环境变量后点“重新读取”。环境变量按字段优先于文件；
                <code>HBOT_LLM_API_KEY</code> 的值只进入 Rust 进程，不回到页面。
              </div>
            </section>
          </>
        )
      )}
    </div>
  )
}
