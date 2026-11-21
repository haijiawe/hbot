/**
 * 首页的「能不能跑」判据：把清单、入口源码、bot 声明摊成一组可执行结论。
 *
 * 为什么不在组件里写 if：同一份判据要同时用于首页卡片、Agent 的建议（"为什么启动不了"）
 * 和侧栏计数。写在组件里就变成第二份真相 —— 三处口径一旦漂移，用户看到首页说"可以跑"
 * 而点击启动报 `HBOT_JOBS_*`，排障方向立刻被带偏。
 *
 * 三条硬口径：
 * 1. **声明不等于装配**（ADR-0005）：这里只判"清单写了没有、入口导出了没有"，
 *    宿主有没有装配（模型凭据、设备授权）运行时才知道，所以那类不在这里判。
 * 2. **读不到 ≠ 不合格**：入口文件还没读到（`entrySource === null`）只给 `warn`，
 *    因为清单可以先写、文件后建，把它判成失败会让新建项目一进来就是红的。
 * 3. **每一项都要能指路**：`goto` 是"去哪个面修"，`null` 表示界面上没有专门的修复入口
 *    （例如 bots.json 要在资源管理器里改）。
 */

import type { ManifestView } from './bot-manifest'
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
}

export interface HealthInput {
  manifest: ManifestView | null
  manifestError: string | null
  /** 这个项目声明的 bot（只用到名字与平台）。 */
  bots: readonly { name: string; platform: string }[]
  /** 入口文件源码；`null` = 还没读到（不是"没有"）。 */
  entrySource: string | null
}

/** 入口里有没有导出某个钩子。宽匹配：`onMessage` / `default { onMessage }` 都算。 */
function exportsHook(source: string, hook: string): boolean {
  return new RegExp('\\b' + hook + '\\b').test(source)
}

/**
 * 生成「能不能跑」清单。顺序固定：先清单本身（其余判据都依赖它），
 * 再"有没有代码"、"代码有没有钩子"、"有没有可启动的 bot"，最后才是能力与渠道。
 */
export function botHealth(input: HealthInput): HealthItem[] {
  const { manifest, manifestError, bots, entrySource } = input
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
      : {
          id: 'manifest',
          label: '清单可用',
          state: 'ok',
          detail: manifest.platform.length > 0 ? manifest.name + ' · ' + manifest.platform : manifest.name + ' · 未声明平台',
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
  } else if (/export\s+default/.test(entrySource)) {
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
      ? { id: 'capabilities', label: '声明了能力', state: 'ok', detail: declared + ' 项（明细见「能力」面）', goto: 'capabilities' }
      : {
          id: 'capabilities',
          label: '没有声明能力',
          state: 'warn',
          detail: '只用 ctx.reply / ctx.log 也能跑；要用 kv、ai、定时器就得在 hbot.json 里声明',
          goto: 'capabilities',
        },
  )

  const platforms = Array.from(new Set(bots.map((bot) => bot.platform).filter((platform) => platform.length > 0)))
  const real = platforms.filter((platform) => platform !== 'local')
  items.push(
    real.length > 0
      ? { id: 'channels', label: '接了真实渠道', state: 'ok', detail: real.join('、'), goto: 'channels' }
      : {
          id: 'channels',
          label: '只有本地平台',
          state: 'warn',
          detail: '能用「试跑」发模拟消息，接不了真实渠道；要接就在 bots.json 里配置平台凭据',
          goto: 'channels',
        },
  )

  return items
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
