/**
 * 工坊项目元数据编辑（批次 1B）。
 *
 * 只写 `.hbot/studio.json`，读模型仍以 `studio_project` 为准：保存后重新拉快照，
 * 不在前端拼一份“看起来保存成功”的本地副本。`patch` 语义由后端保证；这里只负责
 * 把列表编辑器（channels / limits / plan / artifacts / checks）变成真实数组。
 */

import { useEffect, useState } from 'react'
import type { CommandInputs, StudioProjectView } from '../../lib/ipc'
import { errorMessage } from '../../lib/format'
import { formatTime } from '../../lib/project-facts'
import { patchStudioProject } from '../../lib/hub-api'

type Patch = CommandInputs['studio_project_set']

function newId(prefix: string): string {
  const uuid = globalThis.crypto?.randomUUID?.()
  return uuid === undefined ? `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}` : uuid
}

function useStudioPatch(snapshot: StudioProjectView, onReload: () => Promise<void>) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)

  async function save(patch: Patch): Promise<boolean> {
    if (busy) return false
    setBusy(true)
    setError(null)
    setSaved(false)
    try {
      await patchStudioProject({ ...patch, baseHash: snapshot.studioHash })
      await onReload()
      setSaved(true)
      return true
    } catch (reason) {
      setError(errorMessage(reason))
      return false
    } finally {
      setBusy(false)
    }
  }

  return { busy, error, saved, save }
}

function Feedback({ patch }: { patch: ReturnType<typeof useStudioPatch> }) {
  if (patch.error !== null) {
    return <p className="bd-form-error" role="alert">{patch.error}</p>
  }
  if (patch.saved) return <p className="bd-form-success">已保存到 <code>.hbot/studio.json</code>。</p>
  return null
}

interface EditorProps {
  snapshot: StudioProjectView
  onReload: () => Promise<void>
}

/** 蓝图面：项目简述、验收、版本、渠道、预算、策略。 */
export function StudioBriefEditor({ snapshot, onReload }: EditorProps) {
  const [brief, setBrief] = useState(snapshot.brief)
  const [success, setSuccess] = useState(snapshot.success)
  const [version, setVersion] = useState(snapshot.version)
  const [channels, setChannels] = useState<string[]>(snapshot.channels)
  const [limits, setLimits] = useState(snapshot.limits)
  const [policy, setPolicy] = useState(snapshot.policy)
  const patch = useStudioPatch(snapshot, onReload)

  useEffect(() => {
    setBrief(snapshot.brief)
    setSuccess(snapshot.success)
    setVersion(snapshot.version)
    setChannels(snapshot.channels)
    setLimits(snapshot.limits)
    setPolicy(snapshot.policy)
  }, [snapshot])

  function reset(): void {
    setBrief(snapshot.brief)
    setSuccess(snapshot.success)
    setVersion(snapshot.version)
    setChannels(snapshot.channels)
    setLimits(snapshot.limits)
    setPolicy(snapshot.policy)
  }

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div>
          <h2>项目元数据</h2>
          <p>写给 <code>.hbot/studio.json</code>；不覆盖未知字段。预算只是说明，不改变运行时限额。</p>
        </div>
        <span className="bd-chip">手工维护</span>
      </header>
      <div className="bd-form-stack">
        <label>
          项目简述（≤2000）
          <textarea value={brief} maxLength={2000} onChange={(event) => setBrief(event.target.value)} />
        </label>
        <label>
          验收标准（≤2000）
          <textarea value={success} maxLength={2000} onChange={(event) => setSuccess(event.target.value)} />
        </label>
        <label>
          版本说明（≤64）
          <input value={version} maxLength={64} onChange={(event) => setVersion(event.target.value)} />
        </label>

        <div className="bd-meta-list">
          <div className="bd-meta-list__head">
            <b>渠道</b>
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              onClick={() => setChannels((current) => [...current, ''])}
              disabled={channels.length >= 12}
            >
              添加渠道
            </button>
          </div>
          <p className="bd-note">列表编辑器；不按逗号分隔，最多 12 项。</p>
          {channels.length === 0 ? (
            <p className="bd-inline-empty">没有渠道说明。</p>
          ) : (
            channels.map((channel, index) => (
              <div className="bd-meta-row" key={`channel-${index}`}>
                <input
                  value={channel}
                  maxLength={64}
                  placeholder="例如 客服群 / 官网入口"
                  onChange={(event) =>
                    setChannels((current) => current.map((item, i) => (i === index ? event.target.value : item)))
                  }
                />
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => setChannels((current) => current.filter((_, i) => i !== index))}
                >
                  删除
                </button>
              </div>
            ))
          )}
        </div>

        <div className="bd-meta-list">
          <div className="bd-meta-list__head">
            <b>预算说明</b>
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              onClick={() => setLimits((current) => [...current, { key: '', value: '' }])}
              disabled={limits.length >= 24}
            >
              添加预算项
            </button>
          </div>
          <p className="bd-note">key / value 行；不解析成数字，也不参与运行时执行。</p>
          {limits.length === 0 ? (
            <p className="bd-inline-empty">没有预算说明。</p>
          ) : (
            limits.map((limit, index) => (
              <div className="bd-meta-row" key={`limit-${index}`}>
                <input
                  value={limit.key}
                  maxLength={64}
                  placeholder="日 token"
                  onChange={(event) =>
                    setLimits((current) =>
                      current.map((item, i) => (i === index ? { ...item, key: event.target.value } : item)),
                    )
                  }
                />
                <input
                  value={limit.value}
                  maxLength={256}
                  placeholder="例如 200k"
                  onChange={(event) =>
                    setLimits((current) =>
                      current.map((item, i) => (i === index ? { ...item, value: event.target.value } : item)),
                    )
                  }
                />
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => setLimits((current) => current.filter((_, i) => i !== index))}
                >
                  删除
                </button>
              </div>
            ))
          )}
        </div>

        <label>
          策略说明（≤4000）
          <textarea value={policy} maxLength={4000} onChange={(event) => setPolicy(event.target.value)} />
        </label>
      </div>
      <Feedback patch={patch} />
      <div className="bd-form-actions">
        <button type="button" className="bd-btn" onClick={reset} disabled={patch.busy}>
          重置
        </button>
        <button
          type="button"
          className="bd-btn bd-btn--primary"
          disabled={patch.busy}
          onClick={() =>
            void patch.save({
              brief,
              success,
              version,
              channels: channels.filter((item) => item.trim().length > 0),
              limits: limits.filter((item) => item.key.trim().length > 0),
              policy,
            })
          }
        >
          {patch.busy ? '保存中…' : '保存元数据'}
        </button>
      </div>
    </section>
  )
}

