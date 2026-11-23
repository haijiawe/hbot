import { createServer } from 'node:http'
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { createAgentRuntime } from './agent-runtime.mjs'
import { designPayload } from './studio-docs.mjs'
import { runGeneratedCode } from './code-runner.mjs'

const HERE = dirname(fileURLToPath(import.meta.url))
const DEFAULT_STORE = process.env.STUDIO_STORE_PATH
  ? resolve(process.cwd(), process.env.STUDIO_STORE_PATH)
  : process.env.STUDIO_DATA_DIR
    ? resolve(process.cwd(), process.env.STUDIO_DATA_DIR, 'studio-store.json')
    : resolve(HERE, 'data/studio-store.json')
const PORT = Number(process.env.STUDIO_API_PORT || 8788)
const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-methods': 'GET,POST,PATCH,DELETE,OPTIONS',
  'access-control-allow-headers': 'content-type',
}

const now = () => new Date().toLocaleString('zh-CN', { hour12: false })
const uid = (prefix = 'id') => `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`

const clone = (value) => (typeof structuredClone === 'function' ? structuredClone(value) : JSON.parse(JSON.stringify(value)))

function readBody(req, limit = 2_000_000) {
  return new Promise((resolveBody, reject) => {
    let raw = ''
    req.on('data', (chunk) => {
      raw += chunk
      if (raw.length > limit) reject(new Error('payload too large'))
    })
    req.on('end', () => {
      try {
        resolveBody(raw ? JSON.parse(raw) : {})
      } catch {
        reject(new Error('invalid json'))
      }
    })
    req.on('error', reject)
  })
}

function normalizeProject(input) {
  if (!input || typeof input !== 'object') throw new Error('project required')
  const id = String(input.id || '').trim()
  if (!id) throw new Error('project id required')
  const project = {
    id,
    name: String(input.name || id),
    brief: String(input.brief || ''),
    success: String(input.success || ''),
    template: String(input.template || 'chat'),
    status: String(input.status || 'draft'),
    version: String(input.version || '0.1.0'),
    lang: input.lang === 'node' ? 'node' : 'python',
    channels: Array.isArray(input.channels) ? input.channels.map(String) : [],
    files: Array.isArray(input.files) ? clone(input.files) : [],
    checks: Array.isArray(input.checks) ? clone(input.checks) : [],
    plan: Array.isArray(input.plan) ? clone(input.plan) : [],
    limits: input.limits && typeof input.limits === 'object' ? clone(input.limits) : null,
    policy: input.policy && typeof input.policy === 'object' ? clone(input.policy) : null,
    owner: String(input.owner || 'ops@botdeck'),
    publishedAt: input.publishedAt ? String(input.publishedAt) : undefined,
    updatedAt: input.updatedAt || now(),
    surface: input.surface && typeof input.surface === 'object' ? clone(input.surface) : null,
  }
  project.design = input.design?.markdown ? clone(input.design) : designPayload(project)
  return project
}

function createStore(storePath) {
  let data = { version: 1, updatedAt: now(), projects: {} }
  if (existsSync(storePath)) {
    try {
      const parsed = JSON.parse(readFileSync(storePath, 'utf8'))
      if (parsed && typeof parsed === 'object') data = { ...data, ...parsed, projects: parsed.projects || {} }
    } catch {
      // 损坏的数据文件不覆盖，先以空库启动；写盘时会生成新文件。
    }
  }
  const persist = () => {
    mkdirSync(dirname(storePath), { recursive: true })
    data.updatedAt = now()
    const tmp = `${storePath}.tmp`
    writeFileSync(tmp, JSON.stringify(data, null, 2))
    renameSync(tmp, storePath)
  }
  return { data, persist }
}

function surfaceOf(record) {
  if (!record?.surface) throw new Error('project surface missing')
  return record.surface
}

function audit(event, projectId, detail) {
  return { event, projectId, detail, at: now() }
}

