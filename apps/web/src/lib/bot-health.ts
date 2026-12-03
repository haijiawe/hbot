/**
 * 首页的「能不能跑」判据：把清单、入口源码、bot 声明摊成一组可执行结论。
 *
 * 为什么不在组件里写 if：同一份判据要同时用于首页卡片、Agent 的建议（"为什么启动不了"）
 * 和侧栏计数。写在组件里就变成第二份真相 —— 三处口径一旦漂移，用户看到首页说"可以跑"
 * 而点击启动报 `HBOT_JOBS_*`，排障方向立刻被带偏。
 *
 * 四条硬口径：
 * 1. **声明不等于装配**（ADR-0005）：这里只判"清单写了没有、入口导出了没有"，
 *    宿主有没有装配（模型凭据、设备授权）运行时才知道，所以那类不在这里判。
 * 2. **读不到 ≠ 不合格**：入口文件还没读到（`entrySource === null`）只给 `warn`，
 *    因为清单可以先写、文件后建，把它判成失败会让新建项目一进来就是红的。
 * 3. **不知道 ≠ 通过**：渠道能不能被核心读起来，要看 `bots.json` 的 `url`/凭据。
 *    拿不到那些信息时给 `warn` 并指向「渠道」面 —— 原来这里只要平台名不是 `local`
 *    就打对勾，于是"平台名对、url 写错"在首页是全绿的，点启动才报 -32002（假绿灯）。
 * 4. **每一项都要能指路**：`goto` 是"去哪个面修"，`null` 表示界面上没有专门的修复入口。
 */

import type { ManifestIssue, ManifestView } from './bot-manifest'
import { channelCounts, parseChannels } from './bots-file'
import type { SidebarView } from './layout'

/** 三项状态：`ok` 通过、`warn` 能跑但有隐患、`todo` 缺了就跑不起来。 */
export type HealthState = 'ok' | 'warn' | 'todo'

export interface HealthItem {
  id: string
  /** 这一行在说哪件事（短句，名词结尾）。 */
  label: string
  state: HealthState
  /** 一句人话：合格时是事实，不合格时是修复动作。 */
  detail: string
  /** 点它跳到哪个面去修；`null` = 没有专面（要改文件）。 */
  goto: SidebarView | null
  /**
   * 修它要改哪个文件（**项目相对路径**）；`null` = 没有具体文件。
   *
   * 为什么单独给文件而不是让 goto 一肩挑：goto 只能到「面」，用户还得自己在资源管理器里
   * 翻；首页的「去修」拿这个字段直接 openFile，一跳就落到那个文件上。
   *
   * 必须是相对路径：fs.read 走核心的路径守卫（`crates/hbot-workspace` 的
   * `normalized_rel`），绝对路径会被 "absolute paths are not allowed" 拒掉。
   *
   * 为什么是可选的：`botHealth()` 的输出**一定**带它（`fileOf` 统一补，测试锁住这条），
   * 但别的调用方（`agent-suggestions` 的用例）只需要凭空造一条判据来试文案，不该被迫
   * 编一个文件路径。强制必填只会让那些 fixture 写 `file: null` 来交差，一点信息都不多。
   */
  file?: string | null
}

export interface HealthInput {
  manifest: ManifestView | null
  manifestError: string | null
  /** 清单的逐条校验问题；非空时不允许把清单判成 `ok`（与核心同口径）。 */
  manifestIssues?: readonly ManifestIssue[]
  /** 这个项目声明的 bot（只用到名字与平台）。 */
  bots: readonly { name: string; platform: string }[]
  /** 入口文件源码；`null` = 还没读到（不是"没有"）。 */
  entrySource: string | null
  /**
   * 入口正在读盘：为 `true` 时先不生成 `hooks` 项，避免把"还没读完"误报成
   * "入口还没读到"（首屏会闪一条假警告）。读完后无论成功/失败都必须落回 `false`。
   */
  entryLoading?: boolean
  /**
   * `bots.json` 的原文；`undefined` / `null` = 没拿到（渠道项只能给 `warn`）。
   *
   * 为什么不用 `bots` 里的平台名推断：`bot.list` 的条目**不带 url**（见
   * `generated/BotSummary.ts`），平台名对不代表地址对；只有本地把文件解析了才知道。
   */
  channelsRaw?: string | null
}

