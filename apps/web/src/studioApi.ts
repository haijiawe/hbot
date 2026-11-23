import type { AgentRun, AgentToolDefinition, BotManifest, BotSurface, EvalCase, EvalRun, KnowledgeSource, PluginCatalogItem, PluginRecord, PluginToolDefinition, Release, StudioCheck, StudioFile, StudioProject, ToolAction } from './types'

const BASE = ((import.meta.env.VITE_STUDIO_API as string | undefined) ?? 'http://127.0.0.1:8788').replace(/\/$/, '')
const runtimeBase = ((import.meta.env.VITE_RUNTIME_API as string | undefined) ?? 'http://127.0.0.1:8787').replace(/\/$/, '')
const RUNTIME_BASE = runtimeBase.endsWith('/api') ? runtimeBase : `${runtimeBase}/api`

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${BASE}${path}`, {
    headers: { 'content-type': 'application/json', ...(init?.headers || {}) },
    ...init,
  })
  const body = (await res.json().catch(() => null)) as { error?: string } | null
  if (!res.ok) throw new Error(body?.error || `${res.status} ${res.statusText}`)
  return body as T
}

export interface RemoteProject {
  id: string
  name: string
  brief: string
  success: string
  template: string
  status: string
  version: string
  channels: string[]
  updatedAt: string
  surface: BotSurface
  design?: StudioProject['design']
  files?: StudioFile[]
  checks?: StudioCheck[]
  plan?: StudioProject['plan']
  lang?: 'python' | 'node'
  owner?: string
  limits?: StudioProject['limits']
  policy?: StudioProject['policy']
}

export async function fetchStudioProjects() {
  return request<{ ok: true; projects: RemoteProject[] }>('/projects')
}

export async function fetchStudioProject(projectId: string) {
  return request<{ ok: true; project: RemoteProject }>(`/projects/${encodeURIComponent(projectId)}`)
}

export async function bootstrapStudioProjects(projects: StudioProject[]) {
  return request<{ ok: true; created: number; total: number }>('/bootstrap', {
    method: 'POST',
    body: JSON.stringify({
      projects: projects.map((p) => ({
        id: p.id,
        name: p.name,
        brief: p.brief,
        success: p.success,
        template: p.template,
        status: p.status,
        version: p.version,
        channels: p.channels,
        lang: p.lang,
        owner: p.owner,
        limits: p.limits,
        policy: p.policy,
        files: p.files,
        checks: p.checks,
        plan: p.plan,
        updatedAt: p.updatedAt,
        surface: p.surface,
        design: p.design,
      })),
    }),
  })
}

export async function saveStudioSurface(project: StudioProject) {
  return request<{ ok: true; project: RemoteProject }>(`/projects/${encodeURIComponent(project.id)}/surface`, {
    method: 'PUT',
    body: JSON.stringify({ surface: project.surface }),
  })
}

/** 把工坊项目的虚拟工作区（files / checks / plan）同步到后端，供 Agent 变更记录使用。 */
export async function syncStudioProject(project: StudioProject) {
  return request<{ ok: true; project: RemoteProject }>(`/projects/${encodeURIComponent(project.id)}`, {
    method: 'PATCH',
    body: JSON.stringify({
      name: project.name,
      brief: project.brief,
      success: project.success,
      status: project.status,
      version: project.version,
      channels: project.channels,
      lang: project.lang,
      owner: project.owner,
      limits: project.limits,
      policy: project.policy,
      files: project.files,
      checks: project.checks,
      plan: project.plan,
      surface: project.surface,
      design: project.design,
    }),
  })
}

export async function testKnowledge(projectId: string, sourceId: string, query: string) {
  return request<{
    ok: true
    result: { query: string; hits: { chunk: string; score: number; text: string }[]; latency: number; citation: boolean }
  }>(`/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(sourceId)}/test`, {
    method: 'POST',
    body: JSON.stringify({ query }),
  })
}

export async function testTool(projectId: string, toolId: string) {
  return request<{
    ok: true
    result: { tool: string; status: string; latency: number; output: string; requiresApproval: boolean }
  }>(`/projects/${encodeURIComponent(projectId)}/tools/${encodeURIComponent(toolId)}/test`, {
    method: 'POST',
    body: '{}',
  })
}

export async function runEvaluation(projectId: string, caseIds?: string[]) {
  return request<{ ok: true; run: EvalRun; cases: EvalCase[] }>(`/projects/${encodeURIComponent(projectId)}/evaluation/run`, {
    method: 'POST',
    body: JSON.stringify({ caseIds: caseIds ?? [] }),
  })
}

export async function createRelease(projectId: string, payload: { env: Release['env']; version: string; channels: string[] }) {
  return request<{ ok: true; release: Release }>(`/projects/${encodeURIComponent(projectId)}/releases`, {
    method: 'POST',
    body: JSON.stringify(payload),
  })
}

export async function promoteRelease(projectId: string, releaseId: string) {
  return request<{ ok: true; release: Release }>(`/projects/${encodeURIComponent(projectId)}/releases/${encodeURIComponent(releaseId)}/promote`, {
    method: 'POST',
    body: '{}',
  })
}

export async function rollbackRelease(projectId: string, releaseId: string) {
  return request<{ ok: true; release: Release }>(`/projects/${encodeURIComponent(projectId)}/releases/${encodeURIComponent(releaseId)}/rollback`, {
    method: 'POST',
    body: '{}',
  })
}

export async function replaySession(projectId: string, sessionId: string) {
  return request<{ ok: true; session: StudioProject['surface']['sessions'][number] }>(`/projects/${encodeURIComponent(projectId)}/sessions/${encodeURIComponent(sessionId)}/replay`, {
    method: 'POST',
    body: '{}',
  })
}

export async function addKnowledge(projectId: string, source: KnowledgeSource) {
  return request<{ ok: true; item: KnowledgeSource }>(`/projects/${encodeURIComponent(projectId)}/knowledge`, {
    method: 'POST',
    body: JSON.stringify(source),
  })
}

export async function addTool(projectId: string, tool: ToolAction) {
  return request<{ ok: true; item: ToolAction }>(`/projects/${encodeURIComponent(projectId)}/tools`, {
    method: 'POST',
    body: JSON.stringify(tool),
  })
}

export async function askStudioAgent(projectId: string, message: string) {
  return request<{ ok: true; reply: string; steps: { label: string; state: 'done' | 'run' | 'wait' }[]; run: AgentRun }>('/agent', {
    method: 'POST',
    body: JSON.stringify({ projectId, message }),
  })
}

export async function runStudioAgent(projectId: string, message: string) {
  return request<{ ok: true; run: AgentRun }>('/agent/runs', {
    method: 'POST',
    body: JSON.stringify({ projectId, message }),
  })
}

export async function approveStudioAgent(runId: string, approvalId: string, decision: 'approve' | 'reject') {
  return request<{ ok: true; run: AgentRun }>(`/agent/runs/${encodeURIComponent(runId)}/approve`, {
    method: 'POST',
    body: JSON.stringify({ approvalId, decision }),
  })
}

export async function cancelStudioAgent(runId: string) {
  return request<{ ok: true; run: AgentRun }>(`/agent/runs/${encodeURIComponent(runId)}/cancel`, {
    method: 'POST',
    body: '{}',
  })
}

export async function fetchAgentRuns(projectId: string, limit = 20) {
  return request<{ ok: true; runs: AgentRun[] }>(
    `/agent/runs?projectId=${encodeURIComponent(projectId)}&limit=${limit}`,
  )
}

export async function restoreAgentRun(runId: string, changeId = '') {
  return request<{ ok: true; run: AgentRun; project: RemoteProject }>(`/agent/runs/${encodeURIComponent(runId)}/restore`, {
    method: 'POST',
    body: JSON.stringify({ changeId }),
  })
}

async function runtimeRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${RUNTIME_BASE}${path}`, {
    headers: { 'content-type': 'application/json', ...(init?.headers || {}) },
    ...init,
  })
  const body = (await res.json().catch(() => null)) as { error?: string } | null
  if (!res.ok) throw new Error(body?.error || `${res.status} ${res.statusText}`)
  return body as T
}

