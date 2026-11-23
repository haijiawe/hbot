import { Icon } from './Icon'
import { PlatformCapabilityLibrary } from './PlatformCapabilityLibrary'
import { PLATFORM_GUIDES, profileCompleteness, type ConnectionMode } from '../botProfiles'
import type { CatalogModeInfo } from '../adaptersApi'
import type { BotProfile, BotSafetySettings, BotConnectionSettings, Platform } from '../types'

export type ProfileSection = 'persona' | 'model' | 'knowledge' | 'safety' | 'connection'

const ALL_SECTIONS: ProfileSection[] = ['persona', 'model', 'knowledge', 'safety', 'connection']

const TOOL_OPTIONS = [
  { id: 'knowledge.search', label: '知识检索', desc: '召回工坊知识库并附引用' },
  { id: 'handoff', label: '转人工', desc: '命中兜底或高风险时转群管理员' },
  { id: 'order.query', label: '订单查询', desc: '只读订单状态，不返回完整手机号' },
  { id: 'ticket.create', label: '建工单', desc: '把未解决问题落到工单队列' },
  { id: 'web.search', label: '网页搜索', desc: '需要时效信息时联网检索' },
  { id: 'calculator', label: '计算器', desc: '运费、折扣、报价等算术' },
  { id: 'faq.match', label: 'FAQ 匹配', desc: '高频问题优先走固定答案' },
  { id: 'image.ocr', label: '图片识别', desc: '识别用户上传的截图/单据' },
]

const MODEL_OPTIONS = ['doubao-seed-1.6', 'doubao-pro-32k', 'doubao-lite-32k', 'gpt-4o-mini']

/** 事件预设：id 用目录口径（platform.event.*），label 仅作展示，不把原生事件名当 id 存。 */
const EVENT_PRESETS: Record<Platform, [string, string][]> = {
  qq: [
    ['message', 'message'],
    ['notice', 'notice'],
    ['request', 'request'],
    ['GROUP_AT_MESSAGE_CREATE', '群@消息'],
    ['DIRECT_MESSAGE_CREATE', '私聊消息'],
  ],
  feishu: [
    ['im.message.receive_v1', 'im.message.receive_v1'],
    ['im.message.reaction.created_v1', 'reaction.created_v1'],
    ['im.chat.member.bot.added_v1', 'member.bot.added'],
  ],
  discord: [
    ['MESSAGE_CREATE', 'MESSAGE_CREATE'],
    ['INTERACTION_CREATE', 'INTERACTION'],
    ['GUILD_MEMBER_ADD', 'GUILD_MEMBER_ADD'],
    ['MESSAGE_REACTION_ADD', 'REACTION_ADD'],
  ],
  telegram: [
    ['message', 'message'],
    ['callback_query', 'callback_query'],
    ['inline_query', 'inline_query'],
    ['chat_member', 'chat_member'],
  ],
  wechat: [
    ['message', 'message'],
    ['event', 'event'],
    ['change_contact', 'change_contact'],
    ['change_external_contact', '外部联系人'],
  ],
  slack: [
    ['slack.event.message', 'message 公屏消息'],
    ['slack.event.app_mention', 'app_mention @机器人'],
    ['slack.event.reaction_added', 'reaction_added 表情回应'],
    ['slack.event.member_joined_channel', 'member_joined_channel 入群'],
  ],
  dingtalk: [['dingtalk.event.bot_message', 'bot_message 群聊消息']],
  minecraft: [
    ['minecraft.event.chat', 'chat 公屏聊天'],
    ['minecraft.event.whisper', 'whisper 私聊'],
    ['minecraft.event.player_join', 'player_join 进服'],
    ['minecraft.event.player_quit', 'player_quit 离服'],
    ['minecraft.event.death', 'death 死亡事件'],
    ['minecraft.event.kicked', 'kicked 被踢出'],
  ],
}

const splitList = (value: string) =>
  value
    .split(/[,，\n]/)
    .map((x) => x.trim())
    .filter(Boolean)

const joinList = (value: string[]) => value.join('、')

