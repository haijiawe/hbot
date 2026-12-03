/**
 * 当前 Bot 的启动页。
 *
 * 这里只服务**当前打开的项目**：一个文件夹一个 Bot 项目。它不是全局 Bot
 * 目录，也不扫描磁盘；换 Bot 就是打开另一个项目文件夹。
 *
 * 首屏顺序固定：当前 Bot 是谁 → 它在不在跑 → 现在能对它做什么 → 对话。
 * 后台运行的其他项目只放在页尾的轻量运行入口里，避免把启动页又做成项目仪表盘。
 */

import { lazy, Suspense, useEffect, useMemo, useState } from 'react'
import '../../styles/bot-home.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, isBusy, primaryAction, statusDotClass } from '../../lib/bot-action'
import { errorMessage } from '../../lib/format'
import { getBotProfile, getHostSettings, listAdapters, setBotAutostart } from '../../lib/hub-api'
import {
  revealProjectFolder,
  type AdapterView,
  type BotProfileView,
  type BotSummary,
  type HostSettingsView,
} from '../../lib/ipc'
import {
  formatDuration,
  formatTime,
  platformLabel,
  projectName,
  projectPath,
} from '../../lib/project-facts'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { EmptyProject } from '../hub/empty-project'
import { BotChatPanel } from './bot-chat-panel'

const BackgroundRuntimes = lazy(() => import('./bot-background-runtimes'))

function currentBotOf(bots: BotSummary[], botId: string): BotSummary | null {
  return bots.find((bot) => bot.botId === botId) ?? bots[0] ?? null
}

/** 适配器健康只画真实读模型；读不到就说读不到，不拿“在线”兜底。 */
function adapterLine(
  adapter: AdapterView | null,
  error: string | null,
): { label: string; detail: string } {
  if (error !== null) return { label: '状态读取失败', detail: error }
  if (adapter === null) return { label: '未上报', detail: '启动后读取适配器健康' }
  if (adapter.connected === true) {
    return { label: '已连接', detail: adapter.detail ?? adapter.endpoint ?? '适配器在线' }
  }
  if (adapter.connected === false) {
    return { label: '未连接', detail: adapter.detail ?? '适配器明确断开，查看渠道配置或日志' }
  }
  return { label: '本机适配器', detail: adapter.detail ?? '该平台没有连接概念' }
}

function keyStorageLabel(storage: string | null | undefined): string {
  switch (storage) {
    case 'dpapi':
      return 'Windows DPAPI'
    case 'env':
      return '环境变量'
    case 'file':
      return '本机文件'
    case 'corrupt':
      return '密钥损坏'
    default:
      return '本机'
  }
}

function modelLine(
  profile: BotProfileView | null,
  host: HostSettingsView | null,
): { model: string; endpoint: string; key: string } {
  if (profile === null) {
    return { model: '读取中…', endpoint: '—', key: '—' }
  }
  const model = profile.profile?.model
  const provider = model?.provider || host?.provider || ''
  const prefix = provider === '' ? '' : `${provider} · `
  const modelName = model?.model || host?.model || '跟随宿主模型'
  const key = profile.apiKeyPresent
    ? `${prefix}已配置 · ${keyStorageLabel(profile.apiKeyStorage)}`
    : host?.apiKeyPresent
      ? `${prefix}跟随宿主 · key 已配置`
      : host !== null
        ? `${prefix}跟随宿主 · 宿主未配置 key`
        : `${prefix}Bot 未单独配置 key`
  return {
    model: modelName,
    endpoint: model?.baseUrl || host?.baseUrl || '跟随宿主端点',
    key,
  }
}

export interface BotRunHomeProps {
  onOpenDev: () => void
  onOpenSettings?: () => void
  onOpenChannels?: () => void
  onNavigate: (page: 'logs' | 'inspection' | 'platforms' | 'settings') => void
}

