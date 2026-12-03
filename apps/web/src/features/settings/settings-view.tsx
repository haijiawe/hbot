/**
 * 设置面。
 *
 * 这里只放**用户真的能改**的东西，以及**真的会被遵守**的数值：
 *
 * - 主题三选一（浅色 / 深色 / 跟随系统）现在是真的可写；
 * - 模型 / 沙箱 / 命令白名单走 `settings_get` / `settings_set`，落盘在
 *   `<data_dir>/agent.json`；`apiKey` 是只写字段：可以写入/清除，但读回来只给存在性；
 * - 布局宽度是从 `lib/layout.ts` 读出来的事实（拖拽分隔线才能改），所以只显示范围不假装能编辑；
 * - 运行时后端是只读事实。
 *
 * 为什么不再写"M0 只读 / 主题 M1 接入"：那两句在主题已经能改之后就是假话，
 * 用户点不到的原因应该由按钮状态解释，而不是靠一句阶段说明。范围之外的写入
 * （布局数值、后端切换）确实还没有入口，所以写明"拖分隔线"，而不是留空的占位行。
 */

import { useEffect, useState } from 'react'
import '../../styles/settings.css'

import type { AppInfo, HostSettingsPatch, HostSettingsView, MetricsSummary } from '../../lib/ipc'
import { downloadText } from '../../lib/download'
import { getAppInfo, getHostSettings, getMetricsSummary, setHostSettings } from '../../lib/hub-api'
import { runtimeMode } from '../../lib/ipc'
import { errorMessage } from '../../lib/format'
import { registerNavigationGuard } from '../../lib/navigation-guard'
import {
  ACTIVITY_BAR_WIDTH,
  AGENT_DEFAULT_WIDTH,
  AGENT_MAX_WIDTH,
  AGENT_MIN_WIDTH,
  BOTTOM_PANEL_DEFAULT_HEIGHT,
  BOTTOM_PANEL_MAX_HEIGHT,
  BOTTOM_PANEL_MIN_HEIGHT,
  EDITOR_MIN_WIDTH,
  SIDEBAR_DEFAULT_WIDTH,
  SIDEBAR_MAX_WIDTH,
  SIDEBAR_MIN_WIDTH,
  STATUS_BAR_HEIGHT,
} from '../../lib/layout'
import {
  type Theme,
  type ThemePreference,
  onSystemThemeChange,
  readThemePreference,
  setThemePreference,
  systemTheme,
} from '../../lib/theme'
import { useWorkspaceStore } from '../../stores/workspace-store'

/** 三选一，顺序按"最省心 → 最明确"排：默认那档放第一个。 */
const THEME_OPTIONS: readonly { value: ThemePreference; label: string }[] = [
  { value: 'system', label: '跟随系统' },
  { value: 'light', label: '浅色' },
  { value: 'dark', label: '深色' },
]

function preferenceLabel(preference: ThemePreference): string {
  switch (preference) {
    case 'system':
      return '跟随系统'
    case 'light':
      return '浅色'
    case 'dark':
      return '深色'
  }
}

function themeLabel(theme: Theme): string {
  return theme === 'dark' ? '深色' : '浅色'
}

/** API key 来源的展示名：只描述存储事实，不暗示“一定安全”。 */
function apiKeyStorageLabel(
  storage: HostSettingsView['apiKeyStorage'],
  present: boolean,
): string {
  if (!present) return '未配置'
  switch (storage) {
    case 'env':
      return '已配置 · 环境变量 HBOT_LLM_API_KEY（优先于项目文件）'
    case 'dpapi':
      return '已配置 · Windows DPAPI 加密的 agent.key'
    case 'file':
      return '已配置 · 明文 agent.json（当前平台无系统密钥保护）'
    default:
      return '未配置'
  }
}

/** 输入框下的说明：告诉用户这次保存到底会落到哪里。 */
function apiKeyProtectionHint(storage: HostSettingsView['apiKeyStorage']): string {
  switch (storage) {
    case 'dpapi':
      return '保存在当前项目 .hbot/agent.key（Windows DPAPI，只有当前 Windows 用户能解密）；agent.json 不留明文。'
    case 'file':
      return '当前平台没有系统级密钥保护，key 会明文写入当前项目 .hbot/agent.json；不要提交或分享 .hbot 目录。'
    case 'env':
      return '当前由环境变量 HBOT_LLM_API_KEY 提供并优先于项目文件；在这里保存会写项目文件，但运行仍以环境变量为准。'
    default:
      return '写入当前项目 .hbot 目录的密钥存储；环境变量 HBOT_LLM_API_KEY 仍会覆盖它。保存后读回来只有“已配置”。'
  }
}

