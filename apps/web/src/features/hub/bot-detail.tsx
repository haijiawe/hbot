/**
 * Bot 详情：从 Bot 卡进入，先看运行摘要，再按真实数据面切能力 / 作业等待 / 会话 / 日志。
 *
 * 没有 `BotProfileView` 之前，这里**不编造**资料、模型、知识库或成功率：
 * - 运行摘要只读 `BotRuntimeView`（没有就显示 `—`）；
 * - 能力面复用项目级 `hbot.json` 清单，并明确写“项目共享”；
 * - 作业与等待复用 `JobsBoardView`，不再开第二个订阅；
 * - 会话走 `bot_conversations`，日志走同一个 `RunLog`。
 */

import { useCallback, useEffect, useState } from 'react'
import type { BotProfileConfig, BotProfileView, ConversationSummary, KnowledgeSearchResult, PluginCatalogEntryView, PluginInvokeResult, PluginView } from '../../lib/ipc'
import type { BotSummary } from '../../lib/ipc'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { BOT_STATUS_LABEL, isRunning, primaryAction, statusDotClass } from '../../lib/bot-action'
import { errorMessage } from '../../lib/format'
import { chatBot, deleteBot, getBotProfile, getPlatformCatalog, invokePluginTool, installPlugin, listPluginCatalog, listPlugins, searchKnowledge, setBotAutostart, setBotSecret, setPluginEnabled, testBotModel, uninstallPlugin, updateBot } from '../../lib/hub-api'
import { formatDuration, formatTime, platformLabel, statusTone } from '../../lib/project-facts'
import { CONNECTION_FIELD_META, FALLBACK_PLATFORM_FIELDS } from '../../lib/platform-fields'
import { dispatch } from '../../lib/ipc'
import { useRunStore } from '../../stores/run-store'
import { CapabilitiesView } from '../workbench/capabilities-view'
import { JobsBoardView } from '../workbench/jobs-board-view'
import { RunLog } from '../run/run-log'

type DetailTab = 'overview' | 'config' | 'chat' | 'plugins' | 'capabilities' | 'board' | 'conversations' | 'logs'

const TABS: readonly { id: DetailTab; label: string }[] = [
  { id: 'overview', label: '概览' },
  { id: 'config', label: '配置' },
  { id: 'chat', label: '对话' },
  { id: 'plugins', label: '插件' },
  { id: 'capabilities', label: '能力' },
  { id: 'board', label: '作业 / 等待' },
  { id: 'conversations', label: '会话' },
  { id: 'logs', label: '日志' },
]

const EMPTY_PROFILE: BotProfileConfig = {
  persona: null,
  systemPrompt: '',
  model: { provider: null, model: null, temperature: null, baseUrl: null },
  knowledge: [],
  tools: [],
  permissions: { allow: [], deny: [] },
}

function metric(value: number | null | undefined): string {
  return value === null || value === undefined ? '—' : String(value)
}

