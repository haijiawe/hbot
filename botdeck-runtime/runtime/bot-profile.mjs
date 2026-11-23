/**
 * Bot 实例的完整产品模型：人设、模型、能力、安全、平台连接。
 *
 * 这里只做“配置与校验”，不发起真实平台连接。凭据只保存 secret:// 引用；
 * 运行层仍是 demo worker，接 NapCat / 飞书 SDK / Discord Gateway 时替换适配器。
 */

export const PLATFORM_CATALOG = {
  qq: {
    label: 'QQ 机器人',
    docs: [
      { label: 'QQ 机器人 · 启动接入', url: 'https://bot.q.qq.com/wiki/develop/api-v2/' },
      { label: 'QQ 机器人 · AccessToken', url: 'https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/access-token.html' },
      { label: 'QQ 机器人 · 事件订阅与 WebSocket', url: 'https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/interface-framework/event-emit.html' },
      { label: 'NapCat · OneBot API', url: 'https://www.napcat.wiki/develop/api/doc' },
    ],
    modes: [
      {
        id: 'napcat-ws',
        label: 'NapCat · 反向 WebSocket',
        summary: 'NapCat 登录 QQ 后，通过 OneBot 11 反向 WS 把消息推给 BotDeck；需要 WS 地址和鉴权 token。',
        endpointHint: 'ws://127.0.0.1:3001/onebot/v11/ws',
        fields: ['endpoint', 'tokenRef', 'eventTypes'],
        defaultEvents: ['message', 'notice', 'request'],
        docsUrl: 'https://www.napcat.wiki/develop/api/doc',
      },
      {
        id: 'qq-official-ws',
        label: 'QQ 官方 · WebSocket',
        summary: '用官方 AppID + AppSecret 换 AccessToken，再建立 Gateway；Token 鉴权已废弃。',
        endpointHint: 'wss://api.bot.qq.com/websocket/',
        fields: ['appId', 'secretRef', 'eventTypes'],
        defaultEvents: ['GROUP_AT_MESSAGE_CREATE', 'DIRECT_MESSAGE_CREATE'],
        docsUrl: 'https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/access-token.html',
      },
    ],
  },
  feishu: {
    label: '飞书',
    docs: [
      { label: '飞书 · 使用长连接接收事件', url: 'https://open.feishu.cn/document/server-docs/event-subscription-guide/event-subscription-configure-/request-url-configuration-case?lang=zh-CN' },
      { label: '飞书 · 接收消息事件', url: 'https://open.feishu.cn/document/server-docs/im-v1/message/events/receive?lang=zh-CN' },
      { label: '飞书 · 消息概述与发送', url: 'https://open.feishu.cn/document/server-docs/im-v1/introduction?lang=zh-CN' },
    ],
    modes: [
      {
        id: 'feishu-long-connection',
        label: '飞书 · 长连接',
        summary: '应用 AppID + AppSecret 建立 WebSocket；企业自建应用推荐，无需公网回调地址。',
        endpointHint: 'wss://open.feishu.cn',
        fields: ['appId', 'secretRef', 'eventTypes'],
        defaultEvents: ['im.message.receive_v1'],
        docsUrl: 'https://open.feishu.cn/document/server-docs/event-subscription-guide/event-subscription-configure-/request-url-configuration-case?lang=zh-CN',
      },
      {
        id: 'feishu-webhook',
        label: '飞书 · Webhook',
        summary: '开放平台把事件 POST 到你的公网地址；需要 Verification Token / Encrypt Key 验签解密。',
        endpointHint: 'https://botdeck.example.com/webhooks/feishu',
        fields: ['endpoint', 'tokenRef', 'secretRef', 'eventTypes'],
        defaultEvents: ['im.message.receive_v1'],
        docsUrl: 'https://open.feishu.cn/document/event-subscription-guide/callback-subscription/step-1-choose-a-subscription-mode/configure-callback-request-address?lang=zh-CN',
      },
    ],
  },
  discord: {
    label: 'Discord',
    docs: [
      { label: 'Discord · Gateway 与 Intents', url: 'https://discord.com/developers/docs/events/gateway' },
      { label: 'Discord · 创建第一个 Bot', url: 'https://docs.discord.com/developers/quick-start/getting-started' },
      { label: 'Discord · Message Content Intent', url: 'https://support-dev.discord.com/hc/en-us/articles/6207308062871-What-are-Privileged-Intents' },
    ],
    modes: [
      {
        id: 'discord-gateway',
        label: 'Discord · Gateway',
        summary: 'Bot Token 连接 Gateway；读取消息内容需要开启 Message Content privileged intent。',
        endpointHint: 'wss://gateway.discord.gg',
        fields: ['appId', 'tokenRef', 'eventTypes'],
        defaultEvents: ['MESSAGE_CREATE', 'INTERACTION_CREATE'],
        docsUrl: 'https://discord.com/developers/docs/events/gateway',
      },
      {
        id: 'discord-interactions',
        label: 'Discord · HTTP Interactions',
        summary: '用 Interactions Endpoint 接收 slash command / 按钮；需要 Application ID 和 Public Key。',
        endpointHint: 'https://botdeck.example.com/webhooks/discord',
        fields: ['endpoint', 'appId', 'tokenRef', 'eventTypes'],
        defaultEvents: ['INTERACTION_CREATE'],
        docsUrl: 'https://docs.discord.com/developers/quick-start/getting-started',
      },
    ],
  },
  telegram: {
    label: 'Telegram',
    docs: [
      { label: 'Telegram Bot API', url: 'https://core.telegram.org/bots/api' },
      { label: 'Telegram Webhook 指南', url: 'https://core.telegram.org/bots/webhooks' },
      { label: 'Telegram Bots FAQ', url: 'https://core.telegram.org/bots/faq' },
    ],
    modes: [
      {
        id: 'telegram-polling',
        label: 'Telegram · Long Polling',
        summary: 'Bot Token 调 getUpdates；不需要公网地址，适合内网或本地开发。',
        endpointHint: 'https://api.telegram.org',
        fields: ['tokenRef', 'eventTypes'],
        defaultEvents: ['message', 'callback_query'],
        docsUrl: 'https://core.telegram.org/bots/api',
      },
      {
        id: 'telegram-webhook',
        label: 'Telegram · Webhook',
        summary: 'setWebhook 推送到 HTTPS 地址；支持 secret_token 校验来源，端口只支持 443/80/88/8443。',
        endpointHint: 'https://botdeck.example.com/webhooks/telegram',
        fields: ['endpoint', 'tokenRef', 'eventTypes'],
        defaultEvents: ['message', 'callback_query'],
        docsUrl: 'https://core.telegram.org/bots/webhooks',
      },
    ],
  },
  wechat: {
    label: '企业微信',
    docs: [
      { label: '企业微信 · 开发者中心', url: 'https://developer.work.weixin.qq.com/' },
      { label: '企业微信 · 智能机器人开发', url: 'https://developer.work.weixin.qq.com/' },
      { label: '腾讯元器 · 发布到企业微信', url: 'https://yuanqi.tencent.com/guide/publish-agent-work-wechat' },
    ],
    modes: [
      {
        id: 'wecom-webhook',
        label: '企微 · 应用回调',
        summary: '自建应用接收回调；需要 CorpID、AgentID、Secret、Token、EncodingAESKey，并配置公网 URL。',
        endpointHint: 'https://botdeck.example.com/webhooks/wecom',
        fields: ['endpoint', 'appId', 'secretRef', 'tokenRef', 'eventTypes'],
        defaultEvents: ['message', 'event'],
        docsUrl: 'https://developer.work.weixin.qq.com/',
      },
      {
        id: 'wecom-long-connection',
        label: '企微 · 智能机器人长连接',
        summary: '企微智能机器人用 Bot ID + Secret 建长连接；适合内部知识问答与客服。',
        endpointHint: 'wss://qyapi.weixin.qq.com',
        fields: ['appId', 'secretRef', 'eventTypes'],
        defaultEvents: ['message'],
        docsUrl: 'https://developer.work.weixin.qq.com/',
      },
    ],
  },
  slack: {
    label: 'Slack',
    docs: [
      { label: 'Slack · Socket Mode 接入', url: 'https://api.slack.com/apis/connections/socket' },
      { label: 'Slack · apps.connections.open', url: 'https://api.slack.com/methods/apps.connections.open' },
      { label: 'Slack · Events API 事件订阅', url: 'https://api.slack.com/apis/connections/events-api' },
    ],
    modes: [
      {
        id: 'slack-socket-mode',
        label: 'Slack · Socket Mode',
        summary: 'App-level token 调 apps.connections.open 换 WSS，在信封中接收事件并 3 秒内 ack；无需公网回调地址。',
        endpointHint: 'wss://slack.com/api/',
        fields: ['endpoint', 'appId', 'tokenRef', 'secretRef', 'eventTypes'],
        defaultEvents: ['message', 'app_mention', 'reaction_added', 'member_joined_channel'],
        docsUrl: 'https://api.slack.com/apis/connections/socket',
      },
    ],
  },
  dingtalk: {
    label: '钉钉',
    docs: [
      { label: '钉钉 · 服务端 Stream 模式', url: 'https://open.dingtalk.com/document/resourcedownload/introduction-to-stream-mode' },
      { label: '钉钉 · Stream 协议接入说明', url: 'https://open.dingtalk.com/document/direction/stream-mode-protocol-access-description' },
    ],
    modes: [
      {
        id: 'dingtalk-stream',
        label: '钉钉 · Stream Mode',
        summary: 'AppKey + AppSecret 换 Stream endpoint 与 ticket，WSS 接收机器人回调与事件帧；无需公网回调地址。',
        endpointHint: 'wss://api.dingtalk.com',
        fields: ['appId', 'secretRef', 'eventTypes'],
        defaultEvents: ['/v1.0/im/bot/messages/get'],
        docsUrl: 'https://open.dingtalk.com/document/resourcedownload/introduction-to-stream-mode',
      },
    ],
  },
  minecraft: {
    label: 'Minecraft Java',
    docs: [
      { label: 'mineflayer · Bot 客户端库', url: 'https://github.com/PrismarineJS/mineflayer' },
      { label: 'mineflayer · API 与事件清单', url: 'https://github.com/PrismarineJS/mineflayer/blob/master/docs/api.md' },
      { label: 'RCON · 服务器远程命令', url: 'https://minecraft.wiki/w/Server.properties#rcon' },
    ],
    modes: [
      {
        id: 'minecraft-client',
        label: 'Minecraft Java · Mineflayer 客户端',
        summary: 'mineflayer 客户端登入服务器，接收聊天 / 私聊 / 玩家事件；RCON 负责命令出站。支持离线与 Microsoft 账号。',
        endpointHint: '127.0.0.1:25565',
        fields: ['endpoint', 'appId', 'secretRef', 'tokenRef', 'eventTypes'],
        defaultEvents: ['chat', 'whisper', 'player_join', 'player_quit', 'death', 'kicked'],
        docsUrl: 'https://github.com/PrismarineJS/mineflayer',
      },
    ],
  },
}

