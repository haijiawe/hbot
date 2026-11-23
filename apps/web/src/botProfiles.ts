import type { BotConnectionMode, BotProfile, Platform } from './types'

/* 这里只做配置面：凭据用 secret:// 引用，真实连接由运行层适配器负责。 */

export interface ConnectionMode {
  id: BotConnectionMode
  label: string
  summary: string
  endpointHint: string
  fields: ('endpoint' | 'appId' | 'secretRef' | 'tokenRef' | 'eventTypes')[]
  defaultEvents: string[]
  docsUrl: string
}

export interface PlatformGuide {
  label: string
  docs: { label: string; url: string }[]
  modes: ConnectionMode[]
}

export const PLATFORM_GUIDES: Record<Platform, PlatformGuide> = {
  qq: {
    label: 'QQ 机器人',
    docs: [
      { label: 'QQ 机器人 · 启动接入', url: 'https://bot.q.qq.com/wiki/develop/api-v2/' },
      { label: 'QQ 机器人 · AccessToken', url: 'https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/access-token.html' },
      { label: 'QQ 机器人 · 事件订阅', url: 'https://bot.q.qq.com/wiki/develop/api-v2/dev-prepare/interface-framework/event-emit.html' },
      { label: 'NapCat · OneBot API', url: 'https://www.napcat.wiki/develop/api/doc' },
    ],
    modes: [
      {
        id: 'napcat-ws',
        label: 'NapCat · 反向 WebSocket',
        summary: 'NapCat 登录 QQ 后，通过 OneBot 11 反向 WS 推送消息；需要 WS 地址与 token。',
        endpointHint: 'ws://127.0.0.1:3001/onebot/v11/ws',
        fields: ['endpoint', 'tokenRef', 'eventTypes'],
        defaultEvents: ['message', 'notice', 'request'],
        docsUrl: 'https://www.napcat.wiki/develop/api/doc',
      },
      {
        id: 'qq-official-ws',
        label: 'QQ 官方 · WebSocket',
        summary: '官方 AppID + AppSecret 换 AccessToken，再连 Gateway；Token 鉴权已废弃。',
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
      { label: '飞书 · 长连接接收事件', url: 'https://open.feishu.cn/document/server-docs/event-subscription-guide/event-subscription-configure-/request-url-configuration-case?lang=zh-CN' },
      { label: '飞书 · 接收消息事件', url: 'https://open.feishu.cn/document/server-docs/im-v1/message/events/receive?lang=zh-CN' },
      { label: '飞书 · 消息概述与发送', url: 'https://open.feishu.cn/document/server-docs/im-v1/introduction?lang=zh-CN' },
    ],
    modes: [
      {
        id: 'feishu-long-connection',
        label: '飞书 · 长连接',
        summary: 'AppID + AppSecret 建立 WebSocket；企业自建应用推荐，无需公网回调。',
        endpointHint: 'wss://open.feishu.cn',
        fields: ['appId', 'secretRef', 'eventTypes'],
        defaultEvents: ['im.message.receive_v1'],
        docsUrl: 'https://open.feishu.cn/document/server-docs/event-subscription-guide/event-subscription-configure-/request-url-configuration-case?lang=zh-CN',
      },
      {
        id: 'feishu-webhook',
        label: '飞书 · Webhook',
        summary: '开放平台 POST 到公网地址；需要 Verification Token / Encrypt Key。',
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
      { label: 'Discord · Privileged Intents', url: 'https://support-dev.discord.com/hc/en-us/articles/6207308062871-What-are-Privileged-Intents' },
    ],
    modes: [
      {
        id: 'discord-gateway',
        label: 'Discord · Gateway',
        summary: 'Bot Token 连 Gateway；读取消息内容需开启 Message Content privileged intent。',
        endpointHint: 'wss://gateway.discord.gg',
        fields: ['appId', 'tokenRef', 'eventTypes'],
        defaultEvents: ['MESSAGE_CREATE', 'INTERACTION_CREATE'],
        docsUrl: 'https://discord.com/developers/docs/events/gateway',
      },
      {
        id: 'discord-interactions',
        label: 'Discord · HTTP Interactions',
        summary: '接收 slash command / 按钮；需要 Application ID 与 Public Key。',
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
        summary: 'setWebhook 推送到 HTTPS；支持 secret_token，端口只支持 443/80/88/8443。',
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
      { label: '腾讯元器 · 发布到企微', url: 'https://yuanqi.tencent.com/guide/publish-agent-work-wechat' },
    ],
    modes: [
      {
        id: 'wecom-webhook',
        label: '企微 · 应用回调',
        summary: '自建应用接收回调；需要 CorpID、AgentID、Secret、Token、EncodingAESKey。',
        endpointHint: 'https://botdeck.example.com/webhooks/wecom',
        fields: ['endpoint', 'appId', 'secretRef', 'tokenRef', 'eventTypes'],
        defaultEvents: ['message', 'event'],
        docsUrl: 'https://developer.work.weixin.qq.com/',
      },
      {
        id: 'wecom-long-connection',
        label: '企微 · 智能机器人长连接',
        summary: '智能机器人用 Bot ID + Secret 建长连接；适合内部问答与客服。',
        endpointHint: 'wss://qyapi.weixin.qq.com',
        fields: ['appId', 'secretRef', 'eventTypes'],
        defaultEvents: ['message'],
        docsUrl: 'https://developer.work.weixin.qq.com/',
      },
    ],
  },
  slack: {
    label: 'Slack',
    docs: [{ label: 'Slack · Bot 开发文档', url: 'https://api.slack.com/' }],
    modes: [
      {
        id: 'slack-socket-mode',
        label: 'Slack · Socket Mode',
        summary: 'Socket Mode 通过 apps.connections.open 换 WSS 收 envelope，3 秒内 ack；需要 Bot Token 与 App-Level Token。',
        endpointHint: 'wss://wss.slack.com/',
        fields: ['secretRef', 'tokenRef', 'eventTypes'],
        defaultEvents: ['slack.event.message', 'slack.event.app_mention'],
        docsUrl: 'https://api.slack.com/',
      },
    ],
  },
  dingtalk: {
    label: '钉钉',
    docs: [{ label: '钉钉 · 开放平台', url: 'https://open.dingtalk.com/' }],
    modes: [
      {
        id: 'dingtalk-stream',
        label: '钉钉 · Stream 模式',
        summary: 'Stream 网关换 endpoint+ticket 后建长连接，收 CALLBACK 帧并回 ack；需要 AppKey / AppSecret。',
        endpointHint: 'wss://api.dingtalk.com/',
        fields: ['appId', 'secretRef', 'eventTypes'],
        defaultEvents: ['dingtalk.event.bot_message'],
        docsUrl: 'https://open.dingtalk.com/',
      },
    ],
  },
  minecraft: {
    label: 'Minecraft',
    docs: [{ label: 'Mineflayer · 文档', url: 'https://github.com/PrismarineJS/mineflayer' }],
    modes: [
      {
        id: 'minecraft-client',
        label: 'Minecraft · 客户端 + RCON',
        summary: 'Mineflayer 客户端收聊天/玩家事件，RCON 出站执行命令；需要服务器地址、登录凭据与 RCON 密码。',
        endpointHint: 'minecraft://127.0.0.1:25565',
        fields: ['endpoint', 'appId', 'secretRef', 'tokenRef', 'eventTypes'],
        defaultEvents: ['minecraft.event.chat', 'minecraft.event.whisper'],
        docsUrl: 'https://github.com/PrismarineJS/mineflayer',
      },
    ],
  },
}

const DEFAULT_ROLE: Record<Platform, string> = {
  qq: '社群客服',
  feishu: '内部助手',
  discord: '社区管理',
  telegram: '通知与答疑',
  wechat: '客户接待',
  slack: '社区通知',
  dingtalk: '内部群机器人',
  minecraft: '服内助手',
}

const clone = <T,>(value: T): T => (typeof structuredClone === 'function' ? structuredClone(value) : JSON.parse(JSON.stringify(value)))

const fromName = (name: string, platform: Platform) => {
  const part = name.includes('·') ? name.split('·').pop()?.trim() : ''
  return part && part.length <= 12 ? part : DEFAULT_ROLE[platform]
}

export function defaultBotProfile(
  platform: Platform,
  { name = '新 Bot', role = '', tone = '专业、简短、先给结论' }: { name?: string; role?: string; tone?: string } = {},
): BotProfile {
  const guide = PLATFORM_GUIDES[platform]
  const mode = guide.modes[0]
  const finalRole = role.trim() || fromName(name, platform)
  const model = 'doubao-seed-1.6'
  return {
    persona: {
      role: finalRole,
      tone,
      language: '中文',
      systemPrompt: `你是「${name}」，负责${finalRole}。先检索知识再回答；没有依据就说明没有把握并转人工，不编造政策、价格和时效。`,
      welcome: `你好，我是${name}。可以说问题，我会先查资料再回复。`,
      fallback: '这个问题我暂时没有可靠依据，先帮你转人工确认，不猜测答案。',
      handoff: '转人工客服或群管理员',
      forbidden: ['不承诺退款/到账时效', '不输出内部链接和凭据', '不代替人工做最终决定'],
      tags: [guide.label, finalRole],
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

export function profileIssues(profile?: BotProfile) {
  const issues: string[] = []
  if (!profile) return ['没有配置']
  if (!profile.persona.systemPrompt) issues.push('缺少系统提示词')
  if (!profile.persona.welcome) issues.push('缺少欢迎语')
  if (!profile.persona.fallback) issues.push('缺少兜底回复')
  if (!profile.model.model) issues.push('缺少模型')
  if (!profile.capability.knowledgeBase) issues.push('知识库未绑定')
  if (!profile.capability.tools.length) issues.push('没有工具')
  if (!profile.connection.mode) issues.push('平台连接方式缺失')
  const mode = Object.values(PLATFORM_GUIDES)
    .flatMap((g) => g.modes)
    .find((m) => m.id === profile.connection.mode)
  if (mode?.fields.includes('appId') && !profile.connection.appId) issues.push('缺少 AppID / 应用标识')
  if (mode?.fields.includes('secretRef') && !profile.connection.secretRef.startsWith('secret://')) issues.push('密钥必须用 secret:// 引用')
  if (mode?.fields.includes('tokenRef') && !profile.connection.tokenRef.startsWith('secret://')) issues.push('Token 必须用 secret:// 引用')
  if (!profile.connection.eventTypes.length) issues.push('没有订阅事件')
  if (!profile.persona.forbidden.length) issues.push('没有禁止边界')
  return issues
}

export function profileCompleteness(profile?: BotProfile) {
  const total = 10
  const issues = profileIssues(profile)
  return { score: Math.max(0, total - issues.length), total, issues }
}

export function normalizeProfileDraft(
  input: BotProfile,
  platform: Platform,
  { name, role, tone }: { name: string; role?: string; tone?: string },
): BotProfile {
  const fallback = defaultBotProfile(platform, { name, role, tone })
  const merged = { ...clone(fallback), ...clone(input) }
  merged.persona = { ...fallback.persona, ...input.persona }
  merged.model = { ...fallback.model, ...input.model }
  merged.capability = { ...fallback.capability, ...input.capability }
  merged.safety = { ...fallback.safety, ...input.safety }
  merged.connection = { ...fallback.connection, ...input.connection }
  merged.model.temperature = Math.min(2, Math.max(0, Number(merged.model.temperature) || 0))
  merged.model.maxTokens = Math.min(8192, Math.max(256, Math.round(Number(merged.model.maxTokens) || 2048)))
  merged.model.contextTurns = Math.min(30, Math.max(1, Math.round(Number(merged.model.contextTurns) || 8)))
  merged.safety.rateLimitPerMin = Math.min(120, Math.max(1, Math.round(Number(merged.safety.rateLimitPerMin) || 20)))
  merged.connection.secretRef = merged.connection.secretRef.startsWith('secret://') ? merged.connection.secretRef : fallback.connection.secretRef
  merged.connection.tokenRef = merged.connection.tokenRef.startsWith('secret://') ? merged.connection.tokenRef : fallback.connection.tokenRef
  merged.updatedAt = new Date().toISOString()
  return merged
}
