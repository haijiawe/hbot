/**
 * 业务插件：知识回答。
 *
 * 插件不读取或复制 Bot 知识库；只通过宿主注入的 ctx.knowledgeSearch
 * 拿到受控检索结果，再负责组织答案、引用和低置信度转人工建议。
 */
const FALLBACK = '这个问题我暂时没有可靠依据，先帮你转人工确认，不猜测答案。'

function configOf(ctx) {
  const config = ctx.getConfig()
  const minScore = Number(config.minScore)
  return {
    autoAnswer: config.autoAnswer !== false,
    minScore: Number.isFinite(minScore) ? Math.min(0.95, Math.max(0.3, minScore)) : 0.6,
    maxCitations: Number.isInteger(config.maxCitations) ? Math.min(5, Math.max(1, config.maxCitations)) : 2,
    handoffOnLowConfidence: config.handoffOnLowConfidence !== false,
  }
}

function formatAnswer(result, maxCitations) {
  if (!result.hits?.length || result.lowConfidence) return FALLBACK
  const citations = (result.citations || []).slice(0, maxCitations)
  const lines = [`根据「${result.source || result.knowledgeBase || '知识库'}」：${result.answer}`]
  if (citations.length) {
    lines.push(`\n引用：${citations.map((item) => item.chunk).join('；')}`)
  }
  return lines.join('')
}

async function answer(question, ctx, config, topK) {
  const query = String(question || '').trim()
  if (!query) return { ok: false, code: 'invalid_query', error: '问题不能为空' }
  if (typeof ctx.knowledgeSearch !== 'function') {
    return { ok: false, code: 'knowledge_not_configured', error: '当前运行时没有提供知识检索接口' }
  }
  const result = await ctx.knowledgeSearch(query, {
    topK: topK || config.maxCitations,
    minScore: config.minScore,
  })
  if (!result || result.ok === false) {
    const code = String(result?.code || 'knowledge_search_failed')
    return {
      ok: false,
      code: code === 'not_configured' ? 'knowledge_not_configured' : code,
      error: String(result?.error || '知识检索失败'),
    }
  }
  const lowConfidence = Boolean(result.lowConfidence)
  return {
    ok: true,
    question: query,
    answer: formatAnswer(result, config.maxCitations),
    confidence: Number(result.confidence || 0),
    lowConfidence,
    handoffSuggested: lowConfidence || Boolean(result.handoffSuggested),
    handoffReason: String(result.handoffReason || (lowConfidence ? '没有达到最低置信度' : '')),
    source: String(result.source || ''),
    knowledgeBase: String(result.knowledgeBase || ''),
    citations: lowConfidence ? [] : (result.citations || []).slice(0, config.maxCitations),
    hits: result.hits || [],
  }
}

function shouldSkip(event) {
  const text = String(event?.text || '').trim()
  if (!text) return true
  if (/^\/(help|menu|reset|status|ping)/i.test(text)) return true
  if (/你好|hi|hello|在吗/i.test(text) && text.length <= 12) return true
  if (/\bORD-[A-Z0-9]+(?:-[A-Z0-9]+)*\b/i.test(text) || /订单号[：:\s]/i.test(text)) return true
  const reply = String(event?.reply || '')
  if (/^订单\s/.test(reply) || /^没有查到订单/.test(reply)) return true
  return false
}

export function activate(ctx) {
  const config = configOf(ctx)

  ctx.registerTool(
    {
      id: 'kb.answer',
      label: '知识回答',
      description: '从当前 Bot 绑定的知识库检索并回答，返回引用与置信度；低置信度不硬答，建议转人工',
      risk: 'read',
      schema: {
        type: 'object',
        properties: {
          question: { type: 'string', minLength: 2, maxLength: 300, description: '用户问题' },
          topK: { type: 'integer', minimum: 1, maximum: 5, description: '最多返回几个片段' },
        },
        required: ['question'],
      },
    },
    ({ question, topK }) => answer(question, ctx, config, topK),
  )

  ctx.onMessage('afterReply', async (event) => {
    if (!config.autoAnswer || shouldSkip(event)) return
    const result = await answer(event.text, ctx, config, config.maxCitations)
    if (!result.ok) {
      ctx.log('warn', `知识回答失败 · ${result.code} · ${result.error}`)
      return
    }
    if (result.lowConfidence) {
      ctx.log('warn', `知识回答低置信度 · ${result.question} · ${result.confidence}`)
      if (config.handoffOnLowConfidence) event.reply = result.answer
      return
    }
    event.reply = result.answer
    ctx.log('info', `知识回答命中 · ${result.question} · ${result.confidence}`)
  })

  ctx.log('info', `知识回答插件已加载 · 自动回答 ${config.autoAnswer ? '开' : '关'}`)
}
