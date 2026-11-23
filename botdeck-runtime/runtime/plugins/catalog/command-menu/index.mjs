/**
 * 基础插件：命令菜单。
 *
 * 支持固定命令 /help、/menu，以及配置里的自定义命令。
 * 只在 afterReply 阶段精确匹配，避免把普通聊天误判成命令。
 */
function readCommands(config) {
  return Array.isArray(config?.commands) ? config.commands : []
}

function buildHelp(config) {
  const title = String(config?.helpTitle || '可用命令')
  const lines = ['/help — 查看命令列表']
  for (const item of readCommands(config)) {
    const command = String(item?.command || '').trim()
    if (!command || command === '/help' || command === '/menu') continue
    const desc = String(item?.description || item?.reply || '').trim()
    lines.push(desc ? `${command} — ${desc}` : command)
  }
  return `${title}\n${lines.join('\n')}`
}

function matchCommand(input, config) {
  const text = String(input || '').trim()
  if (!text) return null
  const command = readCommands(config).find((item) => String(item?.command || '').trim() === text)
  if (command) return { kind: 'configured', command: String(command.command).trim(), reply: String(command.reply || ''), description: String(command.description || '') }
  if (['/help', '/menu', 'help', 'menu', '菜单', '帮助'].includes(text.toLocaleLowerCase())) {
    return { kind: 'help', command: text, reply: buildHelp(config), description: '查看命令列表' }
  }
  return null
}

export function activate(ctx) {
  const config = ctx.getConfig()

  ctx.registerTool(
    {
      id: 'command.list',
      label: '命令列表',
      description: '列出 /help、/menu 与配置里的自定义命令',
      risk: 'read',
      schema: { type: 'object', properties: {} },
    },
    () => ({
      help: buildHelp(config),
      commands: [
        { command: '/help', description: '查看命令列表' },
        ...readCommands(config).map((item) => ({
          command: String(item?.command || '').trim(),
          description: String(item?.description || ''),
        })),
      ],
    }),
  )

  ctx.registerTool(
    {
      id: 'command.match',
      label: '命令匹配',
      description: '检查一条消息是否命中命令菜单',
      risk: 'read',
      schema: {
        type: 'object',
        properties: { text: { type: 'string', description: '要检查的消息' } },
        required: ['text'],
      },
    },
    ({ text }) => {
      const match = matchCommand(text, config)
      return { matched: Boolean(match), command: match?.command || '', reply: match?.reply || '', kind: match?.kind || '' }
    },
  )

  ctx.onMessage('afterReply', (event) => {
    const match = matchCommand(event.text, config)
    if (!match) return
    event.reply = match.reply
    ctx.log('info', `命令命中 · ${match.command}`)
  })

  ctx.log('info', `命令菜单插件已加载 · ${readCommands(config).length} 条自定义命令`)
}