export function BotRunHome({
  onOpenDev,
  onOpenSettings = () => undefined,
  onOpenChannels = () => undefined,
  onNavigate,
}: BotRunHomeProps) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const rootName = useWorkspaceStore((state) => state.rootName)
  const remoteUrl =
    projectRoot !== null && projectRoot.startsWith('remote://')
      ? projectRoot.slice('remote://'.length)
      : null

  const bots = useRunStore((state) => state.bots)
  const botId = useRunStore((state) => state.botId)
  const status = useRunStore((state) => state.status)
  const runtimes = useRunStore((state) => state.runtimes)
  const busy = useRunStore((state) => state.busy)
  const error = useRunStore((state) => state.error)
  const hydrated = useRunStore((state) => state.hydrated)
  const live = useRunStore((state) => state.live)
  const selectBot = useRunStore((state) => state.selectBot)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const hydrate = useRunStore((state) => state.hydrate)
  const dismissError = useRunStore((state) => state.dismissError)

  const currentBot = useMemo(() => currentBotOf(bots, botId), [bots, botId])
  const runtime = currentBot ? runtimes[currentBot.botId] : undefined
  const currentStatus = currentBot?.status ?? status
  const action = primaryAction(currentStatus)
  const isTransitioning = busy || isBusy(currentStatus)
  const [profile, setProfile] = useState<BotProfileView | null>(null)
  const [profileError, setProfileError] = useState<string | null>(null)
  const [host, setHost] = useState<HostSettingsView | null>(null)
  const [adapter, setAdapter] = useState<AdapterView | null>(null)
  const [adapterError, setAdapterError] = useState<string | null>(null)
  const [settingBusy, setSettingBusy] = useState(false)
  const [settingNote, setSettingNote] = useState<string | null>(null)
  const [settingError, setSettingError] = useState<string | null>(null)
  const [restarting, setRestarting] = useState(false)
  const [diagNote, setDiagNote] = useState<string | null>(null)
  const currentBotId = currentBot?.botId ?? null

  useEffect(() => {
    let active = true
    setProfile(null)
    setProfileError(null)
    if (currentBotId === null) return () => undefined
    void getBotProfile(currentBotId)
      .then((view) => {
        if (active) setProfile(view)
      })
      .catch((cause: unknown) => {
        if (active) setProfileError(errorMessage(cause))
      })
    return () => {
      active = false
    }
  }, [currentBotId])

  useEffect(() => {
    let active = true
    if (projectRoot === null) {
      setHost(null)
      return () => {
        active = false
      }
    }
    void getHostSettings()
      .then((view) => {
        if (active) setHost(view)
      })
      .catch(() => {
        // 宿主设置读失败时保留通用文案，不把启动页打断。
        if (active) setHost(null)
      })
    return () => {
      active = false
    }
  }, [projectRoot])

  useEffect(() => {
    let active = true
    if (currentBotId === null || projectRoot === null) return () => undefined
    async function load(): Promise<void> {
      try {
        const rows = await listAdapters()
        if (!active) return
        setAdapter(rows.find((row) => row.botId === currentBotId) ?? null)
        setAdapterError(null)
      } catch (cause) {
        if (active) setAdapterError(errorMessage(cause))
      }
    }
    void load()
    const timer = window.setInterval(() => void load(), 5_000)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [currentBotId, projectRoot])

  useEffect(() => {
    if (projectRoot === null || hydrated) return
    void hydrate()
  }, [projectRoot, hydrated, hydrate])

  useEffect(() => {
    if (currentBot && currentBot.botId !== botId) selectBot(currentBot.botId)
  }, [currentBot, botId, selectBot])

  if (projectRoot === null) return <EmptyProject />

  async function toggle(): Promise<void> {
    if (!currentBot || action.disabled || busy) return
    if (currentBot.botId !== botId) selectBot(currentBot.botId)
    if (action.kind === 'start') await start()
    else await stop()
  }

  async function toggleAutostart(): Promise<void> {
    if (!currentBot || profile === null || settingBusy) return
    setSettingBusy(true)
    setSettingNote(null)
    setSettingError(null)
    try {
      const view = await setBotAutostart(currentBot.botId, !profile.autostart, profile.botsHash)
      setProfile(view)
      setSettingNote(view.autostart ? '已开启：下次打开项目会自动启动这个 Bot。' : '已关闭：打开项目后保持停止。')
    } catch (cause) {
      setSettingError('写自动启动失败：' + errorMessage(cause))
    } finally {
      setSettingBusy(false)
    }
  }

  async function openFolder(): Promise<void> {
    try {
      const opened = await revealProjectFolder()
      if (!opened) setSettingError('浏览器预览不能打开系统文件管理器；桌面版可以。')
    } catch (cause) {
      setSettingError('打开项目文件夹失败：' + errorMessage(cause))
    }
  }

  async function restart(): Promise<void> {
    if (!currentBot || restarting || isTransitioning) return
    setRestarting(true)
    dismissError()
    await stop()
    // store 的 stop 不抛错，只写 error；停止失败时不能接着启动。
    if (useRunStore.getState().error !== null) {
      setRestarting(false)
      return
    }
    await start()
    setRestarting(false)
  }

  async function copyDiagnostics(): Promise<void> {
    if (!currentBot) return
    const adapterInfo = adapterLine(adapter, adapterError)
    const model = modelLine(profile, host)
    try {
      const { copyBotDiagnostics } = await import('./bot-diagnostics')
      const note = await copyBotDiagnostics({
        projectRoot,
        botName: currentBot.name,
        botId: currentBot.botId,
        status: BOT_STATUS_LABEL[currentStatus],
        platform: currentBot.platform,
        adapterLabel: adapterInfo.label,
        adapterDetail: adapterInfo.detail,
        model: model.model,
        endpoint: model.endpoint,
        key: model.key,
        runtime,
        lastError: error,
        profileError,
      })
      setDiagNote(note)
    } catch (cause) {
      setDiagNote('复制失败：' + errorMessage(cause))
    }
  }

  const projectLabel = projectName(rootName, projectRoot)
  const projectFolder = remoteUrl ?? projectName('', projectRoot)
  const running = currentStatus === 'running' || currentStatus === 'degraded'
  const adapterInfo = adapterLine(adapter, adapterError)
  const model = modelLine(profile, host)

  return (
    <div className="bd-page bd-bot-home">
      <header className="bd-bot-home__head">
        <div className="bd-bot-home__identity">
          <span className="bd-eyebrow">CURRENT BOT · 当前项目</span>
          <h1 className="bd-bot-home__title">{currentBot?.name ?? projectLabel}</h1>
          {currentBot ? (
            <div className="bd-bot-home__meta">
              <span className="bd-bot-home__statusline">
                <span className={statusDotClass(currentStatus)} />
                <span>{BOT_STATUS_LABEL[currentStatus]}</span>
                {isTransitioning ? <span className="bd-bot-home__pending">状态同步中</span> : null}
              </span>
              <span className="bd-bot-home__meta-sep" aria-hidden="true" />
              <button
                type="button"
                className="bd-bot-home__path bd-bot-home__path--button"
                title={
                  remoteUrl === null
                    ? `在文件管理器中打开 ${projectPath(projectRoot)}`
                    : '远程 runtime 没有本机项目文件夹'
                }
                onClick={() => {
                  if (remoteUrl !== null) {
                    setSettingError('远程 runtime 没有本机项目文件夹；请在服务器上查看项目目录。')
                    return
                  }
                  void openFolder()
                }}
              >
                <BotDeckIcon name="folder" size={13} />
                <span>{projectFolder}</span>
              </button>
            </div>
          ) : null}
          <p className="bd-bot-home__sub">
            {currentBot
              ? '这个文件夹就是 Bot；启动、开发和对话都留在项目里，不建立全局目录。'
              : '这个项目还没有登记 Bot；先打开开发页登记一个，再回来启动。'}
          </p>
        </div>
        <div className="bd-bot-home__head-actions">
          {currentBot ? (
            <button
              type="button"
              className={'bd-btn bd-btn--primary bd-bot-home__primary' + (action.kind === 'stop' ? ' bd-btn--danger' : '')}
              disabled={isTransitioning}
              onClick={() => void toggle()}
            >
              <BotDeckIcon name={action.kind === 'start' ? 'play' : 'x'} size={15} />
              {busy ? '处理中…' : action.label}
            </button>
          ) : null}
          {currentBot && running ? (
            <button type="button" className="bd-btn" onClick={() => void restart()} disabled={isTransitioning || restarting}>
              <BotDeckIcon name="replay" size={14} />
              {restarting ? '重启中…' : '重启'}
            </button>
          ) : null}
          <button type="button" className="bd-btn" onClick={onOpenDev}>
            <BotDeckIcon name="code" size={14} />
            开发这个 Bot
          </button>
          {currentBot ? (
            <button type="button" className="bd-btn" onClick={onOpenSettings}>
              <BotDeckIcon name="settings" size={14} />
              配置
            </button>
          ) : null}
        </div>
      </header>

      {error !== null ? (
        <div className="bd-bot-home__error" role="alert">
          <span>{error}</span>
          <button type="button" className="bd-btn bd-btn--sm" onClick={dismissError}>
            关闭
          </button>
        </div>
      ) : null}

      {!currentBot ? (
        <section className="bd-bot-home__missing" aria-label="当前项目还没有 Bot">
          <BotDeckIcon name="bot" size={26} />
          <div>
            <h2>这个项目还没有 Bot</h2>
            <p>
              一个项目文件夹只放一个 Bot。去开发页登记 Bot 后，启动页会自动把
              <b>{projectLabel}</b> 当成当前 Bot。
            </p>
          </div>
          <div className="bd-bot-home__missing-actions">
            <button type="button" className="bd-btn bd-btn--primary" onClick={onOpenDev}>
              去开发页
            </button>
          </div>
        </section>
      ) : (
        <>
          <div className="bd-bot-facts" role="list" aria-label="当前 Bot 摘要">
            <div role="listitem">
              <span>平台适配器</span>
              <b>{platformLabel(currentBot.platform)}</b>
              <small title={adapterInfo.detail}>{adapterInfo.label} · {adapterInfo.detail}</small>
            </div>
            <div role="listitem">
              <span>模型</span>
              <b title={model.model}>{model.model}</b>
              <small title={model.key}>{model.key}</small>
            </div>
            <div role="listitem">
              <span>运行位置</span>
              <b>{remoteUrl === null ? '本机' : '远程'}</b>
              <small title={remoteUrl ?? undefined}>
                {remoteUrl ?? '本机子进程 · hbot serve --project'}
              </small>
            </div>
            <div role="listitem">
              <span>运行状态</span>
              <b>{runtime?.uptimeSec != null ? `已运行 ${formatDuration(runtime.uptimeSec)}` : '未运行'}</b>
              <small
                title={
                  runtime?.uptimeSec != null
                    ? `队列 ${runtime.queueDepth ?? '—'} / 失败 ${runtime.consecutiveFailures ?? '—'} · 更新 ${formatTime(currentBot.updatedAt)}`
                    : `更新 ${formatTime(currentBot.updatedAt)}`
                }
              >
                {runtime?.uptimeSec != null
                  ? `队列 ${runtime.queueDepth ?? '—'} / 失败 ${runtime.consecutiveFailures ?? '—'}`
                  : '启动后显示队列与失败计数'}
              </small>
            </div>
          </div>

          <div className="bd-bot-home__grid">
            <section className="bd-bot-home__main" aria-label="当前 Bot 运行现场">
              <BotChatPanel botId={currentBot.botId} botName={currentBot.name} />
              {running ? (
                <p className="bd-bot-home__running-note">
                  <span className={statusDotClass(currentStatus)} />
                  Bot 正在运行。切到别的项目只会换工作区，不会停它；要停请点上面的“停止”。
                </p>
              ) : null}
            </section>

            <aside className="bd-bot-home__side" aria-label="当前 Bot 快捷入口">
              <section className="bd-card bd-bot-side-card">
                <header className="bd-card__head">
                  <div>
                    <h2>这个 Bot 的下一步</h2>
                    <p>先玩，还是先改。</p>
                  </div>
                </header>
                <div className="bd-bot-side-card__actions">
                  <button type="button" className="bd-bot-side-link" onClick={onOpenDev}>
                    <BotDeckIcon name="code" size={16} />
                    <span>
                      <b>开发内容与功能</b>
                      <small>人格、世界、记忆、提示词、工具、渠道、代码</small>
                    </span>
                    <BotDeckIcon name="chevron" size={13} />
                  </button>
                  <button type="button" className="bd-bot-side-link" onClick={onOpenSettings}>
                    <BotDeckIcon name="settings" size={16} />
                    <span>
                      <b>配置模型、密钥与提示词</b>
                      <small>人设、知识源、工具策略和自动启动</small>
                    </span>
                    <BotDeckIcon name="chevron" size={13} />
                  </button>
                  <button type="button" className="bd-bot-side-link" onClick={onOpenChannels}>
                    <BotDeckIcon name="plug" size={16} />
                    <span>
                      <b>渠道与适配器</b>
                      <small>平台连接、账号、回调与出站</small>
                    </span>
                    <BotDeckIcon name="chevron" size={13} />
                  </button>
                  <button type="button" className="bd-bot-side-link" onClick={() => onNavigate('logs')}>
                    <BotDeckIcon name="logs" size={16} />
                    <span>
                      <b>看运行日志</b>
                      <small>只读当前 Bot；不混别的项目</small>
                    </span>
                    <BotDeckIcon name="chevron" size={13} />
                  </button>
                  <button type="button" className="bd-bot-side-link" onClick={() => onNavigate('inspection')}>
                    <BotDeckIcon name="alert" size={16} />
                    <span>
                      <b>巡检与告警</b>
                      <small>启动失败、连续失败、降级先看这里</small>
                    </span>
                    <BotDeckIcon name="chevron" size={13} />
                  </button>
                </div>
              </section>

              <section className="bd-card bd-bot-side-card bd-bot-side-card--quiet">
                <header className="bd-card__head">
                  <div>
                    <h2>最近运行事件</h2>
                    <p>来自 Bot 运行诊断；新的在前。</p>
                  </div>
                </header>
                {runtime?.lastError ? (
                  <p className="bd-bot-runtime-error" role="alert">
                    {runtime.lastError}
                    {runtime.lastErrorAt ? ` · ${formatTime(runtime.lastErrorAt)}` : ''}
                  </p>
                ) : null}
                {runtime && runtime.recentEvents.length > 0 ? (
                  <ul className="bd-bot-runtime-events">
                    {runtime.recentEvents.slice(0, 6).map((event, index) => (
                      <li key={`${event.kind}-${event.at}-${index}`}>
                        <span>{event.kind}</span>
                        <b>{event.message}</b>
                        <small>{formatTime(event.at)}</small>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p className="bd-inline-empty">还没有运行事件；启动 Bot 后会记录启动、停止与错误。</p>
                )}
              </section>

              <section className="bd-card bd-bot-side-card bd-bot-side-card--quiet">
                <header className="bd-card__head">
                  <div>
                    <h2>运行设置</h2>
                    <p>只读当前配置，不在这里重复渠道连接。</p>
                  </div>
                </header>
                <dl className="bd-bot-runtime-settings">
                  <div>
                    <dt>模型</dt>
                    <dd title={model.model}>{model.model}</dd>
                  </div>
                  <div>
                    <dt>端点</dt>
                    <dd title={model.endpoint}>{model.endpoint}</dd>
                  </div>
                  <div>
                    <dt>密钥</dt>
                    <dd>{model.key}</dd>
                  </div>
                  <div>
                    <dt>适配器</dt>
                    <dd title={adapterInfo.detail}>{adapterInfo.label}</dd>
                  </div>
                </dl>
                {profileError !== null ? <p className="inline-error">读取配置失败：{profileError}</p> : null}
                <div className="bd-bot-side-card__actions">
                  <button
                    type="button"
                    className="bd-bot-side-link"
                    onClick={() => void toggleAutostart()}
                    disabled={profile === null || settingBusy}
                  >
                    <BotDeckIcon name="replay" size={16} />
                    <span>
                      <b>{profile?.autostart ? '关闭随项目自动启动' : '随项目自动启动'}</b>
                      <small>{profile?.autostart ? '打开项目时不再自动启动' : '打开这个项目时自动启动 Bot'}</small>
                    </span>
                    <BotDeckIcon name="chevron" size={13} />
                  </button>
                  <button type="button" className="bd-bot-side-link" onClick={() => void copyDiagnostics()}>
                    <BotDeckIcon name="docs" size={16} />
                    <span>
                      <b>复制诊断信息</b>
                      <small>项目、状态、适配器、模型与最近错误；不含密钥</small>
                    </span>
                    <BotDeckIcon name="chevron" size={13} />
                  </button>
                </div>
                {settingError !== null ? <p className="bd-form-error">{settingError}</p> : null}
                {settingNote !== null ? <p className="bd-form-success">{settingNote}</p> : null}
                {diagNote !== null ? <p className="bd-note">{diagNote}</p> : null}
              </section>

              <section className="bd-card bd-bot-side-card bd-bot-side-card--quiet">
                <header className="bd-card__head">
                  <div>
                    <h2>这个项目的边界</h2>
                  </div>
                </header>
                <ul className="bd-bot-boundary">
                  <li>
                    <BotDeckIcon name="folder" size={13} />
                    一个文件夹 = 一个 Bot 项目
                  </li>
                  <li>
                    <BotDeckIcon name="bot" size={13} />
                    数据、配置、日志都跟项目走
                  </li>
                  <li>
                    <BotDeckIcon name="shield" size={13} />
                    切项目不停 Bot；只有“停止”才停
                  </li>
                </ul>
              </section>
            </aside>
          </div>
        </>
      )}

      <Suspense fallback={null}>
        <BackgroundRuntimes projectRoot={projectRoot} />
      </Suspense>

      {!hydrated && bots.length === 0 ? (
        <p className="bd-note" role="status">正在读取当前项目的 Bot…</p>
      ) : null}
      {!live && hydrated && currentBot ? (
        <p className="bd-note bd-note--muted">
          运行状态来自启动时的快照；收到下一帧事件后会实时更新。
        </p>
      ) : null}
    </div>
  )
}