/** 模型/沙箱表单态：数字与白名单都用字符串存，才能表达“用户刚清空这一格”。 */
interface HostForm {
  baseUrl: string
  model: string
  provider: string
  maxSteps: string
  promptPrice: string
  completionPrice: string
  sandbox: string
  allowedPrograms: string
  /** 只写字段；空串 = 这次不改，非空 = 写入新 key。 */
  apiKey: string
  /** 勾上后保存时删除 agent.json 里的 apiKey；用于轮换/撤销。 */
  clearApiKey: boolean
}

function hostFormOf(settings: HostSettingsView): HostForm {
  return {
    baseUrl: settings.baseUrl ?? '',
    model: settings.model ?? '',
    provider: settings.provider,
    maxSteps: String(settings.maxSteps),
    promptPrice:
      settings.promptPricePerMillion == null
        ? ''
        : String(settings.promptPricePerMillion),
    completionPrice:
      settings.completionPricePerMillion == null
        ? ''
        : String(settings.completionPricePerMillion),
    sandbox: settings.sandbox,
    allowedPrograms: settings.allowedPrograms.join(', '),
    apiKey: '',
    clearApiKey: false,
  }
}

/** 每行一个 / 逗号分隔的白名单：去空白、去空项、按顺序去重（与核心写路径同构）。 */
function parsePrograms(text: string): string[] {
  const programs: string[] = []
  for (const raw of text.split(/[\n,]/)) {
    const name = raw.trim()
    if (name && !programs.includes(name)) programs.push(name)
  }
  return programs
}

/**
 * 指标 CSV：两列 key/value，带 BOM 方便 Excel 直接认出 UTF-8。
 *
 * 只导汇总后的计数与毫秒，不导 Bot 名、prompt 或回复正文——审计要的是
 * “30 天口径能不能算”，不是把运行内容搬出本地库。
 */
function metricsCsv(summary: MetricsSummary): string {
  const rows: readonly (readonly [string, string | number])[] = [
    ['generatedAt', summary.generatedAt],
    ['windowStart', summary.windowStart],
    ['windowDays', summary.windowDays],
    ['firstMessageSamples', summary.firstMessageSamples],
    ['firstMessageP50Ms', summary.firstMessageP50Ms ?? ''],
    ['firstMessageP95Ms', summary.firstMessageP95Ms ?? ''],
    ['sessionCrashes', summary.sessionCrashes],
    ['agentRepairAttempts', summary.agentRepairAttempts],
    ['agentRepairSuccesses', summary.agentRepairSuccesses],
    ['aiPromptTokens', summary.aiPromptTokens],
    ['aiCompletionTokens', summary.aiCompletionTokens],
    ['aiCalls', summary.aiCalls],
  ]
  return `\ufeffkey,value\n${rows.map(([key, value]) => `${key},${value}`).join('\n')}\n`
}

/** 在浏览器/桌面壳里下载一份文本；文件名固定带日期，导出多次不会互相覆盖。 */

/**
 * 把表单折成 `settings_set` 的补丁；`null` 表示本地就拦下了（并给出原因）。
 *
 * 只发**真的改了**的字段：`settings_set` 是补丁语义，没改的字段不发，避免把
 * 文件里原本没配的 `baseUrl` / `model` 无端写成空串。
 */
