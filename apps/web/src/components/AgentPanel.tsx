import { useEffect, useState } from 'react'
import { Icon } from './Icon'
import { useStore } from '../store'
import { roleLibrary } from '../roleLibrary'
import { trialProject } from '../studioApi'
import type { AgentRun, StudioProject } from '../types'

const RUN_STATUS: Record<AgentRun['status'], { label: string; tone: string }> = {
  running: { label: '执行中', tone: 'wait' },
  awaiting_approval: { label: '等待审批', tone: 'wait' },
  completed: { label: '已完成', tone: 'pass' },
  unverified: { label: '未验证', tone: 'wait' },
  failed: { label: '失败', tone: 'fail' },
  blocked: { label: '被护栏拦截', tone: 'fail' },
  budget_exceeded: { label: '超出预算', tone: 'wait' },
  cancelled: { label: '已取消', tone: 'wait' },
}

const RISK_TEXT: Record<AgentRun['toolCalls'][number]['risk'], string> = {
  read: '只读',
  write: '写操作',
  high: '高风险',
}

function RunCard({ run }: { run: AgentRun }) {
  const approve = useStore((s) => s.approveStudioAgent)
  const cancel = useStore((s) => s.cancelStudioAgent)
  const status = RUN_STATUS[run.status]
  const pending = run.approvals.find((x) => x.status === 'pending')
  const active = run.status === 'running' || run.status === 'awaiting_approval'

  return (
    <div className="agent-run">
      <div className="agent-run-head">
        <span className="chip" data-tone={status.tone}>{status.label}</span>
        <span className="agent-run-usage">
          {run.usage.steps} 步 · {Math.round(run.usage.tokens)} tokens · ${run.usage.cost_usd.toFixed(4)}
        </span>
      </div>

      <div className="agent-run-evidence">
        {run.review && (
          <span className="chip" data-tone={run.review.verdict === 'pass' ? 'pass' : run.review.verdict === 'fail' ? 'fail' : 'wait'}>
            评审 {run.review.verdict === 'pass' ? '通过' : run.review.verdict === 'fail' ? '未通过' : '待验证'}
          </span>
        )}
        {run.metrics && (
          <span>
            变更 {run.metrics.changedPaths} · 检查 {run.checks.filter((x) => x.state === 'pass').length}/{run.checks.length}
          </span>
        )}
        {run.restoredAt && <span>已恢复 {run.restoredAt}</span>}
      </div>

      <div className="agent-run-plan">
        {run.plan.map((step) => (
          <div key={step.id} className="agent-run-step" data-state={step.state}>
            <span>{step.state === 'done' ? '✓' : step.state === 'run' ? '›' : step.state === 'fail' ? '!' : '·'}</span>
            <div>
              <b>{step.label}</b>
              <small>{step.role === 'planner' ? '规划' : step.role === 'critic' ? '校验' : '执行'} · {step.tool}</small>
            </div>
          </div>
        ))}
      </div>

      {run.toolCalls.length > 0 && (
        <div className="agent-run-tools">
          {run.toolCalls.map((call) => (
            <div key={call.id} className="agent-run-tool" data-status={call.status}>
              <div className="agent-run-tool-head">
                <b>{call.label}</b>
                <span data-risk={call.risk}>{RISK_TEXT[call.risk]}</span>
              </div>
              <small>{call.status === 'done' ? call.output : call.status === 'awaiting_approval' ? '等待人工确认后执行' : call.status === 'skipped' ? '已跳过' : call.status === 'failed' ? call.output : '执行中…'}</small>
            </div>
          ))}
        </div>
      )}

      {pending && (
        <div className="agent-approval">
          <div>
            <b>需要确认：{pending.label}</b>
            <small>{pending.reason}</small>
          </div>
          {pending.preview && (
            <div className="agent-approval-preview">
              <div className="agent-approval-target">
                <span>{pending.preview.kind === 'file' ? '文件' : pending.preview.kind === 'surface' ? '能力面' : pending.preview.kind === 'command' ? '动作' : '外部'}</span>
                <b>{pending.preview.target}</b>
              </div>
              <small>{pending.preview.note}</small>
              {pending.preview.files?.slice(0, 2).map((file) => (
                <div key={file.path} className="agent-approval-file">
                  <b>{file.path}</b>
                  {file.diff && <pre>{file.diff.slice(0, 420)}</pre>}
                </div>
              ))}
              {!pending.preview.files?.length && pending.preview.diff && <pre>{pending.preview.diff.slice(0, 420)}</pre>}
              {!pending.preview.files?.length && !pending.preview.diff && pending.preview.after && <pre>{pending.preview.after.slice(0, 420)}</pre>}
            </div>
          )}
          <div className="agent-approval-actions">
            <button className="btn btn--primary" onClick={() => void approve(run.id, pending.id, 'approve')}>通过并继续</button>
            <button className="btn" onClick={() => void approve(run.id, pending.id, 'reject')}>拒绝</button>
          </div>
        </div>
      )}

      {active && (
        <button className="agent-run-cancel" onClick={() => void cancel(run.id)}>取消这次运行</button>
      )}

      {run.nextActions.length > 0 && (
        <div className="agent-run-next">
          {run.nextActions.slice(0, 2).map((item) => (
            <span key={item}>{item}</span>
          ))}
        </div>
      )}
    </div>
  )
}

