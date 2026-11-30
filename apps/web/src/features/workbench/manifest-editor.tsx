/**
 * `hbot.json` 的声明 / 授权编辑器。
 *
 * 只替换 `capabilities` 与 `permissions` 两个对象，不重建整份清单：
 * - 常用布尔能力用勾选框，避免让用户记字段层级；
 * - 定时器、作业、Webhook、通知等结构复杂的块放在高级 JSON 里，字段仍可完整编辑；
 * - 保存前把 JSON 交给核心按强类型重解析 + `Manifest::validate`，不过就完全不写盘；
 * - 写盘带 `baseHash`，外部改过 `hbot.json` 时返回冲突，不覆盖。
 *
 * 这里**不**把“声明”显示成“已就绪”：真正装配仍在运行时，页面下方单独说明。
 */

import { useState } from 'react'
import { errorMessage } from '../../lib/format'
import { saveBotManifest } from '../../lib/hub-api'
import type { BotManifestSaveResult } from '../../lib/ipc'

type JsonObject = Record<string, unknown>

const BOOL_CAPS: { path: string[]; label: string; hint: string }[] = [
  { path: ['state', 'kv'], label: 'KV 键值', hint: 'ctx.state.kv' },
  { path: ['state', 'history'], label: '对话历史', hint: 'ctx.state.history' },
  { path: ['state', 'sql'], label: 'SQLite', hint: 'ctx.sql' },
  { path: ['state', 'session'], label: '会话状态', hint: 'ctx.state.session' },
  { path: ['state', 'files', 'read'], label: '读项目文件', hint: 'ctx.state.files.read' },
  { path: ['state', 'files', 'write'], label: '写项目文件', hint: 'ctx.state.files.write' },
  { path: ['ai'], label: '模型调用', hint: 'ctx.ai' },
  { path: ['send'], label: '主动发消息', hint: 'ctx.send' },
]

const DEVICE_SUBS = ['screen', 'ocr', 'input', 'window', 'clipboard'] as const
const DEVICE_LABELS: Record<string, string> = {
  screen: '截图',
  ocr: '读屏文字',
  input: '键鼠注入',
  window: '窗口操作',
  clipboard: '剪贴板',
}

function objectOf(value: unknown): JsonObject | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as JsonObject)
    : null
}

function parseObject(text: string, label: string): JsonObject {
  let value: unknown
  try {
    value = JSON.parse(text)
  } catch (cause: unknown) {
    throw new Error(`${label} 不是合法 JSON：${errorMessage(cause)}`)
  }
  const object = objectOf(value)
  if (object === null) throw new Error(`${label} 必须是 JSON 对象。`)
  return object
}

function pathValue(object: JsonObject, path: string[]): unknown {
  let current: unknown = object
  for (const key of path) {
    const record = objectOf(current)
    if (record === null) return undefined
    current = record[key]
  }
  return current
}

function withPath(object: JsonObject, path: string[], value: unknown): JsonObject {
  if (path.length === 0) return object
  const [head, ...tail] = path
  if (head === undefined) return object
  const next = { ...object }
  if (tail.length === 0) {
    next[head] = value
  } else {
    next[head] = withPath(objectOf(next[head]) ?? {}, tail, value)
  }
  return next
}

function lines(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== '')
}

function pretty(value: unknown): string {
  return JSON.stringify(value, null, 2)
}

