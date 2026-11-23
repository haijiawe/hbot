import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from './Icon'
import { invokePluginTool } from '../studioApi'
import type { PluginRecord, PluginToolDefinition } from '../types'

const RISK_TEXT: Record<string, string> = { read: '只读', write: '写操作', high: '高风险' }

function sampleValue(spec: { type?: string; enum?: unknown[] } | undefined, key: string) {
  if (spec?.type === 'number' || spec?.type === 'integer') return 1
  if (spec?.type === 'boolean') return true
  if (Array.isArray(spec?.enum) && spec.enum.length) return spec.enum[0]
  if (key === 'reason') return '用户要求转人工'
  if (key === 'userId') return 'ui-operator'
  if (key === 'conversationId') return 'ui-conversation'
  if (key === 'orderId') return 'ORD-20261123-0001'
  if (key === 'idempotencyKey') return `ui-${Date.now()}`
  return '示例值'
}

function sampleArgs(tool: PluginToolDefinition | undefined): Record<string, unknown> {
  if (!tool) return {}
  const properties = (tool.schema?.properties || {}) as Record<string, { type?: string; enum?: unknown[] }>
  const args: Record<string, unknown> = {}
  for (const [key, spec] of Object.entries(properties)) args[key] = sampleValue(spec, key)
  return args
}

function parseArgs(text: string) {
  const parsed = JSON.parse(text) as unknown
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) throw new Error('参数必须是一个 JSON 对象')
  return parsed as Record<string, unknown>
}

function formatResult(value: unknown) {
  if (typeof value === 'string') return value
  return JSON.stringify(value, null, 2)
}