export async function fetchPlugins(botId = '') {
  const query = botId ? `?botId=${encodeURIComponent(botId)}` : ''
  return runtimeRequest<{
    ok: true
    botId?: string
    plugins: PluginRecord[]
    catalog: PluginCatalogItem[]
    capabilities: Array<PluginToolDefinition & { provider: string; pluginVersion: string; approval: boolean }>
  }>(`/plugins${query}`)
}

export async function installPlugin(id: string, botId: string) {
  return runtimeRequest<{ ok: true; plugin: PluginRecord; warning?: string }>('/plugins/install', {
    method: 'POST',
    body: JSON.stringify({ id, botId, enable: true }),
  })
}

export async function setPluginEnabled(id: string, enabled: boolean, botId: string) {
  return runtimeRequest<{ ok: true; plugin: PluginRecord }>(`/plugins/${encodeURIComponent(id)}/${enabled ? 'enable' : 'disable'}`, {
    method: 'POST',
    body: JSON.stringify({ botId }),
  })
}

export async function fetchPluginConfig(pluginId: string, botId: string) {
  return runtimeRequest<{
    ok: true
    pluginId: string
    botId: string
    config: Record<string, unknown>
  }>(`/plugins/${encodeURIComponent(pluginId)}/config?botId=${encodeURIComponent(botId)}`)
}

