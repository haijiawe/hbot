/**
 * 清单（hbot.json）的只读视图模型 + **与核心同口径的校验**。
 *
 * 为什么在 Web 侧解析：`hbot.json` 是项目的声明层，核心目前没有一条命令返回它
 * （能力面只有 `docs/07` 的设计表）。读文件用现成的 `fs.read`，解析与校验放在这里
 * 一个纯函数里，测试可以直接喂字符串。
 *
 * ## 校验是"消灭假绿灯"的那一半
 *
 * 核心的 `Manifest` 与它的每个子结构都带 `#[serde(deny_unknown_fields)]`
 * （`crates/hbot-code/src/manifest.rs:77,114,160,291,311,333,353`）：未知键、类型错、
 * 超限、坏 `ws` —— **一律整个项目加载失败**，报 `HBOT_MANIFEST_INVALID`。
 * 所以界面不能"宽松解析之后照常显示已声明"：那会让用户看到 ✓ 而核心起不来。
 * 这里的每一条判据都对着 Rust 源码写，并在注释里给出对照位置。
 *
 * ## 反过来也不能造出"假红灯"
 *
 * 有三处核心是**宽松**的，这里必须跟着宽松，否则界面会拒绝核心能接受的清单：
 *
 * 1. `platform.kind` 不是枚举（`manifest.rs:283-307`）：只有 `onebot11` 这一种拼写
 *    才要求 `ws`，其余拼写一律当元数据收下（`telegram` 也是合法的）。
 * 2. `ScheduleSpec` / `JobSpec` **没有** `deny_unknown_fields`
 *    （`bot_timer.rs:161-181`、`bot_jobs.rs:184-195`）：条目里的未知键核心静默忽略。
 * 3. `permissions.device.sub` 为空数组等价于"没声明"（`manifest.rs:337-338`），
 *    而 `platform.ws` 出现在非 `onebot11` 上是被容忍的（`manifest.rs:299-306`）。
 *
 * ## 判不了的一条，明确写出来
 *
 * `Manifest::validate` 还会检查 `entry` 指向的文件是否**存在**
 * （`manifest.rs:549-555`）。纯函数拿不到文件系统，这一条这里不判；
 * `botHealth` 用 `entrySource === null` 单独给 warn，两个判据不互相冒充。
 *
 * ## 三层求交（ADR-0005）
 *
 * 这里显示的是**声明**，不是装配、也不是授权。面板必须把这件事写出来 ——
 * 声明了 `ai: true` 但宿主没配模型时，运行时是 `HBOT_AI_UNAVAILABLE`，
 * 界面上不能显示成"已启用"。
 */

/** 一条校验问题。`path` 指回清单里的字段，`suggestion` 是修复动作（没有就是空串）。 */
export interface ManifestIssue {
  /** JSON 路径（`limits.handlerMs`）；空串表示问题在顶层。 */
  path: string
  /** 哪个判据不满足（人话，带硬上限）。 */
  message: string
  /** 怎么修；空串 = 没有更好的建议。 */
  suggestion: string
}

/** 一条能力在面板上的一行。 */
export interface CapabilityRow {
  /** 稳定的机器可读 id（测试与样式用，不参与展示）。 */
  id: string
  /** 中文名。 */
  label: string
  /** 是否在清单里声明。 */
  declared: boolean
  /** 声明里的关键参数（条数、目标、子能力）；没有就是空串。 */
  detail: string
  /** 从哪个字段读出来的，出错时能指回清单。 */
  source: string
}

/** 清单里的设备授权（`permissions.device`，第一层闸）。 */
export interface DeviceGrant {
  /** 声明的子能力，按清单原顺序（`screen` / `ocr` / `input` / `window` / `clipboard`）。 */
  sub: string[]
  /** 请求的应用白名单（只是提议，宿主设置里的那份才是另一半）。 */
  apps: string[]
}

/** 清单里的人设（`persona`，角色库写回的形状）。 */
export interface ManifestPersona {
  name: string
  title: string
  summary: string
  boundaries: string[]
  channels: string[]
  tags: string[]
  source: string
}

/** 清单视图。 */
export interface ManifestView {
  name: string
  /** 生效入口：清单没写就是核心的缺省值 `src/main.ts`（`manifest.rs:400`）。 */
  entry: string
  /** 平台标识；开放字符串，不是枚举。 */
  platform: string
  /** `platform.ws`；只有 `onebot11` 会用到，其余平台上是会被忽略的草稿残留。 */
  platformWs: string
  /** 授权过的 HTTP 源（`permissions.http`），已经去重并保留原顺序。 */
  httpHosts: string[]
  /** 设备授权（`permissions.device`）；`null` = 没声明。 */
  device: DeviceGrant | null
  /** 人设（`persona`）；`null` = 没声明。 */
  persona: ManifestPersona | null
  limits: { handlerMs: number | null; heapMb: number | null; maxPendingJobs: number | null; quotaMb: number | null }
  capabilities: CapabilityRow[]
  /** 声明了几项能力（`declared` 为真的行数）。 */
  declaredCount: number
}

/** 解析结果。失败时 `reason` 是首条人话，`issues` 是完整清单（界面可逐条列）。 */
export type ManifestParse =
  | { ok: true; view: ManifestView }
  | { ok: false; reason: string; issues: ManifestIssue[] }

// ---------------------------------------------------------------------------
// 硬上限：每一个都抄自 Rust 常量，改这里之前先改那边（或反之），别让两处各自演化。
// ---------------------------------------------------------------------------

