/**
 * Bot 级知识检索服务。
 *
 * 运行面只读取工坊项目的知识源与设计意图，返回片段、来源和分数；
 * 插件拿不到项目文件本身，只能通过宿主 RPC 调用这里。
 */
import { readFileSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const STORE_FILE = join(here, '..', 'server', 'data', 'studio-store.json')
const cache = { mtime: 0, data: null }

function loadStore() {
  let stat
  try {
    stat = statSync(STORE_FILE)
  } catch (err) {
    return { ok: false, error: err.code === 'ENOENT' ? '工坊项目数据不存在' : `工坊项目数据读取失败：${err.message}` }
  }
  if (cache.data && cache.mtime === stat.mtimeMs) return { ok: true, data: cache.data }
  try {
    const data = JSON.parse(readFileSync(STORE_FILE, 'utf8'))
    cache.mtime = stat.mtimeMs
    cache.data = data
    return { ok: true, data }
  } catch (err) {
    return { ok: false, error: `工坊项目数据解析失败：${err.message}` }
  }
}

function normalize(value) {
  return String(value || '').trim().toLowerCase()
}

function clamp(value, min, max, fallback) {
  const number = Number(value)
  if (!Number.isFinite(number)) return fallback
  return Math.min(max, Math.max(min, number))
}

function unique(values) {
  return [...new Set(values.map((item) => String(item || '').trim()).filter(Boolean))]
}

function sourceOf(project, knowledgeBase) {
  const items = Array.isArray(project?.surface?.knowledge) ? project.surface.knowledge : []
  const enabled = items.filter((item) => item && item.status !== '待配置')
  return enabled[0] || {
    id: 'default',
    name: knowledgeBase || project?.name || '项目知识库',
    citation: true,
  }
}

function buildChunks(project, knowledgeBase) {
  const source = sourceOf(project, knowledgeBase)
  const sourceName = String(source.name || knowledgeBase || project?.name || '项目知识库')
  const design = project?.design && typeof project.design === 'object' ? project.design : {}
  const chunks = []
  const intents = Array.isArray(design.intents) ? design.intents : []
  for (const [index, intent] of intents.entries()) {
    if (!intent || typeof intent !== 'object') continue
    const label = String(intent.label || `意图 ${index + 1}`)
    const reply = String(intent.reply || '').trim()
    if (!reply) continue
    chunks.push({
      id: `intent-${String(intent.id || index)}`,
      chunk: `${sourceName} · ${label}`,
      text: reply,
      keywords: unique([label, ...(Array.isArray(intent.keywords) ? intent.keywords : [])]),
      handoff: Boolean(intent.handoff),
    })
  }
  const boundaries = Array.isArray(design.boundaries) ? design.boundaries.filter(Boolean) : []
  if (boundaries.length) {
    chunks.push({
      id: 'boundaries',
      chunk: `${sourceName} · 安全边界`,
      text: boundaries.join('；'),
      keywords: ['边界', '承诺', '凭据', '审批', '伪造', '写操作'],
      handoff: false,
    })
  }
  const fallback = String(design.fallback || '').trim()
  const handoff = String(design.handoff || '').trim()
  if (fallback || handoff) {
    chunks.push({
      id: 'fallback',
      chunk: `${sourceName} · 兜底`,
      text: [fallback, handoff].filter(Boolean).join('；'),
      keywords: ['人工', '转人工', '客服', '不知道', '没有依据'],
      handoff: true,
    })
  }
  return { source, sourceName, chunks }
}

function scoreChunk(query, chunk) {
  const q = normalize(query)
  if (!q) return { score: 0, matched: [] }
  const matched = chunk.keywords.filter((keyword) => q.includes(normalize(keyword)))
  let score = 0
  if (matched.length) score = 0.55 + Math.min(0.34, matched.length * 0.12)
  if (q === normalize(chunk.chunk)) score = Math.max(score, 0.94)
  if (q.length >= 2 && normalize(chunk.text).includes(q)) score = Math.max(score, 0.82)
  const overlap = new Set([...q].filter((char) => chunk.text.includes(char))).size
  score += Math.min(0.12, overlap / 60)
  return { score: Math.min(0.98, score), matched }
}

export function searchProjectKnowledge({
  projectId = '',
  knowledgeBase = '',
  query = '',
  sourceId = '',
  topK = 3,
  minScore = 0.6,
} = {}) {
  const projectKey = String(projectId || '').trim()
  const q = String(query || '').trim().slice(0, 300)
  if (!projectKey) return { ok: false, code: 'project_not_bound', error: 'Bot 没有绑定工坊项目' }
  if (!q) return { ok: false, code: 'invalid_query', error: '查询问题不能为空' }

  const store = loadStore()
  if (!store.ok) return { ok: false, code: 'knowledge_unavailable', error: store.error }
  const project = store.data?.projects?.[projectKey]
  if (!project) return { ok: false, code: 'project_not_found', error: `没有找到项目 ${projectKey}` }

  const { source, sourceName, chunks } = buildChunks(project, knowledgeBase)
  if (sourceId && source.id !== sourceId) {
    const known = Array.isArray(project.surface?.knowledge)
      ? project.surface.knowledge.some((item) => item.id === sourceId)
      : false
    if (!known) return { ok: false, code: 'source_not_found', error: `知识源 ${sourceId} 不存在` }
  }

  const limit = clamp(topK, 1, 5, 3)
  const floor = clamp(minScore, 0.3, 0.95, 0.6)
  const hits = chunks
    .map((chunk) => {
      const scored = scoreChunk(q, chunk)
      return {
        ...chunk,
        score: Number(scored.score.toFixed(2)),
        matchedKeywords: scored.matched,
        source: sourceName,
      }
    })
    .filter((chunk) => chunk.score >= floor)
    .sort((a, b) => b.score - a.score)
    .slice(0, limit)

  const top = hits[0] || null
  const lowConfidence = !top || top.score < floor
  const citation = source.citation !== false
  return {
    ok: true,
    projectId: projectKey,
    projectName: String(project.name || ''),
    knowledgeBase: String(knowledgeBase || sourceName),
    source: sourceName,
    query: q,
    hits,
    answer: top?.text || '',
    confidence: top?.score || 0,
    lowConfidence,
    citation,
    citations: citation ? hits.map(({ chunk, text, score }) => ({ source: sourceName, chunk, score, text })) : [],
    handoffSuggested: lowConfidence || Boolean(top?.handoff),
    handoffReason: lowConfidence ? '没有达到最低置信度' : (top?.handoff ? '该主题建议人工确认' : ''),
  }
}
