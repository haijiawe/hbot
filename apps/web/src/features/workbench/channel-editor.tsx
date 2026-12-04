/**
 * 渠道编辑器：改 `bots.json` 里**已存在**那一条 Bot 的平台与连接参数。
 *
 * 为什么只编辑不新建：这个产品是「一个项目 = 一个 Bot」，新建 Bot 属于项目初始化，
 * 不该在渠道面顺手造第二个身份。这里只把当前 Bot 接到哪个平台、用什么地址说清楚。
 *
 * 写盘仍走 `bot_update`：只带 `name` / `platform` / `connection`，不带 `profile`，
 * 因此人设、模型、工具授权不会被渠道保存覆盖。密钥只写不读：
 * 输入框每次都是空的，留空表示"不改"，只有真的填了才会提交。
 */

import { useEffect, useMemo, useState } from 'react'
import { errorMessage } from '../../lib/format'
import { getBotProfile, getPlatformCatalog, updateBot } from '../../lib/hub-api'
import type { BotConnectionInput, BotProfileView, PlatformCatalogEntry } from '../../lib/ipc'
import { CONNECTION_FIELD_META, FALLBACK_PLATFORM_FIELDS } from '../../lib/platform-fields'
import '../../styles/capabilities.css'

type ConnectionForm = {
  url: string
  appId: string
  agentId: string
  apiBase: string
  port: string
  account: string
  groups: string
  customBot: string
  token: string
  clientSecret: string
  encryptKey: string
}

const EMPTY_FORM: ConnectionForm = {
  url: '',
  appId: '',
  agentId: '',
  apiBase: '',
  port: '',
  account: '',
  groups: '',
  customBot: '',
  token: '',
  clientSecret: '',
  encryptKey: '',
}

const SECRET_KEYS = new Set(['token', 'clientSecret', 'encryptKey'])

function lines(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== '')
}

function textValue(value: string): string {
  return value.trim()
}

function formOf(profile: BotProfileView): ConnectionForm {
  const connection = profile.connection
  const port = connection?.port
  return {
    ...EMPTY_FORM,
    url: connection?.url ?? '',
    appId: connection?.appId ?? '',
    agentId: connection?.agentId ?? '',
    apiBase: connection?.apiBase ?? '',
    port: port === null || port === undefined ? '' : String(port),
    account: connection?.account ?? '',
    groups: (connection?.groups ?? []).join('\n'),
    customBot: connection?.customBot ?? '',
  }
}

function connectionOf(fields: readonly string[], form: ConnectionForm, switchedPlatform: boolean): BotConnectionInput {
  const optional = (key: string): string | undefined => {
    if (!fields.includes(key)) {
      // 换平台时清掉旧平台的连接键，避免把 OneBot 的 url/token 留在 QQ 官方条目里；
      // 不换平台则不动未展示的键。
      return switchedPlatform ? '' : undefined
    }
    if (SECRET_KEYS.has(key)) {
      const value = form[key as keyof ConnectionForm].trim()
      return value.length > 0 ? value : undefined
    }
    return textValue(form[key as keyof ConnectionForm])
  }
  const rawPort = form.port.trim()
  return {
    url: optional('url'),
    token: optional('token'),
    appId: optional('appId'),
    clientSecret: optional('clientSecret'),
    agentId: optional('agentId'),
    encryptKey: optional('encryptKey'),
    apiBase: optional('apiBase'),
    customBot: optional('customBot'),
    account: fields.length === 0 ? (switchedPlatform ? '' : undefined) : textValue(form.account),
    groups: fields.length === 0 ? (switchedPlatform ? [] : undefined) : lines(form.groups),
    port: fields.includes('port') && rawPort.length > 0 ? Number(rawPort) : undefined,
  }
}

function validPort(value: number): boolean {
  return Number.isInteger(value) && value >= 1 && value <= 65535
}