/** `hbot_code::MAX_HANDLER_MS`：handler 墙钟预算上限。 */
export const MAX_HANDLER_MS = 2000
/** `hbot_code::MAX_HEAP_MB`：isolate 堆上限。 */
export const MAX_HEAP_MB = 64
/** `hbot_code::MAX_PENDING_JOBS`：未完成作业数上限。 */
export const MAX_PENDING_JOBS = 1024
/** `hbot_code::MAX_FILE_QUOTA_MB`：项目内累计占用上限（0 = 不限）。 */
export const MAX_FILE_QUOTA_MB = 1024
/** `hbot_core::MAX_SCHEDULES`：计划表条数上限。 */
export const MAX_SCHEDULES = 16
/** `hbot_core::MAX_SCHEDULE_NAME_BYTES`：计划名字节上限。 */
export const MAX_SCHEDULE_NAME_BYTES = 64
/** `hbot_core::MIN_INTERVAL_MS`：`every` 间隔下限。 */
export const MIN_INTERVAL_MS = 1000
/** `hbot_core::MAX_INTERVAL_MS`：`every` 间隔上限（一天）。 */
export const MAX_INTERVAL_MS = 86_400_000
/** `hbot_core::DAY_MS`：一天毫秒数，`atMsOfDay` 的上界（开区间）。 */
export const DAY_MS = 86_400_000
/** `hbot_core::MIN_UTC_OFFSET_MINUTES`：UTC-12:00。 */
export const MIN_UTC_OFFSET_MINUTES = -720
/** `hbot_core::MAX_UTC_OFFSET_MINUTES`：UTC+14:00。 */
export const MAX_UTC_OFFSET_MINUTES = 840
/** `hbot_core::MAX_JOB_TYPES`：作业类型数上限。 */
export const MAX_JOB_TYPES = 32
/** `hbot_core::MAX_JOB_NAME_BYTES`：作业名字节上限。 */
export const MAX_JOB_NAME_BYTES = 64
/** `hbot_core::MIN_JOB_BUDGET_MS`：单次作业预算下限。 */
export const MIN_JOB_BUDGET_MS = 1000
/** `hbot_core::MAX_JOB_BUDGET_MS`：单次作业预算上限。 */
export const MAX_JOB_BUDGET_MS = 600_000
/** `hbot_core::MAX_JOB_RETRIES`：失败重试次数上限。 */
export const MAX_JOB_RETRIES = 5
/** `hbot_core::MAX_WEBHOOK_ROUTES`：路由条数上限。 */
export const MAX_WEBHOOK_ROUTES = 8
/** `hbot_core::MAX_WEBHOOK_PATH_BYTES`：路由路径字节上限。 */
export const MAX_WEBHOOK_PATH_BYTES = 64
/** `hbot_core::MAX_WEBHOOK_SECRET_ENV_BYTES`：密钥环境变量名字节上限。 */
export const MAX_WEBHOOK_SECRET_ENV_BYTES = 64
/** `hbot_core::MIN_WEBHOOK_TIMEOUT_MS`：路由预算下限。 */
export const MIN_WEBHOOK_TIMEOUT_MS = 10
/** `hbot_core::MAX_WEBHOOK_TIMEOUT_MS`：路由预算上限（与 handlerMs 硬上限同值）。 */
export const MAX_WEBHOOK_TIMEOUT_MS = 2000
/** `hbot_core::MAX_CONVERSATION_ID_BYTES`：会话 ID 字节上限。 */
export const MAX_CONVERSATION_ID_BYTES = 128

/** 核心认的五个设备子能力（`hbot_core::DeviceCapability`，清单里是精确 snake_case）。 */
export const DEVICE_SUBS = ['screen', 'ocr', 'input', 'window', 'clipboard'] as const

/** 通知目标允许的会话类型：`unknown` 被 `validate_notify_target` 明确拒掉。 */
export const CONVERSATION_KINDS = ['private', 'group', 'channel'] as const

/** 缺省入口（`manifest.rs:400` 的 `DEFAULT_ENTRY`）。 */
const DEFAULT_ENTRY = 'src/main.ts'

/** 判定 `onebot11` 的那一个拼写（`manifest.rs:275`）。 */
const ONE_BOT_KIND = 'onebot11'

// 各层的已知字段。抄自 `deny_unknown_fields` 的结构体定义；少一个就是假红灯，多一个就是假绿灯。
const ROOT_FIELDS = ['name', 'entry', 'platform', 'permissions', 'limits', 'capabilities', 'persona']
const PLATFORM_FIELDS = ['kind', 'ws']
const LIMITS_FIELDS = ['handlerMs', 'heapMb', 'maxPendingJobs', 'quotaMb']
const CAPABILITY_FIELDS = ['state', 'ai', 'timer', 'jobs', 'send', 'notify', 'webhook']
const STATE_FIELDS = ['kv', 'history', 'sql', 'files', 'session']
const FILE_FIELDS = ['read', 'write']
const PERMISSION_FIELDS = ['http', 'device']
const DEVICE_FIELDS = ['sub', 'apps']
const NOTIFY_FIELDS = ['conversation', 'kind']
const WEBHOOK_FIELDS = ['path', 'secretEnv', 'timeoutMs']
const PERSONA_FIELDS = ['name', 'title', 'summary', 'boundaries', 'channels', 'tags', 'source']

/** 一个 UTF-8 字节数（Rust 的 `str::len()` 是字节而不是字符）。 */
const encoder = new TextEncoder()

function byteLength(value: string): number {
  return encoder.encode(value).length
}

/** 有没有控制字符（对应 `char::is_control()`，含 C0 与 C1 两段）。 */
function hasControlChar(value: string): boolean {
  // 与核心 `char::is_control()` 对齐，必须覆盖 C0 与 C1；不是误写的控制字符正则。
  // eslint-disable-next-line no-control-regex
  return /[\u0000-\u001F\u007F-\u009F]/.test(value)
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null
}

