/**
 * 当前 Bot 的开发工作台。
 *
 * 不是“项目工坊总览”，而是同一个项目文件夹里的 Bot 编辑室：先看当前 Bot，
 * 再按内容 / 能力 / 交付 / 工程进入真实工作面。角色扮演、记忆、变量进入
 * 编辑驾驶舱，文件仍可在代码工作区打开；驾驶舱只读写当前 `.hbot/roleplay/...`，
 * 不另造假数据。
 */

import { useEffect, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import type { BotDeckIconName } from '../../app/botdeck-icons'
import '../../styles/bot-home.css'
import { BOT_STATUS_LABEL, isRunning, primaryAction, statusDotClass } from '../../lib/bot-action'
import { getBotRoleplay } from '../../lib/hub-api'
import { useBotHealth } from '../../lib/use-bot-health'
import { flattenFiles, formatTime, platformLabel, projectName, projectPath } from '../../lib/project-facts'
import type { StudioPage, StudioSurface } from '../studio/studio-pages'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'

/**
 * `.hbot` 不进 workspace 文件树（里面还有 db / 备份），所以角色扮演文件的
 * 存在性不能拿树来判断。这里读一次真实读模型，用文件哈希确认是否真的存在；
 * 读失败时返回 null，退回文件树，不把“读不到”伪装成“未创建”。
 */
function useRoleplayAvailability(botId: string | null) {
  const [availability, setAvailability] = useState<{
    botId: string
    card: boolean
    config: boolean
    variables: boolean
    memory: boolean
  } | null>(null)

  useEffect(() => {
    if (botId === null || botId.length === 0) {
      setAvailability(null)
      return
    }
    let active = true
    setAvailability(null)
    void getBotRoleplay(botId)
      .then((view) => {
        if (!active) return
        setAvailability({
          botId,
          card: view.cardHash !== null,
          config: view.configHash !== null,
          variables: view.variablesHash !== null,
          memory: view.memoryHash !== null,
        })
      })
      .catch(() => {
        if (active) setAvailability(null)
      })
    return () => {
      active = false
    }
  }, [botId])

  // 切 Bot 的第一帧不能拿上一台的存在性冒充这一台。
  return availability !== null && availability.botId === botId ? availability : null
}

function DevCard({
  icon,
  title,
  detail,
  meta,
  onClick,
  disabled = false,
}: {
  icon: BotDeckIconName
  title: string
  detail: string
  meta?: string
  onClick: () => void
  disabled?: boolean
}) {
  return (
    <button
      type="button"
      className="bd-dev-card"
      onClick={onClick}
      disabled={disabled}
    >
      <span className="bd-dev-card__icon">
        <BotDeckIcon name={icon} size={18} />
      </span>
      <span className="bd-dev-card__body">
        <b>{title}</b>
        <small>{detail}</small>
        {meta ? <em>{meta}</em> : null}
      </span>
      <BotDeckIcon name="chevron" size={13} />
    </button>
  )
}

function DevEmpty() {
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  return (
    <div className="bd-page bd-dev-home">
      <section className="bd-dev-empty">
        <span className="bd-eyebrow">
          <BotDeckIcon name="spark" size={13} />
          BOT LAB · 当前项目
        </span>
        <h1>从一句话，到一个能跑的 Bot。</h1>
        <p>
          开发页和启动页指向同一个文件夹。一个文件夹一个 Bot 项目，项目之间互不影响；
          先打开或新建一个项目，再围绕这个 Bot 做人设、世界、记忆、工具和代码。
        </p>
        <div className="bd-dev-empty__actions">
          <button type="button" className="bd-btn bd-btn--primary" onClick={() => showProjectDialog('create')}>
            <BotDeckIcon name="plus" size={14} />
            新建 Bot 项目
          </button>
          <button type="button" className="bd-btn" onClick={() => showProjectDialog('open')}>
            <BotDeckIcon name="folder" size={14} />
            打开已有项目
          </button>
        </div>
      </section>
    </div>
  )
}

export interface BotDevHomeProps {
  onOpenRun: () => void
  onOpenProjectPage: () => void
  onOpenCode: (path?: string) => void
  onSurface: (surface: StudioSurface) => void
  onPage: (page: StudioPage) => void
  onNewProject: () => void
}

export function BotDevHome({
  onOpenRun,
  onOpenProjectPage,
  onOpenCode,
  onSurface,
  onPage,
  onNewProject,
}: BotDevHomeProps) {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const files = useWorkspaceStore((state) => state.files)
  const bots = useRunStore((state) => state.bots)
  const botId = useRunStore((state) => state.botId)
  const status = useRunStore((state) => state.status)
  const busy = useRunStore((state) => state.busy)
  const selectBot = useRunStore((state) => state.selectBot)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const { health, manifest, entrySource } = useBotHealth()
  const currentBot = bots.find((bot) => bot.botId === botId) ?? bots[0] ?? null
  const healthIssue =
    health.find((item) => item.state === 'todo') ??
    health.find((item) => item.state !== 'ok') ??
    null
  const healthOk = health.filter((item) => item.state === 'ok').length
  const roleplayAvailability = useRoleplayAvailability(currentBot?.botId ?? null)

  if (projectRoot === null) return <DevEmpty />

  const currentStatus = currentBot?.status ?? status
  const action = primaryAction(currentStatus)
  const running = isRunning(currentStatus)
  const projectFolder = projectName('', projectRoot)
  const paths = new Set(flattenFiles(files).map((file) => file.path))
  const entryPath = manifest?.entry ?? ''
  const entryExists = entryPath.length > 0 && (entrySource !== null || paths.has(entryPath))
  const roleplayBase = currentBot ? `.hbot/roleplay/${currentBot.botId}` : ''
  const roleplayFiles = currentBot
    ? [
        { label: '角色卡 / 世界书', path: `${roleplayBase}.json`, hint: '角色设定、世界书、宏' },
        { label: '变量', path: `${roleplayBase}.vars.json`, hint: '变量与宏的持久化值' },
        { label: '长期记忆', path: `${roleplayBase}/memory.json`, hint: '记忆条目与摘要' },
      ]
    : []

  function roleplayFileExists(path: string): boolean {
    if (roleplayAvailability !== null) {
      if (path === roleplayFiles[1]?.path) return roleplayAvailability.variables
      if (path === roleplayFiles[2]?.path) return roleplayAvailability.memory
      if (path === roleplayFiles[0]?.path) return roleplayAvailability.config
    }
    return paths.has(path)
  }

  const roleplayCardReady =
    roleplayAvailability !== null
      ? roleplayAvailability.card
      : roleplayFiles[0] !== undefined && paths.has(roleplayFiles[0].path)

  async function toggle(): Promise<void> {
    if (!currentBot || busy || action.disabled) return
    if (currentBot.botId !== botId) selectBot(currentBot.botId)
    if (action.kind === 'start') await start()
    else await stop()
  }

  return (
    <div className="bd-page bd-dev-home">
      <header className="bd-dev-home__head">
        <div>
          <span className="bd-eyebrow">BOT LAB · 当前项目</span>
          <h1>这个 Bot 的编辑室</h1>
          <p className="bd-dev-home__sub">
            从一句话，到一个能跑的 Bot。启动页和开发页共用同一个项目文件夹；
            换 Bot 就是打开另一个文件夹。
          </p>
        </div>
        <div className="bd-dev-home__head-actions">
          <button type="button" className="bd-btn bd-btn--sm" onClick={onOpenRun}>
            <BotDeckIcon name="play" size={13} />
            回到启动页
          </button>
        </div>
      </header>

      <section className="bd-dev-hero" aria-label="当前 Bot">
        <div className="bd-dev-hero__identity">
          <div className="bd-dev-hero__avatar" aria-hidden="true">
            <BotDeckIcon name="bot" size={28} />
          </div>
          <div>
            <div className="bd-dev-hero__status">
              <span className={statusDotClass(currentStatus)} />
              <span>{BOT_STATUS_LABEL[currentStatus]}</span>
              <span className="bd-dev-hero__platform">{platformLabel(currentBot?.platform ?? 'local')}</span>
            </div>
            <h2>{currentBot?.name ?? '这个项目还没有 Bot'}</h2>
            <p className="bd-dev-hero__path" title={projectPath(projectRoot)}>
              <BotDeckIcon name="project" size={13} />
              <span>{projectFolder}</span>
            </p>
          </div>
        </div>
        <div className="bd-dev-hero__actions">
          {currentBot ? (
            <button
              type="button"
              className={'bd-btn bd-btn--primary' + (action.kind === 'stop' ? ' bd-btn--danger' : '')}
              disabled={busy || action.disabled}
              onClick={() => void toggle()}
            >
              <BotDeckIcon name={action.kind === 'start' ? 'play' : 'x'} size={14} />
              {busy ? '处理中…' : action.label}
            </button>
          ) : (
            <button type="button" className="bd-btn bd-btn--primary" onClick={onOpenProjectPage}>
              去登记 Bot
            </button>
          )}
          <button type="button" className="bd-btn" onClick={() => onOpenCode()}>
            <BotDeckIcon name="code" size={14} />
            代码
          </button>
          <button type="button" className="bd-btn" onClick={onNewProject}>
            <BotDeckIcon name="plus" size={14} />
            新建项目
          </button>
        </div>
      </section>

      <div className="bd-dev-layout">
        <main className="bd-dev-main">
          <section className="bd-dev-group" aria-labelledby="bd-dev-content">
            <header className="bd-dev-group__head">
              <div>
                <h2 id="bd-dev-content">内容</h2>
                <p>这个 Bot 是谁、记得什么、怎么说话。</p>
              </div>
              <span className="bd-dev-group__count">4 个工作面</span>
            </header>
            <div className="bd-dev-grid">
              <DevCard
                icon="bot"
                title="Bot 本体"
                detail="入口代码、人设、系统提示、模型与工具策略"
                meta="src/main.ts · 写入 bots.json"
                onClick={() => onSurface('settings')}
              />
              <DevCard
                icon="spark"
                title="角色扮演"
                detail="角色卡、世界书与 system 预览"
                meta={roleplayCardReady ? '进入编辑驾驶舱' : '角色卡未创建'}
                onClick={() => onSurface('roleplay')}
              />
              <DevCard
                icon="users"
                title="长期记忆"
                detail="记忆条目、重要性与注入预算"
                meta={roleplayFiles[2] && roleplayFileExists(roleplayFiles[2].path) ? '进入编辑驾驶舱' : '记忆未创建'}
                onClick={() => onSurface('roleplay')}
              />
              <DevCard
                icon="layers"
                title="变量与宏"
                detail="当前变量、持久化与宏结果"
                meta={roleplayFiles[1] && roleplayFileExists(roleplayFiles[1].path) ? '进入编辑驾驶舱' : '变量未创建'}
                onClick={() => onSurface('roleplay')}
              />
            </div>
          </section>

          <section className="bd-dev-group" aria-labelledby="bd-dev-capabilities">
            <header className="bd-dev-group__head">
              <div>
                <h2 id="bd-dev-capabilities">功能</h2>
                <p>这个 Bot 能做什么、接哪里、怎么跑。</p>
              </div>
              <span className="bd-dev-group__count">7 个工作面</span>
            </header>
            <div className="bd-dev-grid">
              <DevCard
                icon="plug"
                title="工具与能力"
                detail="声明能力、插件与 Agent 工具面"
                onClick={() => onSurface('capability')}
              />
              <DevCard
                icon="grid"
                title="渠道与适配器"
                detail="平台连接、账号、回调与出站"
                onClick={() => onSurface('channels')}
              />
              <DevCard
                icon="users"
                title="玩家数据"
                detail="RPG 玩家档案、排行榜与当前对局"
                meta="只读 · 来自当前项目的 bot_kv"
                onClick={() => onSurface('players')}
              />
              <DevCard
                icon="board"
                title="编排与作业"
                detail="任务、等待、审批与生命周期"
                onClick={() => onSurface('orchestration')}
              />
              <DevCard
                icon="check"
                title="评测与回放"
                detail="样例、回放、失败回归"
                onClick={() => onSurface('evaluation')}
              />
              <DevCard
                icon="logs"
                title="运行与观测"
                detail="日志、指标、巡检与告警"
                onClick={() => onSurface('observe')}
              />
              <DevCard
                icon="arrow"
                title="发布与版本"
                detail="制品、部署、回滚"
                onClick={() => onSurface('release')}
              />
            </div>
          </section>

          <section className="bd-dev-group" aria-labelledby="bd-dev-engineering">
            <header className="bd-dev-group__head">
              <div>
                <h2 id="bd-dev-engineering">工程</h2>
                <p>代码、清单和项目结构；仍然只属于当前文件夹。</p>
              </div>
              <span className="bd-dev-group__count">2 个工作面</span>
            </header>
            <div className="bd-dev-grid">
              <DevCard
                icon="code"
                title="代码工作区"
                detail="打开当前项目的源码、清单和角色扮演文件"
                onClick={() => onOpenCode()}
              />
              <DevCard
                icon="bug"
                title="工程与诊断"
                detail="入口、清单、依赖与运行问题"
                onClick={() => onSurface('engineering')}
              />
            </div>
          </section>
        </main>

        <aside className="bd-dev-side" aria-label="Bot 文件与项目摘要">
          <section className="bd-card bd-dev-side-card">
            <header className="bd-card__head">
              <div>
                <h2>这个 Bot 的文件</h2>
                <p>真实路径；存在才可打开，不存在不画假内容。</p>
              </div>
            </header>
            {currentBot ? (
              <ul className="bd-dev-file-list">
                {entryPath.length > 0 ? (
                  <li>
                    <button
                      type="button"
                      className="bd-dev-file-row"
                      disabled={!entryExists}
                      title={entryExists ? `打开 ${entryPath}` : `${entryPath} 还没有创建`}
                      onClick={() => onOpenCode(entryPath)}
                    >
                      <BotDeckIcon name={entryExists ? 'code' : 'x'} size={14} />
                      <span>
                        <b>入口代码</b>
                        <small>{entryPath}</small>
                      </span>
                      <em>{entryExists ? '打开' : '未创建'}</em>
                    </button>
                  </li>
                ) : null}
                {roleplayFiles.map((file) => {
                  const exists = roleplayFileExists(file.path)
                  return (
                    <li key={file.path}>
                      <button
                        type="button"
                        className="bd-dev-file-row"
                        disabled={!exists}
                        title={exists ? `打开 ${file.path}` : `${file.path} 还没有创建`}
                        onClick={() => onOpenCode(file.path)}
                      >
                        <BotDeckIcon name={exists ? 'file' : 'x'} size={14} />
                        <span>
                          <b>{file.label}</b>
                          <small>{file.path}</small>
                        </span>
                        <em>{exists ? '打开' : '未创建'}</em>
                      </button>
                    </li>
                  )
                })}
              </ul>
            ) : (
              <p className="bd-note">还没有 Bot。先在这个项目里登记一个，文件路径才会出现。</p>
            )}
            <button type="button" className="bd-btn bd-btn--sm bd-dev-side-card__wide" onClick={onOpenProjectPage}>
              打开项目工作面
              <BotDeckIcon name="arrow" size={13} />
            </button>
          </section>

          <section className="bd-card bd-dev-side-card">
            <header className="bd-card__head">
              <div>
                <h2>项目摘要</h2>
                <p>当前文件夹的清单与文件；健康详情留在工作窗口，不在这里重复一遍。</p>
              </div>
            </header>
            <dl className="bd-dev-meta">
              <div>
                <dt>清单</dt>
                <dd>{manifest?.name ?? '未读取'}</dd>
              </div>
              <div>
                <dt>文件</dt>
                <dd>{flattenFiles(files).length} 个</dd>
              </div>
              <div>
                <dt>最近更新</dt>
                <dd>{currentBot ? formatTime(currentBot.updatedAt) : '—'}</dd>
              </div>
            </dl>
            <div className="bd-dev-side-health" data-state={healthIssue?.state ?? 'ok'}>
              <span className="bd-check-row__icon">
                {healthIssue === null ? (
                  <BotDeckIcon name="check" size={12} />
                ) : healthIssue.state === 'warn' ? (
                  <BotDeckIcon name="alert" size={12} />
                ) : (
                  <span className="bd-check-idle" />
                )}
              </span>
              <div>
                <b>{healthIssue === null ? '健康检查全通过' : `下一步：${healthIssue.label}`}</b>
                <small>
                  {healthIssue === null
                    ? `${healthOk}/${health.length} 项通过，可以启动或去观测看运行态。`
                    : healthIssue.detail}
                </small>
              </div>
              <button
                type="button"
                className="bd-btn bd-btn--sm"
                onClick={() => onSurface('workbench')}
              >
                去工作窗口
                <BotDeckIcon name="arrow" size={12} />
              </button>
            </div>
          </section>

          <section className="bd-card bd-dev-side-card bd-dev-side-card--quiet">
            <header className="bd-card__head">
              <div>
                <h2>资源</h2>
                <p>模板和角色库也围绕当前项目。</p>
              </div>
            </header>
            <div className="bd-dev-resource-actions">
              <button type="button" className="bd-btn bd-btn--sm" onClick={() => onPage('templates')}>
                <BotDeckIcon name="template" size={13} />
                模板库
              </button>
              <button type="button" className="bd-btn bd-btn--sm" onClick={() => onPage('roles')}>
                <BotDeckIcon name="users" size={13} />
                角色库
              </button>
            </div>
          </section>

          {running ? (
            <p className="bd-dev-side-note">
              <span className={statusDotClass(currentStatus)} />
              正在运行。保存内容后，能热加载的会热加载；需要重启的会明确提示。
            </p>
          ) : null}
        </aside>
      </div>
    </div>
  )
}