export function ChannelEditor({
  botId,
  onSaved,
  onCancel,
}: {
  botId: string
  onSaved: (profile: BotProfileView) => void
  onCancel: () => void
}) {
  const [profile, setProfile] = useState<BotProfileView | null>(null)
  const [catalog, setCatalog] = useState<PlatformCatalogEntry[] | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [name, setName] = useState('')
  const [platform, setPlatform] = useState('')
  const [form, setForm] = useState<ConnectionForm>(EMPTY_FORM)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [loadedBot, setLoadedBot] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    setLoadError(null)
    setProfile(null)
    setLoadedBot(null)
    void Promise.all([getBotProfile(botId), getPlatformCatalog().catch(() => null)])
      .then(([view, entries]) => {
        if (!active) return
        setProfile(view)
        setLoadedBot(botId)
        setName(view.name)
        setPlatform(view.platform)
        setForm(formOf(view))
        setCatalog(entries)
      })
      .catch((cause: unknown) => {
        if (active) setLoadError(errorMessage(cause))
      })
    return () => {
      active = false
    }
  }, [botId])

  const platformOptions = useMemo((): { id: string; name: string; fields: readonly string[] }[] => {
    const native = (catalog ?? []).filter((entry) => entry.status === 'native')
    const options: { id: string; name: string; fields: readonly string[] }[] = native.map((entry) => ({
      id: entry.id,
      name: entry.name,
      fields: entry.connectionFields,
    }))
    if (profile !== null && !options.some((item) => item.id === profile.platform)) {
      options.unshift({
        id: profile.platform,
        name: profile.platform,
        fields: FALLBACK_PLATFORM_FIELDS[profile.platform] ?? [],
      })
    }
    return options
  }, [catalog, profile])

  const fields = useMemo(() => {
    const option = platformOptions.find((item) => item.id === platform)
    return option?.fields ?? FALLBACK_PLATFORM_FIELDS[platform] ?? []
  }, [platform, platformOptions])

  const plainFields = fields.filter(
    (key) => key !== 'account' && key !== 'groups' && CONNECTION_FIELD_META[key]?.secret !== true,
  )
  const secretFields = fields.filter((key) => CONNECTION_FIELD_META[key]?.secret === true)
  const rawPort = form.port.trim()
  const portInvalid =
    fields.includes('port') && rawPort.length > 0 && (!Number.isFinite(Number(rawPort)) || !validPort(Number(rawPort)))

  const set = (key: keyof ConnectionForm, value: string) => {
    setForm((current) => ({ ...current, [key]: value }))
    setError(null)
  }

  const submit = async () => {
    if (saving || profile === null) return
    if (name.trim().length === 0) {
      setError('名称不能为空')
      return
    }
    if (platform.trim().length === 0) {
      setError('先选一个平台')
      return
    }
    if (portInvalid) {
      setError('端口必须是 1..65535 的整数，留空表示不设')
      document.getElementById('channel-port')?.focus()
      return
    }
    setSaving(true)
    setError(null)
    try {
      const saved = await updateBot({
        botId,
        name: name.trim(),
        platform,
        connection: connectionOf(fields, form, platform !== profile.platform),
        baseHash: profile.botsHash,
      })
      onSaved(saved)
    } catch (cause: unknown) {
      setError(errorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  if (loadError !== null) {
    return (
      <section className="wb-card" aria-label="编辑渠道">
        <p className="wb-error" role="alert">
          读不到这条 Bot 的连接配置：{loadError}
        </p>
        <div className="wb-actions">
          <button type="button" className="wb-btn" onClick={onCancel}>
            关闭
          </button>
        </div>
      </section>
    )
  }

  if (profile === null || loadedBot !== botId) {
    return (
      <section className="wb-card" aria-label="编辑渠道">
        <p className="wb-empty" role="status">
          正在读取当前 Bot 的平台配置…
        </p>
      </section>
    )
  }

  const renderField = (key: string) => {
    const meta = CONNECTION_FIELD_META[key] ?? { label: key }
    const inputId = `channel-${key}`
    const portError = key === 'port' && portInvalid
    return (
      <label className="wb-field" key={key}>
        <span>{meta.label}</span>
        <input
          id={inputId}
          className="wb-input"
          type={meta.numeric ? 'number' : meta.secret ? 'password' : 'text'}
          min={meta.numeric ? 1 : undefined}
          max={meta.numeric ? 65535 : undefined}
          inputMode={meta.numeric ? 'numeric' : undefined}
          value={form[key as keyof ConnectionForm]}
          placeholder={meta.secret ? '留空 = 不修改' : (meta.placeholder ?? '')}
          onChange={(event) => set(key as keyof ConnectionForm, event.target.value)}
          disabled={saving}
          autoComplete="off"
          aria-invalid={portError ? true : undefined}
          aria-describedby={portError ? 'channel-port-error' : undefined}
        />
        {portError ? (
          <small className="wb-error" id="channel-port-error">
            端口必须是 1–65535 的整数，留空表示不设
          </small>
        ) : null}
      </label>
    )
  }

  return (
    <section className="wb-card wb-channel-editor" aria-label="编辑渠道">
      <div className="wb-card__title">编辑平台接入</div>
      <p className="wb-note">只改这条 Bot 的平台与连接参数，不动人设、模型和授权。密钥只写不读：留空表示保持原值。</p>

      {error !== null ? (
        <p className="wb-error" role="alert">
          {error}
        </p>
      ) : null}

      <div className="wb-channel-editor__grid">
        <label className="wb-field">
          <span>Bot 名称</span>
          <input
            className="wb-input"
            value={name}
            onChange={(event) => setName(event.target.value)}
            disabled={saving}
          />
        </label>
        <label className="wb-field">
          <span>平台</span>
          <select
            className="wb-input"
            value={platform}
            onChange={(event) => setPlatform(event.target.value)}
            disabled={saving}
          >
            {platformOptions.map((option) => (
              <option key={option.id} value={option.id}>
                {option.name}（{option.id}）
              </option>
            ))}
          </select>
        </label>
      </div>

      {fields.length === 0 ? (
        <p className="wb-note">local 不连接任何外部平台：这个 Bot 只能在本地试跑与正式对话里使用。</p>
      ) : (
        <>
          {plainFields.length > 0 ? (
            <section className="wb-channel-editor__section" aria-label="连接参数">
              <div className="wb-card__title">连接参数</div>
              <p className="wb-note">地址、端口与平台身份；写进 bots.json，下一次启动生效。</p>
              <div className="wb-channel-editor__grid">{plainFields.map(renderField)}</div>
            </section>
          ) : null}
          {secretFields.length > 0 ? (
            <section className="wb-channel-editor__section" aria-label="密钥">
              <div className="wb-card__title">密钥（只写不读）</div>
              <p className="wb-note">留空表示保持原值；保存后界面只显示状态，不回显正文。</p>
              <div className="wb-channel-editor__grid">{secretFields.map(renderField)}</div>
            </section>
          ) : null}
          <section className="wb-channel-editor__section" aria-label="账号与范围">
            <div className="wb-card__title">账号与范围</div>
            <p className="wb-note">只用于展示、分组和平台侧过滤，不影响能力声明或模型。</p>
            <div className="wb-channel-editor__grid">
              <label className="wb-field">
                <span>平台账号</span>
                <input
                  className="wb-input"
                  value={form.account}
                  onChange={(event) => set('account', event.target.value)}
                  placeholder="展示 / 分组用，可空"
                  disabled={saving}
                />
              </label>
              <label className="wb-field">
                <span>分组 / 群号</span>
                <textarea
                  className="wb-input"
                  rows={2}
                  value={form.groups}
                  onChange={(event) => set('groups', event.target.value)}
                  placeholder="每行一个，可空"
                  disabled={saving}
                />
              </label>
            </div>
          </section>
        </>
      )}

      <p className="wb-note">保存写入项目根 bots.json；连接参数在下一次启动这个 Bot 时生效。正在运行时先停止再启动。</p>
      <div className="wb-actions">
        <button type="button" className="wb-btn" onClick={onCancel} disabled={saving}>
          取消
        </button>
        <button type="button" className="wb-btn wb-btn--primary" onClick={() => void submit()} disabled={saving}>
          {saving ? '保存中…' : '保存渠道'}
        </button>
      </div>
    </section>
  )
}
