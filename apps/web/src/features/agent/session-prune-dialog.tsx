/**
 * 清理 Agent 历史会话的确认弹层。
 *
 * 单独成模块并从 Agent 面板 `lazy()` 加载：入口 JS 预算只剩几 KB，弹层代码与样式
 * 只在用户点“清理历史会话”时才拉。交互仍是先预演、再确认，至少填一条保留规则。
 */

import { useState } from 'react'
import '../../styles/agent-modal.css'
import type { AgentSessionPruneResult } from '../../generated'
import { dispatch } from '../../lib/ipc'

export function SessionPruneDialog({
  onClose,
  onDone,
}: {
  onClose: () => void
  onDone: (result: AgentSessionPruneResult) => void
}) {
  const [maxCount, setMaxCount] = useState('')
  const [maxAgeDays, setMaxAgeDays] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [preview, setPreview] = useState<AgentSessionPruneResult | null>(null)
  const [done, setDone] = useState<AgentSessionPruneResult | null>(null)

  function values(): { maxCount: number | null; maxAgeDays: number | null } | string {
    const countText = maxCount.trim()
    const ageText = maxAgeDays.trim()
    if (!countText && !ageText) return '至少填写一条：最多保留条数或最多保留天数。'
    const count = countText ? Number(countText) : null
    const age = ageText ? Number(ageText) : null
    if (count !== null && (!Number.isInteger(count) || count < 1)) {
      return '最多保留条数必须是正整数。'
    }
    if (age !== null && (!Number.isInteger(age) || age < 1)) {
      return '最多保留天数必须是正整数。'
    }
    return { maxCount: count, maxAgeDays: age }
  }

  async function run(dryRun: boolean): Promise<void> {
    const input = values()
    if (typeof input === 'string') {
      setError(input)
      return
    }
    setBusy(true)
    setError(null)
    try {
      const result = await dispatch({
        type: 'agent_sessions_prune',
        maxCount: input.maxCount,
        maxAgeDays: input.maxAgeDays,
        dryRun,
      })
      if (dryRun) {
        setPreview(result)
      } else {
        setDone(result)
        onDone(result)
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="agent-modal" role="dialog" aria-modal="true" aria-label="清理历史会话">
      <div className="agent-modal__card">
        <h3>清理历史会话</h3>
        <p className="agent-modal__hint">
          只删本机 <code>agent_sessions</code> 目录里的会话文件；正在跑的会话会跳过。
          先预演看清楚命中多少，再确认删除。两条都留空不会提交。
        </p>
        <label className="agent-modal__field">
          <span>最多保留条数</span>
          <input
            type="number"
            min={1}
            value={maxCount}
            placeholder="例如 50；留空 = 不按条数"
            onChange={(event) => {
              setMaxCount(event.target.value)
              setPreview(null)
              setDone(null)
            }}
          />
        </label>
        <label className="agent-modal__field">
          <span>最多保留天数</span>
          <input
            type="number"
            min={1}
            value={maxAgeDays}
            placeholder="例如 30；留空 = 不按天数"
            onChange={(event) => {
              setMaxAgeDays(event.target.value)
              setPreview(null)
              setDone(null)
            }}
          />
        </label>
        {error !== null ? (
          <p className="agent-modal__error" role="alert">
            {error}
          </p>
        ) : null}
        {preview !== null ? (
          <p className="agent-modal__status" role="status">
            预演：命中 {preview.candidates} 个，其中运行中跳过 {preview.skippedBusy} 个；还没有删除。
          </p>
        ) : null}
        {done !== null ? (
          <p className="agent-modal__status" role="status">
            已删除 {done.removed.length} 个，运行中跳过 {done.skippedBusy} 个。
          </p>
        ) : null}
        <div className="agent-modal__actions">
          <button type="button" className="button button--ghost" onClick={onClose} disabled={busy}>
            关闭
          </button>
          <button type="button" className="button button--ghost" onClick={() => void run(true)} disabled={busy}>
            {busy ? '处理中…' : '预演'}
          </button>
          <button
            type="button"
            className="button"
            onClick={() => void run(false)}
            disabled={busy || preview === null || preview.candidates === 0 || done !== null}
            title={preview === null ? '先预演再确认删除' : undefined}
          >
            确认删除
          </button>
        </div>
      </div>
    </div>
  )
}
