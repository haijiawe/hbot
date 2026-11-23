import { useState } from 'react'
import type { ReactElement } from 'react'
import { Icon } from './Icon'
import type { AgentChange, AgentRun, StudioProject } from '../types'

export type RunLedgerTab = 'task' | 'docs' | 'changes' | 'checks' | 'history'

const RUN_STATUS: Record<AgentRun['status'], string> = {
  running: '执行中',
  awaiting_approval: '等待审批',
  completed: '已完成',
  unverified: '未验证',
  failed: '失败',
  blocked: '被拦截',
  budget_exceeded: '超预算',
  cancelled: '已取消',
}

const CHECK_TEXT: Record<AgentRun['checks'][number]['state'], string> = {
  pass: '通过',
  fail: '失败',
  wait: '待运行',
  running: '运行中',
}

const kindText: Record<AgentChange['kind'], string> = {
  create: '新增',
  update: '更新',
  delete: '删除',
  external: '运行面',
}

const durationText = (ms?: number) => {
  if (!ms) return '—'
  return ms < 1000 ? `${ms}ms` : `${(ms / 1000).toFixed(1)}s`
}

const changeTone = (change: AgentChange) =>
  change.kind === 'create' ? 'pass' : change.kind === 'delete' ? 'fail' : change.kind === 'external' ? 'wait' : 'run'

const diffLineTone = (line: string) => (line.startsWith('+') ? 'add' : line.startsWith('-') ? 'del' : 'ctx')

function DiffView({ change }: { change: AgentChange }) {
  if (!change.diff) {
    return <div className="run-diff-empty">没有可展示的行级差异；该变更只影响运行面。</div>
  }
  return (
    <div className="run-diff" role="figure" aria-label={`${change.path} 的差异`}>
      {change.diff.split('\n').map((line, i) => (
        <div key={`${i}-${line.slice(0, 8)}`} className="run-diff-line" data-tone={diffLineTone(line)}>
          <span>{i + 1}</span>
          <code>{line || ' '}</code>
        </div>
      ))}
    </div>
  )
}

export function RunLedgerTabs({
  tab,
  onChange,
  run,
  runs,
  project,
}: {
  tab: RunLedgerTab
  onChange: (tab: RunLedgerTab) => void
  run: AgentRun | null
  runs: AgentRun[]
  project: StudioProject
}) {
  const passed = run?.checks.filter((x) => x.state === 'pass').length ?? project.checks.filter((x) => x.state === 'pass').length
  const total = run?.checks.length ?? project.checks.length
  const tabs: { key: RunLedgerTab; label: string; count?: string; tone?: string }[] = [
    { key: 'task', label: '任务', count: run ? `${run.plan.length} 步` : `${project.plan.length} 步` },
    { key: 'docs', label: '文档', count: String(project.design?.intents.length || 0) },
    { key: 'changes', label: '变更', count: String(run?.changes.length ?? 0), tone: run?.changes.length ? 'run' : undefined },
    { key: 'checks', label: '检查', count: `${passed}/${total}`, tone: passed === total && total > 0 ? 'pass' : 'wait' },
    { key: 'history', label: '记录', count: String(runs.length) },
  ]
  return (
    <div className="work-ledger-tabs" role="tablist" aria-label="Agent 运行账本">
      {tabs.map((item) => (
        <button
          key={item.key}
          role="tab"
          aria-selected={tab === item.key}
          data-active={tab === item.key}
          onClick={() => onChange(item.key)}
        >
          <span>{item.label}</span>
          {item.count && <b data-tone={item.tone}>{item.count}</b>}
        </button>
      ))}
      <div className="spacer" />
      {run && (
        <span className="work-ledger-run">
          <span className="dot" data-status={run.status === 'completed' ? 'online' : 'degraded'} />
          {RUN_STATUS[run.status]} · {run.createdAt}
        </span>
      )}
    </div>
  )
}


const finishedStatus = new Set<AgentRun['status']>(['completed', 'unverified', 'failed', 'cancelled', 'budget_exceeded', 'blocked'])

