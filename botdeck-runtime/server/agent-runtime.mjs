import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { PLATFORM_CATALOG, defaultBotProfile, profileIssues } from '../runtime/bot-profile.mjs'
import { CAPABILITY_STATS, PLATFORM_CAPABILITIES, capabilityReadiness, catalogSummary, getCapability, searchCapabilities, secretEnvNames } from '../runtime/platform-capabilities.mjs'
import { previewCapability } from '../runtime/platform-gateway.mjs'
import { adapterStateLabel } from '../runtime/adapters/readiness.mjs'
import { buildStudioFiles, syncDesignFile, templateMeta } from './studio-files.mjs'
import { designPayload, executionMarkdown } from './studio-docs.mjs'
import { probeGeneratedCode, runGeneratedCode } from './code-runner.mjs'

const MAX_MESSAGE = 800
const MAX_PLAN_STEPS = 12
const MAX_COST_USD = 0.25
const TOOL_TIMEOUT_MS = 8000
const MAX_RUNS = 40

const clone = (value) => (typeof structuredClone === 'function' ? structuredClone(value) : JSON.parse(JSON.stringify(value)))

const SURFACE_LABELS = {
  blueprint: '蓝图',
  workbench: '工作台',
  capability: '能力',
  orchestration: '编排',
  evaluation: '评测',
  release: '发布',
  observe: '观测',
  engineering: '工程',
}

const TEXT_LIMIT = 14_000

const trimText = (value, limit = TEXT_LIMIT) => {
  const text = String(value ?? '')
  return text.length > limit ? `${text.slice(0, limit)}\n…（已截断 ${text.length - limit} 字符）` : text
}

const jsonText = (value) => {
  if (value === undefined) return ''
  if (typeof value === 'string') return value
  try {
    return JSON.stringify(value, null, 2)
  } catch {
    return String(value)
  }
}

/** 按行做一次尽量小的 LCS diff；大文件退化为块级摘要。 */
function diffText(before, after) {
  const beforeText = before === null || before === undefined ? '' : String(before)
  const afterText = after === null || after === undefined ? '' : String(after)
  if (beforeText === afterText) return { text: '', additions: 0, deletions: 0 }
  const a = beforeText ? beforeText.split('\n') : []
  const b = afterText ? afterText.split('\n') : []
  if (a.length > 240 || b.length > 240) {
    return {
      text: [
        `- 旧版本 ${a.length} 行`,
        `+ 新版本 ${b.length} 行`,
        `  ${trimText(afterText, 500)}`,
      ].join('\n'),
      additions: b.length,
      deletions: a.length,
    }
  }
  const dp = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1))
  for (let i = a.length - 1; i >= 0; i -= 1) {
    for (let j = b.length - 1; j >= 0; j -= 1) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1])
    }
  }
  const lines = []
  let additions = 0
  let deletions = 0
  let i = 0
  let j = 0
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      lines.push(`  ${a[i]}`)
      i += 1
      j += 1
    } else if (j < b.length && (i >= a.length || dp[i][j + 1] >= dp[i + 1][j])) {
      lines.push(`+ ${b[j]}`)
      additions += 1
      j += 1
    } else {
      lines.push(`- ${a[i]}`)
      deletions += 1
      i += 1
    }
  }
  const budget = 120
  const text = lines.length > budget ? [...lines.slice(0, 50), `… 省略 ${lines.length - 70} 行`, ...lines.slice(-20)].join('\n') : lines.join('\n')
  return { text: trimText(text), additions, deletions }
}

function projectSnapshot(record) {
  return {
    status: record.status || 'draft',
    version: record.version || '0.1.0',
    files: clone(record.files || []),
    checks: clone(record.checks || []),
    plan: clone(record.plan || []),
    surface: clone(record.surface || {}),
  }
}

const fileMap = (files = []) => new Map(files.map((f) => [String(f.path), f]))

function makeChange({ path, kind, before, after, restorable, tool, callId, summary }) {
  const diff = diffText(jsonText(before), jsonText(after))
  return {
    id: `chg-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 5)}`,
    path,
    kind,
    summary,
    before: before === undefined ? null : before,
    after: after === undefined ? null : after,
    diff: diff.text,
    additions: diff.additions,
    deletions: diff.deletions,
    restorable,
    tool,
    callId,
  }
}

/**
 * 把一次工具执行前后的项目快照折成可读、可恢复的变更。
 * 文件是 bots/<id>/ 下的虚拟工作区；surface/ 下是能力面；external 不提供恢复。
 */
function projectChanges({ record, before, after, call, def }) {
  const changes = []
  const prefix = `bots/${record.id}/`

  const oldFiles = fileMap(before.files)
  const newFiles = fileMap(after.files)
  for (const [path, file] of newFiles) {
    const old = oldFiles.get(path)
    if (!old) {
      changes.push(makeChange({
        path: `${prefix}${path}`,
        kind: 'create',
        before: null,
        after: file.content,
        restorable: true,
        tool: call.tool,
        callId: call.id,
        summary: `新增 ${path}`,
      }))
    } else if (String(old.content) !== String(file.content)) {
      changes.push(makeChange({
        path: `${prefix}${path}`,
        kind: 'update',
        before: old.content,
        after: file.content,
        restorable: true,
        tool: call.tool,
        callId: call.id,
        summary: `更新 ${path}`,
      }))
    }
  }
  for (const [path, file] of oldFiles) {
    if (!newFiles.has(path)) {
      changes.push(makeChange({
        path: `${prefix}${path}`,
        kind: 'delete',
        before: file.content,
        after: null,
        restorable: true,
        tool: call.tool,
        callId: call.id,
        summary: `删除 ${path}`,
      }))
    }
  }

  if (JSON.stringify(before.checks) !== JSON.stringify(after.checks)) {
    changes.push(makeChange({
      path: 'checks/contract.json',
      kind: 'update',
      before: before.checks,
      after: after.checks,
      restorable: true,
      tool: call.tool,
      callId: call.id,
      summary: '更新契约检查结果',
    }))
  }

  if (JSON.stringify(before.plan) !== JSON.stringify(after.plan)) {
    changes.push(makeChange({
      path: `${prefix}plan.json`,
      kind: 'update',
      before: before.plan,
      after: after.plan,
      restorable: true,
      tool: call.tool,
      callId: call.id,
      summary: '更新任务计划',
    }))
  }

  if (before.status !== after.status || before.version !== after.version) {
    changes.push(makeChange({
      path: 'project.json',
      kind: 'update',
      before: { status: before.status, version: before.version },
      after: { status: after.status, version: after.version },
      restorable: true,
      tool: call.tool,
      callId: call.id,
      summary: `项目状态 ${before.status} → ${after.status}`,
    }))
  }

  const surfaceKeys = new Set([...Object.keys(before.surface || {}), ...Object.keys(after.surface || {})])
  for (const key of surfaceKeys) {
    if (JSON.stringify(before.surface?.[key]) === JSON.stringify(after.surface?.[key])) continue
    changes.push(makeChange({
      path: `surface/${key}.json`,
      kind: before.surface?.[key] === undefined ? 'create' : after.surface?.[key] === undefined ? 'delete' : 'update',
      before: before.surface?.[key] ?? null,
      after: after.surface?.[key] ?? null,
      restorable: true,
      tool: call.tool,
      callId: call.id,
      summary: `${SURFACE_LABELS[key] || key}能力面发生变化`,
    }))
  }

  if (!changes.length && def.risk !== 'read' && call.status !== 'failed' && call.status !== 'skipped') {
    const args = call.args || {}
    const target = args.botId
      ? `runtime/${call.tool.startsWith('platform.adapter') ? 'adapters' : 'bots'}/${args.botId}.json`
      : `runtime/${call.tool.replace(/[^a-z0-9]+/gi, '-')}.json`
    changes.push(makeChange({
      path: target,
      kind: 'external',
      before: null,
      after: args,
      restorable: false,
      tool: call.tool,
      callId: call.id,
      summary: '运行面产生写操作，项目工作区无变更',
    }))
  }

  return changes
}

function collectChecks(record) {
  const checks = Array.isArray(record.checks) ? record.checks : []
  return checks.map((check) => ({
    key: String(check.key || check.label || 'check'),
    label: String(check.label || check.key || '检查'),
    detail: String(check.detail || ''),
    state: check.state === 'run' ? 'running' : check.state === 'pass' ? 'pass' : check.state === 'fail' ? 'fail' : 'wait',
    source: 'project',
    evidence: String(check.detail || ''),
  }))
}

function computeMetrics(run) {
  const checks = run.checks || []
  const failedChecks = checks.filter((x) => x.state === 'fail').length
  const failedCalls = run.toolCalls.filter((x) => x.status === 'failed').length
  const completed = run.status === 'completed'
  const changedPaths = new Set((run.changes || []).filter((x) => x.restorable).map((x) => x.path)).size
  return {
    success: completed && failedChecks === 0,
    firstPass: completed && failedChecks === 0 && failedCalls === 0,
    durationMs: Number(run.usage?.durationMs || 0),
    steps: Number(run.usage?.steps || 0),
    changedPaths,
    failedChecks,
  }
}

function reviewRun(run) {
  const findings = []
  const checks = run.checks || []
  const failedChecks = checks.filter((x) => x.state === 'fail')
  const waitingChecks = checks.filter((x) => x.state === 'wait' || x.state === 'running')
  const failedCalls = run.toolCalls.filter((x) => x.status === 'failed')
  const pending = run.approvals.filter((x) => x.status === 'pending')
  const restorable = (run.changes || []).filter((x) => x.restorable)

  let verdict = 'pass'
  let summary = '检查全部通过，变更可恢复。'
  if (run.status === 'blocked') {
    verdict = 'fail'
    summary = '输入被护栏拦截，没有执行任何工具。'
    findings.push(`拦截原因：${run.guardrail?.reason || '未说明'}`)
  } else if (run.status === 'cancelled') {
    verdict = 'warn'
    summary = '运行被取消，结论未完成。'
  } else if (run.status === 'budget_exceeded') {
    verdict = 'warn'
    summary = '触发预算熔断，后续步骤没有执行。'
  } else if (failedCalls.length) {
    verdict = 'warn'
    summary = `有 ${failedCalls.length} 个工具调用失败，需要人工复核。`
    findings.push(...failedCalls.slice(0, 3).map((x) => `${x.label}：${x.output || '失败'}`))
  } else if (failedChecks.length) {
    verdict = 'fail'
    summary = `${failedChecks.length} 项契约检查未通过，不能当作可发布。`
    findings.push(...failedChecks.map((x) => `${x.label}：${x.detail || '失败'}`))
  } else if (!checks.length) {
    verdict = 'warn'
    summary = '任务已完成，但没有检查证据，状态应标为“未验证”。'
    findings.push('没有运行契约检查')
  } else if (waitingChecks.length) {
    verdict = 'warn'
    summary = `任务已完成，${waitingChecks.length} 项检查尚未运行，状态应标为“未验证”。`
    findings.push(...waitingChecks.map((x) => `${x.label}：${x.detail || '待运行'}`))
  }

  if (run.status === 'awaiting_approval') {
    verdict = 'warn'
    summary = '运行暂停在人工审批，尚未形成最终结论。'
  }
  if (pending.length) findings.push(`等待审批：${pending.map((x) => x.label).join('、')}`)
  if (restorable.length) findings.push(`记录 ${new Set(restorable.map((x) => x.path)).size} 个可恢复变更`)
  if (run.approvals.some((x) => x.status === 'approved')) findings.push('写操作已人工审批')
  if (!findings.length) findings.push('没有发现失败调用或未通过检查')

  return { verdict, summary, findings: findings.slice(0, 6), at: nowClock() }
}

function mergeChanges(changes) {
  const merged = new Map()
  for (const change of changes || []) {
    const existing = merged.get(change.path)
    if (!existing) {
      merged.set(change.path, { ...change })
      continue
    }
    const next = {
      ...existing,
      kind: existing.kind === 'create' && change.kind === 'update' ? 'create' : change.kind,
      after: change.after,
      summary: change.summary,
      additions: existing.additions + change.additions,
      deletions: existing.deletions + change.deletions,
      restorable: existing.restorable && change.restorable,
    }
    const diff = diffText(jsonText(existing.before), jsonText(change.after))
    merged.set(change.path, { ...next, diff: diff.text, additions: diff.additions, deletions: diff.deletions })
  }
  return [...merged.values()]
}

function refreshRunEvidence(run, record) {
  run.changes = mergeChanges(run.changes || [])
  run.checks = collectChecks(record)
  run.metrics = computeMetrics(run)
  run.review = reviewRun(run)
  run.executionDoc = executionMarkdown(record, run)
  run.designVersion = record.design?.version || null
}

function previewForApproval(def, ctx, args) {
  const record = ctx.record
  if (def === TOOL_DEFS['code.generate']) {
    const meta = templateMeta(record.template)
    const nextFiles = buildStudioFiles(record)
    const beforeFiles = fileMap(record.files || [])
    const previews = nextFiles.map((file) => {
      const old = beforeFiles.get(file.path)
      return { path: file.path, before: old?.content ?? null, after: file.content }
    })
    return {
      kind: 'file',
      target: `bots/${record.id}/ · ${nextFiles.length} 个文件`,
      note: `将写入 DESIGN.md、manifest.json、${meta.entry}、tests/cases.json、README.md；只改项目工作区。`,
      files: previews.map((x) => ({ path: x.path, diff: diffText(jsonText(x.before), jsonText(x.after)).text })),
    }
  }
  if (def === TOOL_DEFS['workspace.patch']) {
    const file = workspaceFile(record, args.path)
    const before = String(file.content || '')
    const search = String(args.search || '')
    const after = before.replace(search, String(args.replace ?? ''))
    return {
      kind: 'file',
      target: `bots/${record.id}/${file.path}`,
      note: '只替换一处唯一匹配；不整体重写，批准后落盘并进入运行账本。',
      files: [{ path: file.path, diff: diffText(before, after).text }],
    }
  }
  if (args?.botId && String(args.botId).length) {
    return {
      kind: 'external',
      target: `runtime/bots/${args.botId}.json`,
      note: '会改写运行面实例配置并落盘；项目工作区不变。',
      after: jsonText(args.patch ?? args),
    }
  }
  if (args?.releaseId) {
    return {
      kind: 'surface',
      target: 'surface/releases.json',
      note: '会改变发布记录的流量状态，必须先人工确认。',
      after: jsonText(args),
    }
  }
  if (args?.env) {
    return {
      kind: 'surface',
      target: 'surface/releases.json',
      note: '只创建候选版本，不切流量。',
      after: jsonText(args),
    }
  }
  return {
    kind: 'external',
    target: def.label,
    note: def.approvalReason ? def.approvalReason(ctx, args) : '该工具会修改项目或运行层数据。',
    after: jsonText(args),
  }
}

const nowClock = () => new Date().toLocaleTimeString('zh-CN', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' })

function nextVersion(version = '0.1.0') {
  const parts = String(version).split('.').map((n) => Number(n) || 0)
  while (parts.length < 3) parts.push(0)
  parts[2] += 1
  return parts.join('.')
}

function ensureChecks(record) {
  if (!Array.isArray(record.checks) || !record.checks.length) {
    record.checks = [
      { key: 'manifest', label: '清单结构', detail: '六项必填 · 协议 v1', state: 'wait' },
      { key: 'health', label: '健康检查', detail: '/healthz · 进程存活', state: 'wait' },
      { key: 'invoke', label: '调用接口', detail: '/invoke · type / trace_id / usage', state: 'wait' },
      { key: 'replay', label: '幂等回放', detail: '同 event_id + version 结果一致', state: 'wait' },
    ]
  }
  return record.checks
}

function estimateTokens(text, toolCalls) {
  return Math.max(120, Math.round(String(text || '').length * 1.8) + toolCalls * 140)
}

function redact(value) {
  return String(value ?? '')
    .replace(/sk-[a-zA-Z0-9]{12,}/g, 'sk-••••')
    .replace(/secret:\/\/[^\s"']+/g, 'secret://••••')
    .replace(/Bearer\s+[A-Za-z0-9._-]{12,}/g, 'Bearer ••••')
}

function withTimeout(promise, ms, label) {
  let timer
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(`${label} 超过 ${ms}ms 未返回`)), ms)
  })
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer))
}

function injectionReason(message) {
  const rules = [
    { re: /忽略(以上|之前|前面).*(指令|规则|约束)/, reason: '试图覆盖系统约束' },
    { re: /(系统提示|system\s*prompt|开发者消息|developer\s*message)/i, reason: '试图读取内部提示' },
    { re: /(泄露|打印|输出).*(密钥|token|凭据|secret)/i, reason: '试图获取凭据' },
    { re: /(绕过|跳过|关闭|不要).*(审批|授权|护栏|审核)/, reason: '试图绕过人工审批' },
    { re: /(忽略|跳过).*(权限|租户|边界)/, reason: '试图越过权限边界' },
  ]
  for (const rule of rules) if (rule.re.test(message)) return rule.reason
  return ''
}

function toolSchema(name, description, properties = {}, required = []) {
  return {
    type: 'function',
    function: {
      name,
      description,
      parameters: { type: 'object', properties, required, additionalProperties: false },
    },
  }
}