export function PluginToolModal({
  botId,
  plugin,
  onClose,
}: {
  botId: string
  plugin: PluginRecord
  onClose: () => void
}) {
  const tools = plugin.tools
  const [toolId, setToolId] = useState(tools[0]?.id || '')
  const [argsText, setArgsText] = useState(() => JSON.stringify(sampleArgs(tools[0]), null, 2))
  const [busy, setBusy] = useState(false)
  const [stage, setStage] = useState<'idle' | 'running' | 'approval' | 'done' | 'error'>('idle')
  const [output, setOutput] = useState('')
  const [error, setError] = useState('')
  const [confirmed, setConfirmed] = useState(false)
  const requestRef = useRef(0)
  const inFlightRef = useRef(false)
  const aliveRef = useRef(true)

  useEffect(() => {
    aliveRef.current = true
    return () => {
      aliveRef.current = false
      requestRef.current += 1
    }
  }, [])

  const tool = useMemo(() => tools.find((item) => item.id === toolId) || tools[0], [tools, toolId])
  const properties = (tool?.schema?.properties || {}) as Record<string, { type?: string; description?: string }>
  const required = Array.isArray((tool?.schema?.required as unknown[] | undefined))
    ? new Set((tool?.schema?.required as string[]))
    : new Set<string>()
  const isWrite = Boolean(tool && tool.risk !== 'read')

  function selectTool(next: PluginToolDefinition) {
    requestRef.current += 1
    inFlightRef.current = false
    setToolId(next.id)
    setArgsText(JSON.stringify(sampleArgs(next), null, 2))
    setBusy(false)
    setStage('idle')
    setOutput('')
    setError('')
    setConfirmed(false)
  }

  function editArgs(value: string) {
    setArgsText(value)
    setConfirmed(false)
    if (stage === 'approval' || stage === 'done' || stage === 'error') {
      requestRef.current += 1
      setStage('idle')
      setError('')
      setOutput('')
    }
  }

  async function run(approved: boolean) {
    if (!tool || inFlightRef.current) return
    inFlightRef.current = true
    const requestId = ++requestRef.current
    let args: Record<string, unknown>
    try {
      args = parseArgs(argsText)
    } catch (err) {
      inFlightRef.current = false
      setBusy(false)
      setStage('error')
      setError(err instanceof Error ? `参数 JSON 错误：${err.message}` : '参数 JSON 错误')
      return
    }
    setBusy(true)
    setStage('running')
    setOutput('')
    setError('')
    try {
      const res = await invokePluginTool(plugin.id, tool.id, args, botId, approved)
      if (!aliveRef.current || requestId !== requestRef.current) return
      if (res.requiresApproval || res.status === 'needs_approval') {
        setStage('approval')
        setError(res.error || '该工具需要审批，确认后才会执行')
      } else if (res.ok) {
        setStage('done')
        setOutput(formatResult(res.result))
      } else {
        setStage('error')
        setError(res.error || `调用失败：${res.status || 'unknown'}`)
      }
    } catch (err) {
      if (!aliveRef.current || requestId !== requestRef.current) return
      setStage('error')
      setError(err instanceof Error ? err.message : '调用失败')
    } finally {
      inFlightRef.current = false
      if (aliveRef.current && requestId === requestRef.current) setBusy(false)
    }
  }

  if (!tool) return null

  return (
    <div className="modal-mask" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal card modal--wide" role="dialog" aria-modal="true" aria-label={`试运行 ${plugin.name}`}>
        <div className="modal-head">
          <div>
            <div className="modal-title">试运行 · {plugin.name}</div>
            <div className="modal-sub">只作用于 {botId} · {plugin.id}@{plugin.version}</div>
          </div>
          <button className="icon-btn" onClick={onClose} aria-label="关闭">
            <Icon name="x" size={14} />
          </button>
        </div>
        <div className="modal-body">
          {tools.length > 1 && (
            <div className="toolbar toolbar--wrap">
              {tools.map((item) => (
                <button
                  key={item.id}
                  className="filter"
                  data-active={item.id === tool.id}
                  disabled={busy}
                  onClick={() => selectTool(item)}
                >
                  {item.id}
                  <b>{RISK_TEXT[item.risk] || item.risk}</b>
                </button>
              ))}
            </div>
          )}

          <div className="plugin-tool-head">
            <div>
              <div className="ext-title">
                {tool.label}
                <span className="ability-risk" data-risk={tool.risk}>{RISK_TEXT[tool.risk] || tool.risk}</span>
              </div>
              <div className="ext-desc">{tool.description || '未填写工具说明'}</div>
            </div>
          </div>

          {Object.keys(properties).length > 0 && (
            <div className="ability-tool-params">
              {Object.entries(properties).map(([key, spec]) => (
                <span key={key} className="ability-param" data-required={required.has(key)}>
                  {key}<i>{spec.type || 'string'}{required.has(key) ? ' · 必填' : ''}</i>
                </span>
              ))}
            </div>
          )}

          <div className="plugin-editor-label">调用参数 JSON</div>
          <textarea
            className="plugin-json-editor"
            aria-label="插件工具调用参数"
            spellCheck={false}
            value={argsText}
            disabled={busy}
            onChange={(e) => editArgs(e.target.value)}
            rows={7}
          />
          <div className="form-note">
            {isWrite
              ? '这是写操作。先“试运行”只会检查审批，不会提交；勾选确认后才会真正执行。'
              : '这是只读工具，直接运行不会产生外部副作用。'}
          </div>

          {stage === 'approval' && (
            <div className="plugin-approval">
              <div className="plugin-approval-title">
                <Icon name="alert" size={12} /> 已拦截：需要人工确认
              </div>
              <div className="form-note">{error || '该工具风险为写操作，未审批调用不会执行。'}</div>
              <label className="plugin-approval-confirm">
                <input type="checkbox" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} />
                <span>我已核对上面的参数与影响，确认执行这次写操作。</span>
              </label>
            </div>
          )}

          {stage === 'error' && error && <div className="form-error">{error}</div>}
          {stage === 'done' && <pre className="plugin-result plugin-result--modal" data-tone="pass">{output || '执行成功，无返回内容'}</pre>}
        </div>
        <div className="modal-foot">
          <span className="modal-note">
            {isWrite ? '写操作必须有显式确认；同一 idempotencyKey 重复提交由插件负责去重。' : '只读工具可直接运行。'}
          </span>
          <button className="btn" onClick={onClose} disabled={busy}>关闭</button>
          {isWrite ? (
            stage === 'approval' ? (
              <button className="btn btn--primary" disabled={!confirmed || busy} onClick={() => void run(true)}>
                {busy ? '执行中…' : '确认并执行'}
              </button>
            ) : (
              <button className="btn btn--primary" disabled={busy} onClick={() => void run(false)}>
                {busy ? '检查中…' : '试运行（不执行）'}
              </button>
            )
          ) : (
            <button className="btn btn--primary" disabled={busy} onClick={() => void run(false)}>
              {busy ? '运行中…' : '运行工具'}
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