export function BotProfileEditor({
  value,
  onChange,
  platform,
  name,
  sections = ALL_SECTIONS,
  modesOverride,
}: {
  value: BotProfile
  onChange: (next: BotProfile) => void
  platform: Platform
  name: string
  sections?: ProfileSection[]
  /** 运行层目录返回的模式列表；缺省时回退本地 PLATFORM_GUIDES */
  modesOverride?: CatalogModeInfo[]
}) {
  const guide = PLATFORM_GUIDES[platform]
  const modeList: ConnectionMode[] = (modesOverride && modesOverride.length
    ? modesOverride.map((m) => ({
        id: m.id as ConnectionMode['id'],
        label: m.label || m.id,
        summary: m.summary || '',
        endpointHint: m.endpointHint || '',
        fields: (m.fields || []) as ConnectionMode['fields'],
        defaultEvents: m.defaultEvents || [],
        docsUrl: m.docsUrl || '',
      }))
    : guide.modes)
  const activeMode = modeList.find((m) => m.id === value.connection.mode) || modeList[0]
  const check = profileCompleteness(value)

  const setPersona = (patch: Partial<BotProfile['persona']>) => onChange({ ...value, persona: { ...value.persona, ...patch } })
  const setModel = (patch: Partial<BotProfile['model']>) => onChange({ ...value, model: { ...value.model, ...patch } })
  const setCapability = (patch: Partial<BotProfile['capability']>) => onChange({ ...value, capability: { ...value.capability, ...patch } })
  const setSafety = (patch: Partial<BotSafetySettings>) => onChange({ ...value, safety: { ...value.safety, ...patch } })
  const setConnection = (patch: Partial<BotConnectionSettings>) => onChange({ ...value, connection: { ...value.connection, ...patch } })
  const secretInvalid = (v: string) => v.trim() !== '' && !v.startsWith('secret://')

  const toggleTool = (id: string) => {
    const next = value.capability.tools.includes(id)
      ? value.capability.tools.filter((x) => x !== id)
      : [...value.capability.tools, id]
    setCapability({ tools: next })
  }

  const chooseMode = (modeId: BotProfile['connection']['mode']) => {
    const mode = modeList.find((m) => m.id === modeId)
    if (!mode) return
    setConnection({
      mode: mode.id,
      endpoint: mode.endpointHint,
      eventTypes: [...mode.defaultEvents],
      docsUrl: mode.docsUrl,
      verified: false,
    })
  }

  const renderPersona = () => (
    <section className="profile-section" key="persona">
      <div className="profile-section-head">
        <div>
          <h4>人设与回答边界</h4>
          <p>这段内容就是 Bot 的系统提示词，决定它是谁、怎么答、什么时候转人工。</p>
        </div>
        <span className="chip">系统提示词</span>
      </div>
      <div className="form-grid">
        <div className="field">
          <label>角色</label>
          <input value={value.persona.role} onChange={(e) => setPersona({ role: e.target.value })} placeholder="例如：社群客服 / 售后顾问" />
        </div>
        <div className="field">
          <label>语气</label>
          <input value={value.persona.tone} onChange={(e) => setPersona({ tone: e.target.value })} placeholder="例如：专业、简短、先给结论" />
        </div>
        <div className="field">
          <label>语言</label>
          <select value={value.persona.language} onChange={(e) => setPersona({ language: e.target.value })}>
            <option>中文</option>
            <option>中文 + English</option>
            <option>跟随用户</option>
          </select>
        </div>
        <div className="field">
          <label>标签</label>
          <input value={joinList(value.persona.tags)} onChange={(e) => setPersona({ tags: splitList(e.target.value) })} />
          <span className="field-hint">用于实例列表筛选，逗号分隔</span>
        </div>
      </div>
      <div className="field">
        <label>系统提示词</label>
        <textarea rows={6} value={value.persona.systemPrompt} onChange={(e) => setPersona({ systemPrompt: e.target.value })} />
        <span className="field-hint">建议写清：职责、知识来源、不能做什么、何时转人工；保存后随实例配置持久化。</span>
      </div>
      <div className="form-grid">
        <div className="field">
          <label>欢迎语</label>
          <input value={value.persona.welcome} onChange={(e) => setPersona({ welcome: e.target.value })} />
        </div>
        <div className="field">
          <label>兜底回复</label>
          <input value={value.persona.fallback} onChange={(e) => setPersona({ fallback: e.target.value })} />
        </div>
        <div className="field">
          <label>转人工方式</label>
          <input value={value.persona.handoff} onChange={(e) => setPersona({ handoff: e.target.value })} placeholder="例如：@群管理员 / 工单队列" />
        </div>
        <div className="field">
          <label>禁止事项</label>
          <input value={joinList(value.persona.forbidden)} onChange={(e) => setPersona({ forbidden: splitList(e.target.value) })} />
          <span className="field-hint">逗号分隔，会拼进策略审查与回复前检查</span>
        </div>
      </div>
    </section>
  )

  const renderModel = () => (
    <section className="profile-section" key="model">
      <div className="profile-section-head">
        <div>
          <h4>模型与推理参数</h4>
          <p>按实例配置模型、温度、上下文轮数和输出上限；默认可被运行层环境变量覆盖。</p>
        </div>
        <span className="chip">模型</span>
      </div>
      <div className="form-grid">
        <div className="field">
          <label>供应商</label>
          <input value={value.model.provider} onChange={(e) => setModel({ provider: e.target.value })} />
        </div>
        <div className="field">
          <label>模型</label>
          <select value={value.model.model} onChange={(e) => setModel({ model: e.target.value })}>
            {MODEL_OPTIONS.map((m) => (
              <option key={m}>{m}</option>
            ))}
            {!MODEL_OPTIONS.includes(value.model.model) && <option>{value.model.model}</option>}
          </select>
        </div>
        <div className="field">
          <label>温度 {value.model.temperature.toFixed(2)}</label>
          <input type="range" min={0} max={2} step={0.05} value={value.model.temperature} onChange={(e) => setModel({ temperature: Number(e.target.value) })} />
          <span className="field-hint">客服场景建议 0.2–0.4；创意场景再调高。</span>
        </div>
        <div className="field">
          <label>最大输出 tokens</label>
          <input type="number" min={256} max={8192} step={128} value={value.model.maxTokens} onChange={(e) => setModel({ maxTokens: Number(e.target.value) })} />
        </div>
        <div className="field">
          <label>上下文轮数</label>
          <input type="number" min={1} max={30} value={value.model.contextTurns} onChange={(e) => setModel({ contextTurns: Number(e.target.value) })} />
          <span className="field-hint">只保留最近 N 轮，控制成本与串话。</span>
        </div>
      </div>
    </section>
  )

  const renderKnowledge = () => (
    <section className="profile-section" key="knowledge">
      <div className="profile-section-head">
        <div>
          <h4>知识与工具</h4>
          <p>决定 Bot 能查什么、做什么。工具越多，权限与失败兜底越要收紧。</p>
        </div>
        <span className="chip">{value.capability.tools.length} 个工具</span>
      </div>
      <div className="form-grid">
        <div className="field">
          <label>知识库 / 数据源</label>
          <input value={value.capability.knowledgeBase} onChange={(e) => setCapability({ knowledgeBase: e.target.value })} placeholder="例如：FAQ 知识库 / 商品手册" />
        </div>
        <div className="field">
          <label>触发方式</label>
          <input value={joinList(value.capability.triggers)} onChange={(e) => setCapability({ triggers: splitList(e.target.value) })} />
          <span className="field-hint">@机器人、私聊、关键词等，逗号分隔</span>
        </div>
      </div>
      <div className="field">
        <label>工具权限</label>
        <div className="tool-grid">
          {TOOL_OPTIONS.map((tool) => (
            <button
              type="button"
              key={tool.id}
              className="tool-card"
              data-active={value.capability.tools.includes(tool.id)}
              onClick={() => toggleTool(tool.id)}
            >
              <span className="tool-check">{value.capability.tools.includes(tool.id) ? '✓' : '+'}</span>
              <span>
                <b>{tool.label}</b>
                <small>{tool.desc}</small>
              </span>
            </button>
          ))}
        </div>
      </div>
      <div className="form-grid">
        <div className="field">
          <label>命令</label>
          <input value={joinList(value.capability.commands)} onChange={(e) => setCapability({ commands: splitList(e.target.value) })} />
          <span className="field-hint">例如 /help、/reset、/handoff</span>
        </div>
        <div className="field">
          <label>会话能力</label>
          <div className="toggle-line">
            <button type="button" className="mini-switch" data-on={value.capability.memory} onClick={() => setCapability({ memory: !value.capability.memory })}>
              <span className="switch" data-on={value.capability.memory} />
              记住上下文
            </button>
            <button type="button" className="mini-switch" data-on={value.capability.autoReply} onClick={() => setCapability({ autoReply: !value.capability.autoReply })}>
              <span className="switch" data-on={value.capability.autoReply} />
              自动回复
            </button>
          </div>
        </div>
      </div>
    </section>
  )

  const renderSafety = () => (
    <section className="profile-section" key="safety">
      <div className="profile-section-head">
        <div>
          <h4>安全与权限</h4>
          <p>限制频率、脱敏、群范围和管理员；这些是上线前的下限，不靠提示词自觉。</p>
        </div>
        <span className="chip">上线检查</span>
      </div>
      <div className="form-grid">
        <div className="field">
          <label>内容过滤</label>
          <select value={value.safety.contentFilter} onChange={(e) => setSafety({ contentFilter: e.target.value as BotSafetySettings['contentFilter'] })}>
            <option>关闭</option>
            <option>标准</option>
            <option>严格</option>
          </select>
        </div>
        <div className="field">
          <label>每分钟限流</label>
          <input type="number" min={1} max={120} value={value.safety.rateLimitPerMin} onChange={(e) => setSafety({ rateLimitPerMin: Number(e.target.value) })} />
        </div>
        <div className="field">
          <label>允许群 / 会话</label>
          <input value={joinList(value.safety.allowedGroups)} onChange={(e) => setSafety({ allowedGroups: splitList(e.target.value) })} placeholder="留空 = 不限制，建议上线前填" />
        </div>
        <div className="field">
          <label>管理员</label>
          <input value={joinList(value.safety.adminUsers)} onChange={(e) => setSafety({ adminUsers: splitList(e.target.value) })} placeholder="例如：@张三、user_id" />
        </div>
      </div>
      <div className="field">
        <button type="button" className="switch-row" onClick={() => setSafety({ piiMasking: !value.safety.piiMasking })}>
          <span className="switch" data-on={value.safety.piiMasking} />
          <span>
            <b>{value.safety.piiMasking ? '手机号 / 地址 / 订单号脱敏' : '不脱敏（不建议）'}</b>
            <small>回复与日志里默认打码，只有管理员能看完整值。</small>
          </span>
        </button>
      </div>
    </section>
  )

  const renderConnection = () => (
    <section className="profile-section" key="connection">
      <div className="profile-section-head">
        <div>
          <h4>平台接入与凭据</h4>
          <p>模式来自各平台官方文档；凭据只保存 secret:// 引用，不把 Secret 写进 bots.json。</p>
        </div>
        <span className="chip">{guide.label}</span>
      </div>

      <div className="mode-list">
        {modeList.map((mode) => (
          <div key={mode.id} className="mode-card" data-active={value.connection.mode === mode.id}>
            <button type="button" className="mode-main" onClick={() => chooseMode(mode.id)}>
              <span className="mode-radio">{value.connection.mode === mode.id ? '●' : '○'}</span>
              <span className="mode-copy">
                <b>{mode.label}</b>
                <small>{mode.summary}</small>
              </span>
            </button>
            <a href={mode.docsUrl} target="_blank" rel="noreferrer" className="mode-doc">
              官方文档 <Icon name="arrow" size={11} />
            </a>
          </div>
        ))}
      </div>

      <div className="conn-note">
        <b>{activeMode.label}</b>
        <span>{activeMode.summary}</span>
      </div>

      <div className="form-grid">
        {activeMode.fields.includes('endpoint') && (
          <div className="field">
            <label>接入地址</label>
            <input value={value.connection.endpoint} onChange={(e) => setConnection({ endpoint: e.target.value })} placeholder={activeMode.endpointHint} />
            <span className="field-hint">Webhook 必须是公网 HTTPS；长连接/轮询由 SDK 决定。</span>
          </div>
        )}
        {activeMode.fields.includes('appId') && (
          <div className="field">
            <label>{platform === 'discord' ? 'Application ID' : platform === 'wechat' ? 'CorpID / Bot ID' : 'AppID / 应用标识'}</label>
            <input value={value.connection.appId} onChange={(e) => setConnection({ appId: e.target.value })} placeholder="官方后台里复制" />
          </div>
        )}
        {activeMode.fields.includes('secretRef') && (
          <div className="field">
            <label>Secret 引用</label>
            <input
              value={value.connection.secretRef}
              onChange={(e) => setConnection({ secretRef: e.target.value })}
              placeholder={`secret://${platform}/app-secret`}
              data-invalid={secretInvalid(value.connection.secretRef)}
            />
            <span className="field-hint" data-invalid={secretInvalid(value.connection.secretRef)}>
              {secretInvalid(value.connection.secretRef) ? '必须是 secret:// 引用，不能把真实密钥写在这里' : '只允许 secret:// 引用；真实值放 .env 或密钥托管，保存时服务端会校验。'}
            </span>
          </div>
        )}
        {activeMode.fields.includes('tokenRef') && (
          <div className="field">
            <label>Token 引用</label>
            <input
              value={value.connection.tokenRef}
              onChange={(e) => setConnection({ tokenRef: e.target.value })}
              placeholder={`secret://${platform}/token`}
              data-invalid={secretInvalid(value.connection.tokenRef)}
            />
            <span className="field-hint" data-invalid={secretInvalid(value.connection.tokenRef)}>
              {secretInvalid(value.connection.tokenRef) ? '必须是 secret:// 引用，不能把真实 Token 写在这里' : 'Webhook 验签 / 回调 Token，同样只存引用。'}
            </span>
          </div>
        )}
      </div>

      {platform === 'minecraft' && (
        <div className="form-grid">
          <div className="field">
            <label>登录方式</label>
            <select value={value.connection.auth || 'offline'} onChange={(e) => setConnection({ auth: e.target.value })}>
              <option value="offline">offline（离线验证）</option>
              <option value="microsoft">microsoft（正版账号）</option>
            </select>
          </div>
          <div className="field">
            <label>客户端版本</label>
            <input
              value={value.connection.version || ''}
              onChange={(e) => setConnection({ version: e.target.value })}
              placeholder="例如 1.20.4"
            />
          </div>
          <div className="field">
            <label>RCON 主机</label>
            <input
              value={value.connection.rconHost || ''}
              onChange={(e) => setConnection({ rconHost: e.target.value })}
              placeholder="缺省复用服务器地址"
            />
          </div>
          <div className="field">
            <label>RCON 端口</label>
            <input
              type="number"
              min={1}
              max={65535}
              value={value.connection.rconPort ?? ''}
              onChange={(e) => setConnection({ rconPort: e.target.value === '' ? null : Number(e.target.value) })}
              placeholder="例如 25575"
            />
          </div>
        </div>
      )}

      <div className="field">
        <label>订阅事件</label>
        <input value={joinList(value.connection.eventTypes)} onChange={(e) => setConnection({ eventTypes: splitList(e.target.value) })} />
        <div className="event-presets">
          {(EVENT_PRESETS[platform] || []).map(([id, label]) => (
            <button
              type="button"
              key={id}
              className="event-chip"
              data-active={value.connection.eventTypes.includes(id)}
              onClick={() =>
                setConnection({
                  eventTypes: value.connection.eventTypes.includes(id)
                    ? value.connection.eventTypes.filter((x) => x !== id)
                    : [...value.connection.eventTypes, id],
                })
              }
            >
              {label}
            </button>
          ))}
        </div>
        <span className="field-hint">只订阅真正要处理的事件；Discord 的 MESSAGE_CONTENT 需要在开发者后台单独申请。</span>
      </div>

      <div className="docs-row">
        <span>官方文档</span>
        {guide.docs.map((doc) => (
          <a key={doc.url} href={doc.url} target="_blank" rel="noreferrer">
            {doc.label} <Icon name="arrow" size={11} />
          </a>
        ))}
      </div>

      <PlatformCapabilityLibrary
        platform={platform}
        profile={value}
        modeId={value.connection.mode}
        compact
      />

      <div className="verify-row">
        <button type="button" className="switch-row" onClick={() => setConnection({ verified: !value.connection.verified })}>
          <span className="switch" data-on={value.connection.verified} />
          <span>
            <b>{value.connection.verified ? '已联调通过' : '待联调'}</b>
            <small>只是人工标记，不会代替真实连接测试；接入适配器后应改为自动健康检查。</small>
          </span>
        </button>
      </div>
    </section>
  )

  return (
    <div className="profile-editor">
      <div className="profile-progress">
        <span className="profile-progress-label">
          配置完备度 <b>{check.score}/{check.total}</b>
        </span>
        <span className="profile-progress-bar">
          <i style={{ width: `${(check.score / check.total) * 100}%` }} />
        </span>
        <span className="profile-progress-note">
          {check.issues.length ? `待补：${check.issues[0]}${check.issues.length > 1 ? ` 等 ${check.issues.length} 项` : ''}` : '配置字段已齐全，仍需真实联调'}
        </span>
        {platform && <span className="chip mono">{name || '未命名'}</span>}
      </div>

      {sections.includes('persona') && renderPersona()}
      {sections.includes('model') && renderModel()}
      {sections.includes('knowledge') && renderKnowledge()}
      {sections.includes('safety') && renderSafety()}
      {sections.includes('connection') && renderConnection()}

      {sections.includes('connection') && check.issues.length > 0 && (
        <div className="profile-issues">
          <b>上线前还要补</b>
          <ul>
            {check.issues.map((issue) => (
              <li key={issue}>{issue}</li>
            ))}
          </ul>
        </div>
      )}
    </div>
  )
}
