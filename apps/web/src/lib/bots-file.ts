/**
 * bots.json 的只读视图：项目声明了哪几个平台入口，以及**每一条能不能被核心读起来**。
 *
 * 为什么在 Web 侧解析：`bots.json` 是项目文件，`fs.read` 能读到；核心没有一条命令
 * 返回它（bot.list 只给已登记与已声明的 id / name / platform，**没有 url**）。
 *
 * 判据对着 `crates/hbot-rpc/src/app/runtime/config/` 写：
 *
 * - 启动路径是严格的（`reader.rs` 的 `read_bot_config`）：缺 `id`、平台拼错，
 *   或对应平台缺 `url` / `appId` / `clientSecret` / `token` / `port` / `customBot`
 *   —— 一律 -32002，这个 bot **起不来**。面板必须照这个口径报，否则就是
 *   "界面 ✓、点启动就红"。
 * - 未知字段只**告警不失败**（`warnings.rs` 的 `deserialize_with_warnings`）：
 *   `_` 开头的备注键静默放过，其它未知键 `tracing::warn` 后继续解析。
 *   所以未知键这里只当备注（`notes`），**不**判成问题 —— 那会是假红灯。
 * - `bots` 字段本身有 `#[serde(default)]`（`schema.rs` 的 `BotsFile`）：不写等于空数组，不是错误。
 * - `id` 必填（`schema.rs` 的 `BotEntry`，没有 default）。查找是**字符串比较**
 *   （`reader.rs`：`entry.id.trim() == bot_id.to_string()`），而
 *   `BotId::to_string()` 是小写带连字符的规范形式 —— 写成大写或 32 位裸 hex
 *   虽然能被 `Uuid::parse_str` 解析，却**匹配不上任何 bot**，这条要报出来。
 *
 * 安全口径：这里**只**判 token / clientSecret **在不在**，值一个字节都不读出来、
 * 不带进界面（它们只在核心与 keyring 之间流动）。
 */

/** 核心认的平台标识（`runtime/mod.rs` 的 `platform_list()`）。拼错一律 -32002。 */
export const BOT_PLATFORMS = [
  'onebot11',
  'qq_official',
  'local',
  'wecom',
  'feishu',
  'dingtalk',
  'telegram',
  'discord',
  'webhook',
  'custom',
] as const

/** 缺省平台：不写 `platform` 等价于 `onebot11`（`config/mod.rs` 与 `reader.rs` 的唯一判定点）。 */
export const DEFAULT_PLATFORM = 'onebot11'

/** 一条渠道在界面上的三态。 */
export type ChannelState =
  /** 字段齐、平台认，核心能读起来（`qq_official` 也在这一档）。 */
  | 'ready'
  /** 核心会拒绝这一条（-32002）：面板必须显示原因，不能显示对勾。 */
  | 'problem'
  /** `local`：合法，但不连任何真实平台（试跑用）。 */
  | 'local'

/** 一条渠道行的展示面。**没有** token / clientSecret 字段：值不进这个结构。 */
export interface ChannelRow {
  /** 在 `bots[]` 里的下标（报错时指回文件位置）。 */
  index: number
  /** 清单里写的 id（原样，未 trim：出错时要让用户看见自己写的什么）。 */
  id: string
  /** 展示名；空 = 让界面用 id 兜底。 */
  name: string
  /** 生效平台（缺省已经补成 `onebot11`）。 */
  platform: string
  /** 生效的连接地址：只有 `onebot11` 会有值，其余平台恒空串。 */
  url: string
  /** 非密钥连接提示（custom 的清单 id、回调平台的本机端口）；没有则空串。 */
  detail: string
  state: ChannelState
  /** 这一行为什么起不来（`state === 'problem'` 时非空）。 */
  issue: string
  /** 怎么改。 */
  suggestion: string
  /** 不挡启动、但用户应该知道的事。 */
  notes: string[]
}

/** 文件级解析结果：读不成就是 `ok:false`（面板显示原因，而不是假装"没有渠道"）。 */
export type ChannelsParse =
  | { ok: true; rows: ChannelRow[] }
  | { ok: false; reason: string }