function hostPatchOf(settings: HostSettingsView, form: HostForm): HostSettingsPatch | string {
  const patch: HostSettingsPatch = {
    baseUrl: null,
    model: null,
    provider: null,
    maxSteps: null,
    promptPricePerMillion: null,
    completionPricePerMillion: null,
    sandbox: null,
    allowedPrograms: null,
    apiKey: null,
  }

  const baseUrl = form.baseUrl.trim()
  if (baseUrl !== (settings.baseUrl ?? '')) {
    if (!baseUrl) return 'baseUrl 不能清空；要移除这一项请直接编辑 agent.json。'
    patch.baseUrl = baseUrl
  }

  const model = form.model.trim()
  if (model !== (settings.model ?? '')) {
    if (!model) return 'model 不能清空；要移除这一项请直接编辑 agent.json。'
    patch.model = model
  }

  if (form.provider !== settings.provider) patch.provider = form.provider
  if (form.sandbox !== settings.sandbox) patch.sandbox = form.sandbox

  const maxStepsText = form.maxSteps.trim()
  if (!/^\d+$/.test(maxStepsText)) return 'maxSteps 必须是正整数。'
  const maxSteps = Number(maxStepsText)
  if (maxSteps === 0) return 'maxSteps 必须大于 0。'
  if (maxSteps !== settings.maxSteps) patch.maxSteps = maxSteps

  for (const [label, key, text, current] of [
    ['输入单价', 'promptPricePerMillion', form.promptPrice, settings.promptPricePerMillion],
    [
      '输出单价',
      'completionPricePerMillion',
      form.completionPrice,
      settings.completionPricePerMillion,
    ],
  ] as const) {
    const trimmed = text.trim()
    if (!trimmed) continue
    const price = Number(trimmed)
    if (!Number.isFinite(price) || price < 0) {
      return `${label}必须是大于等于 0 的数字（每百万 token）。`
    }
    // 只在真的改了时才写；0 表示“未配置单价”，不会把文件里的值抹成 null。
    if (price !== (current ?? null)) {
      if (key === 'promptPricePerMillion') patch.promptPricePerMillion = price
      else patch.completionPricePerMillion = price
    }
  }

  const programs = parsePrograms(form.allowedPrograms)
  if (programs.join('\n') !== settings.allowedPrograms.join('\n')) {
    patch.allowedPrograms = programs
  }

  // API key 只写：输入框非空 = 轮换；勾选“清除” = 删除文件里的值。
  // 两者同时给是用户操作冲突，本地拦下，避免猜他想保留哪个。
  if (form.clearApiKey) {
    if (form.apiKey.trim()) return '不能同时填写新 key 和勾选“清除 key”。'
    patch.apiKey = ''
  } else if (form.apiKey.trim()) {
    patch.apiKey = form.apiKey.trim()
  }

  return patch
}