const DEFAULT_ROLE = {
  qq: '社群客服',
  feishu: '内部助手',
  discord: '社区管理',
  telegram: '通知与答疑',
  wechat: '客户接待',
  slack: '内部助手',
  dingtalk: '内部助手',
  minecraft: '服务器管理员 / 游戏助手',
}

const DEFAULT_MODEL = {
  qq: 'doubao-seed-1.6',
  feishu: 'doubao-seed-1.6',
  discord: 'doubao-seed-1.6',
  telegram: 'doubao-seed-1.6',
  wechat: 'doubao-seed-1.6',
  slack: 'doubao-seed-1.6',
  dingtalk: 'doubao-seed-1.6',
  minecraft: 'doubao-seed-1.6',
}

const clone = (value) => (typeof structuredClone === 'function' ? structuredClone(value) : JSON.parse(JSON.stringify(value)))

const text = (value, fallback = '', limit = 4000) => String(value ?? fallback).trim().slice(0, limit)

const list = (value, limit = 40) =>
  [...new Set(
    (Array.isArray(value) ? value : String(value ?? '').split(/[,，\n]/))
      .map((x) => String(x).trim())
      .filter(Boolean),
  )].slice(0, limit)

const clamp = (value, min, max, fallback) => {
  const n = Number(value)
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : fallback
}

