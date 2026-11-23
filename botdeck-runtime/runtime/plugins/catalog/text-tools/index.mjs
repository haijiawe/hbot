/**
 * 基础插件：文本工具箱。
 *
 * 只做纯函数统计和清理，不写文件、不访问网络，适合作为第一个只读工具插件。
 */
function limit(value, maxChars) {
  const text = String(value || '')
  return text.slice(0, Math.max(1, maxChars))
}

function stats(text) {
  const input = String(text || '')
  const chars = [...input].length
  const charsNoSpaces = [...input.replace(/\s/gu, '')].length
  const lines = input ? input.split(/\r?\n/).length : 0
  const paragraphs = input ? input.split(/\r?\n\s*\r?\n/).filter((item) => item.trim()).length : 0
  const words = input.match(/[A-Za-z0-9_]+|[\u3400-\u9fff]/gu)?.length || 0
  return {
    chars,
    charsNoSpaces,
    lines,
    paragraphs,
    words,
    readingMinutes: chars ? Math.max(1, Math.ceil(chars / 300)) : 0,
  }
}

export function activate(ctx) {
  const config = ctx.getConfig()
  const maxChars = Number.isInteger(config?.maxChars) ? config.maxChars : 10000

  ctx.registerTool(
    {
      id: 'text.stats',
      label: '文本统计',
      description: '统计字符数、词数、行数、段落数和预计阅读时间',
      risk: 'read',
      schema: {
        type: 'object',
        properties: { text: { type: 'string', description: '要统计的文本' } },
        required: ['text'],
      },
    },
    ({ text }) => ({ ok: true, ...stats(limit(text, maxChars)), truncated: String(text || '').length > maxChars }),
  )

  ctx.registerTool(
    {
      id: 'text.clean',
      label: '文本清理',
      description: '去除首尾空白，或把连续空白折叠为单个空格',
      risk: 'read',
      schema: {
        type: 'object',
        properties: {
          text: { type: 'string', description: '要清理的文本' },
          mode: { type: 'string', enum: ['trim', 'collapse'], description: 'trim 只去首尾空白；collapse 同时折叠连续空白' },
        },
        required: ['text'],
      },
    },
    ({ text, mode }) => {
      const input = String(text || '')
      const output = mode === 'collapse' ? input.trim().replace(/[ \t]+/g, ' ').replace(/\n{3,}/g, '\n\n') : input.trim()
      return { ok: true, text: limit(output, maxChars), removed: Math.max(0, input.length - output.length), truncated: output.length > maxChars }
    },
  )

  ctx.log('info', `文本工具箱已加载 · 上限 ${maxChars} 字符`)
}