/** 工作窗口：计划步骤。 */
export function StudioPlanEditor({ snapshot, onReload }: EditorProps) {
  const [plan, setPlan] = useState(snapshot.plan)
  const patch = useStudioPatch(snapshot, onReload)

  useEffect(() => {
    setPlan(snapshot.plan)
  }, [snapshot])

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div><h2>计划步骤</h2><p>手工维护；Agent 工具步骤在下方“自动汇总”里只读展示，不写回本文件。</p></div>
        <button
          type="button"
          className="bd-btn bd-btn--sm"
          disabled={plan.length >= 200}
          onClick={() => setPlan((current) => [...current, { id: newId('plan'), title: '', status: 'todo', note: '' }])}
        >
          添加步骤
        </button>
      </header>
      {plan.length === 0 ? (
        <p className="bd-inline-empty">还没有计划步骤。</p>
      ) : (
        <div className="bd-form-stack">
          {plan.map((item, index) => (
            <div className="bd-meta-card" key={item.id}>
              <input
                value={item.title}
                maxLength={200}
                placeholder="步骤标题"
                onChange={(event) =>
                  setPlan((current) =>
                    current.map((row, i) => (i === index ? { ...row, title: event.target.value } : row)),
                  )
                }
              />
              <div className="bd-meta-row">
                <select
                  value={item.status}
                  onChange={(event) =>
                    setPlan((current) =>
                      current.map((row, i) => (i === index ? { ...row, status: event.target.value } : row)),
                    )
                  }
                >
                  <option value="todo">待做</option>
                  <option value="doing">进行中</option>
                  <option value="done">完成</option>
                  <option value="blocked">阻塞</option>
                </select>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => setPlan((current) => current.filter((_, i) => i !== index))}
                >
                  删除
                </button>
              </div>
              <textarea
                value={item.note}
                maxLength={1000}
                placeholder="备注"
                onChange={(event) =>
                  setPlan((current) =>
                    current.map((row, i) => (i === index ? { ...row, note: event.target.value } : row)),
                  )
                }
              />
            </div>
          ))}
        </div>
      )}
      <Feedback patch={patch} />
      <div className="bd-form-actions">
        <button
          type="button"
          className="bd-btn bd-btn--primary"
          disabled={patch.busy}
          onClick={() => void patch.save({ plan: plan.filter((item) => item.title.trim().length > 0) })}
        >
          {patch.busy ? '保存中…' : '保存计划'}
        </button>
      </div>
    </section>
  )
}