export function platformCatalog(platform) {
  return PLATFORM_CATALOG[platform] || PLATFORM_CATALOG.qq
}

export function defaultBotProfile(platform = 'qq', { name = '新 Bot', role = '', tone = '专业、简短、先给结论' } = {}) {
  const catalog = platformCatalog(platform)
  const mode = catalog.modes[0]
  const finalRole = text(role, DEFAULT_ROLE[platform] || 'Bot 助手', 40)
  const model = DEFAULT_MODEL[platform] || 'doubao-seed-1.6'
  return {
    persona: {
      role: finalRole,
      tone,
      language: '中文',
      systemPrompt: `你是「${name}」，负责${finalRole}。先检索知识再回答；没有依据就说没有把握并转人工，不编造政策、价格和时效。`,
      welcome: `你好，我是${name}。可以直接说问题，我会先查资料再回复。`,
      fallback: '这个问题我暂时没有可靠依据，先帮你转人工确认，不猜测答案。',
      handoff: '转人工客服或群管理员',
      forbidden: ['不承诺退款/到账时效', '不输出内部链接和凭据', '不代替人工做最终决定'],
      tags: [catalog.label, finalRole],
    },
    model: {
      provider: 'OpenAI 兼容 / 豆包',
      model,
      temperature: 0.3,
      maxTokens: 2048,
      contextTurns: 8,
    },
    capability: {
      knowledgeBase: '工坊项目知识库',
      tools: ['knowledge.search', 'handoff'],
      commands: ['/help', '/reset'],
      triggers: ['@机器人', '私聊'],
      memory: true,
      autoReply: true,
    },
    safety: {
      piiMasking: true,
      contentFilter: '标准',
      rateLimitPerMin: 20,
      allowedGroups: [],
      adminUsers: [],
    },
    connection: {
      mode: mode.id,
      endpoint: mode.endpointHint,
      appId: '',
      secretRef: `secret://${platform}/app-secret`,
      tokenRef: `secret://${platform}/token`,
      eventTypes: [...mode.defaultEvents],
      docsUrl: mode.docsUrl,
      verified: false,
      auth: 'offline',
      version: '',
      rconHost: '',
      rconPort: null,
      reversePort: null,
      callbackPort: null,
      sandbox: false,
    },
    updatedAt: new Date().toISOString(),
  }
}

