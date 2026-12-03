/**
 * 角色扮演编辑面的共享件：保存状态、保存按钮组与字段标签。
 *
 * 独立出来是为了让各个编辑面（世界书、设置、变量、记忆、备份）可以拆文件而不
 * 互相 import，避免“编辑器 A 引 B、B 又引 A”的循环。
 */

import { useRef, useState } from 'react'
import { errorMessage } from '../../lib/format'
import { saveBotRoleplay } from '../../lib/hub-api'
import type { BotRoleplaySaveResult, BotRoleplaySection } from '../../lib/ipc'

export type SavePhase = 'idle' | 'saving' | 'saved' | 'error'

export interface SaveState {
  phase: SavePhase
  message: string
  backupPath: string | null
}

export const IDLE_SAVE: SaveState = { phase: 'idle', message: '', backupPath: null }

export function useRoleplaySave(botId: string, onSaved: (result: BotRoleplaySaveResult) => void) {
  const [state, setState] = useState<SaveState>(IDLE_SAVE)
  const busy = useRef(false)

  async function run(
    section: BotRoleplaySection,
    patch: unknown,
    baseHash: string | null,
  ): Promise<BotRoleplaySaveResult | null> {
    if (busy.current) return null
    busy.current = true
    setState({ phase: 'saving', message: '保存中…', backupPath: null })
    try {
      const result = await saveBotRoleplay(botId, section, patch, baseHash)
      onSaved(result)
      setState({
        phase: 'saved',
        message: result.backupPath ? `已保存；写前快照：${result.backupPath}` : '已保存；这次没有旧文件需要备份。',
        backupPath: result.backupPath,
      })
      return result
    } catch (cause: unknown) {
      setState({ phase: 'error', message: errorMessage(cause), backupPath: null })
      return null
    } finally {
      busy.current = false
    }
  }

  function clear() {
    setState(IDLE_SAVE)
  }

  return { state, saving: state.phase === 'saving', run, clear }
}

export function SaveNotice({ state }: { state: SaveState }) {
  if (state.phase === 'idle') return null
  return (
    <p
      className={`bd-rp-save bd-rp-save--${state.phase}`}
      role={state.phase === 'error' ? 'alert' : 'status'}
      aria-live="polite"
    >
      {state.message}
    </p>
  )
}

export function EditorActions({
  saving,
  onCancel,
  onSave,
}: {
  saving: boolean
  onCancel: () => void
  onSave: () => void
}) {
  return (
    <div className="bd-rp-edit__actions">
      <button type="button" className="bd-btn bd-btn--sm" onClick={onCancel} disabled={saving}>
        取消
      </button>
      <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" onClick={onSave} disabled={saving}>
        {saving ? '保存中…' : '保存'}
      </button>
    </div>
  )
}

export function Field({
  label,
  value,
  onChange,
  rows,
  hint,
}: {
  label: string
  value: string
  onChange: (value: string) => void
  rows?: number
  hint?: string
}) {
  return (
    <label className="bd-rp-field">
      <span>{label}</span>
      {rows === undefined ? (
        <input className="bd-input" value={value} onChange={(event) => onChange(event.target.value)} />
      ) : (
        <textarea className="bd-input" value={value} rows={rows} onChange={(event) => onChange(event.target.value)} />
      )}
      {hint ? <small>{hint}</small> : null}
    </label>
  )
}