function TrialPane({ project }: { project?: StudioProject }) {
  const online = useStore((s) => s.studioApi.mode === 'online')
  const [text, setText] = useState('')
  const [running, setRunning] = useState(false)
  const [result, setResult] = useState<{
    output: string
    status: string
    trace: { label: string; detail: string; state: string }[]
    usage: { steps: number; tokens: number; cost_usd: number }
    engine?: 'code' | 'simulation'
    meta?: { entry?: string; lang?: string; durationMs?: number; exitCode?: number; stderr?: string }
  } | null>(null)
  const [error, setError] = useState('')

  useEffect(() => {
    setResult(null)
    setError('')
    setText(project?.surface.sessions[0]?.question ?? '')
  }, [project?.id])

  const run = async () => {
    if (!project || !text.trim() || running) return
    setRunning(true)
    setError('')
    try {
      if (online) {
        const res = await trialProject(project.id, text.trim())
        setResult(res.result)
      } else {
        const hit = project.surface.knowledge[0]
        setResult({
          output: `根据「${hit?.name ?? '项目知识'}」检索到的 2 个片段：资料齐全后进入审核，具体时效以受理页为准；答不上来会转人工。`,
          status: hit ? 'ok' : 'degraded',
          trace: [
            { label: '接收事件', detail: 'event_id 已生成', state: 'done' },
            { label: '检索知识', detail: hit ? `命中「${hit.name}」2 个片段` : '未配置知识源', state: hit ? 'done' : 'fail' },
            { label: '调用工具', detail: '只读工具返回 3 条结果', state: 'done' },
            { label: '生成回复', detail: project.surface.blueprint.model, state: 'done' },
          ],
          usage: { steps: 3, tokens: 960, cost_usd: 0.0032 },
        })
      }
    } catch (err) {
      setError((err as Error).message)
    } finally {
      setRunning(false)
    }
  }

  if (!project) {
    return <div className="trial-empty">先打开一个 Bot 项目，再试跑。</div>
  }

  return (
    <div className="trial-pane">
      <div className="trial-note">
        <Icon name="play" size={12} />
        <span>用一条真实事件跑完整调用链；不接生产流量，不写业务数据。</span>
      </div>
      <textarea
        className="trial-input"
        value={text}
        onChange={(e) => setText(e.target.value)}
        placeholder="输入一条用户消息，例如「退款多久到账？」"
        rows={3}
      />
      <button className="btn btn--primary btn--block" disabled={running || !text.trim()} onClick={run}>
        {running ? '试跑中…' : '发送试跑'}
      </button>
      {error && <div className="trial-error">{error}</div>}
      {result && (
        <div className="trial-result">
          <div className="trial-result-head">
            <span className="chip" data-tone={result.status === 'ok' ? 'pass' : 'wait'}>{result.status === 'ok' ? '调用成功' : '降级返回'}</span>
            {result.engine && (
              <span className="chip" data-tone={result.engine === 'code' ? 'pass' : 'wait'}>
                {result.engine === 'code' ? `代码执行 · ${result.meta?.entry || '入口'}` : '模拟链路'}
              </span>
            )}
            <span>{result.usage.steps} 步 · {result.usage.tokens} tokens · ¥{result.usage.cost_usd}</span>
          </div>
          <div className="trial-output">{result.output}</div>
          <div className="trial-trace">
            {result.trace.map((t, i) => (
              <div key={`${t.label}-${i}`} className="trial-trace-row" data-state={t.state}>
                <span>{t.state === 'done' ? '✓' : t.state === 'fail' ? '!' : i + 1}</span>
                <div><b>{t.label}</b><small>{t.detail}</small></div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}

export function AgentPanel() {
  const nav = useStore((s) => s.nav)
  const messages = useStore((s) => s.agentMessages)
  const thinking = useStore((s) => s.agentThinking)
  const selectedId = useStore((s) => s.selectedBotId)
  const botView = useStore((s) => s.botView)
  const bots = useStore((s) => s.bots)
  const sendAgent = useStore((s) => s.sendAgent)
  const studioProjectId = useStore((s) => s.studioProjectId)
  const studioProjects = useStore((s) => s.studioProjects)
  const studioMessages = useStore((s) => s.studioMessages)
  const studioThinking = useStore((s) => s.studioThinking)
  const sendStudioAgent = useStore((s) => s.sendStudioAgent)
  const draft = useStore((s) => s.agentDraft)
  const setDraft = useStore((s) => s.setAgentDraft)
  const [studioTab, setStudioTab] = useState<'dev' | 'trial'>('dev')

  const isStudio = nav === 'studio'
  const isRoles = nav === 'roles'
  const isBots = nav === 'bots'
  const target = bots.find((b) => b.id === (isBots ? botView ?? selectedId : selectedId))
  const studioTarget = studioProjects.find((p) => p.id === studioProjectId)
  const contextLabel = isStudio
    ? studioTarget?.name ?? 'Bot 工坊 · 未选择项目'
    : isRoles
      ? `角色库 · ${roleLibrary.length} 个角色模板`
      : isBots
        ? target?.name ?? 'Bot 实例 · 未选择实例'
        : `主集群 · ${bots.length} 个实例`
  const stream = isStudio ? studioMessages : messages
  const busy = isStudio ? studioThinking : thinking

  const submit = () => {
    const text = draft.trim()
    if (!text || busy) return
    if (isStudio) sendStudioAgent(text)
    else sendAgent(text)
    setDraft('')
  }

  return (
    <aside className="agent">
      <div className="agent-head">
        <span className="dot dot--pulse" />
        <span className="agent-title">{isStudio ? '开发 Agent' : 'Agent 控制台'}</span>
        {isStudio ? (
          <div className="agent-mode-tabs">
            <button data-active={studioTab === 'dev'} onClick={() => setStudioTab('dev')}>开发</button>
            <button data-active={studioTab === 'trial'} onClick={() => setStudioTab('trial')}>试跑</button>
          </div>
        ) : (
          <span className="chip">自动执行</span>
        )}
      </div>

      <div className="agent-context">
        <Icon name={isStudio || isRoles ? 'sparkle' : 'bot'} size={13} />
        <span>
          当前上下文：<b>{contextLabel}</b>
        </span>
      </div>

      {isStudio && studioTab === 'trial' ? (
        <TrialPane project={studioTarget} />
      ) : (
        <>
          <div className="agent-body">
            {stream.map((m) => (
              <div key={m.id} className="msg" data-role={m.role}>
                <div className="msg-bubble">{m.text}</div>
                {m.steps && !m.run && (
                  <div className="steps">
                    {m.steps.map((s) => (
                      <div key={s.label} className="step" data-state={s.state}>
                        <span className="step-icon">{s.state === 'done' ? '✓' : s.state === 'run' ? '›' : s.state === 'fail' ? '!' : '·'}</span>
                        <span>{s.label}</span>
                      </div>
                    ))}
                  </div>
                )}
                {m.run && <RunCard run={m.run} />}
                <div className="msg-time">{m.at}</div>
              </div>
            ))}
            {busy && (
              <div className="thinking">
                <i />
                <i />
                <i />
                {isStudio ? '正在按契约生成…' : '正在编排运维任务'}
              </div>
            )}
          </div>

          <div className="agent-composer">
            <textarea
              value={draft}
              placeholder={isStudio ? '描述目标，或说「生成 / 校验 / 提交发布」…' : '让 Agent 重启实例、扩容、排查掉线…'}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey) {
                  e.preventDefault()
                  submit()
                }
              }}
            />
            <div className="composer-foot">
              <span>{isStudio ? '⌘↵ 发送 · 只写 bots/<id>/' : '⌘↵ 发送 · 可调用 API / Shell'}</span>
              <button className="send" onClick={submit} disabled={!draft.trim() || busy}>
                <Icon name="send" size={12} />
                发送
              </button>
            </div>
          </div>
        </>
      )}
    </aside>
  )
}