export function ManifestEditor({
  botId,
  baseHash,
  capabilities,
  permissions,
  onSaved,
  onCancel,
}: {
  botId: string
  baseHash: string | null
  capabilities: JsonObject
  permissions: JsonObject
  onSaved: (result: BotManifestSaveResult) => void
  onCancel: () => void
}) {
  const [capsText, setCapsText] = useState(() => pretty(capabilities))
  const [permText, setPermText] = useState(() => pretty(permissions))
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const caps = (() => {
    try {
      return parseObject(capsText, 'capabilities')
    } catch {
      return null
    }
  })()
  const perms = (() => {
    try {
      return parseObject(permText, 'permissions')
    } catch {
      return null
    }
  })()

  function toggleCapability(path: string[]) {
    if (caps === null) return
    const current = pathValue(caps, path) === true
    setCapsText(pretty(withPath(caps, path, !current)))
    setError(null)
  }

  function updateHttp(value: string) {
    if (perms === null) return
    setPermText(pretty({ ...perms, http: lines(value) }))
    setError(null)
  }

  function toggleDeviceSub(sub: string) {
    if (perms === null) return
    const device = objectOf(perms.device) ?? {}
    const current = Array.isArray(device.sub)
      ? device.sub.filter((item): item is string => typeof item === 'string')
      : []
    const next = current.includes(sub)
      ? current.filter((item) => item !== sub)
      : [...current, sub]
    setPermText(pretty({ ...perms, device: { ...device, sub: next } }))
    setError(null)
  }

  function updateDeviceApps(value: string) {
    if (perms === null) return
    const device = objectOf(perms.device) ?? {}
    setPermText(pretty({ ...perms, device: { ...device, apps: lines(value) } }))
    setError(null)
  }

  async function submit() {
    if (saving) return
    let capsObject: JsonObject
    let permObject: JsonObject
    try {
      capsObject = parseObject(capsText, 'capabilities')
      permObject = parseObject(permText, 'permissions')
    } catch (cause: unknown) {
      setError(errorMessage(cause))
      return
    }
    setSaving(true)
    setError(null)
    try {
      onSaved(await saveBotManifest(botId, capsObject, permObject, baseHash))
    } catch (cause: unknown) {
      setError(errorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  const httpHosts = Array.isArray(perms?.http)
    ? perms.http.filter((item): item is string => typeof item === 'string')
    : []
  const device = objectOf(perms?.device)
  const deviceSubs = Array.isArray(device?.sub)
    ? device.sub.filter((item): item is string => typeof item === 'string')
    : []
  const deviceApps = Array.isArray(device?.apps)
    ? device.apps.filter((item): item is string => typeof item === 'string')
    : []

  return (
    <section className="wb-card wb-manifest-editor" aria-label="编辑能力声明与授权">
      <div className="wb-manifest-editor__head">
        <div>
          <div className="wb-card__title">编辑声明与授权</div>
          <p className="wb-note">
            只改 `capabilities` 与 `permissions`；`name`、`persona` 等其他已声明字段原样保留，
            未知字段会被核心拒绝。定时器、作业、Webhook、通知在高级 JSON 里完整编辑。
          </p>
        </div>
        <div className="wb-actions">
          <button type="button" className="wb-btn" onClick={onCancel} disabled={saving}>
            取消
          </button>
          <button
            type="button"
            className="wb-btn wb-btn--primary"
            onClick={() => void submit()}
            disabled={saving}
          >
            {saving ? '校验并保存…' : '校验并保存'}
          </button>
        </div>
      </div>

      {error !== null ? (
        <p className="wb-error" role="alert">
          {error}
        </p>
      ) : null}

      <fieldset className="wb-manifest-editor__fieldset">
        <legend>常用能力</legend>
        <p className="wb-note">只列一组布尔开关；未列出的能力仍在下方 JSON 里可编辑。</p>
        <div className="wb-manifest-editor__checks">
          {BOOL_CAPS.map((item) => {
            const checked = caps !== null && pathValue(caps, item.path) === true
            return (
              <label key={item.path.join('.')} className="wb-check">
                <input
                  type="checkbox"
                  checked={checked}
                  disabled={caps === null}
                  onChange={() => toggleCapability(item.path)}
                />
                <span>
                  {item.label}
                  <code>{item.hint}</code>
                </span>
              </label>
            )
          })}
        </div>
      </fieldset>

      <fieldset className="wb-manifest-editor__fieldset">
        <legend>授权</legend>
        <label className="wb-field">
          <span>HTTP 主机</span>
          <textarea
            className="wb-input"
            rows={3}
            value={httpHosts.join('\n')}
            disabled={perms === null}
            onChange={(event) => updateHttp(event.target.value)}
            placeholder="api.example.com&#10;*.example.org"
          />
          <small>每行一个；空 = 不允许任何 HTTP 目标。</small>
        </label>
        <div className="wb-manifest-editor__checks">
          {DEVICE_SUBS.map((sub) => (
            <label key={sub} className="wb-check">
              <input
                type="checkbox"
                checked={deviceSubs.includes(sub)}
                disabled={perms === null}
                onChange={() => toggleDeviceSub(sub)}
              />
              <span>
                {DEVICE_LABELS[sub] ?? sub}
                <code>{sub}</code>
              </span>
            </label>
          ))}
        </div>
        <label className="wb-field">
          <span>设备可操作应用</span>
          <textarea
            className="wb-input"
            rows={2}
            value={deviceApps.join('\n')}
            disabled={perms === null}
            onChange={(event) => updateDeviceApps(event.target.value)}
            placeholder="game.exe&#10;chrome.exe"
          />
          <small>每行一个进程名；还要宿主设置与限时设备会话同时放行。</small>
        </label>
      </fieldset>

      <details className="wb-manifest-editor__advanced">
        <summary>高级 JSON（定时器 / 作业 / Webhook / 通知）</summary>
        <label className="wb-field">
          <span>capabilities</span>
          <textarea
            className="wb-input wb-input--mono"
            rows={14}
            value={capsText}
            onChange={(event) => {
              setCapsText(event.target.value)
              setError(null)
            }}
            spellCheck={false}
          />
        </label>
        <label className="wb-field">
          <span>permissions</span>
          <textarea
            className="wb-input wb-input--mono"
            rows={10}
            value={permText}
            onChange={(event) => {
              setPermText(event.target.value)
              setError(null)
            }}
            spellCheck={false}
          />
        </label>
      </details>
    </section>
  )
}
