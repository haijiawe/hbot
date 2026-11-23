import { useEffect, useState } from 'react'
import { Icon } from './Icon'
import {
  fetchInspectionSettings,
  retryInspectionNotify,
  saveInspectionSettings,
  testInspectionNotify,
  type InspectionBot,
  type InspectionNotifyConfig,
  type InspectionSettingsData,
  type InspectionThresholds,
} from '../inspectionApi'

type NotifyForm = {
  enabled: boolean
  type: 'generic' | 'feishu'
  minSeverity: 'critical' | 'warning'
  ackReminderMinutes: number
  escalationMinutes: number
  url: string
  token: string
}

const DEFAULT_NOTIFY_FORM: NotifyForm = {
  enabled: false,
  type: 'generic',
  minSeverity: 'critical',
  ackReminderMinutes: 30,
  escalationMinutes: 60,
  url: '',
  token: '',
}

type ThresholdKey =
  | 'windowMinutes'
  | 'latencyWarnMs'
  | 'successRateWarnPct'
  | 'errorBurstCount'
  | 'restartLoopCount'
  | 'crashLoopCount'

const thresholdFields: { key: ThresholdKey; label: string; suffix: string; min: number; max: number }[] = [
  { key: 'windowMinutes', label: '巡检窗口', suffix: '分钟', min: 1, max: 60 },
  { key: 'latencyWarnMs', label: '延迟告警阈值', suffix: 'ms', min: 50, max: 2000 },
  { key: 'successRateWarnPct', label: '成功率告警阈值', suffix: '%', min: 50, max: 100 },
  { key: 'errorBurstCount', label: '错误日志爆发', suffix: '条', min: 1, max: 100 },
  { key: 'restartLoopCount', label: '重启风暴', suffix: '次 / 10 分钟', min: 1, max: 10 },
  { key: 'crashLoopCount', label: '崩溃风暴', suffix: '次 / 10 分钟', min: 1, max: 10 },
]

const DELIVERY_TRIGGER_TEXT: Record<string, string> = {
  dispatch: '新告警',
  escalation: '未确认升级',
  recovery: '恢复结果',
  retry: '手动重试',
  test: '测试消息',
}