/** 隔离堆字节数；null/undefined 是"核心没这份数据"，不是 0。 */
function formatBytesOrDash(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined) return '—'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`
}

function BotConversations({ botId }: { botId: string }) {
  const [rows, setRows] = useState<ConversationSummary[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const load = useCallback(async () => {
    try {
      const next = await dispatch({ type: 'bot_conversations', botId })
      setRows(next)
      setError(null)
    } catch (cause) {
      setError('读取会话失败：' + errorMessage(cause))
    }
  }, [botId])

  useEffect(() => {
    void load()
  }, [load])

  if (error !== null) {
    return (
      <div className="bd-card bd-card--center">
        <p>{error}</p>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void load()}>
          重试
        </button>
      </div>
    )
  }
  if (rows === null) {
    return <div className="bd-card bd-card--center">正在读取会话…</div>
  }
  if (rows.length === 0) {
    return (
      <div className="bd-card bd-card--center">
        <p>这个 Bot 还没有登记会话。</p>
        <span>收到第一条消息后，`bot_conversations` 才会返回它。</span>
      </div>
    )
  }

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div>
          <h2>已登记会话</h2>
          <p>来自 `bot_conversations`；会话 ID 就是试跑注入的目标。</p>
        </div>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void load()}>
          刷新
        </button>
      </header>
      <ul className="bd-conversation-list">
        {rows.map((row) => (
          <li key={row.conversationId}>
            <b>{row.kind}</b>
            <code>{row.externalId}</code>
            <small>{row.conversationId}</small>
          </li>
        ))}
      </ul>
    </section>
  )
}

/** 项目级运行时插件：安装目录、启停与显式试跑；不是每 Bot 独立安装。 */
function PluginsPanel() {
  const [plugins, setPlugins] = useState<PluginView[] | null>(null)
  const [catalog, setCatalog] = useState<PluginCatalogEntryView[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [argsText, setArgsText] = useState('{\n  "question": "怎么退货？"\n}')
  const [result, setResult] = useState<PluginInvokeResult | null>(null)
  const [runningKey, setRunningKey] = useState<string | null>(null)

  const reload = useCallback(async () => {
    try {
      const [nextPlugins, nextCatalog] = await Promise.all([listPlugins(), listPluginCatalog()])
      setPlugins(nextPlugins)
      setCatalog(nextCatalog)
      setError(null)
    } catch (cause) {
      setError('读取插件失败：' + errorMessage(cause))
    }
  }, [])

  useEffect(() => {
    void reload()
  }, [reload])

  const mutate = useCallback(
    async (action: () => Promise<unknown>) => {
      setBusy(true)
      try {
        await action()
        await reload()
        setError(null)
      } catch (cause) {
        setError(errorMessage(cause))
      } finally {
        setBusy(false)
      }
    },
    [reload],
  )

  const invoke = useCallback(async (pluginId: string, toolId: string) => {
    let args: Record<string, unknown>
    try {
      const parsed: unknown = JSON.parse(argsText)
      if (parsed === null || typeof parsed !== 'object' || Array.isArray(parsed)) {
        throw new Error('参数必须是 JSON 对象')
      }
      args = parsed as Record<string, unknown>
    } catch (cause) {
      setError('参数不是合法 JSON 对象：' + errorMessage(cause))
      return
    }
    setRunningKey(`${pluginId}.${toolId}`)
    try {
      setResult(await invokePluginTool(pluginId, toolId, args))
      setError(null)
    } catch (cause) {
      setResult(null)
      setError('试跑失败：' + errorMessage(cause))
    } finally {
      setRunningKey(null)
    }
  }, [argsText])

  if (error !== null && plugins === null) {
    return (
      <div className="bd-card bd-card--center">
        <p>{error}</p>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => void reload()}>
          重试
        </button>
      </div>
    )
  }
  if (plugins === null) {
    return <div className="bd-card bd-card--center">正在读取插件…</div>
  }

  return (
    <div className="bd-detail-overview">
      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>已安装插件</h2>
            <p>项目级 `.hbot/plugins`；启用后工具会以 `plugin__&lt;插件&gt;__&lt;工具&gt;` 进 Agent 工具表，仍走审批与审计。</p>
            <p>`command` / `http` 插件不需要 Node；`node` 传输是可选兼容层，要求在项目 `.hbot/agent.json` 里设置 `pluginNode`（例如 `"node"`）或设置环境变量 `HBOT_PLUGIN_NODE`，且它不是 QuickJS 沙箱。`pluginNode` 只给插件用，不会让 `run_command` 直接跑 `node -e`。</p>
          </div>
          <button type="button" className="bd-btn bd-btn--sm" disabled={busy} onClick={() => void reload()}>
            刷新
          </button>
        </header>
        {error !== null ? <p className="inline-error" role="alert">{error}</p> : null}
        {plugins.length === 0 ? (
          <p className="bd-inline-empty">项目里还没有安装插件。下面的目录可以安装声明式插件。</p>
        ) : (
          <ul className="bd-plugin-list">
            {plugins.map((plugin) => (
              <li key={plugin.id} className="bd-plugin">
                <div className="bd-plugin__head">
                  <div>
                    <b>{plugin.name || plugin.id}</b>
                    <code>{plugin.id} · v{plugin.version || '—'}</code>
                    <p>{plugin.description || '没有填写说明。'}</p>
                  </div>
                  <div className="bd-plugin__actions">
                    <span className={'bd-chip ' + (plugin.valid ? 'bd-chip--ok' : 'bd-chip--bad')}>
                      {plugin.valid ? (plugin.enabled ? '已启用' : '已停用') : '清单无效'}
                    </span>
                    {plugin.valid ? (
                      <button
                        type="button"
                        className="bd-btn bd-btn--sm"
                        disabled={busy}
                        onClick={() => void mutate(() => setPluginEnabled(plugin.id, !plugin.enabled))}
                      >
                        {plugin.enabled ? '停用' : '启用'}
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className="bd-btn bd-btn--sm bd-btn--danger"
                      disabled={busy}
                      onClick={() => void mutate(() => uninstallPlugin(plugin.id))}
                    >
                      卸载
                    </button>
                  </div>
                </div>
                {plugin.error !== null ? <p className="inline-error">{plugin.error}</p> : null}
                {plugin.valid && plugin.tools.length > 0 ? (
                  <table className="bd-plugin-tools">
                    <thead>
                      <tr><th>工具</th><th>风险</th><th>传输</th><th>超时</th><th /></tr>
                    </thead>
                    <tbody>
                      {plugin.tools.map((tool) => (
                        <tr key={tool.id}>
                          <td><b>{tool.label || tool.id}</b><small>{tool.id}</small></td>
                          <td>{tool.risk}</td>
                          <td>{tool.transport}</td>
                          <td>{tool.timeoutMs} ms</td>
                          <td>
                            <button
                              type="button"
                              className="bd-btn bd-btn--sm"
                              disabled={runningKey !== null}
                              onClick={() => void invoke(plugin.id, tool.id)}
                            >
                              {runningKey === `${plugin.id}.${tool.id}` ? '试跑中…' : '试跑'}
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                ) : plugin.valid ? (
                  <p className="bd-note">清单没有工具；只声明权限不会做任何事。</p>
                ) : null}
              </li>
            ))}
          </ul>
        )}
        <label className="bd-field">
          <span>试跑参数（JSON 对象）</span>
          <textarea value={argsText} rows={4} onChange={(event) => setArgsText(event.target.value)} />
        </label>
        {result !== null ? (
          <div className="bd-plugin-result">
            <p>
              <b>{result.pluginId}.{result.toolId}</b> · {result.ok ? '成功' : '失败'} · {result.durationMs} ms
            </p>
            <pre>{result.output}</pre>
          </div>
        ) : null}
      </section>

      <section className="bd-card">
        <header className="bd-card__head">
          <div>
            <h2>可安装目录</h2>
            <p>来自项目内 `.hbot/plugin-catalog`；安装只拷常规文件，不跟随符号链接，不加载任意 JS。</p>
          </div>
        </header>
        {catalog.length === 0 ? (
          <p className="bd-inline-empty">目录里没有插件。把插件目录放进 `.hbot/plugin-catalog/&lt;id&gt;/` 后刷新。</p>
        ) : (
          <ul className="bd-plugin-list">
            {catalog.map((entry) => (
              <li key={entry.id} className="bd-plugin">
                <div className="bd-plugin__head">
                  <div>
                    <b>{entry.name || entry.id}</b>
                    <code>{entry.id} · v{entry.version || '—'}</code>
                    <p>{entry.description || '没有填写说明。'}</p>
                  </div>
                  {entry.installed ? (
                    <span className="bd-chip bd-chip--ok">已安装</span>
                  ) : (
                    <button
                      type="button"
                      className="bd-btn bd-btn--sm bd-btn--primary"
                      disabled={busy || entry.error !== null}
                      onClick={() => void mutate(() => installPlugin(entry.id))}
                    >
                      安装
                    </button>
                  )}
                </div>
                {entry.error !== null ? <p className="inline-error">{entry.error}</p> : null}
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
}

/**
 * Bot 详情试聊：按每 Bot 的 profile 人设 / systemPrompt 调宿主模型。
 *
 * 清楚写明边界：这不是平台消息链路，不带工具、不写文件、不落会话库；历史只在
 * 这个页签里，刷新即清空（要长期对话去 Agent 面板）。
 */
function ChatPanel({ botId }: { botId: string }) {
  type Turn = { role: 'user' | 'assistant'; content: string; meta?: string }
  const [turns, setTurns] = useState<Turn[]>([])
  const [input, setInput] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  async function send(): Promise<void> {
    const text = input.trim()
    if (text === '' || busy) return
    if (turns.filter((turn) => turn.role === 'user').length >= 50) {
      setError('一次最多 50 条用户消息；先清空再继续。')
      return
    }
    const next: Turn[] = [...turns, { role: 'user', content: text }]
    setTurns(next)
    setInput('')
    setError(null)
    setBusy(true)
    try {
      const reply = await chatBot(
        botId,
        next.map((turn) => ({ role: turn.role, content: turn.content })),
      )
      setTurns([
        ...next,
        {
          role: 'assistant',
          content: reply.text,
          meta: `${reply.model} · 输入 ${reply.promptTokens} / 输出 ${reply.completionTokens} tokens`,
        },
      ])
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="bd-card bd-chat-card">
      <header className="bd-card__head">
        <div>
          <h2>和这个 Bot 对话</h2>
          <p>按 `bots.json` 的 profile 人设与 systemPrompt 调宿主模型；不接工具、不写项目文件、不落会话库。</p>
        </div>
        <button
          type="button"
          className="bd-btn bd-btn--sm"
          disabled={busy || turns.length === 0}
          onClick={() => {
            setTurns([])
            setError(null)
          }}
        >
          清空
        </button>
      </header>
      <>
        <div className="bd-chat-log" role="log" aria-label="Bot 试聊记录">
          {turns.length === 0 ? (
            <p className="bd-inline-empty">还没有消息。发一句试试；人设来自配置页签里保存的 profile。</p>
          ) : (
            turns.map((turn, index) => (
              <div key={`${turn.role}-${index}`} className={'bd-chat-turn bd-chat-turn--' + turn.role}>
                <span className="bd-chat-role">{turn.role === 'user' ? '你' : 'Bot'}</span>
                <p>{turn.content}</p>
                {turn.meta ? <small>{turn.meta}</small> : null}
              </div>
            ))
          )}
          {busy ? <p className="bd-note">正在等模型回复…</p> : null}
        </div>
        {error !== null ? <p className="inline-error" role="alert">{error}</p> : null}
        <div className="bd-chat-compose">
          <textarea
            rows={3}
            value={input}
            placeholder="问它一句；Enter 发送，Shift+Enter 换行"
            onChange={(event) => setInput(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && !event.shiftKey) {
                event.preventDefault()
                void send()
              }
            }}
          />
          <button type="button" className="bd-btn bd-btn--primary" disabled={busy || input.trim() === ''} onClick={() => void send()}>
            {busy ? '发送中…' : '发送'}
          </button>
        </div>
      </>
    </section>
  )
}

function linesOf(values: string[]): string {
  return values.join('\n')
}

function splitNames(text: string): string[] {
  return text
    .split(/[\n,，]/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

/** 每 Bot 配置编辑器：人设 / 系统提示 / 模型 / 知识 / 工具策略，写回 bots.json。 */
function BotConfig({
  profile,
  onSaved,
  onDeleted,
}: {
  profile: BotProfileView
  onSaved: (view: BotProfileView) => void
  onDeleted: () => void
}) {
  const refresh = useRunStore((state) => state.refresh)
  const initial = profile.profile ?? EMPTY_PROFILE
  const [name, setName] = useState(profile.name)
  const [personaName, setPersonaName] = useState(initial.persona?.name ?? profile.persona?.name ?? '')
  const [personaTitle, setPersonaTitle] = useState(initial.persona?.title ?? profile.persona?.title ?? '')
  const [summary, setSummary] = useState(initial.persona?.summary ?? profile.persona?.summary ?? '')
  const [systemPrompt, setSystemPrompt] = useState(initial.systemPrompt)
  const [provider, setProvider] = useState(initial.model.provider ?? '')
  const [model, setModel] = useState(initial.model.model ?? '')
  const [baseUrl, setBaseUrl] = useState(initial.model.baseUrl ?? '')
  const [account, setAccount] = useState(profile.connection?.account ?? '')
  const [port, setPort] = useState(
    profile.connection?.port === null || profile.connection?.port === undefined
      ? ''
      : String(profile.connection.port),
  )
  const [groups, setGroups] = useState(linesOf(profile.connection?.groups ?? []))
  const [connectionUrl, setConnectionUrl] = useState(profile.connection?.url ?? '')
  const [connectionAppId, setConnectionAppId] = useState(profile.connection?.appId ?? '')
  const [connectionAgentId, setConnectionAgentId] = useState(profile.connection?.agentId ?? '')
  const [connectionApiBase, setConnectionApiBase] = useState(profile.connection?.apiBase ?? '')
  const [connectionSecrets, setConnectionSecrets] = useState({
    token: '',
    clientSecret: '',
    encryptKey: '',
  })
  const [connectionFields, setConnectionFields] = useState<string[]>(
    [...(FALLBACK_PLATFORM_FIELDS[profile.platform] ?? [])],
  )
  useEffect(() => {
    let active = true
    void getPlatformCatalog()
      .then((entries) => {
        const entry = entries.find((item) => item.id === profile.platform)
        if (active && entry) setConnectionFields(entry.connectionFields)
      })
      .catch(() => {
        // 目录读不到就保留旧平台回退；未知平台不画凭证输入框，避免写错键。
      })
    return () => {
      active = false
    }
  }, [profile.platform])
  const [autostartBusy, setAutostartBusy] = useState(false)
  const [autostartError, setAutostartError] = useState<string | null>(null)
  const [apiKey, setApiKey] = useState('')
  const [secretNote, setSecretNote] = useState<string | null>(null)
  const [probe, setProbe] = useState<string | null>(null)
  const [temperature, setTemperature] = useState(
    initial.model.temperature === null || initial.model.temperature === undefined
      ? ''
      : String(initial.model.temperature),
  )
  const [knowledge, setKnowledge] = useState(
    initial.knowledge.map((item) => `${item.id}|${item.path}|${item.description}`).join('\n'),
  )
  const [tools, setTools] = useState(linesOf(initial.tools))
  const [allow, setAllow] = useState(linesOf(initial.permissions.allow))
  const [deny, setDeny] = useState(linesOf(initial.permissions.deny))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [note, setNote] = useState<string | null>(null)
  const [knowledgeQuery, setKnowledgeQuery] = useState('')
  const [knowledgeResult, setKnowledgeResult] = useState<KnowledgeSearchResult | null>(null)
  const [knowledgeError, setKnowledgeError] = useState<string | null>(null)
  const [knowledgeBusy, setKnowledgeBusy] = useState(false)

  const probeKnowledge = (): void => {
    if (knowledgeQuery.trim().length === 0) {
      setKnowledgeError('先写一个问题：检索只按关键词匹配，不生成答案')
      return
    }
    setKnowledgeBusy(true)
    setKnowledgeError(null)
    void searchKnowledge(profile.botId, knowledgeQuery, 5)
      .then(setKnowledgeResult)
      .catch((reason: unknown) => setKnowledgeError(errorMessage(reason)))
      .finally(() => setKnowledgeBusy(false))
  }

  const secretField = (key: string): boolean =>
    key === 'token' || key === 'clientSecret' || key === 'encryptKey'
  const editableValue = (key: string): string | null => {
    switch (key) {
      case 'url':
        return connectionUrl
      case 'appId':
        return connectionAppId
      case 'agentId':
        return connectionAgentId
      case 'apiBase':
        return connectionApiBase
      case 'port':
        return port
      default:
        return null
    }
  }
  const setEditableValue = (key: string, value: string): void => {
    if (key === 'url') setConnectionUrl(value)
    else if (key === 'appId') setConnectionAppId(value)
    else if (key === 'agentId') setConnectionAgentId(value)
    else if (key === 'apiBase') setConnectionApiBase(value)
    else if (key === 'port') setPort(value)
  }

  const save = async () => {
    if (name.trim().length === 0) {
      setError('名称不能为空')
      return
    }
    const parsedTemperature = temperature.trim().length === 0 ? null : Number(temperature)
    if (parsedTemperature !== null && (!Number.isFinite(parsedTemperature) || parsedTemperature < 0 || parsedTemperature > 2)) {
      setError('temperature 必须在 0..2 之间')
      return
    }
    const refs = knowledge
      .split('\n')
      .map((line) => line.trim())
      .filter((line) => line.length > 0)
      .map((line) => {
        const [id, path, ...rest] = line.split('|').map((part) => part.trim())
        return { id: id ?? '', path: path ?? '', description: rest.join('|') }
      })
    if (refs.some((item) => item.id.length === 0 || item.path.length === 0)) {
      setError('知识源每行格式：id|项目内相对路径|说明（后两项可空说明）')
      return
    }
    const parsedPort = port.trim().length === 0 ? null : Number(port)
    if (parsedPort !== null && (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535)) {
      setError('端口必须是 1..=65535 的整数，留空表示不设')
      return
    }
    const next: BotProfileConfig = {
      persona:
        personaName.trim().length === 0 && personaTitle.trim().length === 0 && summary.trim().length === 0
          ? null
          : {
              name: personaName.trim(),
              title: personaTitle.trim(),
              summary: summary.trim(),
              boundaries: profile.persona?.boundaries ?? [],
              channels: profile.persona?.channels ?? [],
              tags: profile.persona?.tags ?? [],
              source: profile.persona?.source ?? null,
            },
      systemPrompt,
      model: {
        provider: provider.trim() || null,
        model: model.trim() || null,
        temperature: parsedTemperature,
        baseUrl: baseUrl.trim() || null,
      },
      knowledge: refs,
      tools: splitNames(tools),
      permissions: { allow: splitNames(allow), deny: splitNames(deny) },
    }
    setBusy(true)
    setError(null)
    setNote(null)
    try {
      const view = await updateBot({
        botId: profile.botId,
        name: name.trim(),
        profile: next,
        connection: {
          account: account.trim(),
          port: parsedPort,
          groups: splitNames(groups),
          url: connectionFields.includes('url') ? connectionUrl.trim() : undefined,
          appId: connectionFields.includes('appId') ? connectionAppId.trim() : undefined,
          agentId: connectionFields.includes('agentId') ? connectionAgentId.trim() : undefined,
          apiBase: connectionFields.includes('apiBase') ? connectionApiBase.trim() : undefined,
          token: connectionSecrets.token.trim() || undefined,
          clientSecret: connectionSecrets.clientSecret.trim() || undefined,
          encryptKey: connectionSecrets.encryptKey.trim() || undefined,
        },
        baseHash: profile.botsHash,
      })
      onSaved(view)
      setNote('已写入 bots.json')
      await refresh()
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setBusy(false)
    }
  }

  const remove = async () => {
    if (!window.confirm(`删除 Bot「${profile.name}」？这会删除 bots.json 条目与库里的登记。`)) return
    setBusy(true)
    setError(null)
    try {
      await deleteBot(profile.botId, profile.botsHash)
      await refresh()
      onDeleted()
    } catch (cause) {
      setError(errorMessage(cause))
      setBusy(false)
    }
  }

  const toggleAutostart = async () => {
    setAutostartBusy(true)
    setAutostartError(null)
    try {
      const view = await setBotAutostart(profile.botId, !profile.autostart, profile.botsHash)
      onSaved(view)
    } catch (cause) {
      setAutostartError(errorMessage(cause))
    } finally {
      setAutostartBusy(false)
    }
  }

  const saveSecret = async (clear: boolean) => {
    setBusy(true)
    setError(null)
    setSecretNote(null)
    try {
      const status = await setBotSecret(profile.botId, clear ? '' : apiKey)
      setApiKey('')
      const view = await getBotProfile(profile.botId)
      onSaved(view)
      setSecretNote(
        clear
          ? '已清除这个 Bot 的 API key；现在会回落项目 agent.json。'
          : status.present
            ? `已保存 API key（存储：${status.storage === 'dpapi' ? 'Windows DPAPI' : '本机文件'}）。正文不会再回显。`
            : '没有保存：输入为空。',
      )
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setBusy(false)
    }
  }

  const runProbe = async () => {
    setBusy(true)
    setError(null)
    setProbe(null)
    try {
      const result = await testBotModel(profile.botId)
      setProbe(
        `连通：${result.model} · ${result.source === 'bot' ? 'Bot 独立端点' : '项目 agent.json'} · ${result.latencyMs} ms · 回复「${result.reply}」`,
      )
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setBusy(false)
    }
  }

  const secretLabel = profile.apiKeyPresent
    ? `已配置（${profile.apiKeyStorage === 'dpapi' ? 'Windows DPAPI' : profile.apiKeyStorage === 'file' ? '本机明文文件' : profile.apiKeyStorage}）`
    : profile.apiKeyStorage === 'corrupt'
      ? '密钥文件损坏，无法解密'
      : '未配置'

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div>
          <h2>每 Bot 配置</h2>
          <p>
            写在项目 <code>bots.json</code> 的 <code>profile</code> 块；不写 <code>hbot.json</code>，
            也不把密钥回显到界面。
          </p>
        </div>
        {profile.profileError ? <span className="bd-chip bd-chip--bad">配置读不了</span> : null}
      </header>
      {profile.profileError ? <p className="inline-error">{profile.profileError}</p> : null}
      <div className="bd-form-grid bd-form-grid--wide">
        <label>
          <span>展示名</span>
          <input value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label>
          <span>人设名</span>
          <input value={personaName} onChange={(event) => setPersonaName(event.target.value)} />
        </label>
        <label>
          <span>职位</span>
          <input value={personaTitle} onChange={(event) => setPersonaTitle(event.target.value)} />
        </label>
        <label>
          <span>Provider（空 = 跟随宿主）</span>
          <input value={provider} onChange={(event) => setProvider(event.target.value)} placeholder="openai / anthropic / …" />
        </label>
        <label>
          <span>模型（空 = 跟随宿主）</span>
          <input value={model} onChange={(event) => setModel(event.target.value)} placeholder="空 = 跟随宿主，例如 doubao" />
        </label>
        <label>
          <span>Base URL（空 = 跟随宿主）</span>
          <input
            value={baseUrl}
            onChange={(event) => setBaseUrl(event.target.value)}
            placeholder="https://api.example.com/v1"
          />
        </label>
        <label>
          <span>Temperature（0–2，空 = 跟随宿主）</span>
          <input value={temperature} onChange={(event) => setTemperature(event.target.value)} />
        </label>
      </div>
      <div className="bd-secret-box">
        <div className="bd-secret-box__head">
          <div>
            <strong>模型 API Key</strong>
            <small>
              当前：{secretLabel}。只写不读：保存后界面只显示状态，正文不会回显。
            </small>
          </div>
          <span className="bd-chip">{baseUrl.trim() && profile.apiKeyPresent ? '独立端点生效' : '跟随项目配置'}</span>
        </div>
        {baseUrl.trim() && !profile.apiKeyPresent ? (
          <p className="bd-note">
            只有端点、没有这个 Bot 自己的 key：运行时会回落项目 <code>agent.json</code>，
            不会把项目 key 发到这个端点。
          </p>
        ) : null}
        <div className="bd-secret-box__row">
          <input
            type="password"
            value={apiKey}
            onChange={(event) => setApiKey(event.target.value)}
            placeholder="粘贴 API key（保存后清空输入）"
            aria-label="Bot API Key"
            autoComplete="off"
          />
          <button
            type="button"
            className="bd-btn bd-btn--sm bd-btn--primary"
            onClick={() => void saveSecret(false)}
            disabled={busy || apiKey.trim().length === 0}
          >
            保存密钥
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            onClick={() => void saveSecret(true)}
            disabled={busy || !profile.apiKeyPresent}
          >
            清除
          </button>
          <button type="button" className="bd-btn bd-btn--sm" onClick={() => void runProbe()} disabled={busy}>
            测试连接
          </button>
        </div>
        {secretNote ? <p className="bd-form-success">{secretNote}</p> : null}
        {probe ? <p className="bd-form-success">{probe}</p> : null}
        <p className="bd-note">
          密钥只在本机有效，项目移动后会失效；Windows 用 DPAPI，其它平台以本机文件存储并如实标注。
        </p>
      </div>
      <div className="bd-connection-box">
        <div className="bd-secret-box__head">
          <div>
            <strong>接入元数据</strong>
            <small>
              账号 / 端口 / 分组写进 <code>bots.json</code>；回调类平台（webhook / 飞书 /
              企业微信）用端口监听，其余平台只登记。密钥留空表示保持原值。
            </small>
          </div>
          <span className="bd-chip">{profile.autostart ? '随项目自动启动' : '手动启动'}</span>
        </div>
        <div className="bd-form-grid bd-form-grid--wide">
          {connectionFields
            .filter((key) => !secretField(key) && !['account', 'groups', 'port'].includes(key))
            .map((key) => {
              const meta = CONNECTION_FIELD_META[key]
              const value = editableValue(key)
              if (!meta || value === null) return null
              return (
                <label key={key}>
                  <span>{meta.label}</span>
                  <input
                    value={value}
                    onChange={(event) => setEditableValue(key, event.target.value)}
                    placeholder={meta.placeholder}
                  />
                </label>
              )
            })}
          {connectionFields
            .filter((key) => secretField(key))
            .map((key) => {
              const meta = CONNECTION_FIELD_META[key]
              const secretKey = key as 'token' | 'clientSecret' | 'encryptKey'
              return (
                <label key={key}>
                  <span>{meta?.label ?? key}（留空不改）</span>
                  <input
                    type="password"
                    value={connectionSecrets[secretKey]}
                    onChange={(event) =>
                      setConnectionSecrets((current) => ({
                        ...current,
                        [secretKey]: event.target.value,
                      }))
                    }
                    placeholder="只写不读；留空保持原值"
                  />
                </label>
              )
            })}
          <label>
            <span>平台账号</span>
            <input value={account} onChange={(event) => setAccount(event.target.value)} placeholder="例如 10001" />
          </label>
          <label>
            <span>端口（1–65535，空 = 不设）</span>
            <input value={port} onChange={(event) => setPort(event.target.value)} placeholder="例如 3001" inputMode="numeric" />
          </label>
          <label>
            <span>分组 / 群号（每行一个）</span>
            <textarea rows={2} value={groups} onChange={(event) => setGroups(event.target.value)} />
          </label>
        </div>
        <div className="bd-form-actions">
          <span className="bd-note">
            {profile.connection?.appId ? `AppID：${profile.connection.appId}` : 'AppID 未设置'}
            {profile.connection?.selfId === null || profile.connection?.selfId === undefined
              ? ''
              : ` · selfId：${profile.connection.selfId}`}
          </span>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            onClick={() => void toggleAutostart()}
            disabled={autostartBusy}
          >
            {autostartBusy ? '写入中…' : profile.autostart ? '关闭自动启动' : '随项目自动启动'}
          </button>
        </div>
        {autostartError !== null ? <p className="bd-form-error">{autostartError}</p> : null}
      </div>
      <div className="bd-form-stack">
        <label>
          <span>人设简介</span>
          <textarea rows={2} value={summary} onChange={(event) => setSummary(event.target.value)} />
        </label>
        <label>
          <span>系统提示词</span>
          <textarea rows={4} value={systemPrompt} onChange={(event) => setSystemPrompt(event.target.value)} />
        </label>
        <label>
          <span>知识源（每行 id|项目内相对路径|说明）</span>
          <textarea rows={3} value={knowledge} onChange={(event) => setKnowledge(event.target.value)} placeholder="faq|docs/faq.md|常见问题" />
        </label>
        <div className="bd-knowledge-test">
          <div className="bd-knowledge-test__row">
            <input
              value={knowledgeQuery}
              onChange={(event) => setKnowledgeQuery(event.target.value)}
              placeholder="用已保存的知识源检索，例如：退款多久到账"
              aria-label="知识检索查询"
            />
            <button type="button" className="bd-btn bd-btn--sm" onClick={probeKnowledge} disabled={knowledgeBusy}>
              {knowledgeBusy ? '检索中…' : '试检索'}
            </button>
          </div>
          {knowledgeError !== null ? <p className="bd-form-error">{knowledgeError}</p> : null}
          {knowledgeResult === null ? null : (
            <div className="bd-knowledge-test__result">
              <small>
                读取 {knowledgeResult.sources.filter((item) => item.exists).length}/{knowledgeResult.sources.length} 个源 ·
                扫描 {knowledgeResult.scannedChunks} 段 · 命中 {knowledgeResult.hits.length}
              </small>
              {knowledgeResult.sources
                .filter((item) => item.error !== null)
                .map((item) => (
                  <code key={item.id}>{item.path}：{item.error}</code>
                ))}
              {knowledgeResult.hits.length === 0 ? (
                <p className="bd-inline-empty">没有命中。知识源要先保存配置再检索。</p>
              ) : (
                <ul>
                  {knowledgeResult.hits.map((hit) => (
                    <li key={`${hit.path}-${hit.score}-${hit.snippet.slice(0, 10)}`}>
                      <code>{hit.path}</code>
                      <span>{hit.snippet}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </div>
        <label>
          <span>工具（每行一个）</span>
          <textarea rows={2} value={tools} onChange={(event) => setTools(event.target.value)} />
        </label>
        <label>
          <span>允许工具（每行一个；空 = 不额外限制）</span>
          <textarea rows={2} value={allow} onChange={(event) => setAllow(event.target.value)} />
        </label>
        <label>
          <span>拒绝工具（优先级高于允许）</span>
          <textarea rows={2} value={deny} onChange={(event) => setDeny(event.target.value)} />
        </label>
      </div>
      {error ? <p className="bd-form-error">{error}</p> : null}
      {note ? <p className="bd-form-success">{note}</p> : null}
      <div className="bd-form-actions">
        <button type="button" className="bd-btn bd-btn--danger" onClick={() => void remove()} disabled={busy}>
          删除这个 Bot
        </button>
        <button type="button" className="bd-btn bd-btn--primary" onClick={() => void save()} disabled={busy}>
          {busy ? '写入中…' : '保存配置'}
        </button>
      </div>
    </section>
  )
}

export function BotDetail({ bot, onBack }: { bot: BotSummary; onBack: () => void }) {
  const runtime = useRunStore((state) => state.runtimes[bot.botId])
  const busy = useRunStore((state) => state.busy)
  const selectBot = useRunStore((state) => state.selectBot)
  const start = useRunStore((state) => state.start)
  const stop = useRunStore((state) => state.stop)
  const [tab, setTab] = useState<DetailTab>('overview')
  const [profile, setProfile] = useState<BotProfileView | null>(null)
  const [profileError, setProfileError] = useState<string | null>(null)
  const action = primaryAction(bot.status)
  const running = isRunning(bot.status)

  // 资料读模型：人设来自当前项目 hbot.json；清单读不了时显示 manifestError，不猜默认值。
  useEffect(() => {
    let active = true
    setProfile(null)
    setProfileError(null)
    void getBotProfile(bot.botId)
      .then((view) => {
        if (active) setProfile(view)
      })
      .catch((error: unknown) => {
        if (active) setProfileError(errorMessage(error))
      })
    return () => {
      active = false
    }
  }, [bot.botId])

  // 进详情即切换当前 bot：日志、作业、等待都依赖这一个选中项。
  useEffect(() => {
    selectBot(bot.botId)
  }, [bot.botId, selectBot])

  function toggle(): void {
    selectBot(bot.botId)
    if (running) void stop()
    else if (bot.status === 'stopped') void start()
  }

  return (
    <div className="bd-page bd-page--detail">
      <div className="bd-page__head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="bot" size={13} />
            BOT DETAIL
          </span>
          <h1 className="bd-title">{bot.name}</h1>
          <p className="bd-sub">
            <span className={statusDotClass(bot.status)} aria-hidden="true" />
            {BOT_STATUS_LABEL[bot.status]} · {platformLabel(bot.platform)} · {bot.botId}
          </p>
        </div>
        <div className="bd-page__actions">
          <button type="button" className="bd-btn" onClick={onBack}>
            <BotDeckIcon name="arrow" size={14} />
            返回列表
          </button>
          <button
            type="button"
            className={'bd-btn' + (running ? '' : ' bd-btn--primary')}
            disabled={busy || action.disabled}
            onClick={toggle}
          >
            <BotDeckIcon name={running ? 'panel' : 'play'} size={14} />
            {action.label}
          </button>
        </div>
      </div>

      <div className="bd-filters" role="tablist" aria-label="Bot 详情页签">
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            aria-selected={tab === item.id}
            data-active={tab === item.id}
            onClick={() => setTab(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>

      {tab === 'overview' ? (
        <div className="bd-detail-overview">
          <section className="bd-card">
            <header className="bd-card__head">
              <div>
                <h2>人设与项目</h2>
                <p>来自 bot_profile；人设优先每 Bot 的 bots.json profile，旧项目回落到 hbot.json 的项目级 persona。</p>
              </div>
              {profile?.manifestError ? <span className="bd-chip bd-chip--bad">清单读不了</span> : null}
            </header>
            {profileError !== null ? (
              <p className="inline-error" role="alert">{profileError}</p>
            ) : profile === null ? (
              <p className="bd-inline-empty">正在读取资料…</p>
            ) : profile.manifestError !== null ? (
              <p className="inline-error" role="alert">{profile.manifestError}</p>
            ) : profile.persona === null ? (
              <p className="bd-inline-empty">这份 hbot.json 没有 persona。可以在开发 → 角色库选一个角色写回。</p>
            ) : (
              <>
                <dl className="bd-detail-metrics">
                  <div><dt>人设</dt><dd>{profile.persona.name}</dd></div>
                  <div><dt>职位</dt><dd>{profile.persona.title || '—'}</dd></div>
                  <div><dt>人设来源</dt><dd>{profile.personaSource === 'bots' ? '每 Bot 配置' : profile.personaSource === 'project' ? '项目级兼容' : '—'}</dd></div>
                  <div><dt>项目</dt><dd>{profile.projectName ?? '—'}</dd></div>
                  <div><dt>入口</dt><dd>{profile.entry ?? '—'}</dd></div>
                </dl>
                <p className="bd-note">{profile.persona.summary || '没有填写简介。'}</p>
                {profile.persona.boundaries.length > 0 ? (
                  <p className="bd-note">边界：{profile.persona.boundaries.join('；')}</p>
                ) : null}
                <p className="bd-note">已声明能力 {profile.capabilities.length} 项 · 清单哈希 {profile.manifestHash ?? '—'}</p>
              </>
            )}
          </section>

          <section className="bd-card">
            <header className="bd-card__head">
              <div>
                <h2>运行摘要</h2>
                <p>来自 `bot_runtime`；未运行时指标为 `—`，不填零。</p>
              </div>
              <span className={'bd-chip bd-chip--' + statusTone(bot.status)}>
                {runtime ? (runtime.degraded ? '已降级' : '正常') : '未运行'}
              </span>
            </header>
            <dl className="bd-detail-metrics">
              <div><dt>运行时长</dt><dd>{formatDuration(runtime?.uptimeSec)}</dd></div>
              <div><dt>宿主 PID</dt><dd>{metric(runtime?.hostPid)}</dd></div>
              <div><dt>隔离内存</dt><dd>{formatBytesOrDash(runtime?.isolateMemoryBytes)}</dd></div>
              <div>
                <dt>平均 CPU</dt>
                <dd>{runtime?.cpuPercent == null ? '—' : `${runtime.cpuPercent.toFixed(1)}%`}</dd>
              </div>
              <div><dt>isolate 数</dt><dd>{metric(runtime?.isolateCount)}</dd></div>
              <div><dt>队列深度</dt><dd>{metric(runtime?.queueDepth)}</dd></div>
              <div><dt>启动步数</dt><dd>{runtime ? String(runtime.startupSteps.length) : '—'}</dd></div>
              <div><dt>连续失败</dt><dd>{metric(runtime?.consecutiveFailures)}</dd></div>
              <div><dt>恢复待发</dt><dd>{metric(runtime?.restoredOutbound)}</dd></div>
              <div><dt>降级</dt><dd>{runtime ? (runtime.degraded ? '是' : '否') : '—'}</dd></div>
              <div><dt>outbox 已发</dt><dd>{metric(runtime?.outboxSent)}</dd></div>
              <div><dt>outbox 重试</dt><dd>{metric(runtime?.outboxRetried)}</dd></div>
              <div><dt>outbox 失败</dt><dd>{metric(runtime?.outboxFailed)}</dd></div>
            </dl>
            <p className="bd-note">
              启动于 {runtime?.startedAt ? formatTime(runtime.startedAt) : '—'} · 更新于 {formatTime(bot.updatedAt)}
              {runtime?.hostPid !== null && runtime?.hostPid !== undefined
                ? ` · 与宿主同进程（PID ${runtime.hostPid}），不是每 Bot 独立进程；CPU 按 isolate 线程拆，平均自启动起算（含启动 / 模块求值）`
                : ''}
            </p>
          </section>

          <section className="bd-card">
            <header className="bd-card__head">
              <div>
                <h2>启动步骤</h2>
                <p>supervisor 的真实阶段；没有 runtime 时列表为空。</p>
              </div>
            </header>
            {runtime && runtime.startupSteps.length > 0 ? (
              <ol className="bd-startup-steps">
                {runtime.startupSteps.map((step, index) => (
                  <li key={`${step}-${index}`}>{step}</li>
                ))}
              </ol>
            ) : (
              <p className="bd-inline-empty">启动 Bot 后，核心会在这里回报启动阶段。</p>
            )}
          </section>
        </div>
      ) : null}

      {tab === 'config' ? (
        profile === null ? (
          <div className="bd-card bd-card--center">正在读取配置…</div>
        ) : (
          <BotConfig
            key={profile.botId}
            profile={profile}
            onSaved={(view) => setProfile(view)}
            onDeleted={onBack}
          />
        )
      ) : null}

      {tab === 'chat' ? <ChatPanel botId={bot.botId} /> : null}

      {tab === 'plugins' ? <PluginsPanel /> : null}

      {tab === 'capabilities' ? (
        <section className="bd-card bd-card--embed">
          <p className="bd-note">`hbot.json` 是项目级清单，多个 Bot 共享；不是这一台的独立配置。</p>
          <CapabilitiesView />
        </section>
      ) : null}

      {tab === 'board' ? (
        <section className="bd-card bd-card--embed">
          <JobsBoardView />
        </section>
      ) : null}

      {tab === 'conversations' ? <BotConversations botId={bot.botId} /> : null}

      {tab === 'logs' ? (
        <section className="bd-card bd-card--logs">
          <RunLog />
        </section>
      ) : null}
    </div>
  )
}
