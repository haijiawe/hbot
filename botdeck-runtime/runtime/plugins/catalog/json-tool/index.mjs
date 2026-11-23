export function activate(ctx) {
  ctx.registerTool(
    {
      id: 'json.pretty',
      label: 'JSON 格式化',
      description: '解析并格式化 JSON 文本',
      risk: 'read',
      schema: {
        type: 'object',
        properties: {
          text: { type: 'string', description: 'JSON 文本' },
        },
        required: ['text'],
      },
    },
    ({ text }) => {
      const parsed = JSON.parse(String(text || ''))
      return {
        ok: true,
        formatted: JSON.stringify(parsed, null, 2),
      }
    },
  )
  ctx.log('info', 'JSON 插件已加载')
}