export function normalizeProfile(input, platform = 'qq', { name = '新 Bot', role = '', tone = '' } = {}) {
  const fallback = defaultBotProfile(platform, { name, role, tone })
  const raw = input && typeof input === 'object' ? input : {}
  const catalog = platformCatalog(platform)
  const modes = catalog.modes.map((m) => m.id)
  const modeId = modes.includes(raw.connection?.mode) ? raw.connection.mode : fallback.connection.mode
  const mode = catalog.modes.find((m) => m.id === modeId) || catalog.modes[0]
  const p = raw.persona || {}
  const m = raw.model || {}
  const c = raw.capability || {}
  const s = raw.safety || {}
  const conn = raw.connection || {}
  const secret = (value, fallbackValue) => {
    const v = text(value, fallbackValue, 120)
    return v.startsWith('secret://') ? v : fallbackValue
  }
  const portNum = (value, fallbackValue) => {
    if (value === null || value === undefined || value === '') return fallbackValue
    return clamp(value, 1, 65535, fallbackValue)
  }

  return {
    persona: {
      role: text(p.role, fallback.persona.role, 40),
      tone: text(p.tone, fallback.persona.tone, 80),
      language: text(p.language, fallback.persona.language, 20),
      systemPrompt: text(p.systemPrompt, fallback.persona.systemPrompt, 2000),
      welcome: text(p.welcome, fallback.persona.welcome, 300),
      fallback: text(p.fallback, fallback.persona.fallback, 300),
      handoff: text(p.handoff, fallback.persona.handoff, 120),
      forbidden: list(p.forbidden, 12),
      tags: list(p.tags, 12),
    },
    model: {
      provider: text(m.provider, fallback.model.provider, 60),
      model: text(m.model, fallback.model.model, 80),
      temperature: Math.round(clamp(m.temperature, 0, 2, fallback.model.temperature) * 100) / 100,
      maxTokens: Math.round(clamp(m.maxTokens, 256, 8192, fallback.model.maxTokens)),
      contextTurns: Math.round(clamp(m.contextTurns, 1, 30, fallback.model.contextTurns)),
    },
    capability: {
      knowledgeBase: text(c.knowledgeBase, fallback.capability.knowledgeBase, 120),
      tools: list(c.tools, 20),
      commands: list(c.commands, 20),
      triggers: list(c.triggers, 20),
      memory: c.memory !== false,
      autoReply: c.autoReply !== false,
    },
    safety: {
      piiMasking: s.piiMasking !== false,
      contentFilter: ['关闭', '标准', '严格'].includes(s.contentFilter) ? s.contentFilter : fallback.safety.contentFilter,
      rateLimitPerMin: Math.round(clamp(s.rateLimitPerMin, 1, 120, fallback.safety.rateLimitPerMin)),
      allowedGroups: list(s.allowedGroups, 30),
      adminUsers: list(s.adminUsers, 30),
    },
    connection: {
      mode: mode.id,
      endpoint: text(conn.endpoint, mode.endpointHint, 200),
      appId: text(conn.appId, fallback.connection.appId, 100),
      secretRef: secret(conn.secretRef, fallback.connection.secretRef),
      tokenRef: secret(conn.tokenRef, fallback.connection.tokenRef),
      eventTypes: list(conn.eventTypes, 20).length ? list(conn.eventTypes, 20) : [...mode.defaultEvents],
      docsUrl: text(conn.docsUrl, mode.docsUrl, 300),
      verified: conn.verified === true,
      auth: ['offline', 'microsoft'].includes(conn.auth) ? conn.auth : fallback.connection.auth,
      version: text(conn.version, fallback.connection.version, 40),
      rconHost: text(conn.rconHost, fallback.connection.rconHost, 200),
      rconPort: portNum(conn.rconPort, fallback.connection.rconPort),
      reversePort: portNum(conn.reversePort, fallback.connection.reversePort),
      callbackPort: portNum(conn.callbackPort, fallback.connection.callbackPort),
      sandbox: conn.sandbox === true,
    },
    updatedAt: new Date().toISOString(),
  }
}

export function profileIssues(profile) {
  const issues = []
  if (!profile?.persona?.systemPrompt) issues.push('人设缺少系统提示词')
  if (!profile?.persona?.welcome) issues.push('缺少欢迎语')
  if (!profile?.persona?.fallback) issues.push('缺少兜底回复')
  if (!profile?.model?.model) issues.push('缺少模型')
  if (!profile?.capability?.knowledgeBase || profile.capability.knowledgeBase === '待绑定工坊知识库') issues.push('知识库未绑定')
  if (!profile?.capability?.tools?.length) issues.push('没有工具')
  if (!profile?.connection?.mode) issues.push('平台连接方式缺失')
  if (!profile?.connection?.appId && profile?.connection?.mode !== 'napcat-ws' && profile?.connection?.mode !== 'telegram-polling') issues.push('缺少 AppID / 应用标识')
  if (!profile?.connection?.secretRef?.startsWith('secret://')) issues.push('密钥必须用 secret:// 引用')
  if (!profile?.connection?.eventTypes?.length) issues.push('没有订阅事件')
  return issues
}

export function profileCompleteness(profile) {
  const total = 10
  const issues = profileIssues(profile)
  return { score: Math.max(0, total - issues.length), total, issues }
}