export async function savePluginConfig(pluginId: string, botId: string, config: Record<string, unknown>) {
  return runtimeRequest<{
    ok: true
    plugin: PluginRecord
    restarted?: boolean
    warning?: string
  }>(`/plugins/${encodeURIComponent(pluginId)}/config`, {
    method: 'PUT',
    body: JSON.stringify({ botId, config }),
  })
}

export async function uninstallPlugin(pluginId: string, botId: string) {
  return runtimeRequest<{
    ok: true
    status: string
    plugin: PluginRecord
    warning?: string
  }>(`/plugins/${encodeURIComponent(pluginId)}/uninstall`, {
    method: 'POST',
    body: JSON.stringify({ botId }),
  })
}

export async function saveBotManifest(botId: string, manifest: BotManifest | null) {
  return runtimeRequest<{
    ok: true
    botId: string
    legacy: boolean
    manifest: BotManifest | null
    errors: string[]
    plugins: Array<{ id: string; available?: boolean; reason?: string }>
    capabilities: Array<{ id: string; available?: boolean; reason?: string }>
  }>(`/bots/${encodeURIComponent(botId)}/manifest`, {
    method: 'PUT',
    body: JSON.stringify({ manifest }),
  })
}

export type PluginLog = {
  id: string
  at: string
  level: string
  bot: string
  text: string
  pluginId?: string
}

export async function fetchPluginLogs(pluginId: string, botId: string, limit = 20) {
  const query = new URLSearchParams({ botId, pluginId, limit: String(limit) })
  return runtimeRequest<{ logs: PluginLog[] }>(`/logs?${query.toString()}`)
}

export async function invokePluginTool(
  pluginId: string,
  toolId: string,
  args: Record<string, unknown> = {},
  botId = '',
  approved = false,
) {
  const res = await fetch(`${RUNTIME_BASE}/plugins/${encodeURIComponent(pluginId)}/tools/${encodeURIComponent(toolId)}/invoke`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ args, botId, approved }),
  })
  const body = (await res.json().catch(() => null)) as {
    ok?: boolean
    status?: string
    result?: unknown
    error?: string
    requiresApproval?: boolean
    tool?: PluginToolDefinition
  } | null
  if (!res.ok && body?.status !== 'needs_approval') {
    throw new Error(body?.error || `${res.status} ${res.statusText}`)
  }
  return (body || { ok: false, status: 'invalid_response', error: '插件返回为空' }) as {
    ok: boolean
    status: string
    result?: unknown
    error?: string
    requiresApproval?: boolean
    tool?: PluginToolDefinition
  }
}

export async function fetchAgentTools() {
  return request<{
    ok: true
    tools: AgentToolDefinition[]
  }>('/agent/tools')
}

export async function trialProject(projectId: string, text: string) {
  return request<{
    ok: true
    result: {
      engine?: 'code' | 'simulation'
      output: string
      status: string
      trace: { label: string; detail: string; state: 'done' | 'fail' | 'wait' }[]
      usage: { steps: number; tokens: number; cost_usd: number }
      meta?: {
        entry?: string
        lang?: string
        durationMs?: number
        exitCode?: number
        stderr?: string
        result?: { type?: string; text?: string; trace_id?: string; handoff?: boolean } | null
      }
      at: string
    }
  }>(`/projects/${encodeURIComponent(projectId)}/trial`, {
    method: 'POST',
    body: JSON.stringify({ text }),
  })
}
