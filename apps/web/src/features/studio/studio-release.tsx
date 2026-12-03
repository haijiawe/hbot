/**
 * 发布与本地版本面：健康检查清单、发布、回滚与部署。
 *
 * 从 `studio-pages.tsx` 拆出；只依赖宿主设置、版本 RPC 和工作区文件列表，
 * 不共享工坊其它页面的局部状态，拆开后发布/回滚的异步错误路径更容易单独验证。
 */

import { useEffect, useMemo, useState } from 'react'
import { errorMessage } from '../../lib/format'
import { deployRelease, getHostSettings, listReleases, publishRelease, rollbackRelease } from '../../lib/hub-api'
import type { DeployResult, HostSettingsView, ReleaseView } from '../../lib/ipc'
import { flattenFiles } from '../../lib/project-facts'
import { useBotHealth } from '../../lib/use-bot-health'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} kB`
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`
}

export function ReleaseSurface({ onOpenCode }: { onOpenCode: (path?: string) => void }) {
  const health = useBotHealth()
  const bots = useRunStore((state) => state.bots)
  const files = useWorkspaceStore((state) => state.files)
  const loadTree = useWorkspaceStore((state) => state.loadTree)
  const refreshManifest = useWorkspaceStore((state) => state.refreshManifest)
  const paths = useMemo(() => new Set(flattenFiles(files).map((file) => file.path)), [files])
  const [settings, setSettings] = useState<HostSettingsView | null>(null)
  const [settingsError, setSettingsError] = useState<string | null>(null)
  const [releases, setReleases] = useState<ReleaseView[]>([])
  const [releaseError, setReleaseError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [releaseBusy, setReleaseBusy] = useState<'publish' | 'rollback' | 'deploy' | null>(null)
  const [deployTarget, setDeployTarget] = useState('')
  const [deployVersion, setDeployVersion] = useState<string | null>(null)
  const [deployResult, setDeployResult] = useState<DeployResult | null>(null)

  useEffect(() => {
    let active = true
    void getHostSettings()
      .then((next) => {
        if (active) setSettings(next)
      })
      .catch((reason: unknown) => {
        if (active) setSettingsError(reason instanceof Error ? reason.message : String(reason))
      })
    void listReleases()
      .then((next) => {
        if (active) setReleases(next)
      })
      .catch((reason: unknown) => {
        if (active) setReleaseError(errorMessage(reason))
      })
    return () => {
      active = false
    }
  }, [])

  const manifest = health.manifest
  const modelReady =
    settings !== null && (settings.apiKeyPresent || settings.envOverrides.some((name) => name.includes('API_KEY')))
  const ran = bots.some((bot) => bot.updatedAt > 0)
  const running = bots.some((bot) => bot.status === 'running')
  const latest = releases[0] ?? null
  const latestBotConfig =
    latest === null
      ? ''
      : latest.botsHash === ''
        ? 'Bot 配置：旧记录无指纹'
        : `Bot 配置 ${latest.botsCount} 个 · 指纹 ${latest.botsHash.slice(0, 12)}`
  const canPublish =
    manifest !== null && health.entrySource !== null && bots.length > 0 && !running && releaseBusy === null
  const checks = [
    {
      label: '清单可解析',
      state: manifest === null ? 'todo' : 'ok',
      detail: manifest === null ? (health.manifestError ?? '还没有 hbot.json') : `${manifest.name} · ${manifest.entry}`,
    },
    {
      label: '入口文件存在',
      state: health.entrySource === null ? 'warn' : 'ok',
      detail: health.entrySource === null ? '入口还没读到（可以先写清单、后建文件）' : health.entryPath,
    },
    {
      label: 'Bot 已登记',
      state: bots.length > 0 ? 'ok' : 'warn',
      detail: bots.length > 0 ? `${bots.length} 个（发布时只记指纹，不复制凭据）` : 'bots.json 里还没有 Bot',
    },
    {
      label: '至少启动过一次',
      state: ran ? 'ok' : 'warn',
      detail: ran ? '有历史状态时间戳' : '还没启动过，建议先试跑',
    },
    {
      label: '模型可用',
      state: modelReady ? 'ok' : 'warn',
      detail:
        settingsError !== null
          ? `读设置失败：${settingsError}`
          : settings === null
            ? '正在读宿主设置…'
            : modelReady
              ? `provider ${settings.provider} · ${settings.model}`
              : '未发现 apiKey / HBOT_LLM_API_KEY',
    },
    {
      label: '本地版本库',
      state: latest === null ? 'warn' : 'ok',
      detail:
        latest === null
          ? '还没有本地版本（发布只把源码冻结到应用数据区，不推送远端）'
          : `最新 ${latest.version} · ${latest.fileCount} 个文件 · ${formatBytes(latest.sizeBytes)} · ${latestBotConfig}`,
    },
  ] as const

  async function onPublish(): Promise<void> {
    setReleaseBusy('publish')
    setReleaseError(null)
    setNotice(null)
    try {
      const next = await publishRelease()
      setReleases((current) => [next, ...current.filter((item) => item.version !== next.version)])
      setNotice(
        `已发布 ${next.version}（${next.fileCount} 个文件，${formatBytes(next.sizeBytes)}；Bot 配置 ${next.botsCount} 个，指纹 ${next.botsHash.slice(0, 12)}）`,
      )
    } catch (reason) {
      setReleaseError(errorMessage(reason))
    } finally {
      setReleaseBusy(null)
    }
  }

  async function onRollback(version: string): Promise<void> {
    if (!window.confirm(`回滚到 ${version} 会用该版本覆盖项目源码。当前未提交的改动可能丢失，确定继续？`)) {
      return
    }
    setReleaseBusy('rollback')
    setReleaseError(null)
    setNotice(null)
    try {
      const rolled = await rollbackRelease(version)
      setNotice(`已回滚到 ${rolled.version}；项目文件已从制品写回`)
      await loadTree()
      await refreshManifest()
    } catch (reason) {
      setReleaseError(errorMessage(reason))
    } finally {
      setReleaseBusy(null)
    }
  }

  async function onDeploy(version: string): Promise<void> {
    const target = deployTarget.trim()
    if (target === '') {
      setReleaseError('先填部署目标（HTTPS；本机自测可用 http://127.0.0.1:端口）')
      return
    }
    if (
      !window.confirm(
        `把 ${version} 上传到 ${target}？目标是用户自己配置的服务；本产品只负责送达与哈希核对，不保证远端已启动。`,
      )
    ) {
      return
    }
    setReleaseBusy('deploy')
    setDeployVersion(version)
    setReleaseError(null)
    setNotice(null)
    setDeployResult(null)
    try {
      const result = await deployRelease(version, target)
      setDeployResult(result)
      setNotice(
        `已送达 ${result.version} → ${result.target}（HTTP ${result.status}，${result.fileCount} 个文件，${formatBytes(result.sizeBytes)}）`,
      )
    } catch (reason) {
      setReleaseError('部署失败：' + errorMessage(reason))
    } finally {
      setReleaseBusy(null)
      setDeployVersion(null)
    }
  }

  return (
    <div className="bd-workbench">
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>发布与本地版本</h2>
            <p>
              发布只把当前项目源码冻结到应用数据区的版本目录，不上传、不托管；清单随包，
              <code>bots.json</code> 不复制，只在版本记录里留登记指纹（id / 名称 / 平台，不含 token /
              Secret），回滚前会重算源码哈希。
            </p>
          </div>
          <span
            className={`bd-chip bd-chip--${health.worst === 'ok' ? 'ok' : health.worst === 'warn' ? 'warn' : 'danger'}`}
          >
            健康 {health.counts.ok}/{health.counts.total}
          </span>
        </header>
        <ul className="bd-release-list">
          {checks.map((check) => (
            <li key={check.label} data-state={check.state}>
              <span className="bd-release-list__dot" aria-hidden="true" />
              <b>{check.label}</b>
              <small>{check.detail}</small>
            </li>
          ))}
        </ul>
        <div className="bd-hero__actions">
          <button
            type="button"
            className="bd-btn bd-btn--primary bd-btn--sm"
            disabled={!canPublish}
            title={
              running
                ? '先停止 Bot：运行中的文件可能在复制途中变化'
                : manifest === null
                  ? '清单不可解析，不能发布'
                  : bots.length === 0
                    ? 'bots.json 里还没有 Bot'
                    : undefined
            }
            onClick={() => void onPublish()}
          >
            {releaseBusy === 'publish' ? '正在发布…' : '发布到本地版本库'}
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            disabled={!paths.has('hbot.json')}
            onClick={() => onOpenCode('hbot.json')}
          >
            检查 hbot.json
          </button>
          <button type="button" className="bd-btn bd-btn--sm" onClick={() => onOpenCode()}>
            打开代码
          </button>
        </div>
        <label className="bd-deploy-field">
          <span>部署目标（HTTPS；本机自测可用 http://127.0.0.1:端口）</span>
          <input
            type="url"
            value={deployTarget}
            placeholder="https://deploy.example.com/hbot"
            onChange={(event) => setDeployTarget(event.target.value)}
          />
          <small>
            协议 <code>hbot.deploy/v1</code>；token 只从环境变量 <code>HBOT_DEPLOY_TOKEN</code> 读，
            不落项目文件。目标端回 2xx 只代表收下，不代表已启动。
          </small>
        </label>
        {releaseError !== null ? <p className="bd-inline-error">{releaseError}</p> : null}
        {notice !== null ? <p className="bd-inline-note">{notice}</p> : null}
        {deployResult !== null ? (
          <p className="bd-inline-note">
            部署结果：HTTP {deployResult.status} · {deployResult.fileCount} 个文件 ·{' '}
            {formatBytes(deployResult.sizeBytes)} · {deployResult.durationMs} ms · hash{' '}
            {deployResult.artifactHash.slice(0, 12)}
          </p>
        ) : null}
      </section>

      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>本地版本</h2>
            <p>从新到旧；回滚只写回制品里的文件，不会删除项目中的其它文件。</p>
          </div>
          <span className="bd-chip">{releases.length} 个</span>
        </header>
        {releases.length === 0 ? (
          <p className="bd-release-empty">还没有本地版本。先停 Bot，再点上面的“发布到本地版本库”。</p>
        ) : (
          <ul className="bd-release-list bd-release-list--versions">
            {releases.map((release) => (
              <li key={release.version} data-state="ok">
                <span className="bd-release-list__dot" aria-hidden="true" />
                <b>{release.version}</b>
                <small>
                  {new Date(release.createdAt).toLocaleString()} · {release.fileCount} 个文件 ·{' '}
                  {formatBytes(release.sizeBytes)} ·{' '}
                  {release.botsHash === '' ? 'Bot 配置 —' : `Bot 配置 ${release.botsCount} 个`} · hash{' '}
                  {release.artifactHash.slice(0, 12)}
                </small>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  disabled={releaseBusy !== null || running}
                  title={running ? '先停止 Bot 再回滚' : undefined}
                  onClick={() => void onRollback(release.version)}
                >
                  {releaseBusy === 'rollback' ? '回滚中…' : '回滚'}
                </button>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  disabled={releaseBusy !== null || running || deployTarget.trim() === ''}
                  title={running ? '先停止 Bot 再部署' : deployTarget.trim() === '' ? '先在上方填部署目标' : undefined}
                  onClick={() => void onDeploy(release.version)}
                >
                  {releaseBusy === 'deploy' && deployVersion === release.version ? '部署中…' : '部署'}
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
}