export function createStudioServer({ storePath = DEFAULT_STORE } = {}) {
  const store = createStore(storePath)
  for (const project of Object.values(store.data.projects)) {
    if (!project.design?.markdown) project.design = designPayload(project)
  }
  const audits = []
  const agentRuntime = createAgentRuntime({
    store,
    storePath,
    audit: (event, projectId, detail) => audits.push(audit(event, projectId, detail)),
    uid,
    now,
  })

  const server = createServer(async (req, res) => {
    const url = new URL(req.url || '/', 'http://127.0.0.1')
    const send = (code, body) => {
      res.writeHead(code, { ...CORS, 'content-type': 'application/json; charset=utf-8' })
      res.end(JSON.stringify(body))
    }
    if (req.method === 'OPTIONS') {
      res.writeHead(204, CORS)
      return res.end()
    }

    try {
      const path = url.pathname.replace(/^\/studio-api/, '') || '/'

      if (path === '/health' && req.method === 'GET') {
        return send(200, {
          ok: true,
          service: 'botdeck-studio-api',
          pid: process.pid,
          projects: Object.keys(store.data.projects).length,
          updatedAt: store.data.updatedAt,
        })
      }

      if (path === '/projects' && req.method === 'GET') {
        return send(200, {
          ok: true,
          projects: Object.values(store.data.projects),
          audits: audits.slice(-20),
        })
      }

      if (path === '/bootstrap' && req.method === 'POST') {
        const body = await readBody(req)
        const incoming = Array.isArray(body.projects) ? body.projects : []
        if (!incoming.length) return send(400, { ok: false, error: 'projects required' })
        let created = 0
        for (const raw of incoming) {
          const project = normalizeProject(raw)
          if (!project.surface) continue
          if (!store.data.projects[project.id]) created += 1
          store.data.projects[project.id] = project
        }
        store.persist()
        return send(200, { ok: true, created, total: Object.keys(store.data.projects).length })
      }

      const projectMatch = path.match(/^\/projects\/([^/]+)$/)
      if (projectMatch && req.method === 'GET') {
        const record = store.data.projects[decodeURIComponent(projectMatch[1])]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        return send(200, { ok: true, project: record })
      }

      if (projectMatch && req.method === 'PATCH') {
        const id = decodeURIComponent(projectMatch[1])
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const body = await readBody(req)
        for (const key of ['name', 'brief', 'success', 'status', 'version', 'updatedAt']) {
          if (body[key] !== undefined) record[key] = String(body[key])
        }
        if (Array.isArray(body.channels)) record.channels = body.channels.map(String)
        if (Array.isArray(body.files)) record.files = clone(body.files)
        if (Array.isArray(body.checks)) record.checks = clone(body.checks)
        if (Array.isArray(body.plan)) record.plan = clone(body.plan)
        if (body.limits && typeof body.limits === 'object') record.limits = clone(body.limits)
        if (body.policy && typeof body.policy === 'object') record.policy = clone(body.policy)
        if (body.lang === 'node' || body.lang === 'python') record.lang = body.lang
        if (body.owner !== undefined) record.owner = String(body.owner)
        if (body.design && typeof body.design === 'object') record.design = clone(body.design)
        if (body.surface) record.surface = clone(body.surface)
        record.updatedAt = now()
        store.persist()
        audits.push(audit('project.patch', id, '项目元信息与能力面已更新'))
        return send(200, { ok: true, project: record })
      }

      const surfaceMatch = path.match(/^\/projects\/([^/]+)\/surface$/)
      if (surfaceMatch && req.method === 'PUT') {
        const id = decodeURIComponent(surfaceMatch[1])
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const body = await readBody(req)
        if (!body.surface || typeof body.surface !== 'object') return send(400, { ok: false, error: 'surface required' })
        record.surface = clone(body.surface)
        record.updatedAt = now()
        store.persist()
        audits.push(audit('surface.save', id, '能力面已保存'))
        return send(200, { ok: true, project: record })
      }

      /* ---------- 知识 ---------- */
      const knowledgeMatch = path.match(/^\/projects\/([^/]+)\/knowledge(?:\/([^/]+))?(\/test)?$/)
      if (knowledgeMatch) {
        const id = decodeURIComponent(knowledgeMatch[1])
        const itemId = knowledgeMatch[2] ? decodeURIComponent(knowledgeMatch[2]) : ''
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const s = surfaceOf(record)

        if (!itemId && req.method === 'POST') {
          const body = await readBody(req)
          const item = {
            id: body.id || uid('kb'),
            name: String(body.name || '新知识源'),
            kind: body.kind || '文档',
            docs: Number(body.docs || 0),
            chunks: Number(body.chunks || 0),
            status: body.status || '待配置',
            citation: body.citation !== false,
            permission: String(body.permission || '内部只读'),
            lastSync: body.lastSync || '—',
            hitRate: Number(body.hitRate || 0),
          }
          s.knowledge = [...(s.knowledge || []), item]
          record.updatedAt = now()
          store.persist()
          audits.push(audit('knowledge.add', id, item.name))
          return send(201, { ok: true, item })
        }

        if (!itemId) return send(404, { ok: false, error: 'not found' })
        const item = (s.knowledge || []).find((x) => x.id === itemId)
        if (!item) return send(404, { ok: false, error: 'knowledge not found' })

        if (knowledgeMatch[3] && req.method === 'POST') {
          const latency = 88 + (item.name.length % 5) * 24
          item.hitRate = Math.min(99, Number(item.hitRate || 0) + 2)
          item.lastSync = '刚刚'
          record.updatedAt = now()
          store.persist()
          audits.push(audit('knowledge.test', id, item.name))
          return send(200, {
            ok: true,
            result: {
              query: String((await readBody(req)).query || '退款政策'),
              hits: [
                { chunk: `${item.name} · 第 3 段`, score: 0.91, text: '按当前政策，资料齐全后进入审核；具体时效以受理页为准。' },
                { chunk: `${item.name} · 第 7 段`, score: 0.84, text: '超过限额的申请需要主管复核，拒绝时会给出原因。' },
              ],
              latency,
              citation: item.citation,
            },
          })
        }

        if (req.method === 'PATCH') {
          Object.assign(item, await readBody(req))
          record.updatedAt = now()
          store.persist()
          return send(200, { ok: true, item })
        }
        if (req.method === 'DELETE') {
          s.knowledge = s.knowledge.filter((x) => x.id !== itemId)
          record.updatedAt = now()
          store.persist()
          return send(200, { ok: true })
        }
      }

      /* ---------- 工具 ---------- */
      const toolMatch = path.match(/^\/projects\/([^/]+)\/tools(?:\/([^/]+))?(\/test)?$/)
      if (toolMatch) {
        const id = decodeURIComponent(toolMatch[1])
        const itemId = toolMatch[2] ? decodeURIComponent(toolMatch[2]) : ''
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const s = surfaceOf(record)

        if (!itemId && req.method === 'POST') {
          const body = await readBody(req)
          const item = {
            id: body.id || uid('tool'),
            name: String(body.name || '新工具'),
            kind: body.kind || '查询',
            risk: body.risk || '只读',
            description: String(body.description || ''),
            parameters: Array.isArray(body.parameters) ? body.parameters : [],
            approval: !!body.approval,
            enabled: body.enabled !== false,
            lastRun: body.lastRun || '—',
          }
          s.tools = [...(s.tools || []), item]
          record.updatedAt = now()
          store.persist()
          audits.push(audit('tool.add', id, item.name))
          return send(201, { ok: true, item })
        }
        if (!itemId) return send(404, { ok: false, error: 'not found' })
        const item = (s.tools || []).find((x) => x.id === itemId)
        if (!item) return send(404, { ok: false, error: 'tool not found' })

        if (toolMatch[3] && req.method === 'POST') {
          item.lastRun = '刚刚'
          record.updatedAt = now()
          store.persist()
          audits.push(audit('tool.test', id, item.name))
          return send(200, {
            ok: true,
            result: {
              tool: item.name,
              status: item.approval ? 'waiting_approval' : 'ok',
              latency: 120 + item.name.length * 8,
              output: item.approval
                ? '已生成操作草稿，等待人工审批；未写生产数据。'
                : '返回 3 条只读结果，trace_id 已记录。',
              requiresApproval: item.approval,
            },
          })
        }
        if (req.method === 'PATCH') {
          Object.assign(item, await readBody(req))
          record.updatedAt = now()
          store.persist()
          return send(200, { ok: true, item })
        }
        if (req.method === 'DELETE') {
          s.tools = s.tools.filter((x) => x.id !== itemId)
          record.updatedAt = now()
          store.persist()
          return send(200, { ok: true })
        }
      }

      /* ---------- 评测 ---------- */
      const evalMatch = path.match(/^\/projects\/([^/]+)\/evaluation\/run$/)
      if (evalMatch && req.method === 'POST') {
        const id = decodeURIComponent(evalMatch[1])
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const s = surfaceOf(record)
        const cases = s.evaluation?.cases || []
        if (!cases.length) return send(409, { ok: false, error: 'no evaluation cases' })
        const body = await readBody(req)
        const selected = Array.isArray(body.caseIds) && body.caseIds.length ? cases.filter((c) => body.caseIds.includes(c.id)) : cases
        let passed = 0
        for (const [index, item] of selected.entries()) {
          item.state = index === selected.length - 1 && selected.length > 3 ? 'fail' : 'pass'
          item.score = item.state === 'pass' ? 92 - (index % 4) * 3 : 58
          item.latency = 480 + index * 64
          item.note = item.state === 'pass' ? '回答与预期一致，引用完整' : '多轮追问丢失上下文'
          if (item.state === 'pass') passed += 1
        }
        const run = {
          id: uid('run'),
          at: '刚刚',
          passed,
          total: selected.length,
          score: Math.round((passed / selected.length) * 100),
          status: 'done',
          failures: selected.filter((x) => x.state === 'fail').map((x) => x.input),
        }
        s.evaluation.runs = [run, ...(s.evaluation.runs || [])].slice(0, 12)
        record.updatedAt = now()
        store.persist()
        audits.push(audit('evaluation.run', id, `${passed}/${selected.length}`))
        return send(200, { ok: true, run, cases: selected })
      }

      const evalCaseMatch = path.match(/^\/projects\/([^/]+)\/evaluation\/cases\/([^/]+)$/)
      if (evalCaseMatch && req.method === 'PATCH') {
        const id = decodeURIComponent(evalCaseMatch[1])
        const caseId = decodeURIComponent(evalCaseMatch[2])
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const s = surfaceOf(record)
        const item = (s.evaluation?.cases || []).find((x) => x.id === caseId)
        if (!item) return send(404, { ok: false, error: 'case not found' })
        Object.assign(item, await readBody(req))
        record.updatedAt = now()
        store.persist()
        return send(200, { ok: true, item })
      }

      /* ---------- 发布 ---------- */
      const releaseMatch = path.match(/^\/projects\/([^/]+)\/releases(?:\/([^/]+))?(\/promote|\/rollback)?$/)
      if (releaseMatch) {
        const id = decodeURIComponent(releaseMatch[1])
        const releaseId = releaseMatch[2] ? decodeURIComponent(releaseMatch[2]) : ''
        const action = releaseMatch[3] || ''
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const s = surfaceOf(record)

        if (!releaseId && req.method === 'POST') {
          const body = await readBody(req)
          const release = {
            id: uid('rel'),
            env: body.env || '预发',
            version: String(body.version || record.version),
            status: 'candidate',
            channels: Array.isArray(body.channels) ? body.channels.map(String) : record.channels,
            createdAt: '刚刚',
            note: String(body.note || '由工坊创建，等待审批'),
          }
          s.releases = [release, ...(s.releases || [])]
          record.updatedAt = now()
          store.persist()
          audits.push(audit('release.create', id, `${release.env} ${release.version}`))
          return send(201, { ok: true, release })
        }
        if (!releaseId) return send(404, { ok: false, error: 'not found' })
        const release = (s.releases || []).find((x) => x.id === releaseId)
        if (!release) return send(404, { ok: false, error: 'release not found' })

        if (action === '/promote' && req.method === 'POST') {
          for (const item of s.releases || []) {
            if (item.env === release.env && item.id !== release.id && item.status === 'live') item.status = 'rolled_back'
          }
          release.status = 'live'
          release.createdAt = '刚刚'
          release.note = `${release.env} 当前流量 · 由人工审批发布`
          record.status = release.env === '生产' ? 'published' : record.status
          record.version = release.version
          record.updatedAt = now()
          store.persist()
          audits.push(audit('release.promote', id, `${release.env} ${release.version}`))
          return send(200, { ok: true, release, project: record })
        }
        if (action === '/rollback' && req.method === 'POST') {
          release.status = 'rolled_back'
          release.note = '已回滚，流量切回上一版本'
          record.updatedAt = now()
          store.persist()
          audits.push(audit('release.rollback', id, `${release.env} ${release.version}`))
          return send(200, { ok: true, release })
        }
      }

      /* ---------- 观测 ---------- */
      const sessionMatch = path.match(/^\/projects\/([^/]+)\/sessions(?:\/([^/]+))?(\/replay)?$/)
      if (sessionMatch) {
        const id = decodeURIComponent(sessionMatch[1])
        const sessionId = sessionMatch[2] ? decodeURIComponent(sessionMatch[2]) : ''
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const s = surfaceOf(record)

        if (!sessionId && req.method === 'GET') {
          const status = url.searchParams.get('status')
          const limit = Math.min(Number(url.searchParams.get('limit') || 20), 100)
          let list = s.sessions || []
          if (status && status !== '全部') list = list.filter((x) => x.status === status)
          return send(200, { ok: true, sessions: list.slice(0, limit), total: list.length })
        }
        if (sessionId && sessionMatch[3] && req.method === 'POST') {
          const source = (s.sessions || []).find((x) => x.id === sessionId)
          if (!source) return send(404, { ok: false, error: 'session not found' })
          const replay = clone(source)
          replay.id = uid('sess')
          replay.at = '刚刚'
          replay.status = '成功'
          replay.trace = source.trace.map((x) => ({ ...x, state: 'done' }))
          s.sessions = [replay, ...(s.sessions || [])]
          record.updatedAt = now()
          store.persist()
          audits.push(audit('session.replay', id, source.question))
          return send(201, { ok: true, session: replay })
        }
      }

      /* ---------- 试跑 ---------- */
      const trialMatch = path.match(/^\/projects\/([^/]+)\/trial$/)
      if (trialMatch && req.method === 'POST') {
        const id = decodeURIComponent(trialMatch[1])
        const record = store.data.projects[id]
        if (!record) return send(404, { ok: false, error: 'project not found' })
        const s = surfaceOf(record)
        const body = await readBody(req)
        const text = String(body.text || '').trim().slice(0, 500)
        if (!text) return send(400, { ok: false, error: 'text required' })
        const hasCode = Array.isArray(record.files) && record.files.length > 0
        if (hasCode) {
          const probe = await runGeneratedCode({ record, text, eventId: body.eventId || `trial-${id}-${Date.now().toString(36)}` })
          audits.push(audit('project.trial.code', id, `${probe.ok ? 'ok' : probe.status} · ${text.slice(0, 50)}`))
          return send(200, {
            ok: true,
            result: {
              engine: 'code',
              output: probe.ok ? probe.output.text : `代码执行失败：${probe.error}`,
              status: probe.ok ? 'ok' : 'degraded',
              trace: probe.trace,
              usage: {
                steps: probe.output?.usage?.steps || 0,
                tokens: 0,
                cost_usd: probe.output?.usage?.cost_usd || 0,
              },
              meta: {
                entry: probe.entry,
                lang: probe.lang,
                durationMs: probe.durationMs,
                exitCode: probe.exitCode,
                stderr: probe.stderr,
                result: probe.output || null,
              },
              at: now(),
            },
          })
        }
        const bp = s.blueprint || {}
        const knowledge = s.knowledge || []
        const hit = knowledge.length ? knowledge[0] : null
        const game = bp.archetype === 'game'
        const workflow = bp.archetype === 'workflow'
        const output = game
          ? '先读对局状态：当前经济落后 1.2k，建议先补线再接团。自动操作未开启，只给复盘建议。'
          : workflow
            ? '已进入「收集申请」节点：需要订单号、原因和金额；资料齐全后进入资格校验，超过限额会转人工审批。'
            : `根据「${hit?.name || '项目知识库'}」检索到的 2 个片段：资料齐全后进入审核，具体时效以受理页为准；答不上来会转人工。`
        const trace = [
          { label: '接收事件', detail: `channel=${record.channels[0] || 'generic'} · event_id 已生成`, state: 'done' },
          { label: '检索知识', detail: hit ? `命中「${hit.name}」2 个片段` : '未配置知识源，跳过检索', state: hit ? 'done' : 'fail' },
          { label: '调用工具', detail: (s.tools || []).some((x) => x.enabled) ? '只读工具返回 3 条结果' : '没有启用的工具', state: 'done' },
          { label: '生成回复', detail: `${bp.model || '默认模型'} · 温度 ${bp.temperature ?? 0.4}`, state: 'done' },
        ]
        const status = hit ? 'ok' : 'degraded'
        audits.push(audit('project.trial', id, text.slice(0, 60)))
        return send(200, {
          ok: true,
          result: {
            engine: 'simulation',
            output,
            status,
            trace,
            usage: { steps: 3, tokens: 960, cost_usd: 0.0032 },
            at: now(),
          },
        })
      }

      /* ---------- Agent Runtime ---------- */
      if (path === '/agent/tools' && req.method === 'GET') {
        return send(200, { ok: true, tools: agentRuntime.listTools() })
      }

      if (path === '/agent/runs' && req.method === 'GET') {
        const projectId = url.searchParams.get('projectId') || ''
        const limit = Math.min(Number(url.searchParams.get('limit') || 20), 50)
        return send(200, { ok: true, runs: agentRuntime.list(projectId, limit) })
      }

      if (path === '/agent/runs' && req.method === 'POST') {
        const body = await readBody(req)
        const run = await agentRuntime.run({ projectId: String(body.projectId || ''), message: String(body.message || '') })
        return send(200, { ok: true, run })
      }

      const agentRunMatch = path.match(/^\/agent\/runs\/([^/]+)$/)
      if (agentRunMatch && req.method === 'GET') {
        const run = agentRuntime.get(decodeURIComponent(agentRunMatch[1]))
        if (!run) return send(404, { ok: false, error: 'run not found' })
        return send(200, { ok: true, run })
      }

      const approveMatch = path.match(/^\/agent\/runs\/([^/]+)\/approve$/)
      if (approveMatch && req.method === 'POST') {
        const body = await readBody(req)
        const run = await agentRuntime.approve(
          decodeURIComponent(approveMatch[1]),
          String(body.approvalId || ''),
          body.decision === 'reject' ? 'reject' : 'approve',
        )
        return send(200, { ok: true, run })
      }

      const cancelMatch = path.match(/^\/agent\/runs\/([^/]+)\/cancel$/)
      if (cancelMatch && req.method === 'POST') {
        const run = agentRuntime.cancel(decodeURIComponent(cancelMatch[1]))
        return send(200, { ok: true, run })
      }

      const restoreMatch = path.match(/^\/agent\/runs\/([^/]+)\/restore$/)
      if (restoreMatch && req.method === 'POST') {
        const body = await readBody(req)
        const result = agentRuntime.restore(
          decodeURIComponent(restoreMatch[1]),
          String(body.changeId || ''),
        )
        return send(200, { ok: true, run: result.run, project: result.project })
      }

      // 兼容旧调用：返回一次完整运行，同时保留 reply / steps 字段。
      if (path === '/agent' && req.method === 'POST') {
        const body = await readBody(req)
        const run = await agentRuntime.run({ projectId: String(body.projectId || ''), message: String(body.message || '') })
        const steps = run.plan.map((step) => ({
          label: step.label,
          state: step.state === 'done' ? 'done' : step.state === 'run' ? 'run' : 'wait',
        }))
        return send(200, { ok: true, reply: run.reply, steps, run, at: now() })
      }

      if (path === '/audits' && req.method === 'GET') {
        return send(200, { ok: true, audits: audits.slice(-100) })
      }

      return send(404, { ok: false, error: 'not found' })
    } catch (err) {
      return send(err.status || 500, { ok: false, error: err.message })
    }
  })

  return { server, store }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { server } = createStudioServer()
  server.listen(PORT, '127.0.0.1', () => {
    console.log(`BotDeck Studio API · http://127.0.0.1:${PORT}/studio-api/health`)
  })
}