/** `bots[]` 里已知的字段（`schema.rs` 的 `BOT_ENTRY_FIELDS`）；只用来识别"未知键"，不参与解析。 */
const ENTRY_FIELDS = [
  'id',
  'url',
  'token',
  'appId',
  'clientSecret',
  'selfId',
  'port',
  'agentId',
  'encryptKey',
  'apiBase',
  'customBot',
  'name',
  'platform',
  'limits',
]

/** `bots[].limits` 里已知的字段（`schema.rs` 的 `BOT_LIMITS_FIELDS`）。 */
const LIMITS_FIELDS = ['memoryMb', 'handlerTimeoutMs', 'jobBudgetMs']

/** 规范 UUID 形态（小写、带连字符）：这正是 `BotId::to_string()` 的输出。 */
const CANONICAL_UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null
}

function text(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

/** 字段"在不在"：只看有没有非空字符串，**不读值**（token / clientSecret 走这条）。 */
function present(value: unknown): boolean {
  return typeof value === 'string' && value.trim().length > 0
}

/** 把一个 id 归一到规范 UUID 形态；不是 UUID 就给 `null`。 */
function canonicalUuid(raw: string): string | null {
  let trimmed = raw.trim().toLowerCase()
  if (trimmed.startsWith('urn:uuid:')) trimmed = trimmed.slice('urn:uuid:'.length)
  if (trimmed.startsWith('{') && trimmed.endsWith('}')) trimmed = trimmed.slice(1, -1)
  const bare = trimmed.replace(/-/g, '')
  if (!/^[0-9a-f]{32}$/.test(bare)) return null
  const groups = [bare.slice(0, 8), bare.slice(8, 12), bare.slice(12, 16), bare.slice(16, 20), bare.slice(20)]
  return groups.join('-')
}

/** 一条渠道行的构造：问题与备注分开收集，最后合成 issue/suggestion/state。 */
interface Draft {
  problems: { message: string; suggestion: string }[]
  notes: string[]
}

function problem(draft: Draft, message: string, suggestion: string): void {
  draft.problems.push({ message, suggestion })
}

/** 回调类平台（webhook / feishu / wecom）要求本机监听端口 1..=65535。 */
function checkPort(draft: Draft, raw: unknown, platform: string): void {
  if (raw === undefined || raw === null) {
    problem(draft, '缺 port：platform = ' + platform + ' 时必须给本机回调监听端口（-32002）', '')
    return
  }
  if (typeof raw !== 'number' || !Number.isInteger(raw) || raw < 1 || raw > 65535) {
    problem(draft, 'port 不合法：必须是 1..=65535 的整数（-32002）', '')
  }
}

/** 企业微信 `agentId` 在 bots.json 里是字符串整数（核心按 `as_str` 再 parse）。 */
function isIntegerText(value: unknown): boolean {
  return typeof value === 'string' && /^-?\d+$/.test(value.trim())
}

/** `bots[].limits`：三个字段都是可选非负整数；只有类型错会让核心 -32002。 */
function checkLimits(draft: Draft, value: unknown): void {
  const limits = record(value)
  if (limits === null) {
    problem(draft, 'limits 类型不对：应为对象（-32002）', '')
    return
  }
  for (const key of Object.keys(limits)) {
    if (LIMITS_FIELDS.includes(key) || key.startsWith('_')) continue
    draft.notes.push('limits 里的未知字段 ' + key + '：核心只告警，这项限额不会生效')
  }
  for (const key of LIMITS_FIELDS) {
    const raw = limits[key]
    if (raw === undefined) continue
    if (typeof raw !== 'number' || !Number.isInteger(raw) || raw < 0) {
      problem(draft, 'limits.' + key + ' 类型不对：应为非负整数（-32002）', '')
    }
  }
  if (limits.memoryMb === 0) {
    // 核心把 0 夹到 1 MiB，不报错 —— 但用户以为写了 0 会得到"无限制"。
    draft.notes.push('limits.memoryMb 写 0 会被核心夹到 1 MiB（不是"无限制"）')
  }
}

/**
 * 逐条判断：类型 → 平台 → 该平台必填 → id 可匹配性。
 *
 * 顺序按"核心真正会先撞上的那道"排：serde 的类型错最先，然后是平台分支，
 * 最后是 `read_bot_config` 的 id 查找（它只发生在 `bot_start` 时）。
 */
function checkEntry(index: number, entry: Record<string, unknown>): ChannelRow {
  const draft: Draft = { problems: [], notes: [] }

  for (const key of Object.keys(entry)) {
    if (ENTRY_FIELDS.includes(key) || key.startsWith('_')) continue
    draft.notes.push('未知字段 ' + key + '：核心只告警、不会失败（_ 开头的备注键连告警都没有）')
  }

  const rawId = entry.id
  if (typeof rawId !== 'string') {
    problem(
      draft,
      rawId === undefined
        ? '缺 id：核心解析这条会直接报 missing field id（-32002），这个 bot 起不来'
        : 'id 类型不对：应为字符串（核心 -32002）',
      '写 bots 表里那个 UUID，例如 22222222-2222-4222-8222-222222222222',
    )
  }

  const rawPlatform = entry.platform
  let platform: string = DEFAULT_PLATFORM
  if (rawPlatform !== undefined) {
    if (typeof rawPlatform !== 'string') {
      problem(
        draft,
        'platform 类型不对：应为字符串，写成对象同样是 -32002（不会静默降档成 onebot11）',
        '改成字符串：onebot11 / qq_official / local',
      )
    } else if (rawPlatform.trim().length === 0) {
      problem(
        draft,
        'platform 是空串：核心不会把它当"没写"，而是当成不认识的平台报 -32002',
        '留空就删掉这个键；要写就写 onebot11 / qq_official / local',
      )
    } else {
      platform = rawPlatform.trim()
      if (!(BOT_PLATFORMS as readonly string[]).includes(platform)) {
        problem(
          draft,
          'platform = ' + platform + ' 不认识：允许 ' + BOT_PLATFORMS.join(' / ') + '（不写等价于 onebot11）',
          '按平台目录选 ' + BOT_PLATFORMS.join(' / ') + ' 之一',
        )
      }
    }
  }

  // ws 是这次审计发现的错字段：核心的字段表里没有它，写了只会被当成未知键告警。
  if (entry.ws !== undefined) {
    if (platform === 'onebot11' && !present(entry.url)) {
      problem(
        draft,
        '地址写在了 ws 上，但核心读的是 url：ws 是未知字段，只告警不生效，这个 bot 仍会因缺 url 报 -32002',
        '把 ws 这个键改名为 url（值不用动）',
      )
    } else {
      draft.notes.push('ws 是未知字段：核心读 url，这个键只告警、不生效')
    }
  }

  const url = text(entry.url)
  if (platform === 'onebot11') {
    if (entry.url === undefined) {
      problem(
        draft,
        '缺 url：platform = onebot11 时必须给 OneBot 11 正向 WebSocket 地址（-32002）',
        '加一个 url 键，值形如 ws://127.0.0.1:3001',
      )
    } else if (typeof entry.url !== 'string') {
      problem(draft, 'url 类型不对：应为字符串（-32002）', '')
    } else if (url.trim().length === 0) {
      problem(
        draft,
        'url 是空串：核心把"空串"与"没写"分开报，两者都起不来（-32002）',
        '写 ws://127.0.0.1:3001',
      )
    } else if (!url.trim().startsWith('ws://') && !url.trim().startsWith('wss://')) {
      problem(
        draft,
        'url 必须以 ws:// 或 wss:// 开头，收到 ' + url.trim(),
        'OneBot 11 走正向 WebSocket；http:// 连不上',
      )
    }
  } else if (url.trim().length > 0) {
    draft.notes.push('填了 url，但 ' + platform + ' 不使用它')
  }

  // 各平台启动路径的必填字段（`bots_doc::validate_connection`）。平台名都不认识时
  // 不再按某个平台补必填，避免把一条错误裂成五条。
  const knownPlatform = (BOT_PLATFORMS as readonly string[]).includes(platform)
  if (knownPlatform && platform === 'qq_official') {
    if (!present(entry.appId)) {
      problem(draft, '缺 appId：platform = qq_official 时必填（-32002）', 'QQ 开放平台机器人后台的 AppID')
    }
    if (!present(entry.clientSecret)) {
      problem(
        draft,
        '缺 clientSecret：platform = qq_official 时必填（-32002）',
        'QQ 开放平台机器人后台的 AppSecret（只在后台重置时显示）',
      )
    }
  } else if (knownPlatform && platform === 'webhook') {
    if (!present(entry.token)) {
      problem(draft, '缺 token：platform = webhook 时必填（入站/出站 HMAC 密钥，-32002）', '')
    }
    checkPort(draft, entry.port, 'webhook')
  } else if (knownPlatform && platform === 'telegram') {
    if (!present(entry.token)) {
      problem(draft, '缺 token：platform = telegram 时必填（BotFather 的 bot token，-32002）', '')
    }
  } else if (knownPlatform && platform === 'feishu') {
    if (!present(entry.appId) || !present(entry.clientSecret)) {
      problem(draft, '缺 appId / clientSecret：platform = feishu 时两者都必填（-32002）', '')
    }
    if (!present(entry.token)) {
      problem(draft, '缺 token：platform = feishu 时必填（事件订阅 Verification Token，-32002）', '')
    }
    checkPort(draft, entry.port, 'feishu')
  } else if (knownPlatform && platform === 'wecom') {
    for (const key of ['appId', 'clientSecret', 'token', 'agentId', 'encryptKey']) {
      if (!present(entry[key])) {
        problem(draft, '缺 ' + key + '：platform = wecom 时必填（-32002）', '')
      }
    }
    if (present(entry.agentId) && !isIntegerText(entry.agentId)) {
      problem(draft, 'agentId 必须是整数（-32002）', '企业微信应用 AgentID')
    }
    checkPort(draft, entry.port, 'wecom')
  } else if (knownPlatform && platform === 'dingtalk') {
    if (!present(entry.appId) || !present(entry.clientSecret)) {
      problem(draft, '缺 appId / clientSecret：platform = dingtalk 时两者都必填（-32002）', '')
    }
  } else if (knownPlatform && platform === 'discord') {
    if (!present(entry.appId) || !present(entry.token)) {
      problem(draft, '缺 appId / token：platform = discord 时两者都必填（-32002）', '')
    }
  } else if (knownPlatform && platform === 'custom') {
    if (!present(entry.customBot)) {
      problem(
        draft,
        '缺 customBot：platform = custom 时必填（-32002）',
        '写 `.hbot/custom-bots/<id>/bot.json` 的清单 id，例如 demo',
      )
    } else if (!/^[a-z][a-z0-9-]{1,39}$/.test(text(entry.customBot).trim())) {
      problem(
        draft,
        'customBot 不合法：只能小写字母开头，2–40 位小写字母/数字/连字符（-32002）',
        '改成清单目录名，例如 demo',
      )
    }
  }

  if (platform === 'qq_official') {
    if (present(entry.token)) {
      draft.notes.push('填了 token，但 qq_official 不用 Bearer token（只有 onebot11 用）')
    }
  } else if (platform === 'local') {
    for (const key of ['token', 'appId', 'clientSecret']) {
      if (present(entry[key])) draft.notes.push('填了 ' + key + '，但 local 不需要、也不会使用')
    }
  } else if (platform === 'onebot11') {
    if (present(entry.appId) || present(entry.clientSecret)) {
      draft.notes.push('填了 appId/clientSecret，但 onebot11 不用它们（那是 qq_official 的字段）')
    }
  } else if (platform === 'custom') {
    for (const key of ['token', 'appId', 'clientSecret', 'encryptKey']) {
      if (present(entry[key])) {
        draft.notes.push('填了 ' + key + '，但 custom 不使用这些字段：连接参数由项目清单的 env 提供')
      }
    }
  }

  if (entry.selfId !== undefined && entry.selfId !== null) {
    if (typeof entry.selfId !== 'number' || !Number.isInteger(entry.selfId)) {
      problem(draft, 'selfId 类型不对：应为整数（i64），核心 -32002', '')
    } else if (platform !== 'onebot11') {
      draft.notes.push('填了 selfId，但它只对 onebot11 有意义')
    }
  }

  if (entry.name !== undefined && typeof entry.name !== 'string') {
    problem(draft, 'name 类型不对：应为字符串（-32002）', '')
  }

  if (entry.limits !== undefined) checkLimits(draft, entry.limits)

  // id 的可匹配性：核心是按字符串找条目的，不是按 UUID 相等。
  if (typeof rawId === 'string') {
    const trimmed = rawId.trim()
    if (trimmed.length === 0) {
      problem(draft, 'id 是空串：任何 bot 都找不到这一条', '写 bots 表里的那个 UUID')
    } else {
      const canonical = canonicalUuid(trimmed)
      if (canonical === null) {
        problem(
          draft,
          'id 不是 UUID，收到 ' + trimmed + '：核心按 id 字符串查找条目，写错就永远匹配不上',
          '写 bots 表里那个 UUID（资源管理器里 bot 条目的 id）',
        )
      } else if (canonical !== trimmed || !CANONICAL_UUID.test(trimmed)) {
        problem(
          draft,
          'id 的写法与规范形式不一致（核心做字符串比较，不会先归一化）：它永远匹配不上任何 bot',
          '改成 ' + canonical,
        )
      }
    }
  }

  const state: ChannelState =
    draft.problems.length > 0 ? 'problem' : platform === 'local' ? 'local' : 'ready'
  const first = draft.problems[0]
  const customBot = text(entry.customBot).trim()
  const port = typeof entry.port === 'number' ? entry.port : null
  const detail =
    platform === 'custom' && customBot.length > 0
      ? '清单 ' + customBot
      : ['webhook', 'feishu', 'wecom'].includes(platform) && port !== null
        ? '本机端口 ' + port
        : ''
  return {
    index,
    id: text(rawId),
    name: text(entry.name),
    platform,
    // local / qq_official 的 url 一律显示空串：界面若显示它，用户会以为真去连了。
    url: platform === 'onebot11' ? url.trim() : '',
    detail,
    state,
    issue: first === undefined ? '' : first.message,
    suggestion: first === undefined ? '' : first.suggestion,
    notes: draft.notes,
  }
}

/**
 * 把 bots.json 解析成渠道行。
 *
 * 读不成（语法错、顶层不是对象、bots 不是数组、某条不是对象）返回 `ok:false` + 原因：
 * 面板要能显示"这份文件没读成"，而不是显示一个空列表让用户以为"没声明渠道"。
 *
 * 不抛异常：这是用户手写的文件，写坏是最常见的输入。
 */
export function parseChannels(raw: string): ChannelsParse {
  let value: unknown
  try {
    value = JSON.parse(raw)
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error)
    return { ok: false, reason: 'bots.json 不是合法 JSON：' + detail }
  }
  const root = record(value)
  if (root === null) {
    return { ok: false, reason: 'bots.json 的顶层必须是对象（形如 { "bots": [] }）' }
  }
  // `bots` 有 serde default：不写 = 空数组，不是错误。
  if (root.bots === undefined) return { ok: true, rows: [] }
  if (!Array.isArray(root.bots)) {
    return { ok: false, reason: 'bots 必须是数组（核心 -32002：invalid type，不是"没有渠道"）' }
  }
  const rows: ChannelRow[] = []
  const seen = new Map<string, number>()
  for (const [index, item] of root.bots.entries()) {
    const entry = record(item)
    if (entry === null) {
      // Vec<BotEntry> 反序列化遇到非对象会整体失败：不是"跳过这一条"。
      return { ok: false, reason: 'bots[' + index + '] 不是对象：核心会整体拒绝这份 bots.json（-32002）' }
    }
    const row = checkEntry(index, entry)
    const key = row.id.trim()
    if (key.length > 0) {
      const first = seen.get(key)
      if (first !== undefined) {
        row.notes.push('id 与 bots[' + first + '] 重复：核心只用第一条，这一条会被遮蔽')
      } else {
        seen.set(key, index)
      }
    }
    rows.push(row)
  }
  return { ok: true, rows }
}

/** 面板标题用的摘要：ready / local / problem 各几条。 */
export function channelCounts(rows: readonly ChannelRow[]): {
  ready: number
  local: number
  problem: number
  total: number
} {
  let ready = 0
  let local = 0
  let problem = 0
  for (const row of rows) {
    if (row.state === 'ready') ready += 1
    else if (row.state === 'local') local += 1
    else problem += 1
  }
  return { ready, local, problem, total: rows.length }
}