function text(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function num(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function bool(value: unknown): boolean {
  return value === true
}

function listLength(value: unknown): number {
  return Array.isArray(value) ? value.length : 0
}

/** 一个无符号整数（Rust 的 `u64`/`u32`：负数与小数都是类型错）。 */
function uint(value: unknown): number | null {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0 ? value : null
}

/** 一个有符号整数（Rust 的 `i32`）。 */
function int(value: unknown): number | null {
  return typeof value === 'number' && Number.isInteger(value) ? value : null
}

function describeType(value: unknown): string {
  if (value === null) return 'null'
  if (Array.isArray(value)) return '数组'
  if (typeof value === 'object') return '对象'
  if (typeof value === 'string') return '字符串'
  if (typeof value === 'number') return '数字'
  if (typeof value === 'boolean') return '布尔'
  return '未知类型'
}

function relative(path: string, key: string): string {
  return path.length === 0 ? key : path + '.' + key
}

function pushType(issues: ManifestIssue[], path: string, expected: string, actual: unknown): void {
  issues.push({ path, message: '类型不对：应为 ' + expected + '，实际是 ' + describeType(actual), suggestion: '' })
}

/**
 * 未知字段：核心带 `deny_unknown_fields`，多一个键整个项目就加载失败。
 *
 * `hints` 用来点名最常见的那几个错位（例如把设备能力写进 `capabilities`）。
 */
function checkUnknown(
  issues: ManifestIssue[],
  value: Record<string, unknown>,
  allowed: readonly string[],
  path: string,
  hints: Record<string, string> = {},
): void {
  for (const key of Object.keys(value)) {
    if (allowed.includes(key)) continue
    issues.push({
      path: relative(path, key),
      message: '未知字段：核心的清单结构带 deny_unknown_fields，整个项目会加载失败（HBOT_MANIFEST_INVALID）',
      suggestion: hints[key] ?? '',
    })
  }
}

/** 读一个必填字符串字段；缺了或类型不对就记一条并返回 `null`。 */
function requireText(issues: ManifestIssue[], obj: Record<string, unknown>, key: string, path: string): string | null {
  const field = relative(path, key)
  const value = obj[key]
  if (value === undefined) {
    issues.push({ path: field, message: '缺少必填字段', suggestion: '' })
    return null
  }
  if (typeof value !== 'string') {
    pushType(issues, field, '字符串', value)
    return null
  }
  return value
}

/** 读一个可选字符串字段（有但类型不对 → 记一条，返回 `null`）。 */
function optionalText(issues: ManifestIssue[], obj: Record<string, unknown>, key: string, path: string): string | null {
  const value = obj[key]
  if (value === undefined) return null
  if (typeof value !== 'string') {
    pushType(issues, relative(path, key), '字符串', value)
    return null
  }
  return value
}

/** 读一个可选布尔的字段；有但不是布尔 → 记一条。 */
function optionalBool(issues: ManifestIssue[], obj: Record<string, unknown>, key: string, path: string): boolean {
  const value = obj[key]
  if (value === undefined) return false
  if (typeof value !== 'boolean') {
    pushType(issues, relative(path, key), '布尔', value)
    return false
  }
  return value
}

/** 读一个可选数组；有但不是数组 → 记一条并当成空数组。 */
function optionalList(
  issues: ManifestIssue[],
  obj: Record<string, unknown>,
  key: string,
  path: string,
): unknown[] {
  const value = obj[key]
  if (value === undefined) return []
  if (!Array.isArray(value)) {
    pushType(issues, relative(path, key), '数组', value)
    return []
  }
  return value
}

// ---------------------------------------------------------------------------
// 逐个能力的判据（每条都在注释里给出 Rust 对照位置）
// ---------------------------------------------------------------------------

/** 计划名：非空、<=64 字节、无控制字符、不许首尾空白（`bot_timer.rs:275-302`）。 */
function checkScheduleName(issues: ManifestIssue[], name: string, path: string, seen: readonly string[]): void {
  const trimmed = name.trim()
  if (trimmed.length === 0) {
    issues.push({ path, message: '计划名不能为空', suggestion: '' })
    return
  }
  if (byteLength(trimmed) > MAX_SCHEDULE_NAME_BYTES) {
    issues.push({
      path,
      message: '计划名有 ' + byteLength(trimmed) + ' 字节，超过上限 ' + MAX_SCHEDULE_NAME_BYTES,
      suggestion: '',
    })
  }
  if (hasControlChar(trimmed)) issues.push({ path, message: '计划名含控制字符', suggestion: '' })
  if (trimmed !== name) {
    issues.push({ path, message: '计划名 `' + name + '` 首尾有空白', suggestion: '去掉首尾空白' })
  }
  if (seen.includes(name)) {
    issues.push({ path, message: '计划名 `' + name + '` 重复', suggestion: '同一项目里的计划名必须唯一' })
  }
}

/** 触发规则：`{kind:"every", everyMs}` 或 `{kind:"daily", atMsOfDay, utcOffsetMinutes}`（`bot_timer.rs:73-92,309-343`）。 */
function checkWhen(issues: ManifestIssue[], value: unknown, path: string): void {
  const when = record(value)
  if (when === null) {
    pushType(issues, path, '对象', value)
    return
  }
  const kind = when.kind
  if (kind === 'every') {
    const every = uint(when.everyMs)
    if (every === null) {
      pushType(issues, relative(path, 'everyMs'), '无符号整数', when.everyMs)
      return
    }
    if (every < MIN_INTERVAL_MS || every > MAX_INTERVAL_MS) {
      issues.push({
        path: relative(path, 'everyMs'),
        message:
          '间隔 ' + every + ' 毫秒超出 ' + MIN_INTERVAL_MS + '..=' + MAX_INTERVAL_MS + '（下限 1 秒、上限一天）',
        suggestion: '更密的触发走 onMessage 或作业池；大于一天用 kind:"daily" 表达',
      })
    }
    return
  }
  if (kind === 'daily') {
    const at = uint(when.atMsOfDay)
    if (at === null) {
      pushType(issues, relative(path, 'atMsOfDay'), '无符号整数', when.atMsOfDay)
    } else if (at >= DAY_MS) {
      issues.push({
        path: relative(path, 'atMsOfDay'),
        message: '一天内的偏移 ' + at + ' 必须小于 ' + DAY_MS,
        suggestion: '0 = 00:00:00.000，32400000 = 09:00',
      })
    }
    const offset = int(when.utcOffsetMinutes)
    if (offset === null) {
      pushType(issues, relative(path, 'utcOffsetMinutes'), '整数', when.utcOffsetMinutes)
    } else if (offset < MIN_UTC_OFFSET_MINUTES || offset > MAX_UTC_OFFSET_MINUTES) {
      issues.push({
        path: relative(path, 'utcOffsetMinutes'),
        message:
          'UTC 偏移 ' + offset + ' 分钟超出 ' + MIN_UTC_OFFSET_MINUTES + '..=' + MAX_UTC_OFFSET_MINUTES,
        suggestion: '北京时间写 480',
      })
    }
    return
  }
  issues.push({
    path: relative(path, 'kind'),
    message: '未知的触发类型：只有 every 与 daily 两种',
    suggestion: '写 { "kind": "every", "everyMs": 60000 } 或 { "kind": "daily", "atMsOfDay": 32400000, "utcOffsetMinutes": 480 }',
  })
}

/** 计划表：条数、逐条名字与规则、名字唯一（`bot_timer.rs:350-381`）。 */
function checkSchedules(issues: ManifestIssue[], value: unknown[]): void {
  const path = 'capabilities.timer'
  if (value.length > MAX_SCHEDULES) {
    issues.push({
      path,
      message: '声明了 ' + value.length + ' 个计划，超过上限 ' + MAX_SCHEDULES,
      suggestion: '',
    })
  }
  const seen: string[] = []
  value.forEach((item, index) => {
    const at = path + '[' + index + ']'
    const schedule = record(item)
    if (schedule === null) {
      pushType(issues, at, '对象', item)
      return
    }
    // ScheduleSpec 没有 deny_unknown_fields：未知键核心静默忽略，这里不报（否则就是假红灯）。
    const name = requireText(issues, schedule, 'name', at)
    if (name !== null) {
      checkScheduleName(issues, name, at + '.name', seen)
      seen.push(name)
    }
    if (schedule.when === undefined) {
      issues.push({
        path: at + '.when',
        message: '缺少必填字段（计划必须说清什么时候触发）',
        suggestion: '写成 { "name": "…", "when": { "kind": "every", "everyMs": 60000 } }',
      })
    } else {
      checkWhen(issues, schedule.when, at + '.when')
    }
    const conversation = optionalText(issues, schedule, 'conversation', at)
    if (conversation !== null) {
      if (conversation.trim().length === 0 || conversation.trim() !== conversation) {
        issues.push({
          path: at + '.conversation',
          message: '不能为空串或带首尾空白，收到 `' + conversation + '`',
          suggestion: '写平台会话的外部 ID（群号），不写就是只能 ctx.log、ctx.reply 会报 HBOT_TIMER_NO_TARGET',
        })
      }
    }
  })
}

/** 作业类型表：条数、名字、预算区间、重试上限、名字唯一（`bot_jobs.rs:353-380,462-498`）。 */
function checkJobs(issues: ManifestIssue[], value: unknown[]): void {
  const path = 'capabilities.jobs'
  if (value.length > MAX_JOB_TYPES) {
    issues.push({
      path,
      message: '声明了 ' + value.length + ' 种作业类型，超过上限 ' + MAX_JOB_TYPES,
      suggestion: '',
    })
  }
  const seen: string[] = []
  value.forEach((item, index) => {
    const at = path + '[' + index + ']'
    const spec = record(item)
    if (spec === null) {
      pushType(issues, at, '对象', item)
      return
    }
    // JobSpec 同样没有 deny_unknown_fields：未知键核心静默忽略。
    const name = requireText(issues, spec, 'name', at)
    if (name !== null) {
      const trimmed = name.trim()
      if (trimmed.length === 0) {
        issues.push({ path: at + '.name', message: '作业名不能为空', suggestion: '' })
      } else if (byteLength(trimmed) > MAX_JOB_NAME_BYTES) {
        issues.push({
          path: at + '.name',
          message: '作业名有 ' + byteLength(trimmed) + ' 字节，超过上限 ' + MAX_JOB_NAME_BYTES,
          suggestion: '',
        })
      }
      if (hasControlChar(trimmed)) issues.push({ path: at + '.name', message: '作业名含控制字符', suggestion: '' })
      if (trimmed !== name) issues.push({ path: at + '.name', message: '作业名首尾有空白', suggestion: '去掉首尾空白' })
      if (seen.includes(name)) {
        issues.push({ path: at + '.name', message: '作业类型 `' + name + '` 重复声明', suggestion: '' })
      }
      seen.push(name)
    }
    if (spec.budgetMs !== undefined) {
      const budget = uint(spec.budgetMs)
      if (budget === null) {
        pushType(issues, at + '.budgetMs', '无符号整数', spec.budgetMs)
      } else if (budget < MIN_JOB_BUDGET_MS || budget > MAX_JOB_BUDGET_MS) {
        issues.push({
          path: at + '.budgetMs',
          message: '预算 ' + budget + ' 毫秒超出 ' + MIN_JOB_BUDGET_MS + '..=' + MAX_JOB_BUDGET_MS,
          suggestion: '不写就是缺省 60000 毫秒',
        })
      }
    }
    if (spec.retries !== undefined) {
      const retries = uint(spec.retries)
      if (retries === null) {
        pushType(issues, at + '.retries', '无符号整数', spec.retries)
      } else if (retries > MAX_JOB_RETRIES) {
        issues.push({
          path: at + '.retries',
          message: '重试次数 ' + retries + ' 超过上限 ' + MAX_JOB_RETRIES,
          suggestion: '不写就是 0（不重试）',
        })
      }
    }
  })
}

/** 会话 ID：非空、<=128 字节、无控制字符、无首尾空白（`bot_egress.rs:243-260`）。 */
function checkConversation(issues: ManifestIssue[], id: string, path: string): void {
  if (id.trim().length === 0) {
    issues.push({ path, message: '目标会话 ID 不能为空', suggestion: '' })
    return
  }
  if (byteLength(id) > MAX_CONVERSATION_ID_BYTES) {
    issues.push({
      path,
      message: '目标会话 ID 有 ' + byteLength(id) + ' 字节，超过上限 ' + MAX_CONVERSATION_ID_BYTES,
      suggestion: '',
    })
  }
  if (hasControlChar(id)) issues.push({ path, message: '目标会话 ID 含控制字符', suggestion: '' })
  if (id.trim() !== id) issues.push({ path, message: '目标会话 ID 首尾有空白', suggestion: '去掉首尾空白' })
}

/** 通知目标：会话 ID + 类型必须写清（`bot_egress.rs:107-114,312-325`）。 */
function checkNotify(issues: ManifestIssue[], value: unknown): void {
  const path = 'capabilities.notify'
  const target = record(value)
  if (target === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, target, NOTIFY_FIELDS, path)
  const conversation = requireText(issues, target, 'conversation', path)
  if (conversation !== null) checkConversation(issues, conversation, path + '.conversation')
  const kind = requireText(issues, target, 'kind', path)
  if (kind !== null && !(CONVERSATION_KINDS as readonly string[]).includes(kind)) {
    issues.push({
      path: path + '.kind',
      message:
        kind === 'unknown'
          ? '会话类型写成了 unknown：主动消息没有入站事件可以继承类型，必须写清 private/group/channel'
          : '未知的会话类型 `' + kind + '`',
      suggestion: '写 private、group 或 channel',
    })
  }
}

/** 路由路径：`[a-z0-9-_/]`、不许前导/尾随 `/`、不许 `//`、不许 `.`/`..` 段、<=64 字节（`bot_webhook.rs:271-301`）。 */
function checkRoutePath(issues: ManifestIssue[], path: string, value: string): void {
  if (value.length === 0) {
    issues.push({ path, message: '路由路径不能为空', suggestion: '' })
    return
  }
  if (byteLength(value) > MAX_WEBHOOK_PATH_BYTES) {
    issues.push({
      path,
      message: '路由路径 ' + byteLength(value) + ' 字节，超过上限 ' + MAX_WEBHOOK_PATH_BYTES,
      suggestion: '',
    })
  }
  if (value.startsWith('/') || value.endsWith('/')) {
    issues.push({
      path,
      message: '路由路径 `' + value + '` 不能以 `/` 开头或结尾',
      suggestion: '写片段即可：tickets → POST /hook/<bot_id>/tickets',
    })
  }
  if (value.includes('//')) {
    issues.push({ path, message: '路由路径 `' + value + '` 不能含连续 `/`', suggestion: '' })
  }
  for (const segment of value.split('/')) {
    if (segment.length === 0 || segment === '.' || segment === '..') {
      issues.push({
        path,
        message: '路由路径 `' + value + '` 出现了空段、`.` 或 `..`',
        suggestion: '',
      })
      return
    }
  }
  const bad = Array.from(value).find((char) => !/[a-z0-9\-_/]/.test(char))
  if (bad !== undefined) {
    issues.push({
      path,
      message: '路由路径 `' + value + '` 含非法字符 `' + bad + '`（只允许 a-z 0-9 - _ /）',
      suggestion: '小写字母、数字、连字符、下划线、斜杠',
    })
  }
}

/** 密钥环境变量名：首字母 A-Z 或 `_`，其余 A-Z 0-9 `_`，<=64 字节（`bot_webhook.rs:307-335`）。 */
function checkSecretEnv(issues: ManifestIssue[], path: string, value: string): void {
  if (value.length === 0) {
    issues.push({ path, message: 'secretEnv 不能为空', suggestion: '' })
    return
  }
  if (byteLength(value) > MAX_WEBHOOK_SECRET_ENV_BYTES) {
    issues.push({
      path,
      message: 'secretEnv ' + value + ' 长度 ' + byteLength(value) + ' 字节，超过上限 ' + MAX_WEBHOOK_SECRET_ENV_BYTES,
      suggestion: '',
    })
    return
  }
  if (!/^[A-Z_]/.test(value)) {
    issues.push({
      path,
      message: 'secretEnv `' + value + '` 必须以大写字母或 `_` 开头（环境变量名惯例）',
      suggestion: '例如 HBOT_TICKETS_SECRET',
    })
    return
  }
  const bad = Array.from(value).find((char) => !/[A-Z0-9_]/.test(char))
  if (bad !== undefined) {
    issues.push({
      path,
      message: 'secretEnv `' + value + '` 含非法字符 `' + bad + '`（只允许 A-Z 0-9 _）',
      suggestion: '',
    })
  }
}

/** 路由表：条数、路径、密钥来源、预算区间、路径唯一（`bot_webhook.rs:338-362`）。 */
function checkWebhooks(issues: ManifestIssue[], value: unknown[]): void {
  const path = 'capabilities.webhook'
  if (value.length > MAX_WEBHOOK_ROUTES) {
    issues.push({
      path,
      message: '声明了 ' + value.length + ' 条 webhook 路由，超过上限 ' + MAX_WEBHOOK_ROUTES,
      suggestion: '',
    })
  }
  const seen: string[] = []
  value.forEach((item, index) => {
    const at = path + '[' + index + ']'
    const route = record(item)
    if (route === null) {
      pushType(issues, at, '对象', item)
      return
    }
    // WebhookRoute 带 deny_unknown_fields（bot_webhook.rs:72）。
    checkUnknown(issues, route, WEBHOOK_FIELDS, at)
    const routePath = requireText(issues, route, 'path', at)
    if (routePath !== null) {
      checkRoutePath(issues, at + '.path', routePath)
      if (seen.includes(routePath)) {
        issues.push({ path: at + '.path', message: '路由 `' + routePath + '` 重复声明', suggestion: '' })
      }
      seen.push(routePath)
    }
    const secretEnv = requireText(issues, route, 'secretEnv', at)
    if (secretEnv !== null) checkSecretEnv(issues, at + '.secretEnv', secretEnv)
    if (route.timeoutMs !== undefined) {
      const timeout = uint(route.timeoutMs)
      if (timeout === null) {
        pushType(issues, at + '.timeoutMs', '无符号整数', route.timeoutMs)
      } else if (timeout < MIN_WEBHOOK_TIMEOUT_MS || timeout > MAX_WEBHOOK_TIMEOUT_MS) {
        issues.push({
          path: at + '.timeoutMs',
          message:
            '必须在 ' + MIN_WEBHOOK_TIMEOUT_MS + '..=' + MAX_WEBHOOK_TIMEOUT_MS + ' 之间，收到 ' + timeout +
            '；路由只能收紧预算，不做静默压缩',
          suggestion: '',
        })
      }
    }
  })
}

/** 设备授权（`manifest.rs:333-349`）：子能力必须是那五个 snake_case 名字。 */
function checkDevice(issues: ManifestIssue[], value: unknown): void {
  const path = 'permissions.device'
  const grant = record(value)
  if (grant === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, grant, DEVICE_FIELDS, path)
  optionalList(issues, grant, 'sub', path).forEach((item, index) => {
    if (typeof item !== 'string') {
      pushType(issues, path + '.sub[' + index + ']', '字符串', item)
      return
    }
    if (!(DEVICE_SUBS as readonly string[]).includes(item)) {
      issues.push({
        path: path + '.sub[' + index + ']',
        message: '未知的设备子能力 `' + item + '`（清单里是精确的 snake_case）',
        suggestion: '只有 ' + DEVICE_SUBS.join(' / '),
      })
    }
  })
  optionalList(issues, grant, 'apps', path).forEach((item, index) => {
    if (typeof item !== 'string') pushType(issues, path + '.apps[' + index + ']', '字符串', item)
  })
}

/** 状态能力块（`manifest.rs:161-186`）。`files` 是结构体，不是布尔。 */
function checkState(issues: ManifestIssue[], value: unknown): void {
  const path = 'capabilities.state'
  const state = record(value)
  if (state === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, state, STATE_FIELDS, path)
  for (const key of ['kv', 'history', 'sql', 'session']) optionalBool(issues, state, key, path)
  const files = state.files
  if (files !== undefined) {
    const spec = record(files)
    if (spec === null) {
      issues.push({
        path: path + '.files',
        message: 'files 是结构体 { read, write }，不是' + describeType(files) + '：核心会当成类型错',
        suggestion: '写 { "read": true, "write": false }；两半都是 false 等于没声明',
      })
    } else {
      checkUnknown(issues, spec, FILE_FIELDS, path + '.files')
      for (const key of FILE_FIELDS) optionalBool(issues, spec, key, path + '.files')
    }
  }
}

/** 能力声明块（`manifest.rs:113-156`）。注意：**没有 device**。 */
function checkCapabilities(issues: ManifestIssue[], value: unknown): void {
  const path = 'capabilities'
  const capabilities = record(value)
  if (capabilities === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, capabilities, CAPABILITY_FIELDS, path, {
    device: '设备能力属于授权层：写到 permissions.device.sub，capabilities 里没有 device 这一项',
    events: '事件类能力已经落地为具名形状：timer / webhook 写数组，不要写 events 块',
    egress: '出口能力写成 capabilities.send（布尔）与 capabilities.notify（目标），没有 egress 块',
  })
  if (capabilities.state !== undefined) checkState(issues, capabilities.state)
  for (const key of ['ai', 'send']) optionalBool(issues, capabilities, key, path)
  const timer = capabilities.timer
  if (timer !== undefined) checkSchedules(issues, optionalList(issues, capabilities, 'timer', path))
  const jobs = capabilities.jobs
  if (jobs !== undefined) checkJobs(issues, optionalList(issues, capabilities, 'jobs', path))
  if (capabilities.notify !== undefined && capabilities.notify !== null) {
    checkNotify(issues, capabilities.notify)
  }
  const webhook = capabilities.webhook
  if (webhook !== undefined) checkWebhooks(issues, optionalList(issues, capabilities, 'webhook', path))
}

/** 人设块（`Manifest::persona`，角色库写回的形状）。 */
function checkPersona(issues: ManifestIssue[], value: unknown): void {
  const path = 'persona'
  const persona = record(value)
  if (persona === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, persona, PERSONA_FIELDS, path)
  const name = requireText(issues, persona, 'name', path)
  if (name !== null && name.trim().length === 0) {
    issues.push({ path: 'persona.name', message: '人设名不能为空', suggestion: '' })
  }
  for (const key of ['title', 'summary', 'source']) optionalText(issues, persona, key, path)
  for (const key of ['boundaries', 'channels', 'tags']) {
    optionalList(issues, persona, key, path).forEach((item, index) => {
      if (typeof item !== 'string') pushType(issues, path + '.' + key + '[' + index + ']', '字符串', item)
    })
  }
}

/** 授权块（`manifest.rs:310-329`）。 */
function checkPermissions(issues: ManifestIssue[], value: unknown): void {
  const path = 'permissions'
  const permissions = record(value)
  if (permissions === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, permissions, PERMISSION_FIELDS, path, {
    hosts: 'HTTP 源写在 permissions.http（数组）',
  })
  optionalList(issues, permissions, 'http', path).forEach((item, index) => {
    if (typeof item !== 'string') pushType(issues, path + '.http[' + index + ']', '字符串', item)
  })
  if (permissions.device !== undefined && permissions.device !== null) {
    checkDevice(issues, permissions.device)
  }
}

/** limits 四项（`manifest.rs:570-614`）。注意 quotaMb 的下界是 0（= 不限）。 */
function checkLimits(issues: ManifestIssue[], value: unknown): void {
  const path = 'limits'
  const limits = record(value)
  if (limits === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, limits, LIMITS_FIELDS, path)
  const ranges: readonly { key: string; min: number; max: number }[] = [
    { key: 'handlerMs', min: 1, max: MAX_HANDLER_MS },
    { key: 'heapMb', min: 1, max: MAX_HEAP_MB },
    { key: 'maxPendingJobs', min: 1, max: MAX_PENDING_JOBS },
    // 配额只判上界：0 是合法值（= 不限），别抄成 == 0 ||。
    { key: 'quotaMb', min: 0, max: MAX_FILE_QUOTA_MB },
  ]
  for (const range of ranges) {
    const raw = limits[range.key]
    if (raw === undefined) continue
    const field = path + '.' + range.key
    const parsed = uint(raw)
    if (parsed === null) {
      pushType(issues, field, '非负整数', raw)
      continue
    }
    if (parsed < range.min || parsed > range.max) {
      issues.push({
        path: field,
        message:
          '必须在 ' + range.min + '..=' + range.max + ' 之间，收到 ' + parsed +
          '；超过宿主硬上限直接报错，不做静默压缩' + (range.key === 'quotaMb' ? '（0 表示不限）' : ''),
        suggestion: '',
      })
    }
  }
}

/** platform 段（`manifest.rs:290-307`）：kind 是开放字符串，只有 onebot11 校验 ws。 */
function checkPlatform(issues: ManifestIssue[], value: unknown): void {
  const path = 'platform'
  const platform = record(value)
  if (platform === null) {
    pushType(issues, path, '对象', value)
    return
  }
  checkUnknown(issues, platform, PLATFORM_FIELDS, path)
  const kind = requireText(issues, platform, 'kind', path)
  if (kind !== null && kind.trim().length === 0) {
    issues.push({ path: path + '.kind', message: 'platform.kind 不能为空', suggestion: '' })
  }
  const ws = optionalText(issues, platform, 'ws', path)
  if (kind === ONE_BOT_KIND) {
    if (ws === null || ws.trim().length === 0) {
      issues.push({
        path: path + '.ws',
        message: 'platform.kind 为 "onebot11" 时 platform.ws 必填且不能为空（OneBot 11 通过正向 WS 连接）',
        suggestion: '例如 ws://127.0.0.1:3001',
      })
    } else if (!ws.startsWith('ws://') && !ws.startsWith('wss://')) {
      issues.push({
        path: path + '.ws',
        message: '必须是 ws:// 或 wss:// 开头，收到 `' + ws + '`',
        suggestion: '',
      })
    }
  }
}

/**
 * entry 的组件检查（`manifest.rs:529-548`）。
 *
 * 只拒 `..`、绝对路径与盘符前缀 —— 与核心一致：`.` 是允许的，重复的分隔符被
 * 跳过后也不算错。**不**检查文件是否存在：纯函数拿不到文件系统（见文件头）。
 */
function checkEntry(issues: ManifestIssue[], entry: string): void {
  const path = 'entry'
  if (entry.length === 0) {
    issues.push({ path, message: 'entry 不能为空', suggestion: '例如 src/main.ts' })
    return
  }
  if (/^[A-Za-z]:/.test(entry)) {
    issues.push({
      path,
      message: '必须是项目内相对路径，收到 `' + entry + '`（盘符前缀是宿主路径）',
      suggestion: '写项目内的模块 id，例如 src/main.ts',
    })
    return
  }
  if (entry.startsWith('/') || entry.startsWith('\\')) {
    issues.push({
      path,
      message: '必须是项目内相对路径，收到 `' + entry + '`（绝对路径被拒）',
      suggestion: '写项目内的模块 id，例如 src/main.ts',
    })
    return
  }
  // Windows 上 `\` 也是分隔符（PathBuf::components），所以两种都切。
  for (const component of entry.split(/[\\/]+/)) {
    if (component === '..') {
      issues.push({
        path,
        message: 'entry 不允许 `..`，收到 `' + entry + '`',
        suggestion: '',
      })
      return
    }
  }
}

/**
 * 整份清单的校验：返回**全部**问题（空数组 = 核心会接受）。
 *
 * 顺序：先是 serde 层（未知键/类型），再按 `Manifest::validate` 的判据顺序
 * （name → platform → limits → timer → notify → jobs → webhook → entry）。
 */
function checkManifest(root: Record<string, unknown>): ManifestIssue[] {
  const issues: ManifestIssue[] = []
  checkUnknown(issues, root, ROOT_FIELDS, '', {
    permissions: '',
  })
  const name = requireText(issues, root, 'name', '')
  if (name !== null && name.trim().length === 0) {
    issues.push({ path: 'name', message: 'name 不能为空', suggestion: '' })
  }
  if (root.platform === undefined) {
    issues.push({ path: 'platform', message: '缺少必填字段', suggestion: '写 { "kind": "local" } 用本地平台试跑' })
  } else {
    checkPlatform(issues, root.platform)
  }
  if (root.limits !== undefined) checkLimits(issues, root.limits)
  if (root.capabilities !== undefined) checkCapabilities(issues, root.capabilities)
  if (root.permissions !== undefined) checkPermissions(issues, root.permissions)
  if (root.persona !== undefined) checkPersona(issues, root.persona)
  const entry = optionalText(issues, root, 'entry', '')
  checkEntry(issues, entry === null ? DEFAULT_ENTRY : entry)
  return issues
}

/** 把问题清单压成一句人话（`parseManifest` 的 `reason`）。 */
function describeIssues(issues: readonly ManifestIssue[]): string {
  const first = issues[0]
  if (first === undefined) return ''
  const head = first.path.length === 0 ? first.message : first.path + ' ' + first.message
  const tail = first.suggestion.length === 0 ? '' : '；' + first.suggestion
  const more = issues.length > 1 ? '（另有 ' + (issues.length - 1) + ' 处问题）' : ''
  return head + tail + more
}

/**
 * 校验一份清单文本，返回全部问题（空数组 = 核心会接受它）。
 *
 * 这是**唯一**的判据实现：`parseManifest` 也走它，所以"界面显示已声明"与
 * "核心会加载"永远是同一个结论。
 */
export function validateManifest(raw: string): ManifestIssue[] {
  let value: unknown
  try {
    value = JSON.parse(raw)
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error)
    return [{ path: '', message: 'hbot.json 不是合法 JSON：' + detail, suggestion: '' }]
  }
  const root = record(value)
  if (root === null) {
    return [{ path: '', message: 'hbot.json 的顶层必须是对象，实际是 ' + describeType(value), suggestion: '' }]
  }
  return checkManifest(root)
}

/** `permissions.http` 是一个源列表；非字符串条目直接丢掉（不猜）。 */
function httpHostsOf(value: unknown): string[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const hosts: string[] = []
  for (const item of value) {
    if (typeof item !== 'string' || item.length === 0 || seen.has(item)) continue
    seen.add(item)
    hosts.push(item)
  }
  return hosts
}

/** 设备授权：`permissions.device`；子能力保留清单原顺序（去重）。 */
function deviceOf(permissions: Record<string, unknown>): DeviceGrant | null {
  const grant = record(permissions.device)
  if (grant === null) return null
  const subs: string[] = []
  for (const item of Array.isArray(grant.sub) ? grant.sub : []) {
    if (typeof item !== 'string' || subs.includes(item)) continue
    subs.push(item)
  }
  const apps: string[] = []
  for (const item of Array.isArray(grant.apps) ? grant.apps : []) {
    if (typeof item !== "string") continue
    apps.push(item)
  }
  return { sub: subs, apps }
}

/** 人设：`persona`；没声明返回 `null`，数组只保留字符串项。 */
function personaOf(value: unknown): ManifestPersona | null {
  const persona = record(value)
  if (persona === null) return null
  const listOf = (input: unknown): string[] =>
    Array.isArray(input) ? input.filter((item): item is string => typeof item === 'string') : []
  return {
    name: text(persona.name),
    title: text(persona.title),
    summary: text(persona.summary),
    boundaries: listOf(persona.boundaries),
    channels: listOf(persona.channels),
    tags: listOf(persona.tags),
    source: text(persona.source),
  }
}

/**
 * 把能力段摊平成面板要的行。顺序固定：先状态子能力，再动作与入站。
 *
 * 两个"照错字段就假绿"的地方在这里改对：
 * - `state.files` 的声明判据是 `read || write`（`bot_file.rs:67`），不是"有对象就算"；
 * - 设备能力来自 `permissions.device`（授权层），不是 `capabilities.device`（核心没这个字段）。
 */
function rowsOf(capabilities: Record<string, unknown>, permissions: Record<string, unknown>): CapabilityRow[] {
  const state = record(capabilities.state) ?? {}
  const files = record(state.files)
  const filesRead = files !== null && bool(files.read)
  const filesWrite = files !== null && bool(files.write)
  const filesDetail = filesRead && filesWrite ? '读 + 写' : filesRead ? '只读' : filesWrite ? '只写' : ''
  const device = deviceOf(permissions)
  const notify = record(capabilities.notify)
  const notifyDetail =
    notify === null
      ? ''
      : [text(notify.conversation), text(notify.kind)].filter((part) => part.length > 0).join(' · ')
  const timerCount = listLength(capabilities.timer)
  const jobCount = listLength(capabilities.jobs)
  const webhookCount = listLength(capabilities.webhook)
  const deviceDetail = device === null || device.sub.length === 0
    ? ''
    : device.sub.join(' / ') + (device.apps.length > 0 ? ' · ' + device.apps.length + ' 个应用' : '')
  return [
    { id: 'state.kv', label: '状态 KV', declared: bool(state.kv), detail: '', source: 'capabilities.state.kv' },
    { id: 'state.history', label: '消息历史', declared: bool(state.history), detail: '', source: 'capabilities.state.history' },
    { id: 'state.sql', label: 'SQL 读', declared: bool(state.sql), detail: '', source: 'capabilities.state.sql' },
    {
      id: 'state.files',
      label: '项目文件读写',
      declared: filesRead || filesWrite,
      detail: filesDetail,
      source: 'capabilities.state.files',
    },
    { id: 'state.session', label: '多步会话等待', declared: bool(state.session), detail: '', source: 'capabilities.state.session' },
    { id: 'ai', label: '模型调用', declared: bool(capabilities.ai), detail: '', source: 'capabilities.ai' },
    { id: 'timer', label: '定时器', declared: timerCount > 0, detail: timerCount > 0 ? timerCount + ' 条计划' : '', source: 'capabilities.timer' },
    { id: 'jobs', label: '后台作业', declared: jobCount > 0, detail: jobCount > 0 ? jobCount + ' 种类型' : '', source: 'capabilities.jobs' },
    { id: 'send', label: '主动发送', declared: bool(capabilities.send), detail: '', source: 'capabilities.send' },
    { id: 'notify', label: '通知目标', declared: notify !== null, detail: notifyDetail, source: 'capabilities.notify' },
    { id: 'webhook', label: '入站 Webhook', declared: webhookCount > 0, detail: webhookCount > 0 ? webhookCount + ' 条路由' : '', source: 'capabilities.webhook' },
    {
      id: 'device',
      label: '设备能力',
      // 空 sub 与 None 等价（manifest.rs:337-338）：那时 ctx.device 上不会长出符号。
      declared: device !== null && device.sub.length > 0,
      detail: deviceDetail,
      source: 'permissions.device',
    },
  ]
}

/** 视图映射（只在校验通过之后调用：进了这里就代表核心会接受这份清单）。 */
function viewOf(root: Record<string, unknown>): ManifestView {
  const capabilities = record(root.capabilities) ?? {}
  const permissions = record(root.permissions) ?? {}
  const limits = record(root.limits) ?? {}
  const platform = record(root.platform) ?? {}
  const rows = rowsOf(capabilities, permissions)
  return {
    name: text(root.name),
    entry: root.entry === undefined ? DEFAULT_ENTRY : text(root.entry),
    platform: text(platform.kind),
    platformWs: text(platform.ws),
    httpHosts: httpHostsOf(permissions.http),
    device: deviceOf(permissions),
    persona: personaOf(root.persona),
    limits: {
      handlerMs: num(limits.handlerMs),
      heapMb: num(limits.heapMb),
      maxPendingJobs: num(limits.maxPendingJobs),
      quotaMb: num(limits.quotaMb),
    },
    capabilities: rows,
    declaredCount: rows.filter((row) => row.declared).length,
  }
}

/**
 * 解析一份清单文本。
 *
 * 失败只返回人话（首条 `reason` + 完整 `issues`），不抛异常：这里读的是用户手写的
 * JSON，语法错是最常见的输入，界面要能显示"哪份文件没读成"，而不是让整块面板白屏。
 *
 * **校验不通过就是解析失败**：核心对未知键/超限/坏 ws 是一律拒绝整个项目加载，
 * 界面若照常显示"已声明"，用户看到的就是假绿灯。
 */
export function parseManifest(raw: string): ManifestParse {
  let value: unknown
  try {
    value = JSON.parse(raw)
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error)
    const issue: ManifestIssue = { path: '', message: 'hbot.json 不是合法 JSON：' + detail, suggestion: '' }
    return { ok: false, reason: issue.message, issues: [issue] }
  }
  const root = record(value)
  if (root === null) {
    const issue: ManifestIssue = {
      path: '',
      message: 'hbot.json 的顶层必须是对象，实际是 ' + describeType(value),
      suggestion: '',
    }
    return { ok: false, reason: issue.message, issues: [issue] }
  }
  const issues = checkManifest(root)
  if (issues.length > 0) return { ok: false, reason: describeIssues(issues), issues }
  return { ok: true, view: viewOf(root) }
}

/** 把 limits 里非 null 的项拼成一句摘要（面板副标题用）。 */
export function limitsSummary(view: ManifestView): string {
  const parts: string[] = []
  if (view.limits.handlerMs !== null) parts.push('handler ' + view.limits.handlerMs + ' ms')
  if (view.limits.heapMb !== null) parts.push('堆 ' + view.limits.heapMb + ' MB')
  if (view.limits.maxPendingJobs !== null) parts.push('待处理作业上限 ' + view.limits.maxPendingJobs)
  if (view.limits.quotaMb !== null) parts.push(view.limits.quotaMb === 0 ? '文件配额不限' : '文件配额 ' + view.limits.quotaMb + ' MB')
  return parts.join(' · ')
}