export function RunQualityStrip({ runs }: { runs: AgentRun[] }) {
  const finished = runs.filter((run) => finishedStatus.has(run.status))
  const successful = finished.filter((run) => run.status === 'completed' && (run.metrics ? run.metrics.success : true))
  const codeRuns = finished.filter((run) => (run.metrics?.changedPaths || 0) > 0)
  const firstPass = codeRuns.filter((run) => run.metrics?.firstPass)
  const regressions = codeRuns.filter((run) => (run.metrics?.failedChecks || 0) > 0)
  const durations = finished.map((run) => Number(run.metrics?.durationMs || 0)).filter((ms) => ms > 0)
  const avgDuration = durations.length ? Math.round(durations.reduce((sum, ms) => sum + ms, 0) / durations.length) : 0
  const rate = (numerator: number, denominator: number) => (denominator ? `${Math.round((numerator / denominator) * 100)}%` : '—')
  return (
    <div className="run-quality" aria-label="项目运行质量">
      <span className="run-quality-label">近 {finished.length} 次</span>
      <span title={`${successful.length}/${finished.length} 次完成且无失败检查`}><b>{rate(successful.length, finished.length)}</b>完成率</span>
      <span title={`${firstPass.length}/${codeRuns.length} 次有代码改动且首轮全过`}><b>{rate(firstPass.length, codeRuns.length)}</b>代码一次过</span>
      <span title={`${regressions.length}/${codeRuns.length} 次有代码改动且检查失败`}><b>{rate(regressions.length, codeRuns.length)}</b>回归失败</span>
      <span title={`${durations.length} 次有耗时的运行`}><b>{avgDuration ? durationText(avgDuration) : '—'}</b>平均耗时</span>
    </div>
  )
}

