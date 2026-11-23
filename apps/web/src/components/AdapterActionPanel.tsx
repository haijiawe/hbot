import { useState } from 'react'
import { Icon } from './Icon'
import { useStore } from '../store'
import { MINECRAFT_ACTIONS } from '../platformCapabilities'
import type { AdapterAction, AdapterInstance } from '../types'

/** 非 connected 时返回禁用原因；null 表示可以执行 */
export function adapterActionDisabledReason(adapter: AdapterInstance | null | undefined): string | null {
  if (!adapter) return '运行层未返回适配器状态'
  if (adapter.implemented === false || adapter.state === 'not_implemented') return '适配器未实现，无法执行动作'
  if (adapter.state !== 'connected') return adapter.lastError?.message || adapter.reason || '未连接，无法执行'
  return null
}

/** 运行层返回的 actions 优先；Minecraft 兼容旧清单以补齐表单字段。 */
function actionDefs(adapter: AdapterInstance): AdapterAction[] {
  const actions = adapter.actions || []
  if (actions.length === 0) return adapter.platform === 'minecraft' ? MINECRAFT_ACTIONS : []
  return actions.map((action) => {
    if ((action.fields || []).length > 0) return action
    const legacy = MINECRAFT_ACTIONS.find((x) => x.id === action.id)
    return legacy ? { ...action, fields: legacy.fields } : { ...action, fields: [] }
  })
}

/**
 * 适配器出站动作面板（Minecraft / NapCat 等由运行层 status().actions 驱动）。
 * 写动作经运行层 POST /api/adapters/:botId/action 下发；非 connected 一律禁用，
 * 结果区只展示运行层返回的真实结果或错误，不在前端伪造成功。
 */
export function AdapterActionPanel({ adapter }: { adapter: AdapterInstance }) {
  const runAdapterAction = useStore((s) => s.runAdapterAction)
  const [busy, setBusy] = useState<string | null>(null)
  const [forms, setForms] = useState<Record<string, Record<string, string>>>({})
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null)

  const reason = adapterActionDisabledReason(adapter)
  const defs = actionDefs(adapter)

  const setField = (actionId: string, key: string, value: string) => {
    setForms((prev) => ({ ...prev, [actionId]: { ...(prev[actionId] || {}), [key]: value } }))
  }

  const submit = async (actionId: string) => {
    const def = defs.find((d) => d.id === actionId)
    const form = forms[actionId] || {}
    const args: Record<string, string> = {}
    for (const f of def?.fields || []) {
      const v = (form[f.key] || '').trim()
      if (v) args[f.key] = v
    }
    setBusy(actionId)
    setResult(null)
    const res = await runAdapterAction(adapter.botId, actionId, args)
    setBusy(null)
    if (res.ok) {
      const body = res.result === undefined ? {} : res.result
      setResult({
        ok: true,
        text: `动作执行成功${res.latencyMs != null ? ` · ${res.latencyMs}ms` : ''}\n${JSON.stringify(body, null, 2)}`,
      })
    } else {
      setResult({ ok: false, text: res.error || `动作失败（HTTP ${res.status ?? '—'}）` })
    }
  }

  if (defs.length === 0) return null

  return (
    <div className="game-actions">
      <div className="game-actions-head">
        <span className="panel-sub">适配器动作 · 经运行层真实下发</span>
        {reason && (
          <span className="adapter-badge" data-state="credentials_missing">
            <Icon name="alert" size={11} />
            {reason}
          </span>
        )}
      </div>
      {defs.map((def) => (
        <div className="game-action" key={def.id}>
          <div className="game-action-row">
            <b>{def.label}</b>
            {def.risk && <span className="game-action-risk" data-risk={def.risk}>{def.risk === 'write' ? '写操作' : '只读'}</span>}
            <code>{def.argsHint}</code>
          </div>
          <div className="game-action-fields">
            {(def.fields || []).map((f) => (
              f.type === 'textarea' ? (
                <textarea
                  key={f.key}
                  className="game-action-input"
                  placeholder={f.placeholder}
                  aria-label={f.label}
                  rows={2}
                  disabled={reason !== null}
                  value={forms[def.id]?.[f.key] || ''}
                  onChange={(e) => setField(def.id, f.key, e.target.value)}
                />
              ) : (
                <input
                  key={f.key}
                  className="game-action-input"
                  type={f.type === 'number' ? 'number' : 'text'}
                  placeholder={f.placeholder}
                  aria-label={f.label}
                  disabled={reason !== null}
                  value={forms[def.id]?.[f.key] || ''}
                  onChange={(e) => setField(def.id, f.key, e.target.value)}
                />
              )
            ))}
            <button
              className="btn btn--sm"
              disabled={reason !== null || busy !== null}
              onClick={() => void submit(def.id)}
            >
              <Icon name="send" size={12} />
              {busy === def.id ? '执行中…' : '执行'}
            </button>
          </div>
        </div>
      ))}
      {result && (
        <div className="game-action-result" data-ok={result.ok}>
          <pre>{result.text}</pre>
        </div>
      )}
    </div>
  )
}