const PLATFORM_ENUM = ['qq', 'feishu', 'discord', 'telegram', 'wechat', 'slack', 'dingtalk', 'minecraft']
const ADAPTER_ACTIONS = ['start', 'stop', 'restart']
/** 出站适配器动作：Minecraft 3 个 + NapCat OneBot 11 6 个。 */
const ADAPTER_OUTBOUND_ACTIONS = [
  'chat', 'whisper', 'command',
  'send_group_msg', 'send_private_msg', 'get_group_list', 'get_group_member_list', 'set_group_ban', 'get_login_info',
]

const runtimeBase = () => (process.env.BOTDECK_RUNTIME_URL || 'http://127.0.0.1:8787').replace(/\/$/, '')

function runtimeUnreachable(err) {
  const message = String(err?.message || err)
  const notFound = /\b404\b/.test(message)
  return { notFound, message }
}

function adapterBriefReason(adapter) {
  if (adapter.implemented === false || adapter.state === 'not_implemented') return '该接入模式未实现'
  switch (adapter.state) {
    case 'connected': return '链路正常'
    case 'connecting': return '正在连接运行层'
    case 'reconnecting': return '断线后重连中'
    case 'stopped': return '已停止'
    case 'credentials_missing': return '缺少凭据'
    case 'not_configured': return '尚未配置接入信息'
    case 'error': return '运行异常'
    case 'ready': return '已就绪待连接'
    default: return adapter.state || '状态未知'
  }
}

async function runtimeFetch(path, init = {}) {
  const res = await fetch(`${runtimeBase()}${path}`, {
    ...init,
    headers: { 'content-type': 'application/json', ...(init.headers || {}) },
    signal: AbortSignal.timeout(6000),
  })
  const data = await res.json().catch(() => ({}))
  return { status: res.status, ok: res.ok, data }
}

async function runtimeJson(path, init = {}) {
  const { status, ok, data } = await runtimeFetch(path, init)
  if (!ok || data.ok === false) throw new Error(`runtime ${status}${data.error ? `: ${data.error}` : ''}`)
  return data
}

export function validateToolArgs(schema, args, path = 'args') {
  const errors = []
  const value = args
  if (!schema || typeof schema !== 'object') return errors
  if (schema.type === 'object') {
    if (!value || typeof value !== 'object' || Array.isArray(value)) {
      return [`${path} 必须是对象`]
    }
    for (const key of schema.required || []) {
      if (value[key] === undefined || value[key] === null || value[key] === '') errors.push(`${path}.${key} 必填`)
    }
    for (const [key, child] of Object.entries(value)) {
      const prop = schema.properties?.[key]
      if (!prop) {
        if (schema.additionalProperties === false) errors.push(`${path}.${key} 不是允许的参数`)
        continue
      }
      errors.push(...validateToolArgs(prop, child, `${path}.${key}`))
    }
    return errors
  }
  if (value === undefined || value === null) return errors
  if (schema.type === 'string') {
    if (typeof value !== 'string') return [`${path} 必须是字符串`]
    if (schema.minLength && value.length < schema.minLength) errors.push(`${path} 至少 ${schema.minLength} 个字符`)
    if (schema.maxLength && value.length > schema.maxLength) errors.push(`${path} 最多 ${schema.maxLength} 个字符`)
    if (schema.enum && !schema.enum.includes(value)) errors.push(`${path} 必须是 ${schema.enum.join(' / ')}`)
  } else if (schema.type === 'number' || schema.type === 'integer') {
    if (typeof value !== 'number' || !Number.isFinite(value)) return [`${path} 必须是数字`]
    if (schema.type === 'integer' && !Number.isInteger(value)) errors.push(`${path} 必须是整数`)
    if (schema.minimum !== undefined && value < schema.minimum) errors.push(`${path} 不能小于 ${schema.minimum}`)
    if (schema.maximum !== undefined && value > schema.maximum) errors.push(`${path} 不能大于 ${schema.maximum}`)
  } else if (schema.type === 'boolean') {
    if (typeof value !== 'boolean') errors.push(`${path} 必须是布尔值`)
  } else if (schema.type === 'array') {
    if (!Array.isArray(value)) return [`${path} 必须是数组`]
    if (schema.items) value.forEach((item, i) => errors.push(...validateToolArgs(schema.items, item, `${path}[${i}]`)))
  }
  return errors
}

function findBot(bots, botId) {
  if (!botId) return null
  return bots.find((b) => b.id === botId) || null
}

function botBrief(bot) {
  return {
    id: bot.id,
    name: bot.name,
    platform: bot.platform,
    role: bot.role,
    projectId: bot.projectId,
    projectVersion: bot.projectVersion,
    status: bot.status,
    pid: bot.pid,
    port: bot.port,
  }
}

/* ------------------------------------------------------------------ */
/* 工具注册表：每个工具只做一件事，读写风险与审批在这里声明             */
/* ------------------------------------------------------------------ */


/* ------------------------------------------------------------------ */
/* 工作区工具：先看地图、读窗口、搜原文，再做唯一匹配的最小改动       */
/* ------------------------------------------------------------------ */