const deliveryTime = (value?: string | null) => {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return '—'
  return date.toLocaleString('zh-CN', { hour12: false, month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' })
}

const notifyFormOf = (config: InspectionNotifyConfig): NotifyForm => ({
  ...DEFAULT_NOTIFY_FORM,
  enabled: config.enabled,
  type: config.type,
  minSeverity: config.minSeverity,
  ackReminderMinutes: config.ackReminderMinutes ?? 30,
  escalationMinutes: config.escalationMinutes ?? 60,
  url: '',
  token: '',
})

export function InspectionSettingsModal({
  onClose,
  onSaved,
  bots = [],
}: {
  onClose: () => void
  onSaved: () => void
  bots?: InspectionBot[]
}) {
  const [data, setData] = useState<InspectionSettingsData | null>(null)
  const [thresholds, setThresholds] = useState<InspectionThresholds | null>(null)
  const [notify, setNotify] = useState<NotifyForm>(DEFAULT_NOTIFY_FORM)
  const [overrideBot, setOverrideBot] = useState('')
  const [overrideLatency, setOverrideLatency] = useState('')
  const [overrideSuccess, setOverrideSuccess] = useState('')
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)
  const [testing, setTesting] = useState(false)
  const [retrying, setRetrying] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')

  useEffect(() => {
    let alive = true
    setLoading(true)
    fetchInspectionSettings()
      .then((value) => {
        if (!alive) return
        setData(value)
        setThresholds(value.thresholds)
        setNotify(notifyFormOf(value.notify))
        setError('')
      })
      .catch((err) => {
        if (!alive) return
        setError(err instanceof Error ? err.message : '读取巡检设置失败')
      })
      .finally(() => {
        if (alive) setLoading(false)
      })
    return () => {
      alive = false
    }
  }, [])

  const updateThreshold = (key: ThresholdKey, value: string) => {
    setThresholds((current) => (current ? { ...current, [key]: Number(value) } : current))
  }

  const overrides = thresholds?.botOverrides || {}

  function selectOverrideBot(botId: string) {
    setOverrideBot(botId)
    const row = overrides[botId]
    setOverrideLatency(String(row?.latencyWarnMs ?? thresholds?.latencyWarnMs ?? ''))
    setOverrideSuccess(String(row?.successRateWarnPct ?? thresholds?.successRateWarnPct ?? ''))
  }

  function upsertOverride() {
    if (!thresholds || !overrideBot) return
    const latency = Number(overrideLatency)
    const success = Number(overrideSuccess)
    if (!Number.isInteger(latency) || latency < 50 || latency > 2000) {
      setError('实例延迟阈值需在 50–2000ms 范围内')
      return
    }
    if (!Number.isInteger(success) || success < 50 || success > 100) {
      setError('实例成功率阈值需在 50–100% 范围内')
      return
    }
    setError('')
    setThresholds({
      ...thresholds,
      botOverrides: {
        ...overrides,
        [overrideBot]: {
          ...(overrides[overrideBot] || {}),
          latencyWarnMs: latency,
          successRateWarnPct: success,
        },
      },
    })
    setOverrideBot('')
  }

  function updateOverride(botId: string, key: 'latencyWarnMs' | 'successRateWarnPct', value: string) {
    setThresholds((current) => {
      if (!current) return current
      return {
        ...current,
        botOverrides: {
          ...(current.botOverrides || {}),
          [botId]: { ...(current.botOverrides?.[botId] || {}), [key]: Number(value) },
        },
      }
    })
  }

  function removeOverride(botId: string) {
    setThresholds((current) => {
      if (!current) return current
      const next = { ...(current.botOverrides || {}) }
      delete next[botId]
      return { ...current, botOverrides: next }
    })
  }

  async function save() {
    if (!thresholds) return
    setError('')
    setNotice('')
    setSaving(true)
    try {
      const result = await saveInspectionSettings({
        thresholds,
        notify: {
          enabled: notify.enabled,
          type: notify.type,
          minSeverity: notify.minSeverity,
          ackReminderMinutes: notify.ackReminderMinutes,
          escalationMinutes: notify.escalationMinutes,
          ...(notify.url.trim() ? { url: notify.url.trim() } : {}),
          ...(notify.token ? { token: notify.token } : {}),
        },
      })
      setData(result)
      setThresholds(result.thresholds)
      setNotify(notifyFormOf(result.notify))
      setNotice('设置已保存；下一次巡检会自动使用新阈值')
      onSaved()
    } catch (err) {
      setError(err instanceof Error ? err.message : '保存巡检设置失败')
    } finally {
      setSaving(false)
    }
  }

  async function test() {
    setError('')
    setNotice('')
    setTesting(true)
    try {
      const result = await testInspectionNotify()
      if (result.ok) {
        setNotice(`测试消息已发送 · HTTP ${result.result.status || '—'} · ${result.result.urlMasked}`)
      } else {
        setError(`测试发送失败：${result.result.error || `HTTP ${result.result.status || '—'}`}`)
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : '测试通知失败')
    } finally {
      setTesting(false)
    }
  }

  async function retryFailed() {
    setError('')
    setNotice('')
    setRetrying(true)
    try {
      const result = await retryInspectionNotify()
      if (result.ok) {
        setNotice(`重试成功 · 已发送 ${result.result.count || 0} 条${result.result.trigger === 'escalation' ? '升级提醒' : '告警'}`)
      } else {
        setError(`重试失败：${result.result.error || result.result.reason || '未知错误'}`)
      }
      const refreshed = await fetchInspectionSettings()
      setData(refreshed)
      setThresholds(refreshed.thresholds)
    } catch (err) {
      setError(err instanceof Error ? err.message : '重试通知失败')
    } finally {
      setRetrying(false)
    }
  }

  return (
    <div className="modal-mask" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal card modal--wide inspection-settings-modal" role="dialog" aria-modal="true" aria-label="巡检设置">
        <div className="modal-head">
          <div>
            <div className="modal-title">巡检设置</div>
            <div className="modal-sub">全局阈值与告警通知 · 修改后立即作用于下一轮巡检</div>
          </div>
          <button className="icon-btn" onClick={onClose} aria-label="关闭">
            <Icon name="x" size={14} />
          </button>
        </div>
        <div className="modal-body">
          {loading ? (
            <div className="panel-sub">正在读取巡检设置…</div>
          ) : (
            <>
              <section className="inspection-settings-section">
                <div className="inspection-settings-head">
                  <b>告警阈值</b>
                  <span>范围有限；不会关闭严重告警的能力</span>
                </div>
                <div className="inspection-settings-grid">
                  {thresholdFields.map((field) => (
                    <label className="field" key={field.key}>
                      <span>{field.label}</span>
                      <div className="inspection-number-input">
                        <input
                          type="number"
                          min={field.min}
                          max={field.max}
                          value={thresholds?.[field.key] ?? ''}
                          onChange={(event) => updateThreshold(field.key, event.target.value)}
                          disabled={saving}
                        />
                        <small>{field.suffix}</small>
                      </div>
                    </label>
                  ))}
                </div>
              </section>

              <section className="inspection-settings-section">
                <div className="inspection-settings-head">
                  <b>实例阈值覆盖</b>
                  <span>只影响指定 Bot；未覆盖字段沿用全局阈值</span>
                </div>
                <div className="inspection-override-add">
                  <select value={overrideBot} onChange={(event) => selectOverrideBot(event.target.value)} disabled={saving}>
                    <option value="">选择实例…</option>
                    {bots.map((bot) => (
                      <option value={bot.id} key={bot.id}>
                        {bot.name}（{bot.id}）
                      </option>
                    ))}
                  </select>
                  <label className="field">
                    <span>延迟</span>
                    <div className="inspection-number-input">
                      <input
                        type="number"
                        min={50}
                        max={2000}
                        value={overrideLatency}
                        onChange={(event) => setOverrideLatency(event.target.value)}
                        disabled={saving || !overrideBot}
                      />
                      <small>ms</small>
                    </div>
                  </label>
                  <label className="field">
                    <span>成功率</span>
                    <div className="inspection-number-input">
                      <input
                        type="number"
                        min={50}
                        max={100}
                        value={overrideSuccess}
                        onChange={(event) => setOverrideSuccess(event.target.value)}
                        disabled={saving || !overrideBot}
                      />
                      <small>%</small>
                    </div>
                  </label>
                  <button className="btn btn--sm" onClick={upsertOverride} disabled={saving || !overrideBot}>
                    添加/更新
                  </button>
                </div>
                {Object.keys(overrides).length ? (
                  <div className="inspection-override-list">
                    {Object.entries(overrides).map(([botId, row]) => (
                      <div className="inspection-override-row" key={botId}>
                        <b>{botId}</b>
                        <label>
                          延迟
                          <input
                            type="number"
                            min={50}
                            max={2000}
                            value={row.latencyWarnMs ?? ''}
                            placeholder={String(thresholds?.latencyWarnMs ?? '')}
                            onChange={(event) => updateOverride(botId, 'latencyWarnMs', event.target.value)}
                            disabled={saving}
                          />
                          ms
                        </label>
                        <label>
                          成功率
                          <input
                            type="number"
                            min={50}
                            max={100}
                            value={row.successRateWarnPct ?? ''}
                            placeholder={String(thresholds?.successRateWarnPct ?? '')}
                            onChange={(event) => updateOverride(botId, 'successRateWarnPct', event.target.value)}
                            disabled={saving}
                          />
                          %
                        </label>
                        <button className="btn btn--sm btn--ghost" onClick={() => removeOverride(botId)} disabled={saving}>
                          移除
                        </button>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="form-note">当前没有实例级覆盖。适合处理 SLA 不同或长期重连的实例。</div>
                )}
              </section>

              <section className="inspection-settings-section">
                <div className="inspection-settings-head">
                  <b>告警通知</b>
                  <span>新告警立即发送；持续未确认时按提醒/升级时间再次发送</span>
                </div>
                <div className="inspection-notify-toggle">
                  <label className="toggle-row">
                    <input
                      type="checkbox"
                      checked={notify.enabled}
                      onChange={(event) => setNotify({ ...notify, enabled: event.target.checked })}
                      disabled={saving}
                    />
                    <span>启用外部通知</span>
                  </label>
                  <span className="form-note">
                    {data?.notify.configured ? '已有 URL，留空保持不变' : '未配置 URL 时无法启用'}
                  </span>
                </div>
                <div className="inspection-settings-grid">
                  <label className="field">
                    <span>通知类型</span>
                    <select
                      value={notify.type}
                      onChange={(event) => setNotify({ ...notify, type: event.target.value as NotifyForm['type'] })}
                      disabled={saving}
                    >
                      <option value="generic">通用 JSON Webhook</option>
                      <option value="feishu">飞书自定义机器人</option>
                    </select>
                  </label>
                  <label className="field">
                    <span>最低通知级别</span>
                    <select
                      value={notify.minSeverity}
                      onChange={(event) => setNotify({ ...notify, minSeverity: event.target.value as NotifyForm['minSeverity'] })}
                      disabled={saving}
                    >
                      <option value="critical">仅严重</option>
                      <option value="warning">严重 + 警告</option>
                    </select>
                  </label>
                  <label className="field">
                    <span>未确认提醒</span>
                    <div className="inspection-number-input">
                      <input
                        type="number"
                        min={0}
                        max={1440}
                        value={notify.ackReminderMinutes}
                        onChange={(event) => setNotify({ ...notify, ackReminderMinutes: Number(event.target.value) })}
                        disabled={saving}
                      />
                      <small>分钟</small>
                    </div>
                  </label>
                  <label className="field">
                    <span>二次升级</span>
                    <div className="inspection-number-input">
                      <input
                        type="number"
                        min={0}
                        max={1440}
                        value={notify.escalationMinutes}
                        onChange={(event) => setNotify({ ...notify, escalationMinutes: Number(event.target.value) })}
                        disabled={saving}
                      />
                      <small>分钟</small>
                    </div>
                  </label>
                </div>
                <label className="field">
                  <span>Webhook URL</span>
                  <input
                    type="url"
                    value={notify.url}
                    placeholder={data?.notify.configured ? `已配置：${data.notify.urlMasked}（留空保持不变）` : 'https://…'}
                    onChange={(event) => setNotify({ ...notify, url: event.target.value })}
                    disabled={saving}
                  />
                </label>
                <label className="field">
                  <span>{notify.type === 'feishu' ? '签名密钥（可选）' : 'Bearer Token（可选）'}</span>
                  <input
                    type="password"
                    value={notify.token}
                    placeholder={data?.notify.hasToken ? '已保存，留空保持不变' : '不配置则不携带凭据'}
                    onChange={(event) => setNotify({ ...notify, token: event.target.value })}
                    disabled={saving}
                  />
                </label>
                <div className="form-note">
                  URL 仅允许 HTTPS；本机回环地址可用 HTTP 做联调。URL 与 token 不会回显给前端；发送测试使用已保存的配置。提醒/升级填 0 表示关闭对应阶段。
                </div>
              </section>

              <section className="inspection-settings-section">
                <div className="inspection-settings-head">
                  <b>最近投递</b>
                  <span>
                    {data?.notifyStatus?.lastFailureAt
                      ? `最近失败 · 下次重试 ${deliveryTime(data.notifyStatus.nextRetryAt)}`
                      : '最近 10 次发送结果，失败可按策略重试'}
                  </span>
                </div>
                {data?.notifyStatus?.deliveries?.length ? (
                  <div className="inspection-delivery-list">
                    {data.notifyStatus.deliveries.slice(0, 6).map((item, index) => (
                      <div className="inspection-delivery-row" key={`${item.at}-${index}`}>
                        <span className={`dot dot--${item.ok ? 'ok' : 'critical'}`} />
                        <b>{DELIVERY_TRIGGER_TEXT[item.trigger] || item.trigger}</b>
                        <span>{deliveryTime(item.at)}</span>
                        <span className="inspection-delivery-status">{item.ok ? `HTTP ${item.status}` : item.error || `HTTP ${item.status}`}</span>
                        <span className="inspection-delivery-count">{item.count} 条</span>
                        {item.nextRetryAt && <span className="inspection-delivery-retry">重试 {deliveryTime(item.nextRetryAt)}</span>}
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="form-note">还没有投递记录。启用通知后，新告警、升级提醒和恢复结果都会记录在这里。</div>
                )}
              </section>

              {error && <div className="form-error">{error}</div>}
              {notice && <div className="inspection-banner" data-tone="ok">{notice}</div>}
            </>
          )}
        </div>
        <div className="modal-foot">
          <span className="modal-note">
            {data?.notify.enabled && data.notify.configured ? '通知已启用；测试发送会真实请求外部 URL。' : '保存后才能发送测试消息。'}
          </span>
          <button className="btn" onClick={onClose} disabled={saving || testing || retrying}>关闭</button>
          {data?.notifyStatus?.lastFailureAt && (
            <button className="btn" onClick={() => void retryFailed()} disabled={loading || saving || testing || retrying}>
              <Icon name="refresh" size={12} /> {retrying ? '重试中…' : '立即重试'}
            </button>
          )}
          <button className="btn" onClick={() => void test()} disabled={loading || saving || testing || retrying}>
            <Icon name="bell" size={12} /> {testing ? '发送中…' : '发送测试'}
          </button>
          <button className="btn btn--primary" onClick={() => void save()} disabled={loading || saving || testing || retrying}>
            {saving ? '保存中…' : '保存设置'}
          </button>
        </div>
      </div>
    </div>
  )
}