/**
 * 把注释与字符串字面量抹成空格，只留代码。
 *
 * 为什么必须抹：入口里写着 `// 处理 onMessage` 或 `'onMessage'` 时，原来的
 * `new RegExp('\\b' + hook + '\\b')` 会命中注释/字符串 —— 于是"根本没导出"的入口
 * 在首页显示"收到消息时有处理函数"（假绿灯）。
 */
function stripSource(source: string): string {
  const out: string[] = []
  let index = 0
  while (index < source.length) {
    const ch = source[index]
    const next = source[index + 1]
    if (ch === undefined) break
    if (ch === '/' && next === '/') {
      while (index < source.length && source[index] !== '\n') {
        index += 1
      }
      continue
    }
    if (ch === '/' && next === '*') {
      index += 2
      while (index < source.length && !(source[index] === '*' && source[index + 1] === '/')) {
        if (source[index] === '\n') out.push('\n')
        index += 1
      }
      index += 2
      continue
    }
    if (ch === '"' || ch === "'" || ch === String.fromCharCode(96)) {
      const quote = ch
      out.push(' ')
      index += 1
      while (index < source.length) {
        const inner = source[index]
        if (inner === '\\') {
          index += 2
          continue
        }
        if (inner === quote) {
          index += 1
          break
        }
        if (inner === '\n') out.push('\n')
        index += 1
      }
      continue
    }
    out.push(ch)
    index += 1
  }
  return out.join('')
}

/** 从 `{` 起找到配对的 `}`（字符串已抹掉，所以数括号是安全的）；找不到就给 -1。 */
function matchBrace(code: string, openIndex: number): number {
  let depth = 0
  for (let index = openIndex; index < code.length; index += 1) {
    const ch = code[index]
    if (ch === '{') depth += 1
    else if (ch === '}') {
      depth -= 1
      if (depth === 0) return index
    }
  }
  return -1
}

/**
 * 入口有没有**真的导出**某个钩子。只认导出语句，不认任意标识符出现：
 *
 * - `export function onMessage` / `export const onMessage` / `export async function onMessage`
 * - `export { onMessage }` / `export { onMessage as default }`
 * - `export default { onMessage }`（默认导出的对象字面量里作为键）
 * - `export default defineBot({ onMessage })`（hbot 的入口写法：对象是工厂参数）
 *
 * `export default makeBot(onMessage)` 这种"传值不算导出"，所以不认 —— 入口契约要求的是导出。
 */