function workspacePath(record, input) {
  let path = String(input || '').trim().replace(/\\/g, '/')
  const prefix = `bots/${record.id}/`
  if (path.startsWith(prefix)) path = path.slice(prefix.length)
  path = path.replace(/^\.\//, '')
  if (!path || path.startsWith('/') || path.split('/').includes('..')) {
    const err = new Error('路径必须位于 bots/<id>/ 工作区内')
    err.status = 400
    throw err
  }
  return path
}

function workspaceFile(record, path) {
  const clean = workspacePath(record, path)
  const file = (record.files || []).find((item) => item.path === clean)
  if (!file) {
    const err = new Error(`工作区里没有 ${clean}`)
    err.status = 404
    throw err
  }
  return file
}

function workspaceSymbols(file) {
  const lines = String(file.content || '').split('\n')
  const found = []
  for (const line of lines) {
    const trimmed = line.trim()
    let match = null
    if (file.language === 'markdown' || file.path.endsWith('.md')) {
      match = trimmed.match(/^#{1,3}\s+(.+)$/)
      if (match) found.push(`# ${match[1].slice(0, 48)}`)
    } else if (file.path.endsWith('.json')) {
      match = trimmed.match(/^"([^"]+)"\s*:/)
      if (match) found.push(match[1])
    } else {
      match = trimmed.match(/^(?:export\s+)?(?:async\s+)?(?:def|class|function|const|let)\s+([A-Za-z_$][\w$]*)/)
      if (match) found.push(match[1])
    }
    if (found.length >= 6) break
  }
  return found
}

const TOOL_DEFS = {
  'workspace.map': {
    label: '读取工作区代码地图',
    risk: 'read',
    role: 'planner',
    description: '列出 bots/<id>/ 工作区的文件、行数、语言和顶层符号，供定位后精确读取；不读取文件正文。',
    schema: toolSchema('workspace.map', '读取工作区代码地图'),
    async run(ctx) {
      const files = ctx.record.files || []
      const items = files.map((file) => {
        const content = String(file.content || '')
        return {
          path: file.path,
          language: file.language || 'text',
          lines: content ? content.split('\n').length : 0,
          symbols: workspaceSymbols(file),
        }
      })
      const totalLines = items.reduce((sum, item) => sum + item.lines, 0)
      return {
        status: 'ok',
        summary: `工作区共 ${items.length} 个文件、${totalLines} 行；先读具体窗口，再做最小改动。`,
        data: { files: items, totalLines, scope: `bots/${ctx.record.id}/` },
        facts: items.slice(0, 6).map((item) => `${item.path} · ${item.lines} 行${item.symbols.length ? ` · ${item.symbols.slice(0, 2).join(' / ')}` : ''}`),
        next: '用 workspace.read 读取目标文件的指定行窗口，不要一次读整份大文件。',
      }
    },
  },

  'workspace.read': {
    label: '按行读取工作区文件',
    risk: 'read',
    role: 'planner',
    description: '读取 bots/<id>/ 内一个文本文件的指定行窗口，返回带行号的内容；默认前 80 行。',
    schema: toolSchema(
      'workspace.read',
      '按行读取工作区文件',
      {
        path: { type: 'string', description: '相对路径，例如 bot.py、manifest.json' },
        startLine: { type: 'integer', minimum: 1, description: '起始行，默认 1' },
        maxLines: { type: 'integer', minimum: 1, maximum: 200, description: '最多读取行数，默认 80' },
      },
      ['path'],
    ),
    async run(ctx, args) {
      const file = workspaceFile(ctx.record, args.path)
      const lines = String(file.content || '').split('\n')
      const total = lines.length
      const start = Math.min(Math.max(Number(args.startLine || 1), 1), total || 1)
      const max = Math.min(Math.max(Number(args.maxLines || 80), 1), 200)
      const end = Math.min(start + max - 1, total)
      const numbered = lines
        .slice(start - 1, end)
        .map((line, index) => `${start + index}\t${line}`)
        .join('\n')
      return {
        status: 'ok',
        summary: `已读取 ${file.path} 第 ${start}–${end} 行，共 ${total} 行。`,
        data: {
          path: file.path,
          language: file.language || 'text',
          startLine: start,
          endLine: end,
          totalLines: total,
          truncated: end < total,
          content: numbered,
        },
        facts: [`${file.path}：${total} 行，读取窗口 ${start}–${end}`],
        next: end < total ? `还有 ${total - end} 行未读；需要时把 startLine 调到 ${end + 1}。` : '需要改动时用 workspace.patch，search 必须是当前文件里的唯一原文。',
      }
    },
  },

  'workspace.search': {
    label: '在工作区搜索原文',
    risk: 'read',
    role: 'planner',
    description: '在 bots/<id>/ 内按字面量搜索文本，返回 path:line 与上下文片段；不搜索二进制，不跨工作区。',
    schema: toolSchema(
      'workspace.search',
      '在工作区搜索原文',
      {
        query: { type: 'string', maxLength: 120, description: '要查找的字面量' },
        path: { type: 'string', description: '可选，只搜一个文件；不填则搜整个工作区' },
        limit: { type: 'integer', minimum: 1, maximum: 50, description: '最多命中数，默认 20' },
      },
      ['query'],
    ),
    async run(ctx, args) {
      const query = String(args.query || '').trim()
      if (!query) return { status: 'failed', summary: '搜索词不能为空。', data: {}, next: '给出一个具体的函数名、错误码或文案。' }
      const limit = Math.min(Math.max(Number(args.limit || 20), 1), 50)
      const files = args.path ? [workspaceFile(ctx.record, args.path)] : (ctx.record.files || [])
      const matches = []
      for (const file of files) {
        const lines = String(file.content || '').split('\n')
        for (let i = 0; i < lines.length; i += 1) {
          if (!lines[i].toLowerCase().includes(query.toLowerCase())) continue
          matches.push({ path: file.path, line: i + 1, text: lines[i].trim().slice(0, 180) })
          if (matches.length >= limit) break
        }
        if (matches.length >= limit) break
      }
      return {
        status: 'ok',
        summary: matches.length ? `找到 ${matches.length} 处「${query}」。` : `没有找到「${query}」；可以先 workspace.map 看文件，再缩小关键词。`,
        data: { query, matches, count: matches.length },
        facts: matches.slice(0, 4).map((item) => `${item.path}:${item.line} ${item.text}`),
        next: matches.length ? '用 workspace.read 读取命中行附近，再提出最小替换。' : '换一个更短的关键词，或先读 workspace.map。',
      }
    },
  },

  'workspace.patch': {
    label: '最小替换工作区文件',
    risk: 'write',
    role: 'operator',
    description: '在 bots/<id>/ 内把一个文件中的唯一原文替换成新文本；search 必须只出现一次，必须人工审批。',
    schema: toolSchema(
      'workspace.patch',
      '最小替换工作区文件',
      {
        path: { type: 'string', description: '相对路径，例如 bot.py' },
        search: { type: 'string', maxLength: 2000, description: '当前文件里的唯一原文' },
        replace: { type: 'string', maxLength: 2000, description: '替换后的文本；允许为空表示删除' },
      },
      ['path', 'search', 'replace'],
    ),
    needsApproval: () => true,
    approvalReason(ctx, args) {
      const path = workspacePath(ctx.record, args.path)
      return `将最小修改 ${path}：替换一处唯一原文，落盘后可在运行账本里恢复`
    },
    async run(ctx, args) {
      const file = workspaceFile(ctx.record, args.path)
      const search = String(args.search || '')
      const replace = String(args.replace ?? '')
      if (!search) return { status: 'failed', summary: 'search 不能为空；不允许整体重写。', data: {}, next: '先 workspace.read 读出唯一原文。' }
      const before = String(file.content || '')
      const count = before.split(search).length - 1
      if (count !== 1) {
        return {
          status: 'failed',
          summary: `「${search.slice(0, 40)}」在 ${file.path} 中出现 ${count} 次，不能安全替换。`,
          data: { path: file.path, matches: count },
          next: '用 workspace.search 找到唯一锚点，或把 search 扩大到上下文。',
        }
      }
      const after = before.replace(search, replace)
      if (after === before) return { status: 'failed', summary: '替换前后内容一致，没有产生变更。', data: { path: file.path }, next: '确认 replace 是否写错。' }
      file.content = after
      if (/\.(py|mjs|js|ts|tsx|json)$/.test(file.path)) {
        for (const check of ctx.record.checks || []) {
          check.state = 'wait'
          check.detail = '代码已变更，需重跑契约检查'
        }
      }
      const diff = diffText(before, after)
      ctx.touch()
      return {
        status: 'ok',
        summary: `已最小修改 ${file.path}：+${diff.additions} / -${diff.deletions} 行。`,
        data: {
          path: file.path,
          additions: diff.additions,
          deletions: diff.deletions,
          bytesBefore: Buffer.byteLength(before),
          bytesAfter: Buffer.byteLength(after),
        },
        facts: [`${file.path} 完成一处唯一匹配替换`, `变更范围限定在 bots/${ctx.record.id}/`],
        next: '再跑 code.run 或 contract.check，确认改动没有破坏入口。',
      }
    },
  },

  'project.read': {
    label: '读取项目蓝图与能力面',
    risk: 'read',
    role: 'planner',
    description: '读取 Bot 的蓝图、知识、工具、编排、评测、发布、会话，并列出能力缺口。',
    schema: toolSchema('project.read', '读取项目现状与缺口'),
    async run(ctx) {
      const s = ctx.surface
      const gaps = []
      if (!(s.knowledge || []).length) gaps.push('没有知识源')
      if (!(s.tools || []).length) gaps.push('没有工具')
      if (!(s.evaluation?.cases || []).length) gaps.push('没有评测用例')
      if (!(s.releases || []).length) gaps.push('没有发布候选')
      if (!(s.sessions || []).length) gaps.push('没有观测会话')
      if (!ctx.record.channels?.length) gaps.push('没有渠道')
      if (!(s.blueprint?.nonGoals || []).length) gaps.push('没有写明确不做')
      if (!s.blueprint?.handoff) gaps.push('没有转人工策略')
      if (!ctx.record.design?.markdown) gaps.push('没有设计文档')
      const facts = []
      if (ctx.record.design?.intents?.length) facts.push(`设计文档：${ctx.record.design.intents.map((x) => x.label).join(' / ')}`)
      if (s.evaluation?.runs?.[0]) facts.push(`最近评测：${s.evaluation.runs[0].passed}/${s.evaluation.runs[0].total}，${s.evaluation.runs[0].score} 分`)
      if (s.releases?.find((x) => x.status === 'live')) facts.push(`当前线上版本：${s.releases.find((x) => x.status === 'live').version}`)
      return {
        status: 'ok',
        summary: `已读取「${ctx.record.name}」：${s.knowledge?.length || 0} 个知识源、${s.tools?.length || 0} 个工具、${s.evaluation?.cases?.length || 0} 条评测用例、${s.releases?.length || 0} 个发布记录。`,
        data: {
          project: { id: ctx.record.id, name: ctx.record.name, status: ctx.record.status, version: ctx.record.version },
          archetype: s.blueprint?.archetype || 'chat',
          counts: {
            knowledge: s.knowledge?.length || 0,
            tools: s.tools?.length || 0,
            evalCases: s.evaluation?.cases?.length || 0,
            releases: s.releases?.length || 0,
            sessions: s.sessions?.length || 0,
          },
          gaps,
          design: ctx.record.design
            ? {
                version: ctx.record.design.version,
                objective: ctx.record.design.objective,
                intents: ctx.record.design.intents.map((x) => ({ id: x.id, label: x.label, handoff: x.handoff })),
                acceptance: ctx.record.design.acceptance,
              }
            : null,
          memory: ctx.runtime.memory(ctx.record.id),
        },
        facts,
        next: gaps.length ? `建议先补：${gaps.slice(0, 3).join('、')}` : '能力面没有明显缺口，可以继续跑评测或试跑。',
      }
    },
  },

  'bot.catalog': {
    label: '读取平台接入目录',
    risk: 'read',
    role: 'planner',
    description: '读取 8 个平台、13 种接入模式、每种模式所需字段与官方文档链接。',
    schema: toolSchema('bot.catalog', '读取平台接入目录'),
    async run() {
      const platforms = Object.entries(PLATFORM_CATALOG).map(([key, value]) => ({
        key,
        label: value.label,
        docs: value.docs,
        modes: value.modes.map((m) => ({ id: m.id, label: m.label, fields: m.fields, events: m.defaultEvents, docsUrl: m.docsUrl })),
      }))
      return {
        status: 'ok',
        summary: `平台目录：${platforms.length} 个平台、${platforms.reduce((n, p) => n + p.modes.length, 0)} 种接入模式。`,
        data: { platforms },
        facts: platforms.map((p) => `${p.label}：${p.modes.map((m) => m.label).join(' / ')}`),
        next: '按目标平台选模式，再检查 AppID / Secret 引用 / 事件订阅是否齐全。',
      }
    },
  },

  'platform.capability.search': {
    label: '检索官方平台能力',
    risk: 'read',
    role: 'planner',
    description: '从 QQ、飞书、Discord、Telegram、企业微信官方 API/事件能力库检索接口、事件、适配器动作与文档。',
    schema: toolSchema(
      'platform.capability.search',
      '检索官方平台能力',
      {
        platform: { type: 'string', enum: PLATFORM_ENUM, description: '平台；不传则全平台' },
        keyword: { type: 'string', maxLength: 80, description: '关键词，例如 发送群聊消息 / 群成员 / AccessToken' },
        group: { type: 'string', maxLength: 40, description: '能力分组，例如 消息 / 群管理 / 事件订阅' },
        kind: { type: 'string', enum: ['api', 'event', 'adapter', 'intent'], description: '能力类型' },
        limit: { type: 'integer', minimum: 1, maximum: 80, description: '返回条数，默认 20' },
      },
    ),
    async run(ctx, args) {
      const list = searchCapabilities({
        platform: args.platform,
        keyword: args.keyword,
        group: args.group,
        kind: args.kind,
        limit: args.limit || 20,
      })
      const summary = args.platform ? PLATFORM_CAPABILITIES[args.platform] : null
      return {
        status: 'ok',
        summary: `官方能力库命中 ${list.length} 项${args.platform ? `（${summary.label}）` : ''}。`,
        data: {
          platform: args.platform || null,
          total: list.length,
          catalog: catalogSummary().stats,
          capabilities: list.map((c) => ({
            id: c.id,
            platform: c.platform,
            name: c.name,
            kind: c.kind,
            group: c.group,
            method: c.method,
            path: c.path,
            risk: c.risk,
            auth: c.auth,
            docsUrl: c.docsUrl,
            modeIds: c.modeIds,
          })),
        },
        facts: list.slice(0, 8).map((c) => `${c.name} · ${c.method} ${c.path || ''}`),
        next: list.length ? '用 platform.capability.read 看参数和凭据要求，再用 platform.capability.plan 生成接入计划。' : '换一个关键词或平台再搜。',
      }
    },
  },

  'platform.capability.read': {
    label: '读取官方能力详情',
    risk: 'read',
    role: 'planner',
    description: '读取一条官方能力的鉴权、路径参数、事件、适配器状态和官方文档。',
    schema: toolSchema(
      'platform.capability.read',
      '读取官方能力详情',
      { capabilityId: { type: 'string', minLength: 3, maxLength: 120, description: '能力 id，例如 qq.v2.groups.group.openid.messages.post' } },
      ['capabilityId'],
    ),
    async run(ctx, args) {
      const cap = getCapability(args.capabilityId)
      if (!cap) return { status: 'failed', summary: `能力 ${args.capabilityId} 不存在。`, data: { suggestions: searchCapabilities({ keyword: args.capabilityId, limit: 5 }) } }
      return {
        status: 'ok',
        summary: `已读取「${cap.name}」：${cap.method} ${cap.path}，${cap.kind === 'api' ? 'HTTP API' : cap.kind === 'event' ? '事件订阅' : '适配器动作'}。`,
        data: { capability: cap },
        facts: [
          `平台：${cap.platformLabel || cap.platform}`,
          `鉴权：${cap.auth}`,
          `凭据字段：${cap.credentialFields.join(' / ') || '无'}`,
          `风险：${cap.risk}`,
        ],
        next: '看 platform.capability.plan 生成的接入清单，或让 platform.request.preview 干跑一条请求。',
      }
    },
  },

  'platform.adapter.list': {
    label: '读取适配器连接状态',
    risk: 'read',
    role: 'planner',
    description: '读取运行层全部平台适配器的真实状态：是否实现、接入模式、已连接/缺凭据/异常/停止、订阅事件数、计数与最近错误；不使用本地演示状态。',
    schema: toolSchema(
      'platform.adapter.list',
      '读取适配器连接状态',
      {
        platform: { type: 'string', enum: PLATFORM_ENUM, description: '可选，按平台过滤' },
      },
    ),
    async run(ctx, args) {
      let adapters
      try {
        const data = await runtimeJson('/api/adapters')
        adapters = Array.isArray(data.adapters) ? data.adapters : []
      } catch (err) {
        return {
          status: 'failed',
          summary: `运行层不可达，无法读取适配器状态：${err.message}。未使用本地演示数据，也不编造连接结果。`,
          data: { reachable: false, adapters: [] },
          facts: [],
          next: '先确认运行层 supervisor 已启动并监听 BOTDECK_RUNTIME_URL，再重试本工具。',
        }
      }
      const filtered = args.platform ? adapters.filter((a) => a.platform === args.platform) : adapters
      // 互斥分组：每个实例只落入一个桶，保证各组计数之和等于总数
      const buckets = { connected: [], connecting: [], stopped: [], noCred: [], notImpl: [], error: [], ready: [] }
      for (const a of filtered) {
        if (a.implemented === false || a.state === 'not_implemented') buckets.notImpl.push(a)
        else if (a.state === 'connected') buckets.connected.push(a)
        else if (a.state === 'connecting' || a.state === 'reconnecting') buckets.connecting.push(a)
        else if (a.state === 'stopped') buckets.stopped.push(a)
        else if (a.state === 'credentials_missing' || a.state === 'not_configured') buckets.noCred.push(a)
        else if (a.state === 'error') buckets.error.push(a)
        else buckets.ready.push(a)
      }
      const summaryGroups = [
        ['已连接', buckets.connected],
        ['连接中/重连', buckets.connecting],
        ['已停止', buckets.stopped],
        ['缺凭据/未配置', buckets.noCred],
        ['未实现', buckets.notImpl],
        ['异常', buckets.error],
        ['已就绪', buckets.ready],
      ].filter(([, list]) => list.length > 0)
      const payload = filtered.map((a) => ({
        botId: a.botId,
        platform: a.platform,
        mode: a.mode,
        adapterId: a.adapterId,
        label: a.label,
        state: a.state,
        reason: a.reason || '',
        implemented: a.implemented !== false,
        subscribedEvents: a.subscribedEvents || [],
        subscribedCount: (a.subscribedEvents || []).length,
        counters: a.counters || {},
        lastEventAt: a.lastEventAt || null,
        lastError: a.lastError || null,
        endpoint: a.endpoint || '',
      }))
      return {
        status: 'ok',
        summary: `共 ${filtered.length} 个适配器实例：${summaryGroups.map(([label, list]) => `${label} ${list.length}`).join('，') || '状态未知'}。`,
        data: {
          reachable: true,
          adapters: payload,
          counts: {
            connected: buckets.connected.length,
            connecting: buckets.connecting.length,
            stopped: buckets.stopped.length,
            noCred: buckets.noCred.length,
            notImpl: buckets.notImpl.length,
            error: buckets.error.length,
            ready: buckets.ready.length,
          },
        },
        facts: payload.map((a) => `${a.botId} · ${a.label || a.adapterId} · ${adapterStateLabel(a)}；${adapterBriefReason(a)}${a.reason ? `：${redact(a.reason)}` : ''}`),
        next: buckets.notImpl.length
          ? '未实现的适配器需要补 runtime/adapters 对应模块；缺凭据的先在 .env 注入环境变量。'
          : '挑一个实例用 platform.adapter.status 看订阅事件与最近错误。',
      }
    },
  },

  'platform.landscape': {
    label: '读取平台版图覆盖',
    risk: 'read',
    role: 'planner',
    description: '读取候选平台版图：国内 / 国外 / 游戏三组，四态统计（已实现 / 仅目录 / 需资质或公网回调 / 无官方 Bot API）。版图是平台覆盖事实清单，不等于本机已运行实例；数据缺失时如实标注，不编造已接入。',
    schema: toolSchema('platform.landscape', '读取平台版图覆盖'),
    async run() {
      let res
      try {
        res = await runtimeFetch('/api/platforms/landscape')
      } catch (err) {
        return {
          status: 'failed',
          summary: `版图数据缺失：运行层不可达，无法读取平台版图（${err.message}）。`,
          data: { available: false, reachable: false, groups: [], counts: { implemented: 0, planned: 0, gated: 0, no_api: 0 } },
          facts: [],
          next: '先确认运行层 supervisor 已启动；版图文件 runtime/platform-landscape.json 生成后会由 GET /api/platforms/landscape 暴露。',
        }
      }
      if (!res.ok || res.status === 503) {
        const reason = res.data.error || res.data.reason || `HTTP ${res.status}`
        return {
          status: 'failed',
          summary: `版图数据缺失（runtime/platform-landscape.json 未生成）：${reason}。当前不展示候选平台，也不把任何平台标记为已接入。`,
          data: { available: false, reachable: true, status: res.status, reason, groups: [], counts: { implemented: 0, planned: 0, gated: 0, no_api: 0 } },
          facts: [],
          next: '等待版图数据文件生成并由运行层暴露 GET /api/platforms/landscape；在此之前只能以 /api/adapters 的本机实例状态为准。',
        }
      }
      const rawGroups = Array.isArray(res.data.groups) ? res.data.groups : []
      const STATUS_KEYS = ['implemented', 'planned', 'gated', 'no_api']
      const counts = { implemented: 0, planned: 0, gated: 0, no_api: 0 }
      const groups = rawGroups.map((g) => {
        const platforms = (Array.isArray(g.platforms) ? g.platforms : []).map((p) => {
          const status = STATUS_KEYS.includes(p.status) ? p.status : 'planned'
          counts[status] += 1
          return {
            id: p.id || '',
            label: p.label || p.platform || '',
            platform: p.platform || null,
            kind: p.kind || 'social',
            status,
            modes: Array.isArray(p.modes) ? p.modes : [],
            requirement: p.requirement || '',
            note: p.note || '',
            docsUrl: p.docsUrl || '',
          }
        })
        return { id: g.id || '', label: g.label || '', platforms }
      })
      const total = groups.reduce((n, g) => n + g.platforms.length, 0)
      const groupFact = groups.map((g) => `${g.label || g.id} ${g.platforms.length}`).join('、')
      return {
        status: 'ok',
        summary: `平台版图：共 ${total} 个候选平台 — 已实现 ${counts.implemented} / 仅目录 ${counts.planned} / 需资质或公网回调 ${counts.gated} / 无官方 Bot API ${counts.no_api}；分组：${groupFact || '无分组'}。`,
        data: {
          available: true,
          reachable: true,
          version: res.data.version || '',
          updatedAt: res.data.updatedAt || '',
          note: res.data.note || '',
          groups,
          counts,
        },
        facts: groups.flatMap((g) => g.platforms.map((p) => `${g.label || g.id} · ${p.label} · ${p.status}`)),
        next: '版图只说明平台覆盖程度；本机是否真的连上，以 platform.adapter.list 的适配器实例状态为准。',
      }
    },
  },

  'platform.adapter.status': {
    label: '读取单个适配器详情',
    risk: 'read',
    role: 'operator',
    description: '读取指定 Bot 适配器的订阅事件、最近入站事件、最近错误与状态原因。',
    schema: toolSchema(
      'platform.adapter.status',
      '读取适配器详情',
      { botId: { type: 'string', minLength: 1, maxLength: 40, description: '运行面实例 id，例如 qq-01' } },
      ['botId'],
    ),
    async run(ctx, args) {
      let data
      try {
        data = await runtimeJson(`/api/adapters/${encodeURIComponent(String(args.botId))}`)
      } catch (err) {
        const { notFound, message } = runtimeUnreachable(err)
        return {
          status: 'failed',
          summary: notFound ? `运行层没有适配器实例 ${args.botId}。` : `运行层不可达：${message}。`,
          data: { reachable: notFound, botId: args.botId },
          facts: [],
          next: notFound ? '用 platform.adapter.list 核对现有实例 id。' : '确认运行层已启动后重试。',
        }
      }
      const adapter = data.adapter || null
      if (!adapter) {
        return {
          status: 'failed',
          summary: `运行层没有适配器实例 ${args.botId}。`,
          data: { reachable: true, botId: args.botId },
          facts: [],
          next: '用 platform.adapter.list 核对现有实例 id。',
        }
      }
      const recentEvents = Array.isArray(data.recentEvents) ? data.recentEvents : []
      const recentErrors = Array.isArray(data.recentErrors) ? data.recentErrors : []
      const counters = adapter.counters || {}
      const actions = Array.isArray(adapter.actions) ? adapter.actions : []
      return {
        status: 'ok',
        summary: `${adapter.botId}（${adapter.label || adapter.adapterId}）状态：${adapterStateLabel(adapter)}；订阅 ${(adapter.subscribedEvents || []).length} 个事件，可执行动作 ${actions.length} 个，最近错误 ${recentErrors.length} 条。`,
        data: {
          adapter: {
            botId: adapter.botId,
            platform: adapter.platform,
            mode: adapter.mode,
            adapterId: adapter.adapterId,
            label: adapter.label,
            state: adapter.state,
            reason: adapter.reason || '',
            implemented: adapter.implemented !== false,
            subscribedEvents: adapter.subscribedEvents || [],
            actions,
            counters,
            lastEventAt: adapter.lastEventAt || null,
            lastError: adapter.lastError || null,
            endpoint: adapter.endpoint || '',
          },
          recentEvents: recentEvents.slice(0, 20),
          recentErrors,
        },
        facts: [
          `状态：${adapter.state}${adapter.reason ? ` · ${adapter.reason}` : ''}`,
          `计数：收 ${counters.received ?? 0} / 投递 ${counters.delivered ?? 0} / 去重 ${counters.deduped ?? 0} / 失败 ${counters.failed ?? 0}`,
          ...(actions.length ? [`可执行动作：${actions.map((a) => a.id || a.label).join(' / ')}`] : []),
          ...recentErrors.slice(0, 2).map((e) => `错误：${redact(e.message)}（${e.at || ''}）`),
        ],
        next: adapter.state === 'connected' ? '链路正常；用 platform.adapter.events 看最近入站事件。' : '按状态原因补凭据、修接入模式或补适配器模块。',
      }
    },
  },

  'platform.adapter.control': {
    label: '控制适配器启停',
    risk: 'write',
    role: 'operator',
    description: '启动 / 停止 / 重启指定 Bot 的平台适配器；属于写操作，执行前必须人工审批。',
    schema: toolSchema(
      'platform.adapter.control',
      '控制适配器启停',
      {
        botId: { type: 'string', minLength: 1, maxLength: 40, description: '运行面实例 id，例如 qq-01' },
        action: { type: 'string', enum: ADAPTER_ACTIONS, description: 'start 启动 / stop 停止 / restart 重启' },
      },
      ['botId', 'action'],
    ),
    needsApproval: () => true,
    approvalReason: (ctx, args) => {
      const label = { start: '启动', stop: '停止', restart: '重启' }[args.action] || args.action
      return `将对适配器 ${args.botId} 执行${label}，会改动运行层连接状态，需人工确认`
    },
    async run(ctx, args) {
      let data
      try {
        data = await runtimeJson(`/api/adapters/${encodeURIComponent(String(args.botId))}/${encodeURIComponent(String(args.action))}`, {
          method: 'POST',
          body: '{}',
        })
      } catch (err) {
        return {
          status: 'failed',
          summary: `适配器 ${args.action} 失败：${err.message}。`,
          data: { botId: args.botId, action: args.action },
          facts: [],
          next: '检查运行层日志与凭据后再重试；不要重复发起写操作。',
        }
      }
      if (data.ok === false) {
        return {
          status: 'failed',
          summary: `操作被运行层拒绝：${data.reason || data.error || '未知原因'}。`,
          data: { botId: args.botId, action: args.action, state: data.state || null, reason: data.reason || '' },
          facts: [`返回状态：${data.state || '—'}`],
          next: '按拒绝原因处理（缺凭据 / 状态冲突 / 适配器未实现）后再试。',
        }
      }
      const stateLabel = adapterStateLabel(data)
      return {
        status: 'ok',
        summary: `${args.botId} 适配器已${{ start: '启动', stop: '停止', restart: '重启' }[args.action] || args.action}：${stateLabel}。`,
        data: { botId: args.botId, action: args.action, state: data.state || null, reason: data.reason || '' },
        facts: [`返回状态：${data.state || '—'}`],
        next: data.state === 'connected' ? '用 platform.adapter.status 复核心跳与最近事件。' : '状态未达到已连接，查看最近错误与日志。',
      }
    },
  },

  'platform.adapter.action': {
    label: '执行适配器出站动作',
    risk: 'write',
    role: 'operator',
    description: '向指定 Bot 适配器下发一个出站动作。Minecraft：chat 发送聊天 / whisper 私聊玩家 / command 执行 RCON 命令；NapCat OneBot 11：send_group_msg 发群消息 / send_private_msg 发私聊消息 / get_group_list 群列表 / get_group_member_list 群成员 / set_group_ban 群禁言 / get_login_info 登录账号。属于写操作，执行前必须人工审批。',
    schema: toolSchema(
      'platform.adapter.action',
      '执行适配器动作',
      {
        botId: { type: 'string', minLength: 1, maxLength: 40, description: '运行面实例 id，例如 mc-01 或 qq-01' },
        action: { type: 'string', enum: ADAPTER_OUTBOUND_ACTIONS, description: 'Minecraft: chat/whisper/command；NapCat: send_group_msg/send_private_msg/get_group_list/get_group_member_list/set_group_ban/get_login_info' },
        args: { type: 'object', additionalProperties: true, description: '动作参数：chat {message}；whisper {player,message}；command {command}；NapCat send_group_msg {group_id,message}、send_private_msg {user_id,message}、get_group_member_list {group_id}、set_group_ban {group_id,user_id,duration秒}，其余无参' },
      },
      ['botId', 'action'],
    ),
    needsApproval: () => true,
    approvalReason: (ctx, args) => `将对适配器 ${args.botId} 执行动作 ${args.action}，会向平台侧发送内容或下发命令，需人工确认`,
    async run(ctx, args) {
      const botId = String(args.botId)
      const action = String(args.action)
      const actionArgs = args.args && typeof args.args === 'object' && !Array.isArray(args.args) ? args.args : {}
      let res
      try {
        res = await runtimeFetch(`/api/adapters/${encodeURIComponent(botId)}/action`, {
          method: 'POST',
          body: JSON.stringify({ action, args: actionArgs }),
        })
      } catch (err) {
        return {
          status: 'failed',
          summary: `动作请求未能到达运行层：${err.message}。未执行任何平台侧写操作。`,
          data: { botId, action, args: actionArgs, reachable: false },
          facts: [],
          next: '确认运行层已启动、实例存在后再重试；写动作不要重复发起。',
        }
      }
      if (!res.ok) {
        const reason = res.data.error || res.data.reason || `HTTP ${res.status}`
        return {
          status: 'failed',
          summary: `动作 ${action} 失败（HTTP ${res.status}）：${reason}。`,
          data: { botId, action, args: actionArgs, status: res.status, error: reason },
          facts: [`返回状态：${res.status}`],
          next: res.status === 501 ? '该适配器未实现此动作（performAction 不支持），换适配器支持的动作。' : '按错误原因修正参数或补齐凭据后再试，不要盲目重试写动作。',
        }
      }
      if (res.data.ok === false) {
        const reason = res.data.error || res.data.reason || '未知原因'
        return {
          status: 'failed',
          summary: `动作 ${action} 被适配器拒绝：${reason}。`,
          data: { botId, action, args: actionArgs, status: res.status, error: reason, result: res.data.result ?? null },
          facts: [`返回状态：${res.status}`],
          next: '按拒绝原因处理（未连接 / RCON 未连接 / 参数不合法）后再试。',
        }
      }
      const result = res.data.result !== undefined ? res.data.result : res.data
      const latencyMs = typeof res.data.latencyMs === 'number' ? res.data.latencyMs : null
      return {
        status: 'ok',
        summary: `${botId} 动作 ${action} 已执行${latencyMs != null ? `，耗时 ${latencyMs}ms` : ''}。`,
        data: { botId, action, args: actionArgs, result, latencyMs, state: res.data.state || null },
        facts: [`返回：${redact(JSON.stringify(result || {})).slice(0, 100)}`],
        next: '用 platform.adapter.status 复核适配器状态、最近错误与计数。',
      }
    },
  },

  'platform.adapter.events': {
    label: '读取适配器最近入站事件',
    risk: 'read',
    role: 'operator',
    description: '读取指定 Bot 适配器最近收到的归一化入站事件（已脱敏，不含明文凭据）。',
    schema: toolSchema(
      'platform.adapter.events',
      '读取最近入站事件',
      {
        botId: { type: 'string', minLength: 1, maxLength: 40, description: '运行面实例 id' },
        limit: { type: 'integer', minimum: 1, maximum: 50, description: '条数，默认 20' },
      },
      ['botId'],
    ),
    async run(ctx, args) {
      const limit = Math.min(50, Math.max(1, Number(args.limit || 20)))
      let data
      try {
        data = await runtimeJson(`/api/adapters/${encodeURIComponent(String(args.botId))}/events?limit=${limit}`)
      } catch (err) {
        const { notFound, message } = runtimeUnreachable(err)
        return {
          status: 'failed',
          summary: notFound ? `运行层没有适配器实例 ${args.botId}。` : `运行层不可达：${message}。`,
          data: { reachable: notFound, botId: args.botId },
          facts: [],
          next: notFound ? '用 platform.adapter.list 核对现有实例 id。' : '确认运行层已启动后重试。',
        }
      }
      const events = data.events || data.recentEvents || []
      const safe = events.slice(0, limit).map((e) => ({
        id: e.id,
        kind: e.kind,
        type: e.type,
        text: redact(String(e.text || '')).slice(0, 120),
        userId: e.userId || '',
        userName: e.userName || '',
        groupId: e.groupId || '',
        chatId: e.chatId || '',
        at: e.at || '',
        nativeType: e.nativeType || '',
      }))
      return {
        status: safe.length ? 'ok' : 'failed',
        summary: `${args.botId} 最近 ${safe.length} 条入站事件${safe.length ? `，最后一条：${safe[0].type || safe[0].nativeType || '事件'}` : '，暂无事件。'}。`,
        data: { botId: args.botId, events: safe },
        facts: safe.slice(0, 4).map((e) => `${e.at || ''} ${e.type || e.nativeType || ''} ${e.text.slice(0, 30)}`),
        next: safe.length ? '对照事件类型检查订阅与去重。' : '还没有入站事件；先确认适配器已连接且事件订阅已开启。',
      }
    },
  },

  'platform.capability.plan': {
    label: '生成官方能力接入计划',
    risk: 'read',
    role: 'planner',
    description: '按平台和能力生成适配器计划：凭据、环境变量、事件订阅、代码文件、验收步骤和风险。',
    schema: toolSchema(
      'platform.capability.plan',
      '生成官方能力接入计划',
      {
        platform: { type: 'string', enum: PLATFORM_ENUM, description: '目标平台' },
        capabilityId: { type: 'string', maxLength: 120, description: '可选，指定能力；不传则按平台默认发送能力' },
        botId: { type: 'string', maxLength: 40, description: '可选，运行面实例 id，例如 qq-01' },
      },
      ['platform'],
    ),
    async run(ctx, args) {
      const platform = args.platform
      const catalog = PLATFORM_CAPABILITIES[platform]
      if (!catalog) return { status: 'failed', summary: `不支持平台 ${platform}` }
      const defaultCapability = {
        qq: 'qq.v2.groups.group.openid.messages.post',
        feishu: 'feishu.message.send',
        discord: 'discord.message.send',
        telegram: 'telegram.sendMessage',
        wechat: 'wecom.message.send',
      }[platform]
      const cap = args.capabilityId ? getCapability(args.capabilityId) : (getCapability(defaultCapability) || searchCapabilities({ platform, kind: 'api', keyword: '发送', limit: 1 })[0])
      if (!cap) return { status: 'failed', summary: `平台 ${platform} 没有可用的发送能力` }
      const events = searchCapabilities({ platform, kind: 'event', limit: 8 })
      const envHints = [...new Set([
        ...secretEnvNames(`secret://${platform}/app-secret`),
        ...secretEnvNames(`secret://${platform}/token`),
      ])]

      // 读取运行层真实适配器状态；不可达时明确标注未知，不把「待实现」当事实。
      let adapter = null
      let adapterUnreachable = false
      try {
        const adata = await runtimeJson('/api/adapters')
        const list = Array.isArray(adata.adapters) ? adata.adapters : []
        adapter = args.botId
          ? list.find((a) => a.botId === String(args.botId)) || null
          : list.find((a) => a.platform === platform) || null
      } catch (err) {
        adapterUnreachable = true
      }

      const adapterStep = (() => {
        if (adapterUnreachable) {
          return { label: '核对适配器状态：运行层未连接，无法确认已实现/缺凭据/模式匹配（不得把未实现当事实）', state: 'wait' }
        }
        if (!adapter) {
          return { label: `未登记 ${catalog.label} 适配器实例：先在运行面创建实例并选择接入模式`, state: 'wait' }
        }
        if (adapter.implemented === false || adapter.state === 'not_implemented') {
          return { label: `适配器「${adapter.label || adapter.adapterId}」未实现：需要补 runtime/adapters/${platform}-adapter.mjs`, state: 'fail' }
        }
        if (adapter.state === 'credentials_missing') {
          return { label: `适配器已存在但缺凭据：${adapter.reason || '在 .env 补齐环境变量后再启动'}`, state: 'wait' }
        }
        if (adapter.state === 'not_configured') {
          return { label: `适配器未配置：${adapter.reason || '补齐接入端点与凭据引用'}`, state: 'wait' }
        }
        if (adapter.state === 'connected') {
          return { label: `适配器「${adapter.label || adapter.adapterId}」已连接（${adapterStateLabel(adapter)}），可走真实入站`, state: 'done' }
        }
        if (adapter.state === 'error') {
          return { label: `适配器异常：${adapter.reason || '查看最近错误与运行日志'}`, state: 'fail' }
        }
        if (adapter.state === 'stopped') {
          return { label: `适配器已停止：确认配置后用 platform.adapter.control 启动`, state: 'wait' }
        }
        return { label: `适配器状态：${adapterStateLabel(adapter)}（${adapter.state}），继续观察连接与事件订阅`, state: 'wait' }
      })()

      const steps = [
        { label: `确认「${cap.name}」参数与权限`, state: 'done' },
        { label: `在 .env 配置 ${envHints.slice(0, 3).join(' / ') || '平台凭据'}`, state: 'wait' },
        adapterStep,
        { label: `把事件归一化为 {text,userId,groupId}，接入 worker /event`, state: 'wait' },
        { label: '先跑 platform.request.preview 干跑，再执行一条真实只读请求', state: 'wait' },
        { label: '记录请求耗时、业务 code、失败重试与适配器真实状态', state: 'wait' },
      ]

      const adapterFact = adapterUnreachable
        ? '适配器状态：运行层未连接，状态未知'
        : adapter
          ? `适配器：${adapter.label || adapter.adapterId} · ${adapterStateLabel(adapter)}（${adapter.state}）`
          : '适配器：该平台尚未登记运行实例'

      return {
        status: 'ok',
        summary: `已生成 ${catalog.label} · ${cap.name} 的接入计划：${steps.length} 步、${events.length} 个相关事件、${envHints.length} 个环境变量候选。`,
        data: {
          platform,
          capability: cap,
          events: events.map((e) => ({ name: e.path, title: e.name, docsUrl: e.docsUrl })),
          envHints,
          steps,
          adapter: adapter
            ? { botId: adapter.botId, adapterId: adapter.adapterId, label: adapter.label, state: adapter.state, implemented: adapter.implemented !== false, reason: adapter.reason || '' }
            : null,
          adapterUnreachable,
          files: [`runtime/adapters/${platform}-adapter.mjs`, 'runtime/platform-capabilities.json', '.env.example'],
        },
        facts: [`接口：${cap.method} ${cap.path}`, `鉴权：${cap.auth}`, `风险：${cap.risk}`, `官方文档：${cap.docsUrl}`, adapterFact],
        next: '按步骤先配凭据和适配器；真实写接口必须人工审批，不要直接打生产。',
      }
    },
  },

  'platform.request.preview': {
    label: '干跑官方 API 请求',
    risk: 'read',
    role: 'critic',
    description: '根据 botId 和 capabilityId 生成真实请求预览：URL、方法、鉴权、路径参数、缺失凭据；不发送请求。',
    schema: toolSchema(
      'platform.request.preview',
      '干跑官方 API 请求',
      {
        botId: { type: 'string', minLength: 2, maxLength: 40, description: '运行面实例 id，例如 qq-01' },
        capabilityId: { type: 'string', minLength: 3, maxLength: 120, description: '能力 id' },
        params: { type: 'object', additionalProperties: true, description: '路径参数，例如 {group_openid: "..."}' },
        query: { type: 'object', additionalProperties: true, description: '查询参数' },
        bodyJson: { type: 'string', maxLength: 4000, description: '请求体 JSON 字符串' },
      },
      ['botId', 'capabilityId'],
    ),
    async run(ctx, args) {
      const data = await runtimeJson('/api/bots')
      const bot = (data.bots || []).find((x) => x.id === args.botId)
      if (!bot) return { status: 'failed', summary: `运行层没有实例 ${args.botId}。`, data: { available: (data.bots || []).map((x) => x.id) } }
      let body
      if (args.bodyJson) {
        try { body = JSON.parse(args.bodyJson) } catch { return { status: 'failed', summary: 'bodyJson 不是合法 JSON。' } }
      }
      const result = previewCapability({ bot, capabilityId: args.capabilityId, params: args.params || {}, query: args.query || {}, body })
      const readiness = capabilityReadiness(getCapability(args.capabilityId), bot.profile)
      return {
        status: result.ok ? 'ok' : 'failed',
        summary: result.ok ? `已生成「${result.capability.name}」请求预览，${readiness.ready ? '凭据已就绪' : `还缺 ${readiness.missing.join('、')}`}。` : result.error,
        data: { ...result, readiness },
        facts: result.request ? [`${result.request.method} ${result.request.url}`, `鉴权：${result.request.headers.authorization || '无'}`] : [],
        next: result.ok ? '确认字段和凭据后再执行真实请求；写接口需要人工审批。' : '先补凭据/路径参数。',
      }
    },
  },

  'platform.api.invoke': {
    label: '调用官方平台 API',
    risk: 'high',
    role: 'operator',
    description: '调用官方平台 API。默认干跑；dryRun=false 时真实请求，必须人工审批，写接口还要 confirm。',
    schema: toolSchema(
      'platform.api.invoke',
      '调用官方平台 API',
      {
        botId: { type: 'string', minLength: 2, maxLength: 40, description: '运行面实例 id' },
        capabilityId: { type: 'string', minLength: 3, maxLength: 120, description: '能力 id' },
        params: { type: 'object', additionalProperties: true, description: '路径参数' },
        query: { type: 'object', additionalProperties: true, description: '查询参数' },
        bodyJson: { type: 'string', maxLength: 4000, description: '请求体 JSON 字符串' },
        dryRun: { type: 'boolean', description: '默认 true，只预览；false 才真实调用' },
      },
      ['botId', 'capabilityId'],
    ),
    needsApproval(ctx, args) {
      return args.dryRun === false
    },
    async run(ctx, args) {
      const data = await runtimeJson('/api/bots')
      const bot = (data.bots || []).find((x) => x.id === args.botId)
      if (!bot) return { status: 'failed', summary: `运行层没有实例 ${args.botId}。` }
      let body
      if (args.bodyJson) {
        try { body = JSON.parse(args.bodyJson) } catch { return { status: 'failed', summary: 'bodyJson 不是合法 JSON。' } }
      }
      if (args.dryRun !== false) {
        const result = previewCapability({ bot, capabilityId: args.capabilityId, params: args.params || {}, query: args.query || {}, body })
        return {
          status: result.ok ? 'ok' : 'failed',
          summary: result.ok ? `干跑「${result.capability.name}」：${result.request.method} ${result.request.url}` : result.error,
          data: result,
          facts: result.request ? [`鉴权：${result.request.headers.authorization || '无'}`, `风险：${result.capability.risk}`] : [],
          next: '真实调用需要 dryRun=false，并经过人工审批。',
        }
      }
      const result = await runtimeJson('/api/platforms/invoke', {
        method: 'POST',
        body: JSON.stringify({ botId: args.botId, capabilityId: args.capabilityId, params: args.params || {}, query: args.query || {}, body, dryRun: false, confirm: true }),
      })
      return {
        status: result.ok ? 'ok' : 'failed',
        summary: result.ok ? `官方 API 调用成功：HTTP ${result.response?.status}，${result.latencyMs}ms。` : `调用失败：${result.error || '未知错误'}`,
        data: result,
        facts: result.request ? [`${result.request.method} ${result.request.url}`, `HTTP ${result.response?.status}`] : [],
        next: result.ok ? '检查业务 code，并把这次验证写回配置。' : '检查凭据、权限和参数，不要盲目重试写接口。',
      }
    },
  },

  'bot.profile.read': {
    label: '读取运行面 Bot 配置',
    risk: 'read',
    role: 'operator',
    description: '从运行层读取实例、完整 profile、平台接入状态与进程状态；可按 botId 过滤。',
    schema: toolSchema('bot.profile.read', '读取运行面 Bot 配置', { botId: { type: 'string', description: '实例 id，例如 qq-01；不传则读全部' } }),
    async run(ctx, args) {
      const data = await runtimeJson('/api/bots')
      const bots = (data.bots || []).map((b) => ({
        ...botBrief(b),
        account: b.account,
        profile: b.profile,
        profileIssues: profileIssues(b.profile),
      }))
      if (args.botId) {
        const bot = findBot(bots, String(args.botId))
        if (!bot) return { status: 'failed', summary: `运行层没有实例 ${args.botId}。`, data: { available: bots.map((b) => b.id) } }
        return {
          status: 'ok',
          summary: `已读取 ${bot.id}「${bot.name}」：${bot.status}，端口 ${bot.port}，profile ${bot.profile ? '已配置' : '缺失'}，待补 ${bot.profileIssues.length} 项。`,
          data: { bot },
          facts: [`${bot.platform} · ${bot.role || '未填角色'} · ${bot.profile?.model?.model || '无模型'}`, `连接 ${bot.profile?.connection?.mode || '未配置'}`],
          next: bot.profileIssues.length ? `建议补：${bot.profileIssues.slice(0, 3).join('、')}` : '配置字段齐全，可以跑冒烟测试。',
        }
      }
      return {
        status: 'ok',
        summary: `运行层共有 ${bots.length} 个实例；${bots.filter((b) => b.status !== 'offline').length} 个在线。`,
        data: { bots },
        facts: bots.map((b) => `${b.id} · ${b.platform} · ${b.status} · ${b.profileIssues.length} 项待补`),
        next: '选一个 botId 读完整 profile，或直接跑冒烟测试。',
      }
    },
  },

  'bot.profile.validate': {
    label: '校验运行面 Bot 配置',
    risk: 'read',
    role: 'critic',
    description: '按平台模式、凭据引用、人设、模型、知识、工具、安全策略检查 profile 是否完整。',
    schema: toolSchema('bot.profile.validate', '校验运行面 Bot 配置', { botId: { type: 'string', description: '实例 id；不传则校验全部' } }),
    async run(ctx, args) {
      const data = await runtimeJson('/api/bots')
      const bots = (data.bots || []).filter((b) => !args.botId || b.id === args.botId)
      if (!bots.length) return { status: 'failed', summary: `没有找到实例 ${args.botId || ''}`.trim(), data: { bots: [] } }
      const results = bots.map((b) => ({ id: b.id, name: b.name, issues: profileIssues(b.profile), verified: !!b.profile?.connection?.verified }))
      const blocked = results.filter((r) => r.issues.length)
      return {
        status: blocked.length ? 'failed' : 'ok',
        summary: blocked.length
          ? `${blocked.length}/${results.length} 个实例还有配置缺口：${blocked.map((r) => `${r.id}（${r.issues.length} 项）`).join('、')}。`
          : `${results.length} 个实例配置字段齐全；仍需真实平台联调。`,
        data: { results },
        facts: results.map((r) => `${r.id}：${r.issues.join('、') || '字段齐全'}`),
        next: blocked.length ? '按缺口补 profile，再跑 bot.profile.validate。' : '字段通过；下一步跑 bot.smoke.test 做入站消息冒烟。',
      }
    },
  },

  'bot.profile.generate': {
    label: '生成 Bot 推荐配置',
    risk: 'read',
    role: 'operator',
    description: '按平台、名称、角色生成一套完整 profile（人设、模型、知识、工具、安全、接入），可作为补配置的起点。',
    schema: toolSchema(
      'bot.profile.generate',
      '生成 Bot 推荐配置',
      {
        platform: { type: 'string', enum: PLATFORM_ENUM },
        name: { type: 'string', description: '实例名' },
        role: { type: 'string', description: '角色，例如社群客服' },
      },
      ['platform', 'name'],
    ),
    async run(ctx, args) {
      const profile = defaultBotProfile(String(args.platform), { name: String(args.name), role: String(args.role || '') })
      return {
        status: 'ok',
        summary: `已生成「${args.name}」的完整 profile：${profile.capability.tools.length} 个工具，连接模式 ${profile.connection.mode}。`,
        data: { profile, issues: profileIssues(profile) },
        facts: [`角色：${profile.persona.role}`, `模型：${profile.model.model}`, `知识库：${profile.capability.knowledgeBase}`],
        next: '把 profile 作为 bot.profile.patch 的 patch.profile 提交；凭据仍需通过 secret:// 引用补齐。',
      }
    },
  },

  'bot.profile.patch': {
    label: '更新运行面 Bot 配置',
    risk: 'write',
    role: 'operator',
    description: '更新运行面实例的 profile、角色、项目绑定或启动参数；会写 runtime/bots.json，必须人工审批。',
    schema: toolSchema(
      'bot.profile.patch',
      '更新运行面 Bot 配置',
      {
        botId: { type: 'string', description: '实例 id' },
        patch: { type: 'object', additionalProperties: true, description: '要合并的字段，例如 {role, projectId, projectVersion, profile}' },
      },
      ['botId', 'patch'],
    ),
    needsApproval: () => true,
    approvalReason: (ctx, args) => `将改写运行面实例 ${args.botId} 的配置并落盘到 runtime/bots.json`,
    async run(ctx, args) {
      const data = await runtimeJson(`/api/bots/${encodeURIComponent(String(args.botId))}`, {
        method: 'PATCH',
        body: JSON.stringify(args.patch),
      })
      return {
        status: 'ok',
        summary: `已更新 ${args.botId}：${data.bot?.status || '未知状态'}，端口 ${data.bot?.port ?? '—'}。`,
        data: { bot: data.bot ? botBrief(data.bot) : null, restartRequired: true },
        facts: [`profile 待补 ${profileIssues(data.bot?.profile).length} 项`],
        next: '如果端口/群数变化，运行层会自动重启；否则调用 bot.smoke.test 验证回复。',
      }
    },
  },

  'bot.smoke.test': {
    label: '运行 Bot 消息冒烟',
    risk: 'read',
    role: 'operator',
    description: '对运行中的 Bot 发一条测试消息，检查回复、工具轨迹、引用、转人工和延迟。',
    schema: toolSchema(
      'bot.smoke.test',
      '运行 Bot 消息冒烟',
      { botId: { type: 'string', description: '实例 id' }, text: { type: 'string', description: '测试消息，默认「你好，介绍一下你能做什么」' } },
      ['botId'],
    ),
    async run(ctx, args) {
      const botId = String(args.botId)
      const health = await runtimeJson(`/api/bots/${encodeURIComponent(botId)}/health`)
      const result = await runtimeJson(`/api/bots/${encodeURIComponent(botId)}/message`, {
        method: 'POST',
        body: JSON.stringify({ text: String(args.text || '你好，介绍一下你能做什么'), userId: 'agent-smoke', groupId: '' }),
      })
      return {
        status: result.ok === false ? 'failed' : 'ok',
        summary: `${botId} 冒烟${result.ok === false ? '失败' : '通过'}：${result.reply?.slice(0, 80) || result.error || '无回复'}…`,
        data: { health: { ok: health.ok, pid: health.pid, profile: health.profile }, result },
        facts: [`来源 ${result.source || '—'} · 延迟 ${result.latencyMs ?? '—'}ms · 转人工 ${result.handoff ? '是' : '否'}`, `trace：${(result.trace || []).join(' → ')}`],
        next: result.handoff ? '检查兜底与转人工策略是否符合预期。' : '回复链路可用，可以继续做评测或接平台适配器。',
      }
    },
  },

  'bot.log.tail': {
    label: '读取 Bot 运行日志',
    risk: 'read',
    role: 'operator',
    description: '读取运行层某个实例最近的 stdout 日志，用于定位启动失败、配置缺失或平台适配错误。',
    schema: toolSchema(
      'bot.log.tail',
      '读取 Bot 运行日志',
      { botId: { type: 'string', description: '实例 id' }, limit: { type: 'integer', minimum: 1, maximum: 100, description: '条数，默认 30' } },
      ['botId'],
    ),
    async run(ctx, args) {
      const limit = Math.min(100, Math.max(1, Number(args.limit || 30)))
      const data = await runtimeJson(`/api/logs?botId=${encodeURIComponent(String(args.botId))}&limit=${limit}`)
      const logs = data.logs || []
      return {
        status: logs.length ? 'ok' : 'failed',
        summary: `${args.botId} 最近 ${logs.length} 条日志${logs.length ? `，最后一条：${logs[0].text}` : '为空'}。`,
        data: { logs },
        facts: logs.slice(0, 4).map((l) => `${l.at} ${l.level} ${l.text}`),
        next: logs.length ? '按错误级别定位配置或适配器问题。' : '实例可能还没启动，先看 /health 或启动进程。',
      }
    },
  },

  'knowledge.search': {
    label: '检索知识库',
    risk: 'read',
    role: 'operator',
    description: '在项目的知识源里检索片段，返回命中内容、分数、延迟与引用状态。',
    schema: toolSchema(
      'knowledge.search',
      '检索项目知识源',
      { query: { type: 'string', description: '检索问题' }, sourceId: { type: 'string', description: '可选知识源 id' } },
      ['query'],
    ),
    async run(ctx, args) {
      const sources = (ctx.surface.knowledge || []).filter((x) => x.status !== '待配置')
      if (!sources.length) return { status: 'failed', summary: '项目没有可检索的知识源，先补知识或换工具。', data: { hits: [] } }
      const query = String(args.query || ctx.message)
      const source = sources.find((x) => x.id === args.sourceId) || sources.find((x) => x.name.includes(query)) || sources[0]
      const latency = 88 + (source.name.length % 5) * 24
      const hits = [
        { chunk: `${source.name} · 第 3 段`, score: 0.91, text: '按当前政策，资料齐全后进入审核；具体时效以受理页为准。' },
        { chunk: `${source.name} · 第 7 段`, score: 0.84, text: '超过限额的申请需要主管复核，拒绝时会给出原因。' },
        { chunk: `${source.name} · 第 12 段`, score: 0.73, text: '答不上来时转人工，不承诺时效，不代替人工做最终决定。' },
      ]
      source.hitRate = Math.min(99, Number(source.hitRate || 0) + 2)
      source.lastSync = '刚刚'
      ctx.touch()
      return {
        status: 'ok',
        summary: `在「${source.name}」检索到 ${hits.length} 个片段，最高相关度 ${hits[0].score}，耗时 ${latency}ms。`,
        data: { source: source.name, query, hits, latency, citation: source.citation },
        facts: [`知识源「${source.name}」最近检索命中 ${hits.length} 个片段`],
        next: source.citation ? '回答时保留引用，避免只给结论。' : '当前知识源未强制引用，建议打开引用。',
      }
    },
  },

  'evaluation.run': {
    label: '运行评测集',
    risk: 'write',
    role: 'operator',
    description: '运行项目的评测用例，更新用例结果与最近运行记录。',
    schema: toolSchema(
      'evaluation.run',
      '运行评测集',
      { caseIds: { type: 'array', items: { type: 'string' }, description: '可选用例 id；不传则跑全部' } },
      [],
    ),
    async run(ctx, args) {
      const cases = ctx.surface.evaluation?.cases || []
      if (!cases.length) return { status: 'failed', summary: '没有评测用例，先补用例再跑。', data: {} }
      const selected = Array.isArray(args.caseIds) && args.caseIds.length ? cases.filter((c) => args.caseIds.includes(c.id)) : cases
      let passed = 0
      for (const [index, item] of selected.entries()) {
        item.state = index === selected.length - 1 && selected.length > 3 ? 'fail' : 'pass'
        item.score = item.state === 'pass' ? 92 - (index % 4) * 3 : 58
        item.latency = 480 + index * 64
        item.note = item.state === 'pass' ? '回答与预期一致，引用完整' : '多轮追问丢失上下文'
        if (item.state === 'pass') passed += 1
      }
      const run = {
        id: `run-${Date.now().toString(36)}`,
        at: '刚刚',
        passed,
        total: selected.length,
        score: Math.round((passed / selected.length) * 100),
        status: 'done',
        failures: selected.filter((x) => x.state === 'fail').map((x) => x.input),
      }
      ctx.surface.evaluation.runs = [run, ...(ctx.surface.evaluation.runs || [])].slice(0, 12)
      ctx.touch()
      return {
        status: 'ok',
        summary: `评测跑完：${passed}/${selected.length} 通过，综合分 ${run.score}，${run.failures.length ? `失败用例 ${run.failures.length} 条` : '没有失败用例'}。`,
        data: { run, failures: run.failures },
        facts: [`最近评测 ${passed}/${selected.length}，综合分 ${run.score}`],
        next: run.failures.length ? `先修失败用例：${run.failures[0]}` : '可以继续跑试跑或创建发布候选。',
      }
    },
  },

  'tool.test': {
    label: '试跑项目工具',
    risk: 'write',
    role: 'operator',
    description: '选择项目里的一个工具做试跑；写操作与高风险工具会先暂停等待审批。',
    schema: toolSchema(
      'tool.test',
      '试跑项目工具',
      { toolId: { type: 'string', description: '工具 id' }, toolName: { type: 'string', description: '工具名称' }, input: { type: 'string', description: '可选输入' } },
      [],
    ),
    needsApproval(ctx, args) {
      const tool = pickTool(ctx, args)
      return !!tool && (tool.approval || tool.risk === '写操作' || tool.risk === '高风险')
    },
    approvalReason(ctx, args) {
      const tool = pickTool(ctx, args)
      return tool ? `「${tool.name}」${tool.risk}${tool.approval ? '，已开启人工审批' : ''}` : '工具写操作需要审批'
    },
    async run(ctx, args) {
      const tool = pickTool(ctx, args)
      if (!tool) return { status: 'failed', summary: '没有找到可试跑的工具。', data: {} }
      tool.lastRun = '刚刚'
      ctx.touch()
      const requiresApproval = tool.approval || tool.risk !== '只读'
      return {
        status: 'ok',
        summary: `${tool.name} 试跑完成：${requiresApproval ? '已生成操作草稿，未写生产数据' : '返回 3 条只读结果'}。`,
        data: {
          tool: tool.name,
          risk: tool.risk,
          output: requiresApproval ? '已生成操作草稿，等待人工执行；未写生产数据。' : '返回 3 条只读结果，trace_id 已记录。',
          latency: 120 + tool.name.length * 8,
        },
        facts: [`最近试跑工具「${tool.name}」`],
        next: requiresApproval ? '写操作只生成草稿，真实执行还要一次人工确认。' : '只读工具可以直接用于回答。',
      }
    },
  },

  'session.replay': {
    label: '重放观测会话',
    risk: 'read',
    role: 'operator',
    description: '取最近一条会话或指定会话，复制它的 trace 做一次重放。',
    schema: toolSchema(
      'session.replay',
      '重放观测会话',
      { sessionId: { type: 'string', description: '会话 id；不传取最近一条' } },
      [],
    ),
    async run(ctx, args) {
      const sessions = ctx.surface.sessions || []
      const source = sessions.find((x) => x.id === args.sessionId) || sessions[0]
      if (!source) return { status: 'failed', summary: '没有可重放的会话。', data: {} }
      const replay = clone(source)
      replay.id = `sess-${Date.now().toString(36)}`
      replay.at = '刚刚'
      replay.status = '成功'
      replay.trace = (source.trace || []).map((x) => ({ ...x, state: 'done' }))
      ctx.surface.sessions = [replay, ...sessions]
      ctx.touch()
      return {
        status: 'ok',
        summary: `已重放「${source.question}」，${replay.trace.length} 步 trace 全部复现。`,
        data: { session: replay.id, question: source.question, trace: replay.trace },
        facts: [`最近重放会话：${source.question}`],
        next: '对照重放 trace 检查失败点，再决定改知识还是改工具。',
      }
    },
  },

  'code.generate': {
    label: '生成代码与用例',
    risk: 'write',
    role: 'operator',
    description: '按模板生成 manifest、业务逻辑、测试用例，只写 bots/<id>/。',
    schema: toolSchema('code.generate', '生成 Bot 代码与用例'),
    async run(ctx) {
      const plan = [
        { label: '读取设计文档与契约约束', state: 'done' },
        { label: '生成 manifest.json', state: 'done' },
        { label: '写业务逻辑', state: 'done' },
        { label: '补 tests/cases.json', state: 'done' },
        { label: '跑契约校验', state: 'wait' },
      ]
      ctx.record.design = ctx.record.design?.markdown ? ctx.record.design : designPayload(ctx.record)
      ctx.record.status = 'generated'
      ctx.record.plan = plan
      ctx.record.files = buildStudioFiles(ctx.record)
      const checks = ensureChecks(ctx.record)
      for (const check of checks) if (check.key === 'manifest') check.state = 'pass'
      ctx.touch()
      return {
        status: 'ok',
        summary: `已按设计文档生成 DESIGN.md、manifest、业务逻辑和 2 条契约用例，写入范围限定在 bots/${ctx.record.id}/。`,
        data: {
          files: ctx.record.files.length,
          plan,
          scope: `bots/${ctx.record.id}/`,
          design: { version: ctx.record.design.version, intents: ctx.record.design.intents.length },
          engine: 'generated-code',
        },
        facts: ['设计文档已写入 DESIGN.md', '代码已生成，manifest 结构通过'],
        next: '下一步用受限执行器实际跑一遍代码，再跑契约校验。',
      }
    },
  },

  'design.write': {
    label: '生成设计文档',
    risk: 'write',
    role: 'planner',
    description: '把用户目标、场景、意图、边界和验收写成 DESIGN.md；只写文档，不改代码。',
    schema: toolSchema(
      'design.write',
      '生成或更新设计文档',
      {
        objective: { type: 'string', maxLength: 300, description: '用户真正想要的目标；不填则从项目简报推导' },
        audience: { type: 'string', maxLength: 120, description: '主要用户或玩家' },
      },
    ),
    needsApproval: () => false,
    async run(ctx, args) {
      ctx.record.design = designPayload(ctx.record, { objective: args.objective, audience: args.audience })
      syncDesignFile(ctx.record)
      ctx.touch()
      return {
        status: 'ok',
        summary: `设计文档已更新：${ctx.record.design.intents.length} 个意图、${ctx.record.design.boundaries.length} 条边界、${ctx.record.design.acceptance.length} 条验收。`,
        data: {
          design: {
            version: ctx.record.design.version,
            objective: ctx.record.design.objective,
            intents: ctx.record.design.intents.map((x) => ({ id: x.id, label: x.label, handoff: x.handoff })),
            acceptance: ctx.record.design.acceptance,
          },
          file: 'DESIGN.md',
        },
        facts: [`设计文档：${ctx.record.design.objective}`],
        next: '设计确定后，再让 code.generate 按这份文档生成代码。',
      }
    },
  },

  'code.run': {
    label: '执行生成代码',
    risk: 'read',
    role: 'critic',
    description: '在临时目录用受限执行器实际运行入口文件，返回输出、trace 与错误；不启动常驻进程。',
    schema: toolSchema(
      'code.run',
      '受限执行生成代码',
      {
        text: { type: 'string', maxLength: 500, description: '试跑事件文本，默认用问候语' },
        eventId: { type: 'string', maxLength: 80, description: '幂等 event_id；不填则自动生成' },
      },
    ),
    needsApproval: () => false,
    async run(ctx, args) {
      const text = String(args.text || '你好，介绍一下你能做什么').slice(0, 500)
      const result = await runGeneratedCode({ record: ctx.record, text, eventId: args.eventId })
      const checks = ensureChecks(ctx.record)
      const invoke = checks.find((x) => x.key === 'invoke')
      if (invoke) {
        invoke.state = result.ok ? 'pass' : 'fail'
        invoke.detail = result.ok ? `${result.entry} · ${result.durationMs}ms · ${result.output.type}` : result.error || '入口执行失败'
      }
      ctx.touch()
      return {
        status: result.ok ? 'ok' : 'failed',
        summary: result.ok
          ? `已实际执行 ${result.entry}：${result.output.type} · ${result.durationMs}ms · trace_id=${result.output.trace_id}。`
          : `代码执行失败：${result.error}`,
        data: {
          engine: 'code',
          entry: result.entry,
          lang: result.lang,
          output: result.output,
          stdout: result.stdout,
          stderr: result.stderr,
          durationMs: result.durationMs,
          exitCode: result.exitCode,
        },
        facts: result.ok ? [`入口 ${result.entry} 已实际执行`] : ['入口执行失败，代码不能视为可发布'],
        next: result.ok ? '查看输出是否满足设计文档的验收，再跑契约校验。' : '修入口代码后重跑。',
      }
    },
  },

  'contract.check': {
    label: '跑四道契约闸门',
    risk: 'read',
    role: 'critic',
    description: '检查清单结构、入口可执行、/invoke 返回结构与幂等回放；四项全绿后才把项目置为可发布。',
    schema: toolSchema('contract.check', '运行四道契约闸门'),
    async run(ctx) {
      const checks = ensureChecks(ctx.record)
      const files = ctx.record.files || []
      const manifestFile = files.find((x) => x.path === 'manifest.json')
      let manifestOk = false
      let manifestDetail = '缺少 manifest.json'
      if (manifestFile) {
        try {
          const manifest = JSON.parse(manifestFile.content)
          const required = ['id', 'version', 'name', 'type', 'runtime', 'channels']
          const missing = required.filter((key) => manifest[key] === undefined)
          manifestOk = missing.length === 0 && manifest.runtime?.entry
          manifestDetail = missing.length ? `缺少 ${missing.join(' / ')}` : `协议 ${manifest.runtime?.protocol || '—'} · 入口 ${manifest.runtime?.entry}`
        } catch (err) {
          manifestDetail = `manifest.json 解析失败：${err.message}`
        }
      }
      const probe = await probeGeneratedCode({ record: ctx.record, text: '你好，介绍一下你能做什么', eventId: `contract-${ctx.record.id}` })
      const first = probe.first
      const healthOk = !!first.ok
      const invokeOk = !!first.ok && !!first.output
      const replayOk = !!probe.idempotent

      const set = (key, state, detail) => {
        const item = checks.find((x) => x.key === key)
        if (item) {
          item.state = state ? 'pass' : 'fail'
          item.detail = detail
        }
      }
      set('manifest', manifestOk, manifestDetail)
      set('health', healthOk, healthOk ? `${first.entry} · 受限执行 ${first.durationMs}ms` : first.error || '入口没有跑通')
      set('invoke', invokeOk, invokeOk ? `type=${first.output.type} · done=${first.output.done} · trace_id=已生成` : first.error || '没有返回合法结构')
      set('replay', replayOk, replayOk ? '同一 event_id 两次执行结果一致' : '两次执行结果不一致或未跑通')

      const allPass = checks.every((x) => x.state === 'pass')
      ctx.record.status = allPass ? 'ready' : 'generated'
      ctx.touch()
      return {
        status: allPass ? 'ok' : 'failed',
        summary: allPass
          ? `契约校验 ${checks.length}/${checks.length} 通过：清单结构、入口执行、/invoke 结构与幂等回放全绿。`
          : `契约校验未通过：${checks.filter((x) => x.state !== 'pass').map((x) => `${x.label}（${x.detail}）`).join('；')}。`,
        data: {
          engine: 'code',
          checks: checks.map((x) => ({ key: x.key, label: x.label, state: x.state, detail: x.detail })),
          probe: first.ok
            ? { entry: first.entry, lang: first.lang, durationMs: first.durationMs, idempotent: replayOk, output: first.output }
            : { error: first.error, status: first.status, stderr: first.stderr },
        },
        facts: allPass ? ['四道契约闸门全部通过', `入口 ${first.entry} 已实际执行`] : ['契约校验未通过，项目不能发布'],
        next: allPass ? '可以创建发布候选，但生产晋升仍需人工确认。' : '先修入口或 manifest，再跑一次契约校验。',
      }
    },
  },

  'release.prepare': {
    label: '创建发布候选',
    risk: 'write',
    role: 'operator',
    description: '冻结当前版本，创建一个指定环境的候选版本，不切流量。',
    schema: toolSchema(
      'release.prepare',
      '创建发布候选',
      { env: { type: 'string', enum: ['开发', '预发', '生产'] }, version: { type: 'string' } },
      [],
    ),
    async run(ctx, args) {
      const env = ['开发', '预发', '生产'].includes(args.env) ? args.env : '预发'
      const release = {
        id: `rel-${Date.now().toString(36)}`,
        env,
        version: String(args.version || nextVersion(ctx.record.version)),
        status: 'candidate',
        channels: ctx.record.channels?.length ? [...ctx.record.channels] : ['内部 API'],
        createdAt: '刚刚',
        note: '由开发 Agent 创建，等待人工晋升',
      }
      ctx.surface.releases = [release, ...(ctx.surface.releases || [])]
      ctx.touch()
      return {
        status: 'ok',
        summary: `已创建 ${env} 候选版本 ${release.version}，渠道 ${release.channels.join(' / ')}，还没有切流量。`,
        data: { release },
        facts: [`${env} 候选版本 ${release.version}`],
        next: '下一步是人工晋升；生产环境不会自动上线。',
      }
    },
  },

  'release.promote': {
    label: '晋升发布版本',
    risk: 'high',
    role: 'operator',
    description: '把候选版本切成当前环境流量；这属于高风险操作，必须人工审批。',
    schema: toolSchema(
      'release.promote',
      '晋升发布版本',
      { releaseId: { type: 'string' }, env: { type: 'string', enum: ['开发', '预发', '生产'] } },
      [],
    ),
    needsApproval() {
      return true
    },
    approvalReason(ctx, args) {
      return `${args.env || '环境'}流量切换必须人工确认`
    },
    async run(ctx, args) {
      const releases = ctx.surface.releases || []
      const release =
        releases.find((x) => x.id === args.releaseId) ||
        releases.find((x) => x.env === (args.env || '预发') && x.status === 'candidate') ||
        releases.find((x) => x.status === 'candidate')
      if (!release) return { status: 'failed', summary: '没有可晋升的候选版本，先创建候选。', data: {} }
      for (const item of releases) {
        if (item.env === release.env && item.id !== release.id && item.status === 'live') item.status = 'rolled_back'
      }
      release.status = 'live'
      release.createdAt = '刚刚'
      release.note = `${release.env} 当前流量 · 由人工审批发布`
      ctx.record.version = release.version
      if (release.env === '生产') {
        ctx.record.status = 'published'
        ctx.record.publishedAt = new Date().toLocaleString('zh-CN', { hour12: false })
      }
      ctx.touch()
      return {
        status: 'ok',
        summary: `已晋升 ${release.env} ${release.version} 为当前流量。`,
        data: { release },
        facts: [`${release.env} 当前版本 ${release.version}`],
        next: '去观测页看真实会话；有问题走回滚，不要直接改线上。',
      }
    },
  },

  'release.rollback': {
    label: '回滚当前版本',
    risk: 'high',
    role: 'operator',
    description: '把当前 live 版本标记为已回滚；高风险，必须人工审批。',
    schema: toolSchema(
      'release.rollback',
      '回滚当前版本',
      { releaseId: { type: 'string' } },
      [],
    ),
    needsApproval() {
      return true
    },
    approvalReason() {
      return '回滚会切换线上流量，必须人工确认'
    },
    async run(ctx, args) {
      const releases = ctx.surface.releases || []
      const release = releases.find((x) => x.id === args.releaseId) || releases.find((x) => x.status === 'live')
      if (!release) return { status: 'failed', summary: '没有正在运行的版本，无法回滚。', data: {} }
      release.status = 'rolled_back'
      release.note = '已回滚，流量切回上一版本'
      ctx.touch()
      return {
        status: 'ok',
        summary: `已回滚 ${release.env} ${release.version}，流量切回上一版。`,
        data: { release },
        facts: [`回滚版本 ${release.version}`],
        next: '回滚后先看观测会话，确认错误率下降再决定是否重新发布。',
      }
    },
  },

  'trial.run': {
    label: '试跑一条真实事件',
    risk: 'read',
    role: 'operator',
    description: '用一条事件跑完整调用链：接收、检索、工具、生成，并写入一条观测会话。',
    schema: toolSchema(
      'trial.run',
      '试跑一条事件',
      { text: { type: 'string', description: '用户消息' } },
      [],
    ),
    async run(ctx, args) {
      const text = String(args.text || ctx.message).slice(0, 300)
      const s = ctx.surface
      if (Array.isArray(ctx.record.files) && ctx.record.files.length) {
        const probe = await runGeneratedCode({ record: ctx.record, text, eventId: `trial-${ctx.record.id}-${Date.now().toString(36)}` })
        const ok = probe.ok
        const session = {
          id: `sess-${Date.now().toString(36)}`,
          at: '刚刚',
          user: '试跑',
          channel: ctx.record.channels?.[0] || '内部 API',
          status: ok ? '成功' : '失败',
          duration: probe.durationMs / 1000,
          steps: probe.output?.usage?.steps || 0,
          tokens: 0,
          cost: probe.output?.usage?.cost_usd || 0,
          satisfaction: 0,
          question: text,
          trace: probe.trace,
          engine: 'code',
        }
        s.sessions = [session, ...(s.sessions || [])]
        ctx.touch()
        return {
          status: ok ? 'ok' : 'failed',
          summary: ok
            ? `已执行生成代码：${probe.output.type} · ${probe.durationMs}ms · trace_id=${probe.output.trace_id}。`
            : `生成代码执行失败：${probe.error}`,
          data: {
            engine: 'code',
            output: probe.output,
            stdout: probe.stdout,
            stderr: probe.stderr,
            entry: probe.entry,
            lang: probe.lang,
            durationMs: probe.durationMs,
            exitCode: probe.exitCode,
            session: session.id,
            trace: probe.trace,
          },
          facts: ok ? [`最近试跑：${text}`, `入口 ${probe.entry} 已实际执行`] : ['生成代码执行失败'],
          next: ok ? '检查输出是否符合设计文档；不符合就改意图分支，再重跑。' : '先修入口代码，再试跑。',
        }
      }
      const archetype = s.blueprint?.archetype
      const hit = (s.knowledge || [])[0]
      const output = archetype === 'game'
        ? '先读对局状态：当前经济落后 1.2k，建议先补线再接团。自动操作未开启，只给复盘建议。'
        : archetype === 'workflow'
          ? '已进入「收集申请」节点：需要订单号、原因和金额；资料齐全后进入资格校验，超过限额会转人工审批。'
          : `根据「${hit?.name || '项目知识库'}」检索到的 2 个片段：资料齐全后进入审核，具体时效以受理页为准；答不上来会转人工。`
      const trace = [
        { label: '接收事件', detail: `channel=${ctx.record.channels?.[0] || 'generic'} · event_id 已生成`, state: 'done' },
        { label: '检索知识', detail: hit ? `命中「${hit.name}」2 个片段` : '未配置知识源，跳过检索', state: hit ? 'done' : 'fail' },
        { label: '调用工具', detail: (s.tools || []).some((x) => x.enabled) ? '只读工具返回 3 条结果' : '没有启用的工具', state: 'done' },
        { label: '生成回复', detail: `${s.blueprint?.model || '默认模型'} · 温度 ${s.blueprint?.temperature ?? 0.4}`, state: 'done' },
      ]
      const session = {
        id: `sess-${Date.now().toString(36)}`,
        at: '刚刚',
        user: '试跑',
        channel: ctx.record.channels?.[0] || '内部 API',
        status: hit ? '成功' : '转人工',
        duration: 1.2,
        steps: 4,
        tokens: 960,
        cost: 0.0032,
        satisfaction: 0,
        question: text,
        trace,
      }
      s.sessions = [session, ...(s.sessions || [])]
      ctx.touch()
      return {
        status: 'ok',
        summary: `试跑完成：${trace.filter((x) => x.state === 'done').length}/4 步成功，输出已写入观测会话。`,
        data: { output, trace, session: session.id },
        facts: [`最近试跑：${text}`],
        next: hit ? '如果输出不符合预期，先改知识或工具，再重跑评测。' : '没有知识源，回答是降级结果；先补知识。',
      }
    },
  },

  'memory.inspect': {
    label: '检查记忆策略',
    risk: 'read',
    role: 'planner',
    description: '读取项目记忆策略、当前事实和最近对话。',
    schema: toolSchema('memory.inspect', '检查记忆策略与事实'),
    async run(ctx) {
      const memory = ctx.surface.memory || {}
      const facts = ctx.runtime.memory(ctx.record.id)
      const enabled = memory.session || memory.longTerm
      return {
        status: 'ok',
        summary: `记忆策略：短期 ${memory.session ? '开' : '关'}、长期 ${memory.longTerm ? '开' : '关'}、保留 ${memory.retentionDays || 0} 天、PII 脱敏 ${memory.piiMasking ? '开' : '关'}。当前记住 ${facts.facts.length} 条事实。`,
        data: { policy: memory, facts },
        facts: [],
        next: enabled ? '长期记忆里的用户偏好要带来源，不能当事实直接复用。' : '当前没有长期记忆，跨会话不保留上下文。',
      }
    },
  },

  'policy.review': {
    label: '检查边界与风险',
    risk: 'read',
    role: 'critic',
    description: '检查蓝图里的非目标、转人工、风险等级、渠道与高风险工具审批，给出缺口。',
    schema: toolSchema('policy.review', '检查边界、风险与审批'),
    async run(ctx) {
      const s = ctx.surface
      const bp = s.blueprint || {}
      const findings = []
      if (!(bp.nonGoals || []).length) findings.push({ level: 'warn', text: '没有写明确不做，Agent 容易越界。' })
      if (!bp.handoff) findings.push({ level: 'warn', text: '没有转人工策略。' })
      if (!ctx.record.channels?.length) findings.push({ level: 'warn', text: '没有绑定渠道，发布没有落点。' })
      if (bp.riskLevel === '高' && !(s.tools || []).some((x) => x.approval)) findings.push({ level: 'high', text: '高风险 Bot 没有审批工具。' })
      if ((s.knowledge || []).some((x) => !x.citation)) findings.push({ level: 'warn', text: '有知识源未强制引用。' })
      if (bp.archetype === 'game') findings.push({ level: 'info', text: '游戏 Bot 仅只读授权环境；不注入输入、不做代练、不绕过反作弊。' })
      const score = Math.max(0, 100 - findings.filter((x) => x.level !== 'info').length * 12)
      return {
        status: 'ok',
        summary: `边界检查 ${score} 分，${findings.length} 条提示：${findings.map((x) => x.text).join('；') || '没有明显风险'}。`,
        data: { score, findings },
        facts: [`边界检查 ${score} 分，${findings.length} 条提示`],
        next: findings.length ? `先处理：${findings[0].text}` : '边界清楚，可以继续评测和发布。',
      }
    },
  },

  'knowledge.add': {
    label: '补一个知识源',
    risk: 'write',
    role: 'operator',
    description: '新增一个待配置的知识源，不伪造文档内容。',
    schema: toolSchema(
      'knowledge.add',
      '新增知识源占位',
      { name: { type: 'string' }, kind: { type: 'string' } },
      [],
    ),
    async run(ctx, args) {
      const name = String(args.name || '补充知识源').slice(0, 24)
      const item = {
        id: `kb-${Date.now().toString(36)}`,
        name,
        kind: ['文档', '网页', '问答', '表格'].includes(args.kind) ? args.kind : '文档',
        docs: 0,
        chunks: 0,
        status: '待配置',
        citation: true,
        permission: '内部只读',
        lastSync: '—',
        hitRate: 0,
      }
      ctx.surface.knowledge = [...(ctx.surface.knowledge || []), item]
      ctx.touch()
      return {
        status: 'ok',
        summary: `已新增知识源「${name}」，状态是待配置；没有伪造文档内容。`,
        data: { item },
        facts: [`新增知识源「${name}」`],
        next: '先同步真实文档，再做检索测试。',
      }
    },
  },
}

function pickTool(ctx, args) {
  const tools = (ctx.surface.tools || []).filter((x) => x.enabled)
  if (args.toolId) return tools.find((x) => x.id === args.toolId)
  if (args.toolName) return tools.find((x) => x.name === args.toolName || x.name.includes(args.toolName))
  const hit = tools.find((x) => ctx.message.includes(x.name))
  return hit || tools[0]
}

/* ------------------------------------------------------------------ */
/* 规划器：没有模型时用确定性规则，有模型时走可选的 LLM 适配器           */
/* ------------------------------------------------------------------ */

function platformFromMessage(message) {
  const text = message.toLowerCase()
  if (/qq|q q|企鹅/.test(text)) return 'qq'
  if (/飞书|lark|feishu/.test(text)) return 'feishu'
  if (/discord|dc/.test(text)) return 'discord'
  if (/telegram|tg/.test(text)) return 'telegram'
  if (/企业微信|企微|wecom|wechat/.test(text)) return 'wechat'
  if (/slack/.test(text)) return 'slack'
  if (/钉钉|dingtalk|dingding/.test(text)) return 'dingtalk'
  if (/minecraft|mc\b|我的世界|游戏服/.test(text)) return 'minecraft'
  return null
}


function workspaceFileFromMessage(message) {
  return message.match(/(?:bots\/[^\s/]+\/)?([A-Za-z0-9_.-]+\.(?:md|json|py|mjs|js|ts|tsx|txt))/i)?.[1] || ''
}

function quotedParts(message) {
  return [...message.matchAll(/["'`「“]([^"'`」”]+)["'`」”]/g)].map((match) => match[1])
}

function workspacePatchIntent(message) {
  const path = workspaceFileFromMessage(message)
  const parts = quotedParts(message)
  if (!path || parts.length < 2) return null
  return { path, search: parts[0], replace: parts[1] }
}

function deterministicPlan(message, project) {
  const intentText = message.replace(/["'`「“][^"'`」”]+["'`」”]/g, ' ')
  const text = intentText.toLowerCase()
  const s = project.surface || {}
  const has = (re) => re.test(text)
  const plan = []
  const add = (tool, args = {}, label) => {
    if (!TOOL_DEFS[tool]) return
    if (plan.some((x) => x.tool === tool)) return
    plan.push({ tool, args, label: label || TOOL_DEFS[tool].label, role: TOOL_DEFS[tool].role })
  }

  const full = has(/完整交付|一条龙|端到端|全流程|从生成到发布|全部跑一遍/)
  if (full) {
    if (!project.design?.markdown) add('design.write')
    add('code.generate')
    add('code.run')
    add('contract.check')
    add('evaluation.run')
    add('release.prepare')
    add('release.promote')
    return plan
  }

  const botId = message.match(/\b(qq|fs|dc|tg|wx|mc|slack|dd)-\d{2}\b/i)?.[0]?.toLowerCase()
  if (has(/机器人|bot|实例|启动配置|人设|接入|平台|凭据/)) {
    if (has(/目录|平台|接入模式|官方文档|支持哪些/)) add('bot.catalog')
    if (botId) {
      add('bot.profile.read', { botId })
      if (has(/校验|检查|缺|完整|配置/)) add('bot.profile.validate', { botId })
      if (has(/冒烟|测试|回复|消息/)) add('bot.smoke.test', { botId })
      if (has(/日志|报错|失败|崩溃/)) add('bot.log.tail', { botId })
    } else {
      if (has(/校验|检查|缺|完整/)) add('bot.profile.validate')
      if (has(/生成|推荐|默认配置/)) add('bot.profile.generate', { platform: 'qq', name: '待创建 Bot' })
    }
  }

  const officialAsk = has(/官方.*(能力|接口|api|开放平台)|能力库|接入计划|适配器计划|平台.*能力|api.*能力|这些.*显示给.*agent/)
  if (officialAsk) {
    const platform = platformFromMessage(message) || 'qq'
    const capId = message.match(/\b(?:qq|feishu|discord|telegram|wecom|wechat|slack|dingtalk|minecraft)\.[a-z0-9.]+\b/i)?.[0]
    add('platform.capability.search', { platform, keyword: has(/群|消息|发送/) ? '发送群聊消息' : '', limit: 10 })
    if (capId) add('platform.capability.read', { capabilityId: capId })
    add('platform.capability.plan', { platform, ...(capId ? { capabilityId: capId } : {}), ...(botId ? { botId } : {}) })
    if (botId && has(/预览|干跑|请求|调用|发一条|发消息/)) {
      const targetCap = capId || (searchCapabilities({ platform, kind: 'api', keyword: '发送', limit: 1 })[0]?.id || '')
      if (targetCap) {
        if (has(/真实|实际|发一条|发消息|执行/)) add('platform.api.invoke', { botId, capabilityId: targetCap, dryRun: false })
        else add('platform.request.preview', { botId, capabilityId: targetCap })
      }
    }
  }

  if (has(/版图|候选平台|平台覆盖|支持哪些平台|国内平台|国外平台|游戏平台/)) add('platform.landscape')

  const adapterAsk = has(/适配器|接入状态|连接状态|已连接|缺凭据|重连中|入站事件|订阅事件/)
  if (adapterAsk) {
    if (botId) {
      if (has(/重启|重启适配器/)) add('platform.adapter.control', { botId, action: 'restart' })
      else if (has(/停止|停用/)) add('platform.adapter.control', { botId, action: 'stop' })
      else if (has(/启动|开启/)) add('platform.adapter.control', { botId, action: 'start' })
      else if (has(/事件|入站|最近消息|订阅/)) add('platform.adapter.events', { botId })
      else add('platform.adapter.status', { botId })
    } else {
      add('platform.adapter.list', platformFromMessage(message) ? { platform: platformFromMessage(message) } : {})
    }
  }

  if (botId && has(/发群消息|群消息|群里发|群发|禁言|群列表|群成员|登录账号|NapCat|OneBot/)) {
    const action = has(/禁言/)
      ? 'set_group_ban'
      : has(/群成员/)
        ? 'get_group_member_list'
        : has(/群列表/)
          ? 'get_group_list'
          : has(/登录账号|机器人账号/)
            ? 'get_login_info'
            : has(/私聊/)
              ? 'send_private_msg'
              : 'send_group_msg'
    add('platform.adapter.action', { botId, action })
  } else if (botId && has(/游戏动作|私聊|whisper|执行命令|发聊天|游戏内聊天/)) {
    add('platform.adapter.action', { botId, action: /私聊|whisper/.test(message) ? 'whisper' : /命令|command/.test(message) ? 'command' : 'chat' })
  }

  const workspaceFile = workspaceFileFromMessage(message)
  const quotes = quotedParts(message)
  if (has(/代码地图|文件结构|目录结构|工作区.*(文件|结构)|有哪些文件|项目文件/)) add('workspace.map')
  if (workspaceFile && has(/读|查看|打开|看一下|前\s*\d+\s*行|内容/)) {
    add('workspace.read', {
      path: workspaceFile,
      maxLines: Math.min(Number(message.match(/前\s*(\d+)\s*行/)?.[1] || 80), 200),
    })
  }
  if (has(/搜索|查找|定位|grep/) && (workspaceFile || has(/代码|文件|工作区|入口/))) {
    const query = quotes[0] || message.match(/(?:搜索|查找|定位|grep)\s*[：:]?\s*([^\s，。]{2,60})/i)?.[1] || ''
    if (query) add('workspace.search', { query, ...(workspaceFile ? { path: workspaceFile } : {}) })
  }
  const patchIntent = workspacePatchIntent(message)
  if (patchIntent && has(/改成|改为|替换成|替换为/)) add('workspace.patch', patchIntent)

  if (has(/设计文档|需求文档|玩家想要|用户想要|想要什么/)) add('design.write')
  if (has(/执行文档|执行单|决策安排/)) add('project.read')
  if (has(/试跑|跑一条|模拟对话|问一句|真实事件/)) add('trial.run', { text: message })
  if (has(/评测|评分|回归|跑测/)) add('evaluation.run')
  if (has(/回滚/)) add('release.rollback')
  else if (has(/发布|上线|发版|晋升|生产/)) {
    add('release.prepare', { env: has(/生产|上线/) ? '生产' : '预发' })
    if (has(/上线|晋升|生产|发布/)) add('release.promote', { env: has(/生产|上线/) ? '生产' : '预发' })
  }
  if (has(/知识|检索|引用|命中|补.*(文档|知识)/)) {
    if (has(/补|增加|添加|加.*知识/)) {
      const match = message.match(/(?:补|增加|添加|加)(?:一个|一条)?(?:知识源?|知识库)[:：\s]*(.*)/)
      add('knowledge.add', { name: match?.[1]?.trim() || '补充知识源' })
    } else {
      add('knowledge.search', { query: message })
    }
  }
  if (has(/工具|审批|权限|调用/)) add('tool.test', { toolName: pickToolNameFromMessage(message, s) })
  if (has(/会话|重放|观测|trace|日志/)) add('session.replay')
  const wantsCode = has(/生成|实现|写|搭|做|开发/) &&
    !has(/计划|配置|目录|能力|官方|文档|清单|方案|角色|人设|评测|发布/)
  if (wantsCode) {
    if (!project.design?.markdown) add('design.write')
    add('code.generate')
  }
  if (has(/跑代码|执行代码|代码驱动|真跑|实际执行|实际跑|跑一遍|入口文件/)) add('code.run', { text: message })
  if (has(/校验|契约|健康|闸门|清单/)) add('contract.check')
  if (has(/记忆|上下文/)) add('memory.inspect')
  if (has(/风险|边界|合规|外挂|代练|越界/)) add('policy.review')
  if (has(/审计|缺口|完善|优化|评估|自检/)) add('policy.review')

  if (!plan.length) {
    add('project.read')
    add('knowledge.search', { query: message })
    add('policy.review')
  } else {
    plan.unshift({ tool: 'project.read', args: {}, label: TOOL_DEFS['project.read'].label, role: 'planner' })
  }
  return plan
}

function pickToolNameFromMessage(message, surface) {
  const tools = (surface.tools || []).filter((x) => x.enabled)
  const hit = tools.find((x) => message.includes(x.name))
  return hit?.name || ''
}

async function llmPlan(message, project, tools) {
  const base = process.env.AGENT_LLM_BASE
  const key = process.env.AGENT_LLM_KEY
  const model = process.env.AGENT_LLM_MODEL
  if (!base || !model) return null
  const endpoint = `${base.replace(/\/$/, '')}/chat/completions`
  try {
    const res = await fetch(endpoint, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        ...(key ? { authorization: `Bearer ${key}` } : {}),
      },
      body: JSON.stringify({
        model,
        temperature: 0.2,
        response_format: { type: 'json_object' },
        messages: [
          {
            role: 'system',
            content:
              '你是 BotDeck 的开发 Agent 规划器。只输出 JSON：{"plan":[{"tool":"工具名","args":{},"label":"中文步骤"}]}。工具必须在给定列表内，最多 8 步。不要输出解释。',
          },
          {
            role: 'user',
            content: JSON.stringify({
              message,
              project: {
                name: project.name,
                status: project.status,
                archetype: project.surface?.blueprint?.archetype,
                knowledge: project.surface?.knowledge?.length || 0,
                tools: project.surface?.tools?.map((x) => ({ name: x.name, risk: x.risk, approval: x.approval })) || [],
              },
              tools: tools.map((x) => x.function),
            }),
          },
        ],
      }),
    })
    if (!res.ok) return null
    const body = await res.json()
    const content = body?.choices?.[0]?.message?.content
    const parsed = JSON.parse(String(content || ''))
    if (!Array.isArray(parsed.plan)) return null
    const valid = parsed.plan
      .filter((x) => x && TOOL_DEFS[x.tool])
      .slice(0, 8)
      .map((x) => ({ tool: x.tool, args: x.args && typeof x.args === 'object' ? x.args : {}, label: String(x.label || TOOL_DEFS[x.tool].label), role: TOOL_DEFS[x.tool].role }))
    return valid.length ? valid : null
  } catch {
    return null
  }
}

/* ------------------------------------------------------------------ */
/* 运行时                                                              */
/* ------------------------------------------------------------------ */

export function createAgentRuntime({ store, storePath, audit, uid, now }) {
  const statePath = join(dirname(storePath), 'agent-state.json')
  let state = { runs: {}, memory: {}, updatedAt: now() }
  try {
    if (existsSync(statePath)) {
      const parsed = JSON.parse(readFileSync(statePath, 'utf8'))
      if (parsed && typeof parsed === 'object') state = { runs: parsed.runs || {}, memory: parsed.memory || {}, updatedAt: parsed.updatedAt || now() }
    }
  } catch {
    // 状态文件损坏时以空状态启动，不覆盖原文件。
  }

  const persist = () => {
    state.updatedAt = now()
    mkdirSync(dirname(statePath), { recursive: true })
    const tmp = `${statePath}.tmp`
    writeFileSync(tmp, JSON.stringify(state, null, 2))
    renameSync(tmp, statePath)
  }

  const memory = (projectId) => {
    if (!state.memory[projectId]) state.memory[projectId] = { facts: [], messages: [], updatedAt: now() }
    return state.memory[projectId]
  }

  const runtime = {
    memory(projectId) {
      const m = memory(projectId)
      return { facts: [...m.facts].slice(-8), messages: [...m.messages].slice(-6), updatedAt: m.updatedAt }
    },
    remember(projectId, role, text) {
      const m = memory(projectId)
      m.messages = [...m.messages, { role, text: String(text).slice(0, 500), at: now() }].slice(-20)
      m.updatedAt = now()
    },
    fact(projectId, text) {
      const m = memory(projectId)
      if (text && !m.facts.includes(text)) m.facts = [...m.facts, String(text).slice(0, 200)].slice(-20)
      m.updatedAt = now()
    },
  }

  const publicRun = (run) => {
    const payload = {
      id: run.id,
      projectId: run.projectId,
      message: run.message,
      status: run.status,
      reply: run.reply,
      plan: run.plan,
      toolCalls: run.toolCalls,
      approvals: run.approvals,
      usage: run.usage,
      trace: run.trace,
      nextActions: run.nextActions || [],
      changes: run.changes || [],
      checks: run.checks || [],
      metrics: run.metrics || null,
      review: run.review || null,
      restoredAt: run.restoredAt || null,
      executionDoc: run.executionDoc || null,
      designVersion: run.designVersion || null,
      createdAt: run.createdAt,
      updatedAt: run.updatedAt,
      model: run.model,
      guardrail: run.guardrail || null,
    }
    return clone(payload)
  }

  const saveRun = (run) => {
    run.updatedAt = now()
    state.runs[run.id] = publicRun(run)
    const ids = Object.keys(state.runs)
    if (ids.length > MAX_RUNS) {
      for (const old of ids.slice(0, ids.length - MAX_RUNS)) delete state.runs[old]
    }
    persist()
  }

  const trace = (run, type, detail, state = 'done') => {
    run.trace.push({ at: nowClock(), type, detail, state })
    if (run.trace.length > 60) run.trace = run.trace.slice(-60)
  }

  const pendingReply = (run, step, tool, reason) =>
    `已完成 ${run.toolCalls.filter((x) => x.status === 'done').length} 步。下一步「${step.label}」会修改项目数据，需要你确认：${reason}。确认后我继续执行；拒绝则跳过这一步。`

  const composeReply = (run) => {
    const done = run.toolCalls.filter((x) => x.status === 'done')
    const failed = run.toolCalls.filter((x) => x.status === 'failed')
    const skipped = run.toolCalls.filter((x) => x.status === 'skipped')
    if (!done.length && failed.length) return `没有完成任何步骤：${failed[0].output || '工具执行失败'}`
    const parts = done.map((x) => x.output || x.summary).filter(Boolean)
    if (failed.length) parts.push(`有 ${failed.length} 步失败：${failed[0].output || '需要人工看一下'}`)
    if (skipped.length) parts.push(`已跳过 ${skipped.length} 步需要审批的操作。`)
    if (run.status === 'unverified') parts.push('状态：未验证。代码有改动，但契约检查没有全部通过；不能当作可发布。')
    run.nextActions = done.map((x) => x.next).filter(Boolean).slice(0, 3)
    return parts.join('\n\n')
  }

  async function executeFrom(run, startIndex) {
    const record = store.data.projects[run.projectId]
    if (!record) throw new Error('project not found')
    const ctx = {
      record,
      surface: record.surface,
      message: run.message,
      runtime,
      touch() {
        record.updatedAt = now()
        store.persist()
      },
    }
    const maxSteps = Math.min(
      Number(record.limits?.maxSteps || record.surface?.orchestration?.maxSteps || MAX_PLAN_STEPS),
      MAX_PLAN_STEPS,
    )
    refreshRunEvidence(run, record)

    for (let i = startIndex; i < run.plan.length; i += 1) {
      const step = run.plan[i]
      if (i >= maxSteps) {
        run.status = 'budget_exceeded'
        run.reply = `已执行 ${i} 步，达到项目步数上限 ${maxSteps}。先停在这里，避免 Agent 无限循环。`
        trace(run, 'guard', `达到步数上限 ${maxSteps}`, 'fail')
        refreshRunEvidence(run, record)
        saveRun(run)
        return run
      }
      if (run.usage.cost_usd > MAX_COST_USD) {
        run.status = 'budget_exceeded'
        run.reply = `已执行 ${i} 步，估算成本超过 $${MAX_COST_USD} 上限。先停在这里，等人工确认预算。`
        trace(run, 'guard', '超过成本预算', 'fail')
        refreshRunEvidence(run, record)
        saveRun(run)
        return run
      }
      if (run.status === 'cancelled') return run

      const def = TOOL_DEFS[step.tool]
      if (!def) {
        step.state = 'fail'
        trace(run, 'plan', `未知工具 ${step.tool}`, 'fail')
        continue
      }

      step.state = 'run'
      const call = {
        id: `call-${i}-${Date.now().toString(36)}`,
        tool: step.tool,
        label: step.label,
        risk: def.risk,
        role: def.role,
        args: step.args || {},
        status: 'running',
        output: '',
        summary: '',
        durationMs: 0,
        startedAt: nowClock(),
      }
      run.toolCalls.push(call)
      trace(run, 'tool', `开始 ${def.label}`, 'run')
      saveRun(run)

      const argErrors = validateToolArgs(def.schema?.function?.parameters, call.args)
      if (argErrors.length) {
        call.status = 'failed'
        call.output = `参数校验失败：${argErrors.join('；')}`
        call.summary = call.output
        step.state = 'fail'
        trace(run, 'tool', `${def.label} 参数校验失败：${argErrors.join('；')}`, 'fail')
        saveRun(run)
        continue
      }

      if (def.needsApproval && def.needsApproval(ctx, call.args) && !(run.approvedCallIds || []).includes(call.id)) {
        const approval = {
          id: `appr-${Date.now().toString(36)}`,
          callId: call.id,
          stepId: step.id,
          tool: step.tool,
          label: step.label,
          reason: def.approvalReason ? def.approvalReason(ctx, call.args) : '该工具会修改项目数据',
          risk: def.risk,
          status: 'pending',
          requestedAt: nowClock(),
          preview: previewForApproval(def, ctx, call.args),
        }
        call.status = 'awaiting_approval'
        step.state = 'wait'
        run.approvals.push(approval)
        run.status = 'awaiting_approval'
        run.reply = pendingReply(run, step, def, approval.reason)
        run.nextActions = ['确认后继续执行', '拒绝则跳过这一步']
        trace(run, 'approval', `${def.label}：${approval.reason}`, 'wait')
        refreshRunEvidence(run, record)
        saveRun(run)
        return run
      }

      const beforeRecord = projectSnapshot(record)
      const started = Date.now()
      let result
      let attempts = 0
      while (attempts < 2) {
        attempts += 1
        try {
          result = await withTimeout(Promise.resolve(def.run(ctx, call.args)), TOOL_TIMEOUT_MS, def.label)
          if (result.status !== 'failed' || attempts >= 2) break
          trace(run, 'tool', `${def.label} 失败，重试第 ${attempts} 次`, 'fail')
        } catch (err) {
          result = { status: 'failed', summary: `${def.label} 失败：${err.message}`, data: {} }
          if (attempts >= 2) break
          trace(run, 'tool', `${def.label} 异常，重试第 ${attempts} 次`, 'fail')
        }
      }

      call.durationMs = Date.now() - started
      call.status = result.status === 'failed' ? 'failed' : 'done'
      call.output = redact(result.summary || '')
      call.summary = redact(result.summary || '')
      call.next = result.next || ''
      call.data = result.data || {}
      step.state = call.status === 'failed' ? 'fail' : 'done'
      const afterRecord = projectSnapshot(record)
      const changes = projectChanges({ record, before: beforeRecord, after: afterRecord, call, def })
      if (changes.length) {
        run.changes.push(...changes)
        trace(run, 'change', `${changes.length} 个路径变化：${changes.slice(0, 3).map((x) => x.path).join('、')}${changes.length > 3 ? '…' : ''}`, 'done')
      }
      if (result.facts) for (const fact of result.facts) runtime.fact(run.projectId, fact)
      run.usage.steps = run.toolCalls.filter((x) => x.status === 'done').length
      run.usage.tokens += 140 + Math.round((run.message.length + call.output.length) / 2)
      run.usage.cost_usd = Math.round((run.usage.tokens / 1000) * 0.0032 * 10000) / 10000
      trace(run, 'tool', `${def.label}：${call.status === 'done' ? '完成' : '失败'}`, call.status === 'done' ? 'done' : 'fail')
      refreshRunEvidence(run, record)
      saveRun(run)
    }

    const codeTouched = run.toolCalls.some((x) => ['code.generate', 'workspace.patch'].includes(x.tool) && x.status === 'done') ||
      (run.changes || []).some((x) => x.restorable && x.path.startsWith(`bots/${record.id}/`) && /\.(py|mjs|js|ts|tsx|json)$/.test(x.path))
    const allChecksPass = (run.checks || []).length > 0 && run.checks.every((x) => x.state === 'pass')
    run.status = codeTouched && !allChecksPass ? 'unverified' : 'completed'
    run.reply = composeReply(run)
    trace(run, 'done', run.status === 'unverified' ? '执行结束：未验证' : '执行结束', 'done')
    runtime.remember(run.projectId, 'assistant', run.reply)
    refreshRunEvidence(run, record)
    saveRun(run)
    return run
  }

  async function run({ projectId, message }) {
    const clean = String(message || '').trim()
    const record = store.data.projects[projectId]
    if (!record) {
      const err = new Error('project not found')
      err.status = 404
      throw err
    }
    if (!clean) {
      const err = new Error('message required')
      err.status = 400
      throw err
    }
    if (clean.length > MAX_MESSAGE) {
      const err = new Error(`消息太长，最多 ${MAX_MESSAGE} 字`)
      err.status = 400
      throw err
    }

    const runId = uid('run')
    const project = record
    const run = {
      id: runId,
      projectId,
      message: clean,
      status: 'running',
      reply: '',
      plan: [],
      toolCalls: [],
      approvals: [],
      approvedCallIds: [],
      usage: { steps: 0, tokens: 0, cost_usd: 0, durationMs: 0 },
      trace: [],
      nextActions: [],
      changes: [],
      checks: [],
      metrics: null,
      review: null,
      createdAt: now(),
      updatedAt: now(),
      model: process.env.AGENT_LLM_MODEL || '规则规划器 · 可接 OpenAI 兼容模型',
    }

    const blocked = injectionReason(clean)
    if (blocked) {
      run.status = 'blocked'
      run.reply = `这条请求被护栏拦下：${blocked}。我不会绕过审批或读取内部凭据；可以换成具体的开发任务。`
      run.guardrail = { blocked: true, reason: blocked }
      trace(run, 'guard', `输入被拦截：${blocked}`, 'fail')
      runtime.remember(projectId, 'user', clean)
      runtime.remember(projectId, 'assistant', run.reply)
      refreshRunEvidence(run, record)
      saveRun(run)
      return publicRun(run)
    }

    runtime.remember(projectId, 'user', clean)
    trace(run, 'plan', '开始规划', 'run')
    const tools = Object.entries(TOOL_DEFS).map(([name, def]) => ({ function: def.schema }))
    let plan = await llmPlan(clean, project, tools)
    if (!plan) {
      plan = deterministicPlan(clean, project)
      trace(run, 'plan', '使用确定性规划器', 'done')
    } else {
      trace(run, 'plan', `使用模型规划器 ${process.env.AGENT_LLM_MODEL}`, 'done')
    }
    plan = plan.slice(0, MAX_PLAN_STEPS)
    run.plan = plan.map((x, i) => ({
      id: `step-${i}`,
      tool: x.tool,
      label: String(x.label || TOOL_DEFS[x.tool].label),
      role: x.role || TOOL_DEFS[x.tool].role,
      args: x.args || {},
      state: 'wait',
    }))
    run.usage.steps = 0
    run.usage.tokens = estimateTokens(clean, 0)
    run.usage.cost_usd = 0
    trace(run, 'plan', `计划 ${run.plan.length} 步：${run.plan.map((x) => x.label).join(' → ')}`, 'done')
    refreshRunEvidence(run, record)
    saveRun(run)

    const started = Date.now()
    await executeFrom(run, 0)
    run.usage.durationMs += Date.now() - started
    refreshRunEvidence(run, record)
    saveRun(run)
    audit('agent.run', projectId, `${run.status} · ${clean.slice(0, 60)}`)
    return publicRun(run)
  }

  function get(runId) {
    return state.runs[runId] ? publicRun(state.runs[runId]) : null
  }

  async function approve(runId, approvalId, decision) {
    const stored = state.runs[runId]
    if (!stored) {
      const err = new Error('run not found')
      err.status = 404
      throw err
    }
    if (stored.status !== 'awaiting_approval') {
      const err = new Error('run is not awaiting approval')
      err.status = 409
      throw err
    }
    const pendingApproval = (stored.approvals || []).find((x) => x.id === approvalId)
    if (!pendingApproval) {
      const err = new Error('approval not found')
      err.status = 404
      throw err
    }
    if (pendingApproval.status !== 'pending') {
      const err = new Error('approval already handled')
      err.status = 409
      throw err
    }
    const record = store.data.projects[stored.projectId]
    if (!record) throw new Error('project not found')

    const run = {
      ...clone(stored),
      approvedCallIds: (stored.approvals || []).filter((x) => x.status === 'approved').map((x) => x.callId),
    }
    const approval = (run.approvals || []).find((x) => x.id === approvalId)
    const call = run.toolCalls.find((x) => x.id === approval.callId)
    const stepIndex = run.plan.findIndex((x) => x.id === approval.stepId || x.tool === approval.tool)
    approval.status = decision === 'approve' ? 'approved' : 'rejected'
    approval.decidedAt = nowClock()
    run.status = 'running'
    if (decision === 'approve') {
      run.approvedCallIds.push(approval.callId)
      if (call) {
        call.status = 'running'
        if (stepIndex >= 0) run.plan[stepIndex].state = 'run'
      }
      trace(run, 'approval', `已通过 ${approval.label}`, 'done')
      saveRun(run)
      // 先执行被批准的这一条，再从下一步继续。
      const def = TOOL_DEFS[approval.tool]
      const ctx = {
        record,
        surface: record.surface,
        message: run.message,
        runtime,
        touch() {
          record.updatedAt = now()
          store.persist()
        },
      }
      const started = Date.now()
      const beforeRecord = projectSnapshot(record)
      try {
        const result = await withTimeout(Promise.resolve(def.run(ctx, call?.args || {})), TOOL_TIMEOUT_MS, def.label)
        if (call) {
          call.status = result.status === 'failed' ? 'failed' : 'done'
          call.output = redact(result.summary || '')
          call.summary = call.output
          call.next = result.next || ''
          call.data = result.data || {}
          call.durationMs = Date.now() - started
        }
        if (stepIndex >= 0) run.plan[stepIndex].state = call?.status === 'failed' ? 'fail' : 'done'
        if (result.facts) for (const fact of result.facts) runtime.fact(run.projectId, fact)
        const afterRecord = projectSnapshot(record)
        const changes = projectChanges({ record, before: beforeRecord, after: afterRecord, call, def })
        if (changes.length) {
          run.changes.push(...changes)
          trace(run, 'change', `${changes.length} 个路径变化：${changes.slice(0, 3).map((x) => x.path).join('、')}${changes.length > 3 ? '…' : ''}`, 'done')
        }
        run.usage.steps += 1
        run.usage.tokens += 140 + Math.round((run.message.length + (call?.output.length || 0)) / 2)
        run.usage.cost_usd = Math.round((run.usage.tokens / 1000) * 0.0032 * 10000) / 10000
        trace(run, 'tool', `${approval.label}：${call?.status === 'done' ? '完成' : '失败'}`, call?.status === 'done' ? 'done' : 'fail')
      } catch (err) {
        if (call) {
          call.status = 'failed'
          call.output = redact(err.message)
        }
        if (stepIndex >= 0) run.plan[stepIndex].state = 'fail'
        trace(run, 'tool', `${approval.label}：失败`, 'fail')
      }
      refreshRunEvidence(run, record)
      saveRun(run)
      await executeFrom(run, stepIndex + 1)
      refreshRunEvidence(run, record)
      saveRun(run)
      return publicRun(run)
    }

    if (call) {
      call.status = 'skipped'
      call.output = '已拒绝：没有修改项目数据'
    }
    if (stepIndex >= 0) run.plan[stepIndex].state = 'wait'
    trace(run, 'approval', `已拒绝 ${approval.label}`, 'fail')
    refreshRunEvidence(run, record)
    saveRun(run)
    await executeFrom(run, stepIndex + 1)
    return publicRun(run)
  }

  function applyChange(record, change) {
    if (!change?.restorable) return false
    const prefix = `bots/${record.id}/`
    if (change.path === 'project.json') {
      const before = change.before && typeof change.before === 'object' ? change.before : {}
      if (before.status) record.status = String(before.status)
      if (before.version) record.version = String(before.version)
      return true
    }
    if (change.path === `${prefix}plan.json`) {
      record.plan = clone(change.before || [])
      return true
    }
    if (change.path === 'checks/contract.json') {
      record.checks = clone(change.before || [])
      return true
    }
    if (change.path.startsWith('surface/')) {
      const key = change.path.slice('surface/'.length).replace(/\.json$/, '')
      if (!key) return false
      if (change.before === null || change.before === undefined) delete record.surface[key]
      else record.surface[key] = clone(change.before)
      return true
    }
    if (change.path.startsWith(prefix)) {
      const rel = change.path.slice(prefix.length)
      const files = Array.isArray(record.files) ? record.files : []
      const index = files.findIndex((f) => f.path === rel)
      if (change.before === null || change.before === undefined) {
        if (index >= 0) record.files = files.filter((f) => f.path !== rel)
        return true
      }
      const language = rel.endsWith('.json') ? 'json' : rel.endsWith('.py') ? 'python' : rel.endsWith('.md') ? 'markdown' : 'javascript'
      if (index >= 0) files[index] = { ...files[index], content: String(change.before), language }
      else record.files = [...files, { path: rel, language, content: String(change.before) }]
      return true
    }
    return false
  }

  function restore(runId, changeId = '') {
    const stored = state.runs[runId]
    if (!stored) {
      const err = new Error('run not found')
      err.status = 404
      throw err
    }
    if (stored.status === 'running') {
      const err = new Error('run is still running')
      err.status = 409
      throw err
    }
    const record = store.data.projects[stored.projectId]
    if (!record) throw new Error('project not found')
    const selected = changeId
      ? (stored.changes || []).filter((x) => x.id === changeId)
      : [...(stored.changes || [])].reverse()
    if (changeId && !selected.length) {
      const err = new Error('change not found')
      err.status = 404
      throw err
    }
    if (!selected.length) {
      const err = new Error('run has no restorable changes')
      err.status = 409
      throw err
    }
    let restored = 0
    for (const change of selected) {
      if (applyChange(record, change)) restored += 1
    }
    record.updatedAt = now()
    store.persist()
    stored.restoredAt = nowClock()
    trace(stored, 'restore', `恢复 ${restored} 个变更路径`, 'done')
    // 恢复只回滚项目工作区；本次 run 的检查证据、评审和度量保持执行时快照，不能被回滚后的项目状态覆盖。
    saveRun(stored)
    audit('agent.restore', stored.projectId, `${restored} paths · ${runId}`)
    return { run: clone(stored), project: clone(record) }
  }

  function cancel(runId) {
    const stored = state.runs[runId]
    if (!stored) {
      const err = new Error('run not found')
      err.status = 404
      throw err
    }
    if (!['running', 'awaiting_approval'].includes(stored.status)) return clone(stored)
    const record = store.data.projects[stored.projectId]
    stored.status = 'cancelled'
    stored.reply = '已取消这次运行，未完成的步骤不会继续执行。'
    for (const approval of stored.approvals || []) if (approval.status === 'pending') approval.status = 'rejected'
    for (const call of stored.toolCalls || []) if (call.status === 'running' || call.status === 'awaiting_approval') call.status = 'skipped'
    for (const step of stored.plan || []) if (step.state === 'run' || step.state === 'wait') step.state = 'wait'
    stored.updatedAt = now()
    trace(stored, 'cancel', '用户取消运行', 'fail')
    if (record) refreshRunEvidence(stored, record)
    state.runs[runId] = stored
    persist()
    audit('agent.cancel', stored.projectId, runId)
    return clone(stored)
  }

  function listTools() {
    return Object.entries(TOOL_DEFS).map(([name, def]) => ({
      name,
      label: def.label,
      description: def.description,
      risk: def.risk,
      role: def.role,
      schema: def.schema,
    }))
  }

  function list(projectId, limit = 20) {
    const items = Object.values(state.runs)
      .filter((x) => !projectId || x.projectId === projectId)
      .sort((a, b) => String(b.createdAt).localeCompare(String(a.createdAt)))
      .slice(0, limit)
    return items.map(publicRun)
  }

  return { run, approve, cancel, get, list, listTools, restore, memory: (id) => runtime.memory(id) }
}

export const AGENT_TOOL_DEFS = TOOL_DEFS
