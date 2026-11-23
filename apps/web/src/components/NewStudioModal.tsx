import { useEffect, useMemo, useState } from 'react'
import { Icon } from './Icon'
import { useStore } from '../store'
import { channelOptions, templates } from '../studioData'
import type { StudioTemplateId } from '../types'

const WIZARD_STEPS = [
  { key: 'brief', label: '说需求', sub: '目标、渠道、验收' },
  { key: 'template', label: '选模板', sub: 'Agent 推荐 + 官方模板' },
  { key: 'limits', label: '定边界', sub: '预算、工具、数据级别' },
  { key: 'confirm', label: '确认生成', sub: '只写 bots/<id>/' },
]

const recommend = (brief: string): StudioTemplateId => {
  if (/工单|分诊|报障|运维|任务|工具|巡检|扩容|故障|值班|处理/.test(brief)) return 'agent'
  if (/退款|报销|办理|审批|预约|下单|资格|流程/.test(brief)) return 'workflow'
  if (/广告|秩序|禁言|风控|社群|入群|欢迎/.test(brief)) return 'community'
  if (/游戏|对局|陪玩|攻略|NPC|副本|电竞/.test(brief)) return 'game'
  if (/电话|语音|热线|外呼|打断|坐席/.test(brief)) return 'voice'
  if (/多个?专家|多智能体|会诊|路由|协同/.test(brief)) return 'multi-agent'
  if (/流|传感器|弹幕|聚合|高频/.test(brief)) return 'stream'
  if (/租户|客户|SaaS|嵌入|品牌/.test(brief)) return 'embedded'
  if (/设备|环境|仿真|控制/.test(brief)) return 'realtime'
  return 'chat'
}

const reason = (id: StudioTemplateId) =>
  ({
    chat: '需求是问答/客服型，先走知识库与转人工，成本最低。',
    agent: '需求包含多步任务与工具调用，需要计划与预算熔断。',
    workflow: '需求有明确表单、分支和人工节点，适合流程编排。',
    community: '需求是常驻群场景，要先判断该不该说话，再走风控。',
    game: '需求是游戏互动，只读对局状态；自动操作仅限授权环境。',
    embedded: '需求涉及多客户隔离，需要租户上下文与配额。',
    realtime: '需求要操作环境，必须启用 authorized_env_only。',
    stream: '需求是高频事件，先聚合采样，热点才调模型。',
    voice: '需求是语音回合，需要低延迟、可打断与转人工。',
    'multi-agent': '需求适合主 Bot 路由、专家接手，再汇总结果。',
    node: '需求要求 Node 技术栈，用跨语言模板验证契约。',
  })[id]