export function exportsHook(source: string, hook: string): boolean {
  const code = stripSource(source)
  const name = hook.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  if (new RegExp('export\\s+(?:async\\s+)?(?:function|const|let|var|class)\\s+' + name + '\\b').test(code)) {
    return true
  }
  const lists = code.match(new RegExp('export\\s*\\{[^}]*\\}', 'g'))
  if (lists !== null) {
    for (const list of lists) {
      if (new RegExp('\\b' + name + '\\b').test(list)) return true
    }
  }
  // 默认导出的对象字面量，可能是直接 `{`，也可能是工厂参数 `defineBot({ ... })`。
  const defaultObject = /export\s+default\s*\{/.exec(code)
  const wrappedObject = /export\s+default\s*[A-Za-z_$][\w$.]*\s*\(\s*\{/.exec(code)
  const match = defaultObject ?? wrappedObject
  if (match !== null) {
    const open = match.index + match[0].length - 1
    const close = matchBrace(code, open)
    if (close > open) {
      const body = code.slice(open + 1, close)
      if (new RegExp('(?:^|[,{\\s])' + name + '\\s*(?::|,|}|$)').test(body)) return true
      // 简写属性：{ onMessage } —— 上面那条已经覆盖（前面是 { 或 , 或空白）。
      if (new RegExp('\\b' + name + '\\b').test(body)) return true
    }
  }
  return false
}

/** 入口有没有 `export default`（决定"有 default 但没 onMessage"的措辞）。 */
export function hasDefaultExport(source: string): boolean {
  return /export\s+default\b/.test(stripSource(source))
}

/**
 * 生成「能不能跑」清单。顺序固定：先清单本身（其余判据都依赖它），
 * 再"有没有代码"、"代码有没有钩子"、"有没有可启动的 bot"，最后才是能力与渠道。
 */
export function botHealth(input: HealthInput): HealthItem[] {
  const { manifest, manifestError, bots, entrySource, channelsRaw } = input
  const issues = input.manifestIssues ?? []
  // 先按判据生成，最后统一补 `file`（见 `fileOf`）：十几处分支各写一遍必漏。
  const items: HealthItem[] = []

  items.push(
    manifest === null
      ? {
          id: 'manifest',
          label: 'hbot.json 读不出来',
          state: 'todo',
          detail: manifestError ?? '还没读到清单文件',
          goto: 'explorer',
        }
      : issues.length > 0
        ? {
            // 清单被解析出来了、但校验有错：核心会拒绝加载，界面不能打对勾。
            id: 'manifest',
            label: 'hbot.json 有 ' + issues.length + ' 处会被核心拒绝',
            state: 'todo',
            detail: issues[0] === undefined ? (manifestError ?? '') : issues[0].path + ' ' + issues[0].message,
            goto: 'capabilities',
          }
        : {
            id: 'manifest',
            label: '清单可用',
            state: 'ok',
            detail:
              manifest.platform.length > 0
                ? manifest.name + ' · ' + manifest.platform
                : manifest.name + ' · 未声明平台',
            goto: 'capabilities',
          },
  )

  const entry = manifest !== null ? manifest.entry : ''
  items.push(
    entry.length > 0
      ? { id: 'entry', label: '入口文件', state: 'ok', detail: entry, goto: 'explorer' }
      : {
          id: 'entry',
          label: '没有声明入口',
          state: 'todo',
          detail: manifest === null ? '先修好 hbot.json' : '在 hbot.json 的 entry 里写入口文件（如 src/main.ts）',
          goto: manifest === null ? 'explorer' : 'capabilities',
        },
  )

  if (input.entryLoading !== true) {
    if (entrySource === null) {
      items.push({
        id: 'hooks',
        label: '入口还没读到',
        state: 'warn',
        detail: entry.length > 0 ? '文件 ' + entry + ' 读不到：入口可能还没建，或路径写错了' : '先声明入口文件',
        goto: 'explorer',
      })
    } else if (exportsHook(entrySource, 'onMessage')) {
      items.push({
        id: 'hooks',
        label: '收到消息时有处理函数',
        state: 'ok',
        detail: entry + ' 导出了 onMessage',
        goto: 'explorer',
      })
    } else if (hasDefaultExport(entrySource)) {
      items.push({
        id: 'hooks',
        label: '没有 onMessage',
        state: 'warn',
        detail: entry + ' 有 export default，但没有 onMessage：消息进来不会调用你的代码',
        goto: 'explorer',
      })
    } else {
      items.push({
        id: 'hooks',
        label: '入口没有导出',
        state: 'warn',
        detail: entry + ' 里没看到 export default：这个模块不会被当成 bot 入口',
        goto: 'explorer',
      })
    }
  }

  const names = bots.map((bot) => bot.name)
  items.push(
    bots.length > 0
      ? {
          id: 'bots',
          label: '有可启动的 bot',
          state: 'ok',
          detail: bots.length + ' 台：' + names.join('、'),
          goto: null,
        }
      : {
          id: 'bots',
          label: '没有可启动的 bot',
          state: 'todo',
          detail: '在项目根的 bots.json 里加一条（platform 写 local 就能本地试跑）',
          goto: 'explorer',
        },
  )

  const declared = manifest === null ? 0 : manifest.declaredCount
  items.push(
    declared > 0
      ? {
          id: 'capabilities',
          label: '声明了能力',
          state: 'ok',
          detail: declared + ' 项（明细见「能力」面）',
          goto: 'capabilities',
        }
      : {
          id: 'capabilities',
          label: '没有声明能力',
          state: 'warn',
          detail: '只用 ctx.reply / ctx.log 也能跑；要用 kv、ai、定时器就得在 hbot.json 里声明',
          goto: 'capabilities',
        },
  )

  items.push(channelItem(channelsRaw))

  return items.map((item) => ({ ...item, file: fileOf(item.id, entry) }))
}

/**
 * 每项按 id 映射到要改的文件：清单与能力在 hbot.json，bot 与渠道在 bots.json，
 * 入口与钩子在入口文件（没声明入口时退回 hbot.json —— 那正是要先改的文件）。
 *
 * 集中在一处而不是每条分支里写：分支一多就漏，漏掉的那条「去修」会退回切面、白点一次。
 */
function fileOf(id: string, entry: string): string | null {
  switch (id) {
    case 'manifest':
    case 'capabilities':
      return 'hbot.json'
    case 'bots':
    case 'channels':
      return 'bots.json'
    case 'entry':
    case 'hooks':
      return entry.length > 0 ? entry : 'hbot.json'
    default:
      return null
  }
}

/**
 * 渠道项：**只有真的解析过 bots.json 才可能给 ok**。
 *
 * 假绿灯的两个来源都在这条判据里：
 * 1. 只看平台名不看地址 —— 平台写 onebot11、url 写错/没写，核心照样 -32002；
 * 2. bot.list 根本不返回 url —— 拿不到就别打勾（给 warn 指路），而不是默认通过。
 */
function channelItem(channelsRaw: string | null | undefined): HealthItem {
  if (channelsRaw === undefined || channelsRaw === null) {
    return {
      id: 'channels',
      label: '渠道没核对',
      state: 'warn',
      detail: '看不到 bots.json 的解析结果：地址与凭据对不对要按启动路径判（去「渠道」面）',
      goto: 'channels',
    }
  }
  const parsed = parseChannels(channelsRaw)
  if (!parsed.ok) {
    return { id: 'channels', label: 'bots.json 读不出来', state: 'todo', detail: parsed.reason, goto: 'channels' }
  }
  const counts = channelCounts(parsed.rows)
  const broken = parsed.rows.filter((row) => row.state === 'problem')
  const brokenDetail = broken[0]
  if (counts.problem > 0) {
    return {
      id: 'channels',
      label: counts.problem + ' 条渠道起不来',
      state: 'todo',
      detail:
        brokenDetail === undefined
          ? '有渠道会被核心拒绝（-32002）'
          : 'bots[' + brokenDetail.index + '] ' + brokenDetail.issue,
      goto: 'channels',
    }
  }
  if (counts.ready > 0) {
    const ready = parsed.rows.filter((row) => row.state === 'ready')
    return {
      id: 'channels',
      label: '接了真实渠道',
      state: 'ok',
      detail: ready.map((row) => row.platform + (row.url.length > 0 ? '(' + row.url + ')' : '')).join('、'),
      goto: 'channels',
    }
  }
  if (counts.local > 0) {
    return {
      id: 'channels',
      label: '只有本地平台',
      state: 'warn',
      detail: '能用「试跑」发模拟消息，接不了真实渠道；要接就把 platform 改成 onebot11 并填 url',
      goto: 'channels',
    }
  }
  return {
    id: 'channels',
    label: '没有渠道',
    state: 'warn',
    detail: 'bots.json 里没有 bot 条目：先加一条（local 可以先本地试跑）',
    goto: 'channels',
  }
}

/** 三个计数（侧栏徽标与首页标题用）。 */
export function healthCounts(items: readonly HealthItem[]): { ok: number; warn: number; todo: number; total: number } {
  let ok = 0
  let warn = 0
  let todo = 0
  for (const item of items) {
    if (item.state === 'ok') ok += 1
    else if (item.state === 'warn') warn += 1
    else todo += 1
  }
  return { ok, warn, todo, total: items.length }
}

/** 最差的那一档（`todo` 压过 `warn` 压过 `ok`）：首页横幅只用它决定语气。 */
export function worstState(items: readonly HealthItem[]): HealthState {
  let worst: HealthState = 'ok'
  for (const item of items) {
    if (item.state === 'todo') return 'todo'
    if (item.state === 'warn') worst = 'warn'
  }
  return worst
}
