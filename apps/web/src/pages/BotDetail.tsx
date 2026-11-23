import { useEffect, useState } from 'react'
import { AreaChart } from '../components/Sparkline'
import { Icon } from '../components/Icon'
import { AdapterActionPanel } from '../components/AdapterActionPanel'
import { BotProfileEditor } from '../components/BotProfileEditor'
import { BotChatPanel } from '../components/BotChatPanel'
import { BotPluginsPanel } from '../components/BotPluginsPanel'
import { defaultBotProfile, normalizeProfileDraft, profileCompleteness, profileIssues } from '../botProfiles'
import { platformMeta } from '../data'
import { BOT_STATUS_TEXT, LOG_LEVELS, LOG_LEVEL_TEXT } from '../labels'
import { ADAPTER_STATE_TEXT } from '../platformCapabilities'
import { useStore } from '../store'
import type { AdapterControlAction, BotProfile, LogEntry } from '../types'

type Tab = 'run' | 'config' | 'chat' | 'plugins' | 'logs'

export function BotDetail() {
  const bots = useStore((s) => s.bots)
  const botView = useStore((s) => s.botView)
  const logs = useStore((s) => s.logs)
  const live = useStore((s) => s.live)
  const projects = useStore((s) => s.studioProjects)
  const openBot = useStore((s) => s.openBot)
  const closeBot = useStore((s) => s.closeBot)
  const toggleBot = useStore((s) => s.toggleBot)
  const restartBot = useStore((s) => s.restartBot)
  const crashBot = useStore((s) => s.crashBot)
  const updateBot = useStore((s) => s.updateBot)
  const deleteBot = useStore((s) => s.deleteBot)
  const notify = useStore((s) => s.notify)
  const adapters = useStore((s) => s.adapters)
  const controlAdapter = useStore((s) => s.controlAdapter)

  const [tab, setTab] = useState<Tab>('run')
  const [level, setLevel] = useState<(typeof LOG_LEVELS)[number]>('all')
  const [logQuery, setLogQuery] = useState('')
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [saving, setSaving] = useState(false)
  const [form, setForm] = useState({
    name: '',
    account: '',
    role: '',
    description: '',
    tags: '',
    projectId: '',
    groups: 0,
    port: 0,
    autoStart: true,
  })
  const [profile, setProfile] = useState<BotProfile | undefined>()
  const [adapterBusy, setAdapterBusy] = useState<AdapterControlAction | null>(null)

  const bot = bots.find((b) => b.id === botView)
  const adapter = adapters.find((a) => a.botId === botView)

  useEffect(() => {
    if (!bot) return
    setForm({
      name: bot.name,
      account: bot.account,
      role: bot.role ?? '',
      description: bot.description ?? '',
      tags: (bot.tags ?? []).join('、'),
      projectId: bot.projectId ?? '',
      groups: bot.groups,
      port: bot.port,
      autoStart: bot.autoStart !== false,
    })
    setProfile(bot.profile || defaultBotProfile(bot.platform, { name: bot.name, role: bot.role || '' }))
    setConfirmDelete(false)
    setTab('run')
  }, [bot?.id])

  if (!bot) return null

  const meta = platformMeta[bot.platform]
  const busy = bot.status === 'starting' || bot.status === 'stopping'
  const running = bot.status !== 'offline' && bot.status !== 'stopping'
  const botLogs = logs.filter((l) => {
    const q = logQuery.trim().toLowerCase()
    return l.bot === bot.id && (level === 'all' || l.level === level) && (!q || l.text.toLowerCase().includes(q))
  })
  const trend = bot.trend.length ? bot.trend : new Array(18).fill(0)

  const save = async (alsoRestart: boolean) => {
    if (!profile) return
    const finalProfile = normalizeProfileDraft(profile, bot.platform, { name: form.name, role: form.role })
    setSaving(true)
    const ok = await updateBot(bot.id, {
      name: form.name,
      account: form.account,
      role: form.role || finalProfile.persona.role,
      description: form.description,
      tags: form.tags
        .split(/[,，、\n]/)
        .map((x) => x.trim())
        .filter(Boolean),
      projectId: form.projectId || '',
      projectVersion: form.projectId ? projects.find((p) => p.id === form.projectId)?.version || '' : '',
      groups: Number(form.groups),
      port: Number(form.port),
      autoStart: form.autoStart,
      profile: finalProfile,
    })
    setSaving(false)
    if (!ok) return
    setProfile(finalProfile)
    if (alsoRestart && Number(form.port) === bot.port) restartBot(bot.id)
  }

  const onAdapterControl = async (action: AdapterControlAction) => {
    if (!bot) return
    setAdapterBusy(action)
    const res = await controlAdapter(bot.id, action)
    setAdapterBusy(null)
    notify(res.ok ? `适配器已${action === 'start' ? '启动' : action === 'stop' ? '停止' : '重启'}，状态以运行层刷新为准` : (res.error || '适配器操作失败'))
  }

  return (
    <div className="content-inner">
      <div className="detail-bar">
        <button className="crumb" onClick={closeBot}>
          <Icon name="chevron" size={12} />
          Bot 实例
        </button>
        <span className="crumb-sep">/</span>
        <div className="bot-switch" title="切换实例">
          <select value={bot.id} onChange={(e) => openBot(e.target.value)}>
            {bots.map((b) => (
              <option key={b.id} value={b.id}>
                {b.name} · {b.id} · :{b.port}
              </option>
            ))}
          </select>
          <Icon name="chevron" size={12} />
        </div>
        <span className="chip">{bots.length} 个实例</span>
        <div className="spacer" />
        <button className="btn btn--sm" disabled={busy} onClick={() => toggleBot(bot.id)}>
          <Icon name={running ? 'pause' : 'play'} size={12} />
          {running ? '停止' : '启动'}
        </button>
        <button className="btn btn--sm" disabled={busy} onClick={() => restartBot(bot.id)}>
          <Icon name="refresh" size={12} />
          重启
        </button>
        {live && (
          <button
            className="btn btn--sm"
            disabled={!bot.pid || busy}
            title="kill -9 当前子进程，观察自动拉起"
            onClick={() => crashBot(bot.id)}
          >
            <Icon name="terminal" size={12} />
            模拟崩溃
          </button>
        )}
      </div>

      <div className="detail-head card">
        <span className="platform-badge detail-badge" style={{ background: meta.color }}>
          {meta.short}
        </span>
        <div className="detail-identity">
          <div className="detail-name">{bot.name}</div>
          <div className="detail-sub">
            {meta.label} · {bot.account} · {bot.id}
          </div>
        </div>
        <span className="bot-status detail-status">
          <span className={`dot dot--${bot.status}`} />
          {BOT_STATUS_TEXT[bot.status]}
        </span>
        <div className="detail-chips">
          <span className="chip mono">进程 {bot.pid ?? '—'}</span>
          <span className="chip mono">:{bot.port}</span>
          <span className="chip">{bot.uptime}</span>
        </div>
      </div>

      <div className="detail-tabs">
        {(
          [
            ['run', '运行概览'],
            ['config', `启动配置${profileCompleteness(profile).score < 10 ? ` · ${profileCompleteness(profile).score}/10` : ''}`],
            ['chat', '消息试跑'],
            ['plugins', `Bot 插件${bot.manifest?.plugins?.length ? ` · ${bot.manifest.plugins.length}` : ''}`],
            ['logs', `实时日志${botLogs.length ? ` · ${botLogs.length}` : ''}`],
          ] as [Tab, string][]
        ).map(([key, label]) => (
          <button key={key} className="detail-tab" data-active={tab === key} onClick={() => setTab(key)}>
            {label}
          </button>
        ))}
      </div>

      {tab === 'run' && (
        <>
          <div className="bot-metrics detail-metrics card">
            <div className="bot-metric">
              <b className="num">{bot.pid ?? '—'}</b>
              <span>进程号</span>
            </div>
            <div className="bot-metric">
              <b className="num">:{bot.port}</b>
              <span>监听端口</span>
            </div>
            <div className="bot-metric">
              <b className="num">{bot.latency || '—'} ms</b>
              <span>心跳延迟</span>
            </div>
            <div className="bot-metric">
              <b className="num">{bot.cpu}%</b>
              <span>CPU</span>
            </div>
            <div className="bot-metric">
              <b className="num">{bot.mem} MB</b>
              <span>内存</span>
            </div>
            <div className="bot-metric">
              <b className="num">{bot.restarts} / {bot.crashes}</b>
              <span>重启 / 崩溃</span>
            </div>
          </div>

          <div className="panel card">
            <div className="panel-head">
              <div>
                <div className="panel-title">平台适配器</div>
                <div className="panel-sub">状态来自运行层真实连接；进程在线不等于平台已连接</div>
              </div>
              {adapter && (
                <span className="adapter-badge" data-state={adapter.state}>
                  <span className={`dot dot--${['connected', 'connecting', 'reconnecting', 'ready'].includes(adapter.state) ? 'online' : 'offline'}`} />
                  {ADAPTER_STATE_TEXT[adapter.state]}
                </span>
              )}
            </div>
            {!adapter ? (
              <div className="form-note" style={{ padding: 16 }}>运行层未返回该实例的适配器状态；启动运行层后自动刷新，这里不展示本地假连接。</div>
            ) : (
              <div className="kv">
                <div>
                  <span>适配器</span>
                  <b>{adapter.label || adapter.adapterId || '—'}</b>
                </div>
                <div>
                  <span>接入模式</span>
                  <b>{adapter.mode || '—'}</b>
                </div>
                {bot.platform === 'minecraft' && (
                  <div>
                    <span>接入方式</span>
                    <b className="meta-note">Mineflayer 客户端 + RCON 出站</b>
                  </div>
                )}
                <div>
                  <span>状态原因</span>
                  <b className="meta-note">{adapter.lastError?.message || adapter.reason || '—'}</b>
                </div>
                <div>
                  <span>订阅事件</span>
                  <b>{(adapter.subscribedEvents || []).length} 个</b>
                </div>
                <div>
                  <span>最近错误</span>
                  <b className="meta-note">{adapter.lastError?.message || '无'}</b>
                </div>
                <div className="adapter-actions">
                  <button
                    className="btn btn--sm"
                    disabled={adapter.implemented === false || ['connected', 'connecting', 'reconnecting'].includes(adapter.state) || adapterBusy !== null}
                    onClick={() => void onAdapterControl('start')}
                  >
                    <Icon name="play" size={12} /> 启动
                  </button>
                  <button
                    className="btn btn--sm"
                    disabled={adapter.implemented === false || ['stopped', 'not_configured', 'credentials_missing', 'not_implemented'].includes(adapter.state) || adapterBusy !== null}
                    onClick={() => void onAdapterControl('stop')}
                  >
                    <Icon name="pause" size={12} /> 停止
                  </button>
                  <button
                    className="btn btn--sm"
                    disabled={adapter.implemented === false || adapter.state === 'not_implemented' || adapterBusy !== null}
                    onClick={() => void onAdapterControl('restart')}
                  >
                    <Icon name="refresh" size={12} /> 重启
                  </button>
                </div>
                {(bot.platform === 'minecraft' || (adapter.actions || []).length > 0) && (
                  <AdapterActionPanel adapter={adapter} />
                )}
              </div>
            )}
          </div>

          <div className="detail-grid">
            <div className="panel card">
              <div className="panel-head">
                <div>
                  <div className="panel-title">进程信息</div>
                  <div className="panel-sub">这些字段都可以在 ps / 端口探测里核对</div>
                </div>
                <button
                  className="btn btn--sm"
                  onClick={() => void navigator.clipboard.writeText(bot.command ?? `node bot-worker.mjs --id ${bot.id} --port ${bot.port} --platform ${bot.platform}`).then(() => notify('启动命令已复制'))}
                >
                  <Icon name="copy" size={12} />
                  复制命令
                </button>
              </div>
              <div className="kv">
                <div>
                  <span>启动命令</span>
                  <code>{bot.command ?? `node bot-worker.mjs --id ${bot.id} --port ${bot.port} --platform ${bot.platform}`}</code>
                </div>
                <div>
                  <span>父进程</span>
                  <b className="mono">运行层 · {bot.supervisorPid ?? '—'}</b>
                </div>
                <div>
                  <span>监听地址</span>
                  <b className="mono">127.0.0.1:{bot.port}</b>
                </div>
                <div>
                  <span>运行时长</span>
                  <b>{bot.uptime}</b>
                </div>
                <div>
                  <span>自动拉起</span>
                  <b>{bot.autoStart ? '开启 · 崩溃 ≤ 8 次' : '关闭 · 仅手动启动'}</b>
                </div>
                <div>
                  <span>已处理</span>
                  <b className="num">{bot.messages.toLocaleString()} 条</b>
                </div>
              </div>
            </div>

            <div className="panel card">
              <div className="panel-head">
                <div>
                  <div className="panel-title">消息趋势</div>
                  <div className="panel-sub">最近 18 次探活窗口（2s 一次）</div>
                </div>
                <span className="chip mono">{bot.successRate}% 成功</span>
              </div>
              <AreaChart series={trend} height={168} />
              <div className="chart-foot">
                <span>
                  峰值 <b>{Math.max(...trend)} / 2s</b>
                </span>
                <span>
                  当前窗口 <b>{trend[trend.length - 1]} 条</b>
                </span>
              </div>
            </div>
          </div>

          <div className="panel card">
            <div className="panel-head">
              <div>
                <div className="panel-title">最近日志</div>
                <div className="panel-sub">这条进程的 stdout，只保留最近 50 条</div>
              </div>
              <button className="btn btn--sm" onClick={() => setTab('logs')}>
                查看全部
                <Icon name="arrow" size={12} />
              </button>
            </div>
            <div className="logs logs--compact">
              {botLogs.slice(0, 7).map((l) => (
                <div key={l.id} className="log-row">
                  <time>{l.at}</time>
                  <span className="log-level" data-level={l.level}>
                    {LOG_LEVEL_TEXT[l.level]}
                  </span>
                  <span className="log-bot">{l.bot}</span>
                  <span className="log-text">{l.text}</span>
                </div>
              ))}
              {!botLogs.length && <div className="form-note" style={{ padding: 16 }}>还没有日志，启动实例后从 stdout 收。</div>}
            </div>
          </div>
        </>
      )}

      {tab === 'config' && profile && (
        <>
          <div className="config-overview card">
            <div className="config-score">
              <div>
                <span>配置完备度</span>
                <b>
                  {profileCompleteness(profile).score}/{profileCompleteness(profile).total}
                </b>
              </div>
              <span className="profile-progress-bar">
                <i style={{ width: `${(profileCompleteness(profile).score / profileCompleteness(profile).total) * 100}%` }} />
              </span>
              <small>
                {profileIssues(profile).length
                  ? `待补：${profileIssues(profile).join('、')}`
                  : '字段已齐全；平台接入仍要真实联调后才算上线'}
              </small>
            </div>
            <div className="config-facts">
              <span>角色 <b>{profile.persona.role || form.role || '未填'}</b></span>
              <span>模型 <b>{profile.model.model}</b></span>
              <span>知识 <b>{profile.capability.knowledgeBase || '未绑定'}</b></span>
              <span>工具 <b>{profile.capability.tools.length} 个</b></span>
              <span>接入 <b>{profile.connection.mode}</b></span>
              <span>项目 <b>{projects.find((p) => p.id === form.projectId)?.name ?? '未绑定'}</b></span>
            </div>
            <div className="config-actions">
              <button className="btn" disabled={saving} onClick={() => void save(false)}>
                {saving ? '保存中…' : '保存配置'}
              </button>
              <button className="btn btn--primary" disabled={saving} onClick={() => void save(true)}>
                保存并重启
              </button>
            </div>
          </div>

          <div className="form-card card detail-form">
            <div className="panel-head">
              <div>
                <div className="panel-title">实例与启动</div>
                <div className="panel-sub">只影响进程本身：名称、账号、端口、群数、自启动；保存后写入 runtime/bots.json</div>
              </div>
              <span className="chip mono">{bot.id}</span>
            </div>

            <div className="form-grid">
              <div className="field">
                <label>实例名称</label>
                <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} />
              </div>
              <div className="field">
                <label>账号标识</label>
                <input value={form.account} onChange={(e) => setForm({ ...form, account: e.target.value })} />
              </div>
              <div className="field">
                <label>角色</label>
                <input
                  value={form.role}
                  onChange={(e) => {
                    setForm({ ...form, role: e.target.value })
                    if (profile) setProfile({ ...profile, persona: { ...profile.persona, role: e.target.value } })
                  }}
                  placeholder="例如：社群客服 / 售后顾问"
                />
              </div>
              <div className="field">
                <label>绑定工坊项目</label>
                <select value={form.projectId} onChange={(e) => setForm({ ...form, projectId: e.target.value })}>
                  <option value="">不绑定 · 独立配置</option>
                  {projects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} · v{p.version} · {p.status}
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <label>群 / 会话数</label>
                <input
                  type="number"
                  min={0}
                  max={999}
                  value={form.groups}
                  onChange={(e) => setForm({ ...form, groups: Number(e.target.value) })}
                />
                <span className="field-hint">作为 --groups 传给子进程，保存后需重启生效</span>
              </div>
              <div className="field">
                <label>监听端口</label>
                <input
                  type="number"
                  min={6101}
                  max={6199}
                  value={form.port}
                  onChange={(e) => setForm({ ...form, port: Number(e.target.value) })}
                />
                <span className="field-hint">端口变更会自动停止旧进程、按新端口重启</span>
              </div>
            </div>

            <div className="form-grid">
              <div className="field">
                <label>一句话说明</label>
                <input value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} placeholder="这个 Bot 负责什么、服务谁" />
              </div>
              <div className="field">
                <label>标签</label>
                <input value={form.tags} onChange={(e) => setForm({ ...form, tags: e.target.value })} placeholder="客服、社群、售后" />
              </div>
            </div>

            <div className="field">
              <label>启动方式</label>
              <button type="button" className="switch-row" onClick={() => setForm({ ...form, autoStart: !form.autoStart })}>
                <span className="switch" data-on={form.autoStart} />
                <span>
                  <b>{form.autoStart ? '随运行层自动启动' : '只登记，手动启动'}</b>
                  <small>运行层重启后，只拉起 autoStart 的实例</small>
                </span>
              </button>
            </div>

            <div className="cmd-preview">
              <span>启动命令预览</span>
              <code>{bot.command ?? `node bot-worker.mjs --id ${bot.id} --port ${form.port} --platform ${bot.platform}`}</code>
              <small>平台与实例 ID 创建后固定；人设、模型、知识与接入配置随 profile 传递，不改启动参数。</small>
            </div>
          </div>

          <div className="form-card card detail-form">
            <div className="panel-head">
              <div>
                <div className="panel-title">Bot 完整配置</div>
                <div className="panel-sub">人设、模型、知识、工具、安全与平台接入都在这里；凭据只保存 secret:// 引用</div>
              </div>
              <span className="chip">{profileCompleteness(profile).score} 项已填</span>
            </div>
            <BotProfileEditor value={profile} onChange={setProfile} platform={bot.platform} name={form.name} />
          </div>

          <div className="config-footer">
            <span>保存后运行层会重新读取 profile；端口/群数变化时自动重启子进程。</span>
            <button className="btn btn--primary" disabled={saving} onClick={() => void save(true)}>
              保存并重启
            </button>
          </div>

          <div className="form-card card danger-zone">
            <div>
              <div className="panel-title">删除实例</div>
              <div className="panel-sub">停止子进程、释放端口，并从 runtime/bots.json 移除；操作不可撤销。</div>
            </div>
            <button
              className="btn btn--danger"
              disabled={saving}
              onClick={() => {
                if (confirmDelete) void deleteBot(bot.id)
                else setConfirmDelete(true)
              }}
            >
              {confirmDelete ? '确认删除' : '删除实例'}
            </button>
          </div>
        </>
      )}

      {tab === 'chat' && <BotChatPanel bot={bot} />}

      {tab === 'plugins' && (
        <BotPluginsPanel bot={bot} />
      )}

      {tab === 'logs' && (
        <div className="card" style={{ overflow: 'hidden' }}>
          <div className="toolbar toolbar--inside toolbar--wrap">
            {LOG_LEVELS.map((l) => (
              <button key={l} className="filter" data-active={level === l} onClick={() => setLevel(l)}>
                {l === 'all' ? '全部' : LOG_LEVEL_TEXT[l]}
              </button>
            ))}
            <div className="spacer" />
            <label className="table-search">
              <Icon name="search" size={12} />
              <input value={logQuery} onChange={(e) => setLogQuery(e.target.value)} placeholder="搜索这条进程的日志" aria-label="搜索实例日志" />
            </label>
            <span className="chip">
              <span className="dot dot--pulse" />
              实时
            </span>
          </div>
          <div className="logs">
            {botLogs.map((l: LogEntry) => (
              <div key={l.id} className="log-row">
                <time>{l.at}</time>
                <span className="log-level" data-level={l.level}>
                  {LOG_LEVEL_TEXT[l.level]}
                </span>
                <span className="log-bot">{l.bot}</span>
                <span className="log-text">{l.text}</span>
              </div>
            ))}
            {!botLogs.length && <div className="form-note" style={{ padding: 18 }}>该实例暂无日志</div>}
          </div>
        </div>
      )}
    </div>
  )
}
