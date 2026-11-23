/**
 * 基础插件：关键词自动回复。
 *
 * 在 afterReply 阶段检查用户原话；命中规则时用配置的回复覆盖模型回复。
 * 同时提供 keyword.match 只读工具，方便在插件面板试运行。
 */
function normalize(value, caseSensitive) {
  const text = String(value || '').trim()
  return caseSensitive ? text : text.toLocaleLowerCase()
}

function readRules(config) {
  return Array.isArray(config?.rules) ? config.rules : []
}

function findRule(input, config) {
  const text = normalize(input, config?.caseSensitive === true)
  if (!text) return null
  for (const rule of readRules(config)) {
    const keyword = normalize(rule?.keyword, config?.caseSensitive === true)
    if (!keyword) continue
    const mode = rule?.match === 'exact' ? 'exact' : 'contains'
    const hit = mode === 'exact' ? text === keyword : text.includes(keyword)
    if (hit) return { ...rule, match: mode }
  }
  return null
}

export function activate(ctx) {
  const config = ctx.getConfig()

  ctx.registerTool(
    {
      id: 'keyword.match',
      label: '关键词匹配',
      description: '检查一段文本是否命中关键词自动回复规则',
      risk: 'read',
      schema: {
        type: 'object',
        properties: {
          text: { type: 'string', description: '要检查的用户消息' },
        },
        required: ['text'],
      },
    },
    ({ text }) => {
      const rule = findRule(text, config)
      return {
        matched: Boolean(rule),
        keyword: rule?.keyword || '',
        reply: rule?.reply || '',
        mode: rule?.match || '',
        rules: readRules(config).length,
      }
    },
  )

  ctx.onMessage('afterReply', (event) => {
    const rule = findRule(event.text, config)
    if (!rule) return
    event.reply = String(rule.reply || '')
    ctx.log('info', `关键词命中 · ${rule.keyword}`)
  })

  ctx.log('info', `关键词回复插件已加载 · ${readRules(config).length} 条规则`)
}