export function SettingsView() {
  const mode = runtimeMode()
  const theme = useWorkspaceStore((state) => state.theme)
  const setTheme = useWorkspaceStore((state) => state.setTheme)
  const autoReopenLastProject = useWorkspaceStore((state) => state.autoReopenLastProject)
  const setAutoReopenLastProject = useWorkspaceStore(
    (state) => state.setAutoReopenLastProject,
  )

  // 偏好（三态）存自己的键，渲染值（二元）在 store 里 —— 见 lib/theme.ts 顶部注释。
  const [preference, setPreference] = useState<ThemePreference>(() => readThemePreference())
  const [system, setSystem] = useState<Theme>(() => systemTheme())
  // 写不进本地存储时（隐私模式/配额满）如实说"只在本次会话生效"，不假装成功。
  const [persisted, setPersisted] = useState(true)

  // 宿主模型/沙箱设置：null = 还在读；hostError 非空时表单不可用，只显示原文。
  const [host, setHost] = useState<HostSettingsView | null>(null)
  const [hostForm, setHostForm] = useState<HostForm | null>(null)
  const [hostError, setHostError] = useState<string | null>(null)
  const [hostNotice, setHostNotice] = useState<string | null>(null)
  const [hostSaving, setHostSaving] = useState(false)
  // 本地指标：null = 还在读；读失败只影响这一块，不让整个设置页变红。
  const [metrics, setMetrics] = useState<MetricsSummary | null>(null)
  const [metricsError, setMetricsError] = useState<string | null>(null)
  // 关于页只读事实：读不到原文展示，不编版本号。
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null)
  const [appInfoError, setAppInfoError] = useState<string | null>(null)

  useEffect(() => {
    let alive = true
    getHostSettings()
      .then((settings) => {
        if (!alive) return
        setHost(settings)
        setHostForm(hostFormOf(settings))
      })
      .catch((error: unknown) => {
        if (alive) setHostError(errorMessage(error))
      })
    getMetricsSummary()
      .then((summary) => {
        if (alive) setMetrics(summary)
      })
      .catch((error: unknown) => {
        if (alive) setMetricsError(errorMessage(error))
      })
    getAppInfo()
      .then((info) => {
        if (alive) setAppInfo(info)
      })
      .catch((error: unknown) => {
        if (alive) setAppInfoError(errorMessage(error))
      })
    return () => {
      alive = false
    }
  }, [])

  // 活动栏那个浅/深切换按钮也会改偏好键：store 的 theme 一变就重读，
  // 否则这里会一直显示"跟随系统"而实际已经切成明确的浅/深。
  useEffect(() => {
    setPreference(readThemePreference())
  }, [theme])

  // 跟随系统时系统换了深浅，界面上的文字（"当前深色"）也要跟着换。
  // 只在这张面板里订阅：别的面板只显示颜色，不显示"当前是哪一档"。
  useEffect(() => onSystemThemeChange(setSystem), [])

  // 跟随系统时用订阅到的系统值（而不是每次渲染都读一次 matchMedia）：
  // 系统在面板开着的时候换色，这里也要跟着变。
  const resolved: Theme = preference === 'system' ? system : preference

  // 宿主表单是否还有未保存的输入。比较表单快照而不是逐个字段，
  // 以后加字段不会漏掉脏标记；API key 输入框本来就以空串表示“不改”。
  const hostDirty =
    host !== null && hostForm !== null && JSON.stringify(hostForm) !== JSON.stringify(hostFormOf(host))

  useEffect(() => {
    if (!hostDirty) return
    return registerNavigationGuard(() =>
      window.confirm('宿主设置还有未保存的修改，确定离开这一页？'),
    )
  }, [hostDirty])

  useEffect(() => {
    if (!hostDirty) return
    function handleBeforeUnload(event: BeforeUnloadEvent): void {
      event.preventDefault()
      event.returnValue = ''
    }
    window.addEventListener('beforeunload', handleBeforeUnload)
    return () => window.removeEventListener('beforeunload', handleBeforeUnload)
  }, [hostDirty])

  function choose(next: ThemePreference): void {
    const choice = setThemePreference(next)
    setPreference(choice.preference)
    setSystem(systemTheme())
    setPersisted(choice.persisted)
    // store 的 theme 只认二元联合（Monaco 配色靠它），所以把解析值写进去；
    // 偏好是"跟随系统"时这一次写回会被 applyTheme 认成回声，监听不会被摘掉。
    setTheme(choice.resolved)
  }

  async function saveHostSettings(): Promise<void> {
    if (!host || !hostForm) return
    const patch = hostPatchOf(host, hostForm)
    if (typeof patch === 'string') {
      setHostNotice(null)
      setHostError(patch)
      return
    }
    if (!Object.values(patch).some((value) => value !== null)) {
      setHostError(null)
      setHostNotice('没有改动。')
      return
    }
    setHostSaving(true)
    setHostError(null)
    setHostNotice(null)
    try {
      const saved = await setHostSettings(patch)
      setHost(saved)
      setHostForm(hostFormOf(saved))
      const savedHint =
        patch.apiKey === ''
          ? 'API key 已清除。'
          : saved.apiKeyStorage === 'dpapi' && patch.apiKey
            ? '已保存。API key 在 DPAPI 保护的 agent.key 中，agent.json 不留明文。'
            : saved.apiKeyStorage === 'file' && patch.apiKey
              ? '已写入 agent.json。当前平台没有系统级密钥保护，API key 是明文；不要分享 .hbot。'
              : '设置已保存。'
      setHostNotice(
        saved.envOverrides.length > 0
          ? `${savedHint} 上面列出的环境变量仍会覆盖同名字段，实际运行以环境变量为准。`
          : savedHint,
      )
    } catch (error) {
      setHostError(errorMessage(error))
    } finally {
      setHostSaving(false)
    }
  }

  function updateHost(patch: Partial<HostForm>): void {
    setHostForm((current) => (current ? { ...current, ...patch } : current))
  }

  return (
    <section className="settings" aria-label="宿主设置">
      <div className="panel-scroll">
        {hostDirty ? (
          <p className="settings__dirty" role="status">
            宿主设置还有未保存的修改；切换页面或关闭窗口前会先确认。
          </p>
        ) : null}

        <div className="settings__grid">
          <div className="settings__group settings__group--appearance" role="group" aria-label="外观">
            <div className="settings__appearance-row">
              <div className="settings__appearance-copy">
                <h3>外观</h3>
                <p>主题偏好存在本机，不上传；布局宽度在分隔线上拖，这里只列范围。</p>
              </div>
              <div className="settings__theme" role="group" aria-label="主题">
                {THEME_OPTIONS.map((option) => {
                  const active = preference === option.value
                  return (
                    <button
                      key={option.value}
                      type="button"
                      className={active ? 'button button--primary' : 'button'}
                      aria-pressed={active}
                      onClick={() => choose(option.value)}
                    >
                      {option.label}
                    </button>
                  )
                })}
              </div>
            </div>
            {persisted ? null : (
              <p className="settings__theme-note" role="status">
                本地存储写不进去（隐私模式或配额满）：这次选择只在本次会话生效。
              </p>
            )}
          </div>

          <div className="settings__column">
            <div className="settings__group settings__group--startup" aria-label="启动行为">
              <header className="settings__group-head">
                <h3>启动行为</h3>
                <p>
                  自动重开只读最近项目列表的第一条；路径失效、清单坏掉或门闩拦住时，
                  停在启动台并在状态栏给出原因，不重试、不伪造打开成功。
                </p>
              </header>
              <label className="settings__toggle">
                <input
                  type="checkbox"
                  checked={autoReopenLastProject}
                  onChange={(event) => setAutoReopenLastProject(event.target.checked)}
                />
                <span>启动时自动打开最近项目（默认开启）</span>
              </label>
            </div>

            <div className="settings__group settings__group--metrics" aria-label="本地指标">
              <header className="settings__group-head">
                <h3>本地指标（30 天）</h3>
                <p>
                  只在本机 <code>metrics</code> 表累计四类上线口径：首条消息耗时、会话崩溃、Agent 自动修复尝试/成功、
                  <code>ctx.ai</code> token。不采集 prompt/回复正文，也不上传；导出 CSV 只含汇总值。
                </p>
              </header>

              {metricsError ? (
                <p className="settings__error" role="alert">
                  读取本地指标失败：{metricsError}
                </p>
              ) : null}

              {!metrics && !metricsError ? <p className="panel-hint">正在读取本地指标…</p> : null}

              {metrics ? (
                <>
                  <dl className="settings__list settings__list--host">
                    <dt>首条消息耗时</dt>
                    <dd>
                      {metrics.firstMessageSamples === 0
                        ? '还没有样本（Bot 启动后未发出第一条回复）'
                        : `p50 ${metrics.firstMessageP50Ms ?? '-'} ms / p95 ${metrics.firstMessageP95Ms ?? '-'} ms（${metrics.firstMessageSamples} 个样本）`}
                    </dd>
                    <dt>会话崩溃</dt>
                    <dd>{metrics.sessionCrashes} 次（handler 连续失败进入降级）</dd>
                    <dt>Agent 自动修复</dt>
                    <dd>
                      尝试 {metrics.agentRepairAttempts} 次，成功 {metrics.agentRepairSuccesses} 次
                      {metrics.agentRepairAttempts === 0
                        ? '（没有回灌记录）'
                        : `（成功率 ${Math.round((metrics.agentRepairSuccesses / metrics.agentRepairAttempts) * 100)}%）`}
                    </dd>
                    <dt>ctx.ai token</dt>
                    <dd>
                      {metrics.aiCalls} 次调用 · prompt {metrics.aiPromptTokens} / completion{' '}
                      {metrics.aiCompletionTokens}
                    </dd>
                  </dl>
                  <div className="settings__actions">
                    <button
                      type="button"
                      className="button"
                      onClick={() =>
                        downloadText(
                          `hbot-metrics-${new Date(metrics.generatedAt).toISOString().slice(0, 10)}.csv`,
                          metricsCsv(metrics),
                          'text/csv;charset=utf-8',
                        )
                      }
                    >
                      导出指标 CSV
                    </button>
                    <span className="settings__notice" aria-live="polite">
                      本地保存，不上传
                    </span>
                  </div>
                </>
              ) : null}
            </div>

          </div>

          <div className="settings__column settings__column--model">
            <div className="settings__group settings__group--model" aria-label="模型与沙箱">
              <header className="settings__group-head">
                <h3>模型与沙箱</h3>
                <p>
                  写入当前项目的 <code>.hbot/agent.json</code>（A 路线每个项目独立，不是宿主级共用）。
                  这里可改模型/命令策略，也可写入或清除 API key；key 只写不回显，页面永远只显示“有没有”。
                </p>
              </header>

              {hostError ? (
                <p className="settings__error" role="alert">
                  {hostError}
                </p>
              ) : null}

              {!host && !hostError ? <p className="panel-hint">正在读取宿主设置…</p> : null}

              {host && hostForm ? (
                <div className="settings__form">
                  <label className="settings__field">
                    <span>Base URL</span>
                    <input
                      type="url"
                      value={hostForm.baseUrl}
                      placeholder="https://api.example.com"
                      onChange={(event) => updateHost({ baseUrl: event.target.value })}
                    />
                  </label>

                  <label className="settings__field">
                    <span>模型</span>
                    <input
                      type="text"
                      value={hostForm.model}
                      placeholder="gpt-4.1-mini"
                      onChange={(event) => updateHost({ model: event.target.value })}
                    />
                  </label>

                  <label className="settings__field">
                    <span>上游协议</span>
                    <select
                      value={hostForm.provider}
                      onChange={(event) => updateHost({ provider: event.target.value })}
                    >
                      <option value="openai">openai</option>
                      <option value="anthropic">anthropic</option>
                    </select>
                  </label>

                  <label className="settings__field settings__field--wide">
                    <span>API key</span>
                    <input
                      type="password"
                      aria-label="API key"
                      autoComplete="new-password"
                      spellCheck={false}
                      value={hostForm.apiKey}
                      disabled={hostForm.clearApiKey}
                      placeholder={
                        host.apiKeyPresent
                          ? '已配置；留空不修改，粘贴新值则轮换'
                          : '粘贴 API key（只写入当前项目，不回显）'
                      }
                      onChange={(event) => updateHost({ apiKey: event.target.value })}
                    />
                    <small>{apiKeyProtectionHint(host.apiKeyStorage)}</small>
                  </label>

                  {host.apiKeyPresent ? (
                    <label className="settings__toggle settings__field--wide">
                      <input
                        type="checkbox"
                        checked={hostForm.clearApiKey}
                        onChange={(event) =>
                          updateHost({
                            clearApiKey: event.target.checked,
                            ...(event.target.checked ? { apiKey: '' } : {}),
                          })
                        }
                      />
                      <span>清除当前项目文件里的 API key（环境变量不受影响）</span>
                    </label>
                  ) : null}

                  <label className="settings__field">
                    <span>单轮最大步数</span>
                    <input
                      type="number"
                      min={1}
                      value={hostForm.maxSteps}
                      onChange={(event) => updateHost({ maxSteps: event.target.value })}
                    />
                  </label>

                  <label className="settings__field">
                    <span>输入单价（每百万 token）</span>
                    <input
                      type="number"
                      min={0}
                      step="any"
                      value={hostForm.promptPrice}
                      placeholder="留空 / 0 = 未配置"
                      onChange={(event) => updateHost({ promptPrice: event.target.value })}
                    />
                  </label>

                  <label className="settings__field">
                    <span>输出单价（每百万 token）</span>
                    <input
                      type="number"
                      min={0}
                      step="any"
                      value={hostForm.completionPrice}
                      placeholder="留空 / 0 = 未配置"
                      onChange={(event) => updateHost({ completionPrice: event.target.value })}
                    />
                  </label>

                  <label className="settings__field">
                    <span>沙箱档</span>
                    <select
                      value={hostForm.sandbox}
                      onChange={(event) => updateHost({ sandbox: event.target.value })}
                    >
                      <option value="read_only">read_only（只读）</option>
                      <option value="workspace_write">workspace_write（默认）</option>
                      <option value="danger">danger（允许命令，需白名单）</option>
                    </select>
                  </label>

                  <label className="settings__field settings__field--wide">
                    <span>命令白名单</span>
                    <textarea
                      rows={3}
                      value={hostForm.allowedPrograms}
                      placeholder="git, rg, cargo（逗号或换行分隔；空 = 一个都不许）"
                      onChange={(event) => updateHost({ allowedPrograms: event.target.value })}
                    />
                    <small>命中解释器/外壳（cmd、powershell、node、python 等）会被核心拒绝。</small>
                  </label>

                  <div className="settings__actions">
                    <button
                      type="button"
                      className="button button--primary"
                      disabled={hostSaving}
                      onClick={() => void saveHostSettings()}
                    >
                      {hostSaving ? '保存中…' : '保存模型与沙箱设置'}
                    </button>
                    {hostNotice ? (
                      <span className="settings__notice" role="status">
                        {hostNotice}
                      </span>
                    ) : null}
                  </div>

                  <dl className="settings__list settings__list--host">
                    <dt>配置文件</dt>
                    <dd>
                      <code>{host.agentConfigPath}</code>
                      <span className="settings__readonly">只读路径</span>
                    </dd>
                    <dt>API key</dt>
                    <dd>{apiKeyStorageLabel(host.apiKeyStorage, host.apiKeyPresent)}</dd>
                    <dt>环境变量覆盖</dt>
                    <dd>
                      {host.envOverrides.length > 0
                        ? `${host.envOverrides.join('、')}（这些变量优先于文件同名字段）`
                        : '无'}
                    </dd>
                    {host.warnings.length > 0 ? (
                      <>
                        <dt>文件提示</dt>
                        <dd>
                          {host.warnings.map((warning) => (
                            <span key={warning} className="settings__warning">
                              {warning}
                            </span>
                          ))}
                        </dd>
                      </>
                    ) : null}
                  </dl>
                </div>
              ) : null}
            </div>

          </div>

          <div className="settings__wide">
            <div className="settings__group settings__group--about" aria-label="关于">
              <header className="settings__group-head">
                <h3>关于</h3>
                <p>版本 / 构建号 / 许可证 / 数据目录来自 <code>app_info</code>；只读，不在这里改任何东西。</p>
              </header>
              {appInfoError !== null ? (
                <p className="settings__error">读取应用信息失败：{appInfoError}</p>
              ) : appInfo === null ? (
                <p className="settings__notice">正在读取应用信息…</p>
              ) : (
                <dl className="settings__list">
                  <dt>产品</dt>
                  <dd>{appInfo.name}</dd>
                  <dt>版本</dt>
                  <dd>{appInfo.version}</dd>
                  <dt>构建号</dt>
                  <dd>{appInfo.build}</dd>
                  <dt>许可证</dt>
                  <dd>{appInfo.license}</dd>
                  <dt>平台</dt>
                  <dd>{appInfo.platform}</dd>
                  <dt>数据目录</dt>
                  <dd>
                    <code>{appInfo.dataDir}</code>
                  </dd>
                </dl>
              )}
            </div>

            <dl className="settings__list settings__facts">
              <dt>主题</dt>
              <dd>
                {preferenceLabel(preference)}
                {preference === 'system' ? `（当前${themeLabel(resolved)}）` : null}
              </dd>
              {preference === 'system' && system !== theme ? (
                <>
                  <dt>颜色生效</dt>
                  <dd>界面已按系统主题重绘；编辑器配色要等下一次主题切换才跟上。</dd>
                </>
              ) : null}
              <dt>运行时后端</dt>
              <dd>
                {mode === 'tauri'
                  ? 'Tauri（IPC：invoke("dispatch") + hbot://event 事件）'
                  : '浏览器 mock（无后端）'}
              </dd>
              <dt>侧栏宽度</dt>
              <dd>
                {SIDEBAR_MIN_WIDTH}–{SIDEBAR_MAX_WIDTH}，默认 {SIDEBAR_DEFAULT_WIDTH}px
              </dd>
              <dt>Agent 栏宽度</dt>
              <dd>
                {AGENT_MIN_WIDTH}–{AGENT_MAX_WIDTH}，默认 {AGENT_DEFAULT_WIDTH}px
              </dd>
              <dt>编辑区最小宽度</dt>
              <dd>
                {EDITOR_MIN_WIDTH}px（窗口变窄时先压 Agent 栏，压到底就自动折叠它）
              </dd>
              <dt>底部面板高度</dt>
              <dd>
                {BOTTOM_PANEL_MIN_HEIGHT}–{BOTTOM_PANEL_MAX_HEIGHT}，默认 {BOTTOM_PANEL_DEFAULT_HEIGHT}px
              </dd>
              <dt>活动栏 / 状态栏</dt>
              <dd>
                {ACTIVITY_BAR_WIDTH}px / {STATUS_BAR_HEIGHT}px
              </dd>
            </dl>
          </div>
        </div>
      </div>
    </section>
  )
}