export function NewStudioModal() {
  const open = useStore((s) => s.newProjectOpen)
  const preset = useStore((s) => s.newProjectTemplate)
  const close = useStore((s) => s.closeNewProject)
  const create = useStore((s) => s.createStudioProject)

  const [step, setStep] = useState(0)
  const [name, setName] = useState('')
  const [brief, setBrief] = useState('')
  const [success, setSuccess] = useState('')
  const [channels, setChannels] = useState<string[]>(['飞书'])
  const [template, setTemplate] = useState<StudioTemplateId>('chat')
  const [maxSteps, setMaxSteps] = useState(8)
  const [maxCost, setMaxCost] = useState(0.05)
  const [timeout, setTimeoutSec] = useState(30)
  const [concurrency, setConcurrency] = useState(20)
  const [dataClass, setDataClass] = useState('internal')
  const [allowNetwork, setAllowNetwork] = useState(false)
  const [tools, setTools] = useState('docs · read')
  const [confirmed, setConfirmed] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setStep(0)
    setName('')
    setBrief('')
    setSuccess('')
    setChannels(['飞书'])
    setTemplate(preset ?? 'chat')
    setMaxSteps(8)
    setMaxCost(0.05)
    setTimeoutSec(30)
    setConcurrency(20)
    setDataClass('internal')
    setAllowNetwork(false)
    setTools('docs · read')
    setConfirmed(false)
    setError(null)
  }, [open, preset])

  const suggested = useMemo(() => recommend(brief), [brief])
  const chosen = templates.find((t) => t.id === template)!

  useEffect(() => {
    if (!open || step !== 1) return
    if (!preset) setTemplate(suggested)
  }, [open, step, suggested, preset])

  if (!open) return null

  const folder = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '') || `${template}-xxxx`

  const next = () => {
    if (step === 0) {
      if (!name.trim() || !brief.trim()) {
        setError('先填名称和一句话目标，Agent 才有生成依据。')
        return
      }
    }
    setError(null)
    setStep((s) => Math.min(3, s + 1))
  }

  const submit = () => {
    if (!confirmed) {
      setError('请先确认写入范围。')
      return
    }
    create({
      name: name.trim(),
      brief: brief.trim(),
      success: success.trim() || '4/4 契约校验通过，样例事件返回合法 type',
      template,
      channels: channels.length ? channels : ['内部 API'],
      limits: { maxSteps, maxCost, timeout, concurrency },
      policy: { dataClass, allowNetwork, tools },
    })
  }

  return (
    <div className="modal-mask" onClick={close}>
      <div className="modal card studio-modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <div className="modal-title">创建一个 Bot</div>
            <div className="modal-sub">先定需求和边界，再交给 Agent 生成；不会直接上线。</div>
          </div>
          <button className="icon-btn" onClick={close} title="关闭">
            ×
          </button>
        </div>

        <div className="studio-wizard">
          <aside className="studio-wizard-rail">
            {WIZARD_STEPS.map((s, i) => (
              <button
                key={s.key}
                className="wizard-step"
                data-state={i < step ? 'done' : i === step ? 'current' : 'todo'}
                onClick={() => {
                  if (i < step) setStep(i)
                }}
              >
                <span className="wizard-num">{i < step ? '✓' : String(i + 1).padStart(2, '0')}</span>
                <span>
                  <b>{s.label}</b>
                  <small>{s.sub}</small>
                </span>
              </button>
            ))}
            <div className="wizard-rail-note">
              <Icon name="key" size={12} />
              凭据只放引用，不写进代码
            </div>
          </aside>

          <section className="studio-wizard-main">
            {step === 0 && (
              <div className="wizard-pane">
                <div className="wizard-pane-head">
                  <span className="req-label">01 / 说需求</span>
                  <h3>先描述「它要替你做什么」。</h3>
                  <p>不用写技术细节。写清目标、渠道和验收线，Agent 会据此选模板并写业务逻辑。</p>
                </div>
                <div className="field">
                  <label>Bot 名称</label>
                  <input value={name} onChange={(e) => setName(e.target.value)} placeholder="例如：售后 FAQ 助手" autoFocus />
                </div>
                <div className="field">
                  <label>一句话目标</label>
                  <textarea
                    rows={4}
                    value={brief}
                    onChange={(e) => setBrief(e.target.value)}
                    placeholder="例如：回答退款、发票、密码问题；答不上来转人工，不承诺时效。"
                  />
                </div>
                <div className="field">
                  <label>成功标准</label>
                  <textarea
                    rows={2}
                    value={success}
                    onChange={(e) => setSuccess(e.target.value)}
                    placeholder="例如：KB 命中率 ≥ 70%，转人工率 ≤ 25%，单次成本 < $0.02"
                  />
                </div>
                <div className="field">
                  <label>接入渠道</label>
                  <div className="wizard-chips">
                    {channelOptions.map((c) => (
                      <button
                        key={c}
                        className="wiz-chip"
                        data-active={channels.includes(c)}
                        onClick={() =>
                          setChannels((list) => (list.includes(c) ? list.filter((x) => x !== c) : [...list, c]))
                        }
                      >
                        {channels.includes(c) && <Icon name="check" size={11} />}
                        {c}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {step === 1 && (
              <div className="wizard-pane">
                <div className="wizard-pane-head">
                  <span className="req-label">02 / 选模板</span>
                  <h3>Agent 推荐一个起点，你确认。</h3>
                  <p>模板只提供骨架和护栏，业务逻辑由 Agent 写进 handle(ctx)。</p>
                </div>

                <div className="wizard-recommend">
                  <span className="wizard-reco-badge">
                    <Icon name="sparkle" size={12} />
                    Agent 推荐
                  </span>
                  <div className="wizard-reco-body">
                    <span className="studio-type" style={{ background: `${chosen.color}18`, color: chosen.color }}>
                      {chosen.code}
                    </span>
                    <div>
                      <b>{chosen.name}</b>
                      <span>{reason(suggested)}</span>
                    </div>
                    <button className="btn btn--sm" onClick={() => setTemplate(suggested)}>
                      用这个
                    </button>
                  </div>
                </div>

                <div className="wizard-template-grid">
                  {templates.map((t) => (
                    <button
                      key={t.id}
                      className="wizard-template"
                      data-active={template === t.id}
                      onClick={() => setTemplate(t.id)}
                    >
                      <span className="wizard-template-code" style={{ color: t.color }}>{t.code}</span>
                      <b>{t.name}</b>
                      <span>{t.desc}</span>
                      <small>{t.lang === 'python' ? 'Python' : 'Node'} · {t.entry}</small>
                      {template === t.id && <Icon name="check" size={12} className="wizard-template-check" />}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {step === 2 && (
              <div className="wizard-pane">
                <div className="wizard-pane-head">
                  <span className="req-label">03 / 定边界</span>
                  <h3>把预算和权限先关死。</h3>
                  <p>这些数字会写进 manifest，运行时按它熔断；不是建议值。</p>
                </div>

                <div className="wizard-limits">
                  <div className="field">
                    <label>最大步数</label>
                    <input type="number" min={1} max={64} value={maxSteps} onChange={(e) => setMaxSteps(Number(e.target.value))} />
                    <span className="field-hint">max_steps · 超过即停，不允许无限循环</span>
                  </div>
                  <div className="field">
                    <label>单次成本上限</label>
                    <input type="number" min={0} step={0.01} value={maxCost} onChange={(e) => setMaxCost(Number(e.target.value))} />
                    <span className="field-hint">max_cost_usd · 每次调用的成本上限</span>
                  </div>
                  <div className="field">
                    <label>超时秒数</label>
                    <input type="number" min={5} max={300} value={timeout} onChange={(e) => setTimeoutSec(Number(e.target.value))} />
                    <span className="field-hint">timeout_seconds · 网关与运行时共同生效</span>
                  </div>
                  <div className="field">
                    <label>并发数</label>
                    <input type="number" min={1} max={200} value={concurrency} onChange={(e) => setConcurrency(Number(e.target.value))} />
                    <span className="field-hint">concurrency · 单实例同时处理的请求数</span>
                  </div>
                </div>

                <div className="wizard-policy">
                  <div className="field">
                    <label>数据级别</label>
                    <div className="wizard-seg">
                      {[
                        ['public', '公开'],
                        ['internal', '内部'],
                        ['pii', '个人数据'],
                      ].map(([d, label]) => (
                        <button key={d} data-active={dataClass === d} onClick={() => setDataClass(d)} title={d}>
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>
                  <button className="switch-row wizard-switch" onClick={() => setAllowNetwork(!allowNetwork)}>
                    <span className="switch" data-on={allowNetwork} />
                    <span>
                      <b>{allowNetwork ? '允许访问外部网络' : '默认断网'}</b>
                      <small>模型与 MCP 都走网关；Bot 内不直连</small>
                    </span>
                  </button>
                  <div className="field">
                    <label>工具声明</label>
                    <input value={tools} onChange={(e) => setTools(e.target.value)} placeholder="docs · read" />
                    <span className="field-hint">只声明 MCP server 与 scope，不写地址和 key</span>
                  </div>
                </div>

                <div className="wizard-warn">
                  <Icon name="key" size={12} />
                  渠道凭据只写 <code>credential_ref</code>；密钥由网关注入到 <code>ctx.config</code>，只在本次调用有效。
                </div>
              </div>
            )}

            {step === 3 && (
              <div className="wizard-pane">
                <div className="wizard-pane-head">
                  <span className="req-label">04 / 确认生成</span>
                  <h3>Agent 会改哪些文件，先说清楚。</h3>
                  <p>创建后只生成草稿；生成、校验、试跑都在工坊里，不会影响生产实例。</p>
                </div>

                <div className="wizard-summary">
                  <div className="wizard-summary-top">
                    <span className="studio-type" style={{ background: `${chosen.color}18`, color: chosen.color }}>
                      {chosen.code}
                    </span>
                    <div>
                      <b>{name || '未命名 Bot'}</b>
                      <span>{brief || '还没有目标描述'}</span>
                    </div>
                    <span className="chip">{chosen.name}</span>
                  </div>
                  <div className="wizard-summary-grid">
                    <div><span>语言</span><b>{chosen.lang === 'python' ? 'Python' : 'Node'}</b></div>
                    <div><span>渠道</span><b>{channels.join(' / ') || '内部 API'}</b></div>
                    <div><span>预算</span><b>{maxSteps} 步 · ${maxCost}</b></div>
                    <div><span>数据</span><b>{dataClass === 'internal' ? '内部' : dataClass === 'pii' ? '个人数据' : '公开'} · {allowNetwork ? '联网' : '断网'}</b></div>
                  </div>
                </div>

                <div className="wizard-artifacts">
                  <div>
                    <span className="req-label">将要生成</span>
                    {['manifest.json', chosen.entry, 'tests/cases.json', 'README.md'].map((f) => (
                      <div key={f} className="wizard-artifact">
                        <span className="file-badge" data-lang={f.endsWith('.json') ? 'json' : f.endsWith('.py') ? 'py' : f.endsWith('.mjs') ? 'js' : 'md'}>
                          {f.endsWith('.json') ? '{}' : f.endsWith('.py') ? 'PY' : f.endsWith('.mjs') ? 'JS' : 'MD'}
                        </span>
                        <b>{f}</b>
                        <span>{f === 'manifest.json' ? '契约描述' : f === chosen.entry ? '业务逻辑' : f === 'tests/cases.json' ? '验收用例' : '交接说明'}</span>
                      </div>
                    ))}
                  </div>
                  <div className="wizard-plan">
                    <span className="req-label">执行计划</span>
                    {['读取模板与契约约束', '生成 manifest.json', '写业务逻辑', '补 tests/cases.json', '跑契约校验'].map((p, i) => (
                      <div key={p} className="wizard-plan-row">
                        <span>{String(i + 1).padStart(2, '0')}</span>
                        <b>{p}</b>
                      </div>
                    ))}
                  </div>
                </div>

                <label className="wizard-confirm">
                  <input type="checkbox" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} />
                  <span>
                    我确认只写入 <code>bots/{folder}/</code>，
                    不改动契约目录与运行目录。
                  </span>
                </label>
              </div>
            )}

            {error && <div className="wizard-error">{error}</div>}
          </section>
        </div>

        <div className="modal-foot studio-wizard-foot">
          <span className="wizard-foot-note">
            {step < 3 ? `第 ${step + 1} / 4 步` : '创建后进入工坊工作台，由 Agent 生成'}
          </span>
          <div className="spacer" />
          <button className="btn" onClick={close}>取消</button>
          {step > 0 && <button className="btn" onClick={() => setStep((s) => s - 1)}>上一步</button>}
          {step < 3 ? (
            <button className="btn btn--primary" onClick={next}>下一步</button>
          ) : (
            <button className="btn btn--primary" onClick={submit} disabled={!confirmed}>
              创建草稿
              <Icon name="arrow" size={12} />
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