export function RunTaskSummary({ run, project }: { run: AgentRun | null; project: StudioProject }) {
  if (!run) {
    return (
      <div className="run-empty">
        <Icon name="sparkle" size={16} />
        <b>本轮还没有 Agent 运行</b>
        <span>在右侧描述目标；运行结束后，变更、检查证据和评审会落在这里。</span>
      </div>
    )
  }
  const metrics = run.metrics
  const review = run.review
  return (
    <div className="run-summary">
      <div className="run-summary-task">
        <span className="run-summary-label">任务单</span>
        <b>{run.message}</b>
        <small>{run.model} · {run.createdAt} · {project.name}</small>
      </div>
      <div className="run-summary-metrics">
        <div>
          <b>{metrics ? (metrics.success ? '成功' : '未完成') : '—'}</b>
          <span>任务结果</span>
        </div>
        <div>
          <b>{metrics ? (metrics.firstPass ? '是' : '否') : '—'}</b>
          <span>一次通过</span>
        </div>
        <div>
          <b>{durationText(metrics?.durationMs)}</b>
          <span>运行耗时</span>
        </div>
        <div>
          <b>{metrics?.changedPaths ?? 0}</b>
          <span>变更路径</span>
        </div>
      </div>
      {review && (
        <div className="run-review" data-verdict={review.verdict}>
          <div className="run-review-head">
            <span className="chip" data-tone={review.verdict === 'pass' ? 'pass' : review.verdict === 'fail' ? 'fail' : 'wait'}>
              确定性评审 · {review.verdict === 'pass' ? '通过' : review.verdict === 'fail' ? '未通过' : '待验证'}
            </span>
            <small>{review.at}</small>
          </div>
          <b>{review.summary}</b>
          {review.findings.length > 0 && (
            <div className="run-review-findings">
              {review.findings.map((item) => (
                <div key={item}>
                  <span>·</span>
                  {item}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  )
}

const inlineText = (text: string) =>
  text.replace(/`/g, '').replace(/\*\*/g, '').trim()

export function DocMarkdown({ source }: { source: string }) {
  const lines = source.split('\n')
  const blocks: ReactElement[] = []
  let i = 0
  let key = 0
  while (i < lines.length) {
    const line = lines[i]
    const trimmed = line.trim()
    if (!trimmed) {
      i += 1
      continue
    }
    if (trimmed.startsWith('|')) {
      const rows: string[][] = []
      while (i < lines.length && lines[i].trim().startsWith('|')) {
        const cells = lines[i].trim().split('|').slice(1, -1).map((x) => inlineText(x))
        if (!cells.every((x) => /^:?-{3,}:?$/.test(x))) rows.push(cells)
        i += 1
      }
      const [head, ...body] = rows
      blocks.push(
        <table key={`t-${key++}`} className="run-doc-table">
          {head && <thead><tr>{head.map((x, idx) => <th key={idx}>{x}</th>)}</tr></thead>}
          <tbody>
            {body.map((row, ridx) => (
              <tr key={ridx}>{row.map((x, idx) => <td key={idx}>{x}</td>)}</tr>
            ))}
          </tbody>
        </table>,
      )
      continue
    }
    if (trimmed.startsWith('#')) {
      const level = Math.min(3, trimmed.match(/#/g)?.length || 1)
      const text = inlineText(trimmed.replace(/^#+\s*/, ''))
      const Tag = (`h${level + 2}`) as 'h3' | 'h4' | 'h5'
      blocks.push(<Tag key={`h-${key++}`} className="run-doc-h">{text}</Tag>)
      i += 1
      continue
    }
    if (trimmed.startsWith('>')) {
      blocks.push(<blockquote key={`q-${key++}`} className="run-doc-quote">{inlineText(trimmed.slice(1))}</blockquote>)
      i += 1
      continue
    }
    if (/^(-|\d+\.)\s/.test(trimmed)) {
      const items: string[] = []
      while (i < lines.length && /^(-|\d+\.)\s/.test(lines[i].trim())) {
        items.push(inlineText(lines[i].trim().replace(/^(-|\d+\.)\s/, '')))
        i += 1
      }
      blocks.push(
        <ul key={`l-${key++}`} className="run-doc-list">
          {items.map((x, idx) => <li key={idx}>{x}</li>)}
        </ul>,
      )
      continue
    }
    blocks.push(<p key={`p-${key++}`} className="run-doc-p">{inlineText(trimmed)}</p>)
    i += 1
  }
  return <div className="run-doc-md">{blocks}</div>
}

export function RunDocsPanel({
  project,
  run,
  onAskDesign,
}: {
  project: StudioProject
  run: AgentRun | null
  onAskDesign: () => void
}) {
  const design = project.design
  return (
    <div className="run-docs">
      <section className="run-doc-card">
        <div className="run-doc-head">
          <div>
            <span className="run-summary-label">设计文档</span>
            <b>{design ? design.objective : '还没有设计文档'}</b>
            <small>
              {design ? `${design.version} · ${design.intents.length} 个意图 · ${design.acceptance.length} 条验收` : '先让 Agent 把用户想要什么写成文档'}
            </small>
          </div>
          <button className="btn btn--sm" onClick={onAskDesign}>让 Agent 重写</button>
        </div>
        {design ? (
          <>
            <div className="run-doc-meta">
              <span>{design.audience}</span>
              {(design.channels || []).map((x) => <span key={x}>{x}</span>)}
            </div>
            <DocMarkdown source={design.markdown} />
          </>
        ) : (
          <div className="run-empty">
            <b>设计文档是代码的上游</b>
            <span>它记录用户 / 玩家要什么；没有它，代码生成只能按模板猜。</span>
          </div>
        )}
      </section>

      <section className="run-doc-card">
        <div className="run-doc-head">
          <div>
            <span className="run-summary-label">执行文档</span>
            <b>{run ? run.message : '还没有运行'}</b>
            <small>{run ? `${run.id} · ${run.plan.length} 步 · 决策 Agent 生成` : '下发任务后，决策 Agent 会在这里写计划、变更与验收'}</small>
          </div>
          {run && <span className="chip" data-tone={run.review?.verdict === 'pass' ? 'pass' : 'wait'}>{run.review?.verdict === 'pass' ? '已验收' : '未验收'}</span>}
        </div>
        {run?.executionDoc ? (
          <DocMarkdown source={run.executionDoc} />
        ) : (
          <div className="run-empty">
            <b>执行文档由本轮运行生成</b>
            <span>它把设计文档拆成可执行步骤，并记录每一步的工具、变更和检查证据。</span>
          </div>
        )}
      </section>
    </div>
  )
}

export function RunChangesPanel({ run, onRestore }: { run: AgentRun | null; onRestore: (runId: string) => void }) {
  const [openId, setOpenId] = useState<string | null>(null)
  if (!run) {
    return (
      <div className="run-empty">
        <b>还没有运行记录</b>
        <span>先下发一条任务；Agent 每次写工作区，都会在这里留下可恢复的差异。</span>
      </div>
    )
  }
  if (!run.changes.length) {
    return (
      <div className="run-empty">
        <b>本轮没有产生变更</b>
        <span>只读任务不会改项目；写操作被拒绝或被护栏拦截时也不会落盘。</span>
      </div>
    )
  }
  const restorable = run.changes.filter((x) => x.restorable)
  return (
    <div className="run-changes">
      <div className="run-panel-head">
        <div>
          <b>本轮变更</b>
          <span>{restorable.length} 个可恢复路径 · {run.changes.filter((x) => !x.restorable).length} 个运行面写入</span>
        </div>
        {restorable.length > 0 && (
          <button className="btn btn--sm" onClick={() => onRestore(run.id)} disabled={!!run.restoredAt}>
            {run.restoredAt ? `已恢复 ${run.restoredAt}` : '恢复本轮变更'}
          </button>
        )}
      </div>
      {run.restoredAt && <div className="run-restored">已恢复本轮变更 · {run.restoredAt}；恢复动作写入 trace，可继续审计。</div>}
      <div className="run-change-list">
        {run.changes.map((change) => (
          <div key={change.id} className="run-change" data-open={openId === change.id}>
            <button className="run-change-head" onClick={() => setOpenId(openId === change.id ? null : change.id)}>
              <span className="chip" data-tone={changeTone(change)}>{kindText[change.kind]}</span>
              <b>{change.path}</b>
              <span className="run-change-summary">{change.summary}</span>
              <span className="run-change-stat">+{change.additions} −{change.deletions}</span>
              <Icon name="chevron" size={12} />
            </button>
            {!change.restorable && <small className="run-change-note">运行面写操作，不提供工作区恢复；可在审计里追踪。</small>}
            {openId === change.id && <DiffView change={change} />}
          </div>
        ))}
      </div>
    </div>
  )
}

export function RunChecksPanel({ run, project }: { run: AgentRun | null; project: StudioProject }) {
  const checks = run ? run.checks : project.checks.map((check) => ({
    key: check.key,
    label: check.label,
    detail: check.detail,
    state: check.state === 'run' ? 'running' as const : check.state,
    source: 'project' as const,
    evidence: check.detail,
  }))
  const passed = checks.filter((x) => x.state === 'pass').length
  const checkCalls = run?.toolCalls.filter((x) => x.tool === 'contract.check' || x.tool === 'evaluation.run') ?? []
  return (
    <div className="run-checks">
      <div className="run-panel-head">
        <div>
          <b>检查证据</b>
          <span>{passed}/{checks.length} 通过 · {checks.length ? `${checks.filter((x) => x.state === 'wait').length} 项待运行` : '还没有契约检查'}</span>
        </div>
        {run?.review && <span className="chip" data-tone={run.review.verdict === 'pass' ? 'pass' : run.review.verdict === 'fail' ? 'fail' : 'wait'}>{run.review.verdict === 'pass' ? '可验收' : run.review.verdict === 'fail' ? '不可发布' : '未验证'}</span>}
      </div>
      {checks.length === 0 ? (
        <div className="run-empty">
          <b>没有检查证据</b>
          <span>先运行「契约校验」；检查结果会随本轮运行一起存档，不会用“已完成”冒充“已验证”。</span>
        </div>
      ) : (
        <div className="run-check-list">
          {checks.map((check) => (
            <div key={check.key} className="run-check" data-state={check.state}>
              <span className="run-check-icon">
                {check.state === 'pass' ? '✓' : check.state === 'fail' ? '!' : check.state === 'running' ? '›' : '·'}
              </span>
              <div>
                <b>{check.label}</b>
                <small>{check.detail || check.evidence || '未提供细节'}</small>
              </div>
              <span className="chip" data-tone={check.state === 'pass' ? 'pass' : check.state === 'fail' ? 'fail' : 'wait'}>{CHECK_TEXT[check.state]}</span>
              <span className="run-check-source">{check.source === 'project' ? '项目契约' : '本轮'}</span>
            </div>
          ))}
        </div>
      )}
      {checkCalls.length > 0 && (
        <div className="run-check-calls">
          <b>检查调用</b>
          {checkCalls.map((call) => (
            <div key={call.id} className="run-check-call">
              <span>{call.label}</span>
              <small>{call.output}</small>
              <span>{durationText(call.durationMs)}</span>
            </div>
          ))}
        </div>
      )}
      {run?.review?.findings.length ? (
        <div className="run-check-findings">
          <b>评审关注</b>
          {run.review.findings.map((item) => <div key={item}>· {item}</div>)}
        </div>
      ) : null}
    </div>
  )
}

export function RunHistoryPanel({
  runs,
  activeId,
  onSelect,
  onRestore,
}: {
  runs: AgentRun[]
  activeId: string | null
  onSelect: (runId: string) => void
  onRestore: (runId: string) => void
}) {
  if (!runs.length) {
    return (
      <div className="run-empty">
        <b>还没有历史运行</b>
        <span>每次任务都会落盘成一条记录；刷新页面后仍能从这里恢复。</span>
      </div>
    )
  }
  return (
    <div className="run-history">
      <div className="run-panel-head">
        <div>
          <b>运行历史</b>
          <span>最近 {runs.length} 条 · 按时间倒序</span>
        </div>
      </div>
      <div className="run-history-list">
        {runs.map((run) => (
          <div key={run.id} className="run-history-row" data-active={activeId === run.id}>
            <button className="run-history-main" onClick={() => onSelect(run.id)}>
              <span className="run-history-status" data-status={run.status}>{RUN_STATUS[run.status]}</span>
              <b>{run.message}</b>
              <small>{run.createdAt} · {run.usage.steps} 步 · {durationText(run.metrics?.durationMs ?? run.usage.durationMs)}</small>
            </button>
            <div className="run-history-meta">
              <span>{run.changes.length} 变更</span>
              <span>{run.checks.filter((x) => x.state === 'pass').length}/{run.checks.length} 检查</span>
              {run.restoredAt && <span>已恢复</span>}
            </div>
            {run.changes.some((x) => x.restorable) && (
              <button className="btn btn--sm" onClick={() => onRestore(run.id)} disabled={!!run.restoredAt}>
                {run.restoredAt ? '已恢复' : '恢复'}
              </button>
            )}
          </div>
        ))}
      </div>
    </div>
  )
}