/** 工作窗口：制品登记。 */
export function StudioArtifactEditor({ snapshot, onReload, onOpenCode }: EditorProps & { onOpenCode: (path?: string) => void }) {
  const [artifacts, setArtifacts] = useState(snapshot.artifacts)
  const patch = useStudioPatch(snapshot, onReload)

  useEffect(() => {
    setArtifacts(snapshot.artifacts)
  }, [snapshot])

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div><h2>制品登记</h2><p>路径必须是项目内相对路径；只登记，不执行发布。</p></div>
        <button
          type="button"
          className="bd-btn bd-btn--sm"
          disabled={artifacts.length >= 200}
          onClick={() =>
            setArtifacts((current) => [...current, { id: newId('artifact'), path: '', kind: 'source', note: '' }])
          }
        >
          添加制品
        </button>
      </header>
      {artifacts.length === 0 ? (
        <p className="bd-inline-empty">还没有登记制品。</p>
      ) : (
        <div className="bd-form-stack">
          {artifacts.map((item, index) => (
            <div className="bd-meta-card" key={item.id}>
              <div className="bd-meta-row">
                <input
                  value={item.path}
                  maxLength={500}
                  placeholder="src/main.ts"
                  onChange={(event) =>
                    setArtifacts((current) =>
                      current.map((row, i) => (i === index ? { ...row, path: event.target.value } : row)),
                    )
                  }
                />
                <input
                  value={item.kind}
                  maxLength={32}
                  placeholder="source / release"
                  onChange={(event) =>
                    setArtifacts((current) =>
                      current.map((row, i) => (i === index ? { ...row, kind: event.target.value } : row)),
                    )
                  }
                />
              </div>
              <div className="bd-meta-row">
                <input
                  value={item.note}
                  maxLength={1000}
                  placeholder="备注"
                  onChange={(event) =>
                    setArtifacts((current) =>
                      current.map((row, i) => (i === index ? { ...row, note: event.target.value } : row)),
                    )
                  }
                />
                <button type="button" className="bd-btn bd-btn--sm" onClick={() => onOpenCode(item.path)}>
                  打开
                </button>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => setArtifacts((current) => current.filter((_, i) => i !== index))}
                >
                  删除
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
      <Feedback patch={patch} />
      <div className="bd-form-actions">
        <button
          type="button"
          className="bd-btn bd-btn--primary"
          disabled={patch.busy}
          onClick={() => void patch.save({ artifacts: artifacts.filter((item) => item.path.trim().length > 0) })}
        >
          {patch.busy ? '保存中…' : '保存制品'}
        </button>
      </div>
    </section>
  )
}

/** 工作窗口：检查项（手工维护，不自动跑）。 */
export function StudioCheckEditor({ snapshot, onReload }: EditorProps) {
  const [checks, setChecks] = useState(snapshot.checks)
  const patch = useStudioPatch(snapshot, onReload)

  useEffect(() => {
    setChecks(snapshot.checks)
  }, [snapshot])

  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div><h2>检查项</h2><p>手工维护；没有 runner 的检查保持 <code>unknown</code>，不画假通过。</p></div>
        <button
          type="button"
          className="bd-btn bd-btn--sm"
          disabled={checks.length >= 200}
          onClick={() => setChecks((current) => [...current, { id: newId('check'), name: '', status: 'unknown', detail: '' }])}
        >
          添加检查
        </button>
      </header>
      {checks.length === 0 ? (
        <p className="bd-inline-empty">还没有检查项。</p>
      ) : (
        <div className="bd-form-stack">
          {checks.map((item, index) => (
            <div className="bd-meta-card" key={item.id}>
              <div className="bd-meta-row">
                <input
                  value={item.name}
                  maxLength={200}
                  placeholder="检查项名称"
                  onChange={(event) =>
                    setChecks((current) =>
                      current.map((row, i) => (i === index ? { ...row, name: event.target.value } : row)),
                    )
                  }
                />
                <select
                  value={item.status}
                  onChange={(event) =>
                    setChecks((current) =>
                      current.map((row, i) => (i === index ? { ...row, status: event.target.value } : row)),
                    )
                  }
                >
                  <option value="unknown">未验证</option>
                  <option value="pass">通过</option>
                  <option value="fail">失败</option>
                  <option value="skip">跳过</option>
                </select>
                <button
                  type="button"
                  className="bd-btn bd-btn--sm"
                  onClick={() => setChecks((current) => current.filter((_, i) => i !== index))}
                >
                  删除
                </button>
              </div>
              <textarea
                value={item.detail}
                maxLength={2000}
                placeholder="详情 / 证据"
                onChange={(event) =>
                  setChecks((current) =>
                    current.map((row, i) => (i === index ? { ...row, detail: event.target.value } : row)),
                  )
                }
              />
            </div>
          ))}
        </div>
      )}
      <Feedback patch={patch} />
      <div className="bd-form-actions">
        <button
          type="button"
          className="bd-btn bd-btn--primary"
          disabled={patch.busy}
          onClick={() => void patch.save({ checks: checks.filter((item) => item.name.trim().length > 0) })}
        >
          {patch.busy ? '保存中…' : '保存检查'}
        </button>
      </div>
    </section>
  )
}

/**
 * 工作窗口的自动汇总：Agent 工具步骤、发布/文件制品、健康与评测检查。
 *
 * 全部只读：来源是已落盘会话历史、`release_list` 与 `.hbot/evaluations.json`，
 * 不写回 `.hbot/studio.json`。没有数据时显示空态，不拿手工计划冒充自动步骤。
 */
export function StudioAutoSummary({
  snapshot,
  onOpenCode,
}: {
  snapshot: StudioProjectView
  onOpenCode: (path?: string) => void
}) {
  // 旧快照/手写夹具可能没有 2A 新增字段；缺字段按空展示，不把整张工作面炸掉。
  const agentSteps = snapshot.agentSteps ?? []
  const derivedArtifacts = snapshot.derivedArtifacts ?? []
  const derivedChecks = snapshot.derivedChecks ?? []
  return (
    <section className="bd-card">
      <header className="bd-card__head">
        <div>
          <h2>自动汇总</h2>
          <p>只读投影：Agent 工具步骤、发布版本/文件变更、运行健康态与最近一次评测；不写回 studio.json。</p>
        </div>
        <span className="bd-chip">只读</span>
      </header>

      <div className="bd-meta-list">
        <div className="bd-meta-list__head">
          <b>Agent 执行步骤（{agentSteps.length}）</b>
          <span className="bd-chip">来源 agent · 最近 30 条</span>
        </div>
        {agentSteps.length === 0 ? (
          <p className="bd-inline-empty">还没有已落盘的 Agent 工具步骤。这里不生成占位步骤。</p>
        ) : (
          agentSteps.map((step) => (
            <div className="bd-meta-row" key={step.id}>
              <span className={step.status === 'failed' ? 'bd-chip bd-chip--danger' : 'bd-chip'}>{step.status}</span>
              <span><b>{step.title}</b> · {step.detail}</span>
              <span className="bd-note">{formatTime(step.at)}</span>
            </div>
          ))
        )}
      </div>

      <div className="bd-meta-list">
        <div className="bd-meta-list__head">
          <b>自动制品（{derivedArtifacts.length}）</b>
          <span className="bd-chip">release_list + agent 文件变更</span>
        </div>
        {derivedArtifacts.length === 0 ? (
          <p className="bd-inline-empty">还没有发布版本，也没有 Agent 成功写过的文件。</p>
        ) : (
          derivedArtifacts.map((item) => (
            <div className="bd-meta-row" key={item.id}>
              <span className="bd-chip">{item.kind}</span>
              <span><b>{item.path === '' ? item.note : item.path}</b> · {item.source}</span>
              {item.path === '' ? null : (
                <button type="button" className="bd-btn bd-btn--sm" onClick={() => onOpenCode(item.path)}>
                  打开
                </button>
              )}
              <span className="bd-note">{formatTime(item.at)}</span>
            </div>
          ))
        )}
      </div>

      <div className="bd-meta-list">
        <div className="bd-meta-list__head">
          <b>自动检查（{derivedChecks.length}）</b>
          <span className="bd-chip">health + evaluation</span>
        </div>
        {derivedChecks.length === 0 ? (
          <p className="bd-inline-empty">还没有运行中的 Bot，也没有已落盘的评测结果。</p>
        ) : (
          derivedChecks.map((item) => (
            <div className="bd-meta-row" key={item.id}>
              <span className={item.status === 'fail' ? 'bd-chip bd-chip--danger' : 'bd-chip'}>{item.status}</span>
              <span><b>{item.name}</b> · {item.detail}</span>
              <span className="bd-note">{item.source} · {formatTime(item.at)}</span>
            </div>
          ))
        )}
      </div>
    </section>
  )
}
