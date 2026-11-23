/**
 * 示例插件：回复前敏感词检查。
 *
 * 这里只使用宿主提供的 ctx，不 import 运行时内部模块。
 */
export function activate(ctx) {
  const words = Array.isArray(ctx.getConfig().words) ? ctx.getConfig().words : []

  ctx.registerTool(
    {
      id: 'filter.check',
      label: '敏感词检查',
      description: '检查一段文本是否命中敏感词',
      risk: 'read',
      schema: {
        type: 'object',
        properties: {
          text: { type: 'string', description: '要检查的文本' },
        },
        required: ['text'],
      },
    },
    ({ text }) => {
      const input = String(text || '')
      const hits = words.filter((word) => word && input.includes(word))
      return { hit: hits.length > 0, hits, checked: input.length }
    },
  )

  ctx.onMessage('beforeReply', (event) => {
    const text = String(event.text || '')
    const hits = words.filter((word) => word && text.includes(word))
    if (hits.length) {
      event.blocked = true
      event.blockReason = `命中敏感词：${hits.join('、')}`
      ctx.log('warn', `回复已阻断 · ${event.blockReason}`)
    }
  })

  ctx.log('info', `敏感词插件已加载 · ${words.length} 个词`)
}
