/**
 * 角色扮演驾驶舱（编辑）。
 *
 * 数据来自当前项目的 `.hbot/roleplay`：角色卡、世界书、生效设置、变量、最近记忆
 * 和空扫描的 system 预览。角色卡、世界书、编译设置、变量和记忆可以保存；保存带
 * 文件哈希、覆盖前先备份。世界书按来源分别编辑，试聊仍走真实 `bot.chat`。
 */

import { useEffect, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import type { BotRoleplaySaveResult, BotRoleplayTransferKind, BotRoleplayView } from '../../lib/ipc'
import { errorMessage } from '../../lib/format'
import { exportBotRoleplay, getBotRoleplay, importBotRoleplay } from '../../lib/hub-api'
import { pickRoleplayImport, runtimeMode, saveRoleplayExport } from '../../lib/ipc'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { BotChatPanel } from '../bot/bot-chat-panel'
import { BackupsPanel, CardEditor, FirstCardWizard, MemoryEditor, SettingsEditor, VariablesEditor, WorldEditor } from './roleplay-editors'
import '../../styles/roleplay.css'

type Tab = 'card' | 'world' | 'memory' | 'variables' | 'prompt'

const TABS: { key: Tab; label: string; icon: Parameters<typeof BotDeckIcon>[0]['name'] }[] = [
  { key: 'card', label: '角色卡', icon: 'spark' },
  { key: 'world', label: '世界书', icon: 'layers' },
  { key: 'memory', label: '记忆', icon: 'users' },
  { key: 'variables', label: '变量', icon: 'settings' },
  { key: 'prompt', label: '提示词', icon: 'docs' },
]

export function RoleplayCockpit({
  botId,
  botName,
  onOpenCode,
}: {
  botId: string
  botName: string
  onOpenCode: (path?: string) => void
}) {
  const [view, setView] = useState<BotRoleplayView | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [tab, setTab] = useState<Tab>('card')
  const [reloadKey, setReloadKey] = useState(0)
  const [backupReload, setBackupReload] = useState(0)

  function handleSaved(result: BotRoleplaySaveResult) {
    setView(result.view)
    setBackupReload((value) => value + 1)
  }

  useEffect(() => {
    if (botId === '') {
      setView(null)
      setLoading(false)
      setError(null)
      return
    }
    let active = true
    setLoading(true)
    setError(null)
    setView((current) => (current?.botId === botId ? current : null))
    void getBotRoleplay(botId)
      .then((next) => {
        if (!active) return
        setView(next)
      })
      .catch((cause: unknown) => {
        if (!active) return
        setView(null)
        setError(errorMessage(cause))
      })
      .finally(() => {
        if (active) setLoading(false)
      })
    return () => {
      active = false
    }
  }, [botId, reloadKey])

  function openIfExists(path: string): void {
    // `.hbot` 不进 workspace 树（里面有 db / 备份），存在性以角色扮演读模型为准。
    // 能点到的文件都已经由哈希证明存在，这里不再用树二次拦截。
    onOpenCode(path)
  }

  if (botId === '') {
    return (
      <section className="bd-card bd-roleplay">
        <div className="bd-roleplay__empty">
          <span className="bd-roleplay__empty-icon"><BotDeckIcon name="spark" size={22} /></span>
          <h2>当前项目还没有 Bot</h2>
          <p>先在项目里登记一个 Bot，角色扮演驾驶舱才有可读的角色卡与记忆。</p>
        </div>
      </section>
    )
  }

  const card = view?.card ?? null
  const preview = view?.preview ?? null
  const settings = view?.settings ?? null
  const active = view?.active === true
  const configured = view?.configured === true
  // 世界书与编译设置都是宽表单；保留右侧边界栏会把主列压到 210px，保存按钮
  // 还会溢出到 aside 下面。进入这两页时收起 aside，让表单拿到完整主列。
  const wide = tab === 'world' || tab === 'prompt'

  return (
    <div className={`bd-roleplay${wide ? ' bd-roleplay--wide' : ''}`}>
      <header className="bd-roleplay__head">
        <div>
          <span className="bd-kicker">ROLEPLAY · 编辑驾驶舱</span>
          <h2>角色扮演</h2>
          <p>
            {botName ? `当前 Bot：${botName}。` : null}
            角色卡、世界书、变量、记忆与 system 预览都从当前项目的 <code>.hbot/roleplay</code> 读取；
            保存只写当前项目，覆盖前先备份。
          </p>
        </div>
        <div className="bd-roleplay__head-actions">
          <span className={'bd-chip' + (active ? ' bd-chip--ok' : '')}>
            {active ? '已启用' : configured ? '已配置但未启用' : '未配置'}
          </span>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            disabled={loading}
            onClick={() => setReloadKey((value) => value + 1)}
          >
            <BotDeckIcon name="replay" size={12} />
            {loading ? '读取中…' : '刷新'}
          </button>
          {view ? (
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              disabled={view.configHash === null}
              title={view.configHash === null ? '配置文件尚未创建' : `打开 ${view.configPath}`}
              onClick={() => openIfExists(view.configPath)}
            >
              <BotDeckIcon name="code" size={12} />
              打开配置
            </button>
          ) : null}
        </div>
      </header>

      {error !== null ? (
        <p className="bd-roleplay__error" role="alert">
          <span>{error}</span>
          <button type="button" className="bd-btn bd-btn--sm" onClick={() => setReloadKey((value) => value + 1)}>
            重试
          </button>
        </p>
      ) : null}

      {loading && view === null ? (
        <section className="bd-card bd-roleplay__empty" aria-busy="true">
          <span className="bd-roleplay__spin"><BotDeckIcon name="replay" size={20} /></span>
          <h2>正在读取当前 Bot 的角色扮演</h2>
          <p>读取 <code>.hbot/roleplay/{botId}.json</code>、变量与记忆；不会写入任何文件。</p>
        </section>
      ) : null}

      {!loading && view !== null && !active ? (
        <InactiveView
          view={view}
          botId={botId}
          onSaved={handleSaved}
          onOpen={openIfExists}
        />
      ) : null}

      {view !== null && active && card !== null ? (
        <>
          <section className="bd-roleplay__summary" aria-label="角色扮演摘要">
            <div className="bd-roleplay__summary-main">
              <span className="bd-roleplay__avatar"><BotDeckIcon name="spark" size={22} /></span>
              <div>
                <h3>{card.name}</h3>
                <p>{card.path}</p>
                <div className="bd-roleplay__chips">
                  <span className="bd-chip bd-chip--ok">来源 {view.origin ?? '未声明'}</span>
                  <span className="bd-chip">{card.worldEntries.length} 条世界书</span>
                  <span className="bd-chip">{view.memoryCount} 条记忆</span>
                  <span className="bd-chip">{card.regexScripts} 个正则</span>
                </div>
              </div>
            </div>
            <div className="bd-roleplay__metrics">
              <Metric label="system" value={preview ? `${preview.systemTokens} tok` : '—'} hint="空扫描" />
              <Metric label="上下文" value={settings ? `${settings.maxContext} tok` : '—'} hint="预算" />
              <Metric label="记忆上限" value={settings ? `${settings.memoryLimit} 条/轮` : '—'} hint="注入" />
              <Metric label="世界书" value={preview ? `${preview.worldEntries} 条` : '—'} hint="参与编译" />
            </div>
          </section>

          <div className={`bd-roleplay__grid${wide ? ' bd-roleplay__grid--wide' : ''}`}>
            <section className="bd-card bd-roleplay__main">
              <nav className="bd-roleplay__tabs" role="tablist" aria-label="角色扮演视图">
                {TABS.map((item) => (
                  <button
                    key={item.key}
                    id={`roleplay-tab-${item.key}`}
                    type="button"
                    role="tab"
                    aria-controls="roleplay-panel"
                    aria-selected={tab === item.key}
                    data-active={tab === item.key}
                    onClick={() => setTab(item.key)}
                  >
                    <BotDeckIcon name={item.icon} size={13} />
                    {item.label}
                    {item.key === 'world' ? <i>{card.worldEntries.length}</i> : null}
                    {item.key === 'memory' ? <i>{view.memoryCount}</i> : null}
                    {item.key === 'variables' ? <i>{view.variables.chatCount + view.variables.globalCount}</i> : null}
                  </button>
                ))}
              </nav>

              <div
                className="bd-roleplay__panel"
                id="roleplay-panel"
                role="tabpanel"
                aria-labelledby={`roleplay-tab-${tab}`}
              >
                {tab === 'card' ? <CardTab botId={botId} view={view} onSaved={handleSaved} /> : null}
                {tab === 'world' ? <WorldTab botId={botId} view={view} onSaved={handleSaved} /> : null}
                {tab === 'memory' ? <MemoryTab botId={botId} view={view} onSaved={handleSaved} /> : null}
                {tab === 'variables' ? <VariablesTab botId={botId} view={view} onSaved={handleSaved} /> : null}
                {tab === 'prompt' ? <PromptTab botId={botId} view={view} onSaved={handleSaved} /> : null}
              </div>
            </section>

            {!wide ? (
            <aside className="bd-card bd-roleplay__aside">
              <header className="bd-card__head">
                <div>
                  <h2>当前项目边界</h2>
                  <p>保存只写当前项目；恢复前先停止 Bot。</p>
                </div>
              </header>
              <dl className="bd-roleplay__files">
                <FileRow label="配置" path={view.configPath} exists={view.configHash !== null} onOpen={openIfExists} />
                <FileRow label="变量" path={view.variablesPath} exists={view.variablesHash !== null} onOpen={openIfExists} />
                <FileRow label="记忆" path={view.memoryPath} exists={view.memoryHash !== null} onOpen={openIfExists} />
              </dl>
              {settings !== null ? (
                <>
                  <h3 className="bd-roleplay__aside-title">编译设置</h3>
                  <dl className="bd-roleplay__settings">
                    <Setting label="tokenizer" value={settings.tokenizer} />
                    <Setting label="上下文" value={`${settings.maxContext} tok`} />
                    <Setting label="预留" value={`${settings.reserveTokens} tok`} />
                    <Setting label="世界书预算" value={`${Math.round(settings.worldBudgetRatio * 100)}%`} />
                    <Setting label="扫描深度" value={`${settings.scanDepth}`} />
                    <Setting label="温度" value={settings.temperature === null ? '跟随模型' : settings.temperature.toFixed(2)} />
                  </dl>
                </>
              ) : null}
              <BackupsPanel botId={botId} reloadKey={backupReload} onRestored={handleSaved} />
              <p className="bd-roleplay__boundary">
                一个文件夹一个 Bot；这里只编辑当前项目。切换项目只看新项目的数据，不停止已经运行的 Bot。
              </p>
            </aside>
            ) : null}
          </div>

          <BotChatPanel
            botId={botId}
            botName={botName}
            title="用这个角色卡试聊"
            compact
          />
        </>
      ) : null}

      {!loading && view !== null && active && card === null ? (
        <section className="bd-roleplay__empty">
          <h2>角色卡内容为空</h2>
          <p>配置声明了角色扮演，但没有读到角色卡；检查配置文件后刷新。</p>
        </section>
      ) : null}
    </div>
  )
}

function InactiveView({
  view,
  botId,
  onSaved,
  onOpen,
}: {
  view: BotRoleplayView
  botId: string
  onSaved: (result: BotRoleplaySaveResult) => void
  onOpen: (path: string) => void
}) {
  const [creating, setCreating] = useState(false)
  if (creating) {
    return (
      <FirstCardWizard
        botId={botId}
        configHash={view.configHash}
        onSaved={onSaved}
        onCancel={() => setCreating(false)}
      />
    )
  }
  const canCreate = !view.configured
  return (
    <section className="bd-card bd-roleplay__empty">
      <span className="bd-roleplay__empty-icon"><BotDeckIcon name="spark" size={22} /></span>
      <h2>{view.configured ? '角色扮演已配置，但没有启用' : '这个 Bot 还没有角色卡'}</h2>
      <p>{view.reason ?? '没有可用的角色卡。'}</p>
      {canCreate ? (
        <div className="bd-roleplay__empty-actions">
          <button
            type="button"
            className="bd-btn bd-btn--primary"
            onClick={() => setCreating(true)}
          >
            <BotDeckIcon name="plus" size={13} />
            创建第一张角色卡
          </button>
        </div>
      ) : null}
      <TransferPanel
        botId={botId}
        kind="card"
        baseHash={view.configHash}
        defaultImport="imports/hero.json"
        defaultExport="exports/hero.json"
        onSaved={onSaved}
      />
      <dl className="bd-roleplay__empty-paths">
        <FileRow label="配置" path={view.configPath} exists={view.configHash !== null} onOpen={onOpen} />
        <FileRow label="变量" path={view.variablesPath} exists={view.variablesHash !== null} onOpen={onOpen} />
        <FileRow label="记忆" path={view.memoryPath} exists={view.memoryHash !== null} onOpen={onOpen} />
      </dl>
      {view.variables.chatCount + view.variables.globalCount + view.memoryCount > 0 ? (
        <p className="bd-roleplay__empty-hint">
          已有 {view.variables.chatCount + view.variables.globalCount} 个变量、{view.memoryCount} 条记忆；
          这些文件会保留，不会因为未启用被删除。
        </p>
      ) : (
        <p className="bd-roleplay__empty-hint">
          配置角色卡后，这里会显示开场白、世界书、变量、记忆和 system 预览。不会自动创建示例角色。
        </p>
      )}
    </section>
  )
}

function CardTab({
  botId,
  view,
  onSaved,
}: {
  botId: string
  view: BotRoleplayView
  onSaved: (result: BotRoleplaySaveResult) => void
}) {
  const [editing, setEditing] = useState(false)
  const card = view.card
  if (card === null) return <p className="bd-inline-empty">没有角色卡。</p>
  const cardFileName = card.path.split('/').pop() ?? 'hero.json'
  const cardStem = cardFileName.replace(/\.[^.]+$/, '') || 'hero'
  const cardExtension = card.path.toLowerCase().endsWith('.png') ? 'png' : 'json'
  if (editing) {
    return <CardEditor botId={botId} view={view} onSaved={onSaved} onCancel={() => setEditing(false)} />
  }
  return (
    <div className="bd-roleplay__stack">
      <div className="bd-rp-tab-head">
        <p className="bd-roleplay__hint">角色卡只展示摘要；编辑时会读取完整原文，只回写改动字段。</p>
        <button
          type="button"
          className="bd-btn bd-btn--primary bd-btn--sm"
          disabled={view.cardEdit === null}
          title={view.cardEdit === null ? '没有可编辑的角色卡全文' : '编辑角色卡'}
          onClick={() => setEditing(true)}
        >
          <BotDeckIcon name="edit" size={12} />
          编辑角色卡
        </button>
      </div>
      <TransferPanel
        botId={botId}
        kind="card"
        baseHash={view.configHash}
        defaultImport="imports/hero.json"
        defaultExport={`exports/${cardStem}-export.${cardExtension}`}
        onSaved={onSaved}
      />
      <div className="bd-roleplay__identity">
        <div>
          <h3>{card.name}</h3>
          <p>{card.path}</p>
        </div>
        <div className="bd-roleplay__chips">
          {card.tags.map((tag) => <span key={tag} className="bd-chip">{tag}</span>)}
          {card.alternateGreetings > 0 ? <span className="bd-chip">{card.alternateGreetings} 个备选开场白</span> : null}
          {card.hasExamples ? <span className="bd-chip">有示例对话</span> : null}
          {card.hasDepthPrompt ? <span className="bd-chip">有深度提示</span> : null}
        </div>
      </div>
      <TextBlock title="开场白" text={card.firstMes} chars={card.firstMesChars} empty="没有开场白；空 messages 试聊不会返回角色卡首句。" />
      <TextBlock title="角色描述" text={card.description} chars={card.descriptionChars} empty="没有角色描述。" />
      <TextBlock title="性格" text={card.personality} chars={card.personalityChars} empty="没有单独的性格字段。" />
      <TextBlock title="场景" text={card.scenario} chars={card.scenarioChars} empty="没有场景字段。" />
      <TextBlock title="System Prompt" text={card.systemPrompt} chars={card.systemPromptChars} empty="没有卡片自带 system prompt。" />
      <TextBlock title="Post History" text={card.postHistory} chars={card.postHistoryChars} empty="没有后置指令。" />
      <TextBlock title="作者备注" text={card.creatorNotes} chars={card.creatorNotesChars} empty="没有作者备注。" note="作者备注不进入提示词，只在这里展示。" />
    </div>
  )
}

function WorldTab({
  botId,
  view,
  onSaved,
}: {
  botId: string
  view: BotRoleplayView
  onSaved: (result: BotRoleplaySaveResult) => void
}) {
  const [editing, setEditing] = useState(false)
  const sources = view.worldBook?.sources ?? []
  if (editing && sources.length > 0) {
    return <WorldEditor botId={botId} view={view} onSaved={onSaved} onCancel={() => setEditing(false)} />
  }
  if (sources.length > 0) {
    return (
      <div className="bd-roleplay__stack">
        <div className="bd-rp-tab-head">
          <div>
            <h3>世界书</h3>
            <p>按来源读取；编辑只写当前来源，未知字段保留，写前备份。</p>
          </div>
          <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" onClick={() => setEditing(true)}>
            编辑世界书
          </button>
        </div>
        <TransferPanel
          botId={botId}
          kind="world"
          baseHash={view.configHash}
          defaultImport="imports/lore.json"
          defaultExport="exports/lore.json"
          onSaved={onSaved}
        />
        {sources.map((source) => (
          <section className="bd-rp-world-read" key={source.kind}>
            <header>
              <div>
                <h4>{source.kind === 'external' ? '外挂世界书' : '角色卡内嵌'}</h4>
                <code>{source.path}</code>
              </div>
              <span className="bd-chip">{source.entries.length} 条</span>
            </header>
            {source.entries.length === 0 ? <p className="bd-inline-empty">这一层还没有条目。</p> : null}
            {source.entries.map((entry, index) => (
              <article className="bd-roleplay__world-entry" key={`${source.kind}-${entry.index ?? index}`}>
                <header>
                  <div>
                    <h4>{entry.comment.trim() || `条目 ${index + 1}`}</h4>
                    <p>{entry.keys.length > 0 ? entry.keys.join(' / ') : '（无主键，只靠常驻）'}</p>
                  </div>
                  <div className="bd-roleplay__chips">
                    {entry.constant ? <span className="bd-chip bd-chip--ok">常驻</span> : <span className="bd-chip">{entry.enabled ? '启用' : '停用'}</span>}
                    <span className="bd-chip">{entry.position}</span>
                    {entry.depth > 0 ? <span className="bd-chip">depth {entry.depth}</span> : null}
                    <span className="bd-chip">order {entry.insertionOrder}</span>
                  </div>
                </header>
                {entry.secondaryKeys.length > 0 ? <p className="bd-roleplay__meta">次级键：{entry.secondaryKeys.join(' / ')}</p> : null}
                <pre className="bd-roleplay__pre bd-roleplay__pre--soft">{entry.content || '（正文为空）'}</pre>
              </article>
            ))}
          </section>
        ))}
        {view.settings !== null ? (
          <p className="bd-rp-hint">
            世界书预算 {Math.round(view.settings.worldBudgetRatio * 100)}%，默认扫描 {view.settings.scanDepth} 条；在“提示词 / 编译设置”里调整。
          </p>
        ) : null}
      </div>
    )
  }
  const entries = view.card?.worldEntries ?? []
  if (entries.length === 0) {
    return (
      <div className="bd-roleplay__stack">
        <p className="bd-inline-empty">角色卡没有世界书条目。可以导入一份 JSON 世界书，或先创建角色卡。</p>
        <TransferPanel
          botId={botId}
          kind="world"
          baseHash={view.configHash}
          defaultImport="imports/lore.json"
          defaultExport="exports/lore.json"
          onSaved={onSaved}
        />
      </div>
    )
  }
  return (
    <div className="bd-roleplay__stack">
      <TransferPanel
        botId={botId}
        kind="world"
        baseHash={view.configHash}
        defaultImport="imports/lore.json"
        defaultExport="exports/lore.json"
        onSaved={onSaved}
      />
      <p className="bd-roleplay__hint">
        共 {entries.length} 条；这里展示元数据与截断正文，完整内容在角色卡文件里。启用、常驻、位置和顺序按原字段读取。
      </p>
      {entries.map((entry, index) => (
        <article className="bd-roleplay__world-entry" key={`${entry.comment}-${index}`}>
          <header>
            <div>
              <h4>{entry.comment.trim() || `条目 ${index + 1}`}</h4>
              <p>{entry.keys.length > 0 ? entry.keys.join(' / ') : '（无主键，只靠常驻）'}</p>
            </div>
            <div className="bd-roleplay__chips">
              {entry.constant ? <span className="bd-chip bd-chip--ok">常驻</span> : <span className="bd-chip">{entry.enabled ? '启用' : '停用'}</span>}
              <span className="bd-chip">{entry.position}</span>
              {entry.depth > 0 ? <span className="bd-chip">depth {entry.depth}</span> : null}
              <span className="bd-chip">order {entry.insertionOrder}</span>
            </div>
          </header>
          {entry.secondaryKeys.length > 0 ? <p className="bd-roleplay__meta">次级键：{entry.secondaryKeys.join(' / ')}</p> : null}
          <pre className="bd-roleplay__pre bd-roleplay__pre--soft">{entry.content || '（正文为空）'}</pre>
          {entry.contentChars > [...entry.content].length ? <small>原文 {entry.contentChars} 字，以上为截断预览。</small> : null}
        </article>
      ))}
    </div>
  )
}

function TransferPanel({
  botId,
  kind,
  baseHash,
  defaultImport,
  defaultExport,
  onSaved,
}: {
  botId: string
  kind: BotRoleplayTransferKind
  baseHash: string | null
  defaultImport: string
  defaultExport: string
  onSaved: (result: BotRoleplaySaveResult) => void
}) {
  const [path, setPath] = useState('')
  const [overwrite, setOverwrite] = useState(false)
  const [busy, setBusy] = useState<'import' | 'export' | null>(null)
  const [picking, setPicking] = useState(false)
  const [message, setMessage] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const label = kind === 'card' ? '角色卡' : '世界书'
  const placeholder = busy === 'export' ? defaultExport : defaultImport
  const desktop = runtimeMode() === 'tauri'
  const remote = projectRoot?.startsWith('remote://') ?? false
  const nativeAvailable = desktop && !remote
  const extension = defaultExport.toLowerCase().endsWith('.png') ? 'png' : 'json'

  async function run(action: 'import' | 'export', override?: string) {
    const target = (override ?? path).trim()
    if (target === '') {
      setError('先填一个项目内相对路径，例如 imports/hero.json')
      return
    }
    setBusy(action)
    setError(null)
    setMessage(null)
    try {
      const result =
        action === 'import'
          ? await importBotRoleplay(botId, kind, target, baseHash)
          : await exportBotRoleplay(botId, kind, target, overwrite)
      onSaved(result)
      setPath(result.path)
      setMessage(
        action === 'import'
          ? `已导入 ${label} 到 ${result.path}（${result.bytes} 字节）`
          : `已导出 ${label} 到 ${result.path}（${result.bytes} 字节）`,
      )
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setBusy(null)
    }
  }

  async function chooseImport() {
    if (!nativeAvailable || busy !== null || picking) return
    setPicking(true)
    setError(null)
    setMessage(null)
    try {
      const picked = await pickRoleplayImport(kind)
      if (picked === null) return
      setPath(picked.path)
      await run('import', picked.path)
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setPicking(false)
    }
  }

  async function saveAs() {
    if (!nativeAvailable || busy !== null || picking) return
    const stamp = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`
    const staging = `exports/.staging/export-${stamp}.${extension}`
    setBusy('export')
    setError(null)
    setMessage(null)
    try {
      const result = await exportBotRoleplay(botId, kind, staging, true)
      onSaved(result)
      setPath(result.path)
      const saved = await saveRoleplayExport(
        result.path,
        defaultExport.split('/').pop() ?? `export.${extension}`,
      )
      setMessage(
        saved === null
          ? '已取消保存；项目内暂存文件已清理'
          : `已另存到 ${saved.path}（${saved.bytes} 字节）`,
      )
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setBusy(null)
    }
  }

  return (
    <details className="bd-rp-transfer">
      <summary>
        <BotDeckIcon name="arrow" size={12} />
        导入 / 导出{label}
      </summary>
      <div className="bd-rp-transfer__body">
        <label className="bd-rp-transfer__path">
          <span>项目内文件路径</span>
          <input
            type="text"
            value={path}
            placeholder={placeholder}
            spellCheck={false}
            onChange={(event) => setPath(event.currentTarget.value)}
          />
        </label>
        <label className="bd-rp-transfer__check">
          <input
            type="checkbox"
            checked={overwrite}
            onChange={(event) => setOverwrite(event.currentTarget.checked)}
          />
          导出时覆盖已存在的目标
        </label>
        <div className="bd-rp-transfer__actions">
          <button
            type="button"
            className="bd-btn bd-btn--primary bd-btn--sm"
            disabled={busy !== null || picking}
            onClick={() => void run('import')}
          >
            {busy === 'import' && !picking ? '导入中…' : `导入${label}`}
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            disabled={busy !== null || picking}
            onClick={() => void run('export')}
          >
            {busy === 'export' ? '导出中…' : `导出${label}`}
          </button>
        </div>
        {desktop ? (
          <div className="bd-rp-transfer__native">
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              disabled={busy !== null || picking || !nativeAvailable}
              title={remote ? '远程 runtime 访问不到本机文件；请用服务器内相对路径' : undefined}
              onClick={() => void chooseImport()}
            >
              {picking ? '选择中…' : '从电脑选择…'}
            </button>
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              disabled={busy !== null || picking || !nativeAvailable}
              title={remote ? '远程 runtime 访问不到本机文件；请用服务器内相对路径' : undefined}
              onClick={() => void saveAs()}
            >
              {busy === 'export' && !picking ? '另存中…' : '另存为…'}
            </button>
          </div>
        ) : null}
        {remote ? (
          <p className="bd-rp-transfer__hint">
            当前是远程 runtime：本机文件选择器不可用，只能用服务器项目内的相对路径。
          </p>
        ) : null}
        {message !== null ? <p className="bd-rp-transfer__ok" role="status">{message}</p> : null}
        {error !== null ? <p className="bd-rp-transfer__error" role="alert">{error}</p> : null}
        <p className="bd-rp-transfer__hint">
          路径相对项目根，不能写 `.hbot/`。角色卡支持 JSON / PNG；世界书支持 JSON。
          「从电脑选择」会把外部文件复制到 `imports/`；「另存为」先导出到 `exports/` 再复制到
          你选的位置。导入会自动取唯一文件名并更新配置，手动导出不会覆盖已有文件，除非勾选。
        </p>
      </div>
    </details>
  )
}

function MemoryTab({
  botId,
  view,
  onSaved,
}: {
  botId: string
  view: BotRoleplayView
  onSaved: (result: BotRoleplaySaveResult) => void
}) {
  return <MemoryEditor botId={botId} view={view} onSaved={onSaved} />
}

function VariablesTab({
  botId,
  view,
  onSaved,
}: {
  botId: string
  view: BotRoleplayView
  onSaved: (result: BotRoleplaySaveResult) => void
}) {
  const [editing, setEditing] = useState(false)
  if (editing) {
    return <VariablesEditor botId={botId} view={view} onSaved={onSaved} onCancel={() => setEditing(false)} />
  }
  return (
    <div className="bd-roleplay__stack">
      <div className="bd-rp-tab-head">
        <p className="bd-roleplay__hint">
          变量从当前项目读取；局部 {view.variables.chatCount} 个，全局 {view.variables.globalCount} 个。
        </p>
        <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" onClick={() => setEditing(true)}>
          <BotDeckIcon name="edit" size={12} />
          编辑变量
        </button>
      </div>
      <VariableGroup title="局部变量" values={view.variables.chat} empty="还没有局部变量。" />
      <VariableGroup title="全局变量" values={view.variables.global} empty="还没有全局变量。" />
    </div>
  )
}

function VariableGroup({
  title,
  values,
  empty,
}: {
  title: string
  values: Record<string, unknown>
  empty: string
}) {
  const entries = Object.entries(values)
  return (
    <section className="bd-roleplay__variable-group">
      <h3>{title}</h3>
      {entries.length === 0 ? <p className="bd-inline-empty">{empty}</p> : (
        <div className="bd-roleplay__table-wrap">
          <table className="bd-roleplay__table">
            <thead><tr><th>键</th><th>值</th></tr></thead>
            <tbody>
              {entries.map(([key, value]) => (
                <tr key={key}>
                  <td><code>{key}</code></td>
                  <td><pre>{JSON.stringify(value, null, 2) ?? 'null'}</pre></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  )
}

function PromptTab({
  botId,
  view,
  onSaved,
}: {
  botId: string
  view: BotRoleplayView
  onSaved: (result: BotRoleplaySaveResult) => void
}) {
  const [editing, setEditing] = useState(false)
  const preview = view.preview
  const settings = view.settings
  if (editing) {
    return <SettingsEditor botId={botId} view={view} onSaved={onSaved} onCancel={() => setEditing(false)} />
  }
  if (preview === null) return <p className="bd-inline-empty">没有可预览的 system。</p>
  return (
    <div className="bd-roleplay__stack">
      <div className="bd-rp-tab-head">
        <p className="bd-roleplay__hint">空扫描预览只作静态检查；真实每轮提示词看试聊的“本轮上下文”。</p>
        <button
          type="button"
          className="bd-btn bd-btn--primary bd-btn--sm"
          disabled={settings === null}
          onClick={() => setEditing(true)}
        >
          <BotDeckIcon name="edit" size={12} />
          编辑编译设置
        </button>
      </div>
      <div className="bd-roleplay__preview-stats">
        <span className="bd-chip">system {preview.systemTokens} tok</span>
        <span className="bd-chip">世界书 {preview.worldEntries} 条</span>
        <span className="bd-chip">深度 {preview.depthEntries} 条 / {preview.depthTokens} tok</span>
        <span className={'bd-chip' + (preview.overflow ? ' bd-roleplay__chip-danger' : '')}>
          {preview.overflow ? '超出上下文预算' : '未超预算'}
        </span>
      </div>
      <p className="bd-roleplay__hint">
        这是空扫描的 system 预览：不带对话历史，不注入本轮记忆，也不跑随机宏。实际 `bot.chat` 会按历史、扫描深度和记忆召回重新编译。
      </p>
      <pre className="bd-roleplay__pre bd-roleplay__pre--system" aria-label="system 预览">{preview.system || '（system 为空）'}</pre>
      {settings !== null ? (
        <section className="bd-roleplay__prompt-order">
          <h3>编译顺序</h3>
          <ol>{settings.promptOrder.map((block) => <li key={block}><code>{block}</code></li>)}</ol>
          <p className="bd-rp-hint">顺序可在“编辑编译设置”里调整；这里展示当前生效顺序。</p>
        </section>
      ) : null}
    </div>
  )
}

function TextBlock({
  title,
  text,
  chars,
  empty,
  note,
}: {
  title: string
  text: string
  chars: number
  empty: string
  note?: string
}) {
  return (
    <section className="bd-roleplay__text-block">
      <header>
        <h3>{title}</h3>
        <span>{chars} 字{[...text].length < chars ? ' · 已截断' : ''}</span>
      </header>
      {text.trim() === '' ? <p className="bd-inline-empty">{empty}</p> : <pre className="bd-roleplay__pre">{text}</pre>}
      {note ? <small>{note}</small> : null}
    </section>
  )
}

function FileRow({
  label,
  path,
  exists,
  onOpen,
}: {
  label: string
  path: string
  exists: boolean
  onOpen: (path: string) => void
}) {
  return (
    <div className="bd-roleplay__file-row">
      <dt>{label}</dt>
      <dd>
        <code>{path}</code>
        <button
          type="button"
          className="bd-btn bd-btn--sm"
          disabled={!exists}
          title={exists ? `打开 ${path}` : '文件尚未创建'}
          onClick={() => onOpen(path)}
        >
          {exists ? '打开' : '未创建'}
        </button>
      </dd>
    </div>
  )
}

function Setting({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt>{label}</dt>
      <dd>{value}</dd>
    </div>
  )
}

function Metric({ label, value, hint }: { label: string; value: string; hint: string }) {
  return (
    <div className="bd-roleplay__metric">
      <span>{label}</span>
      <strong>{value}</strong>
      <small>{hint}</small>
    </div>
  )
}
