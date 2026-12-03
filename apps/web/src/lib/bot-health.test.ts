/**
 * 「能不能跑」判据的回归测试。
 *
 * 六项判据各自有"通过 / 有隐患 / 未完成"三档，测试逐项钉住 —— 这些结论会直接显示在首页
 * 第一屏，判错就是给用户指错方向（说能跑、点下去报 HBOT_* 或 -32002 是最糟的一种）。
 *
 * 本文件重点守三条曾经的假绿灯：
 * 1. 清单校验不过（manifestIssues 非空）时不能再打对勾 —— 核心会整份拒载；
 * 2. 入口注释里写 onMessage 不算导出（原来用正则在全文里找标识符）；
 * 3. 渠道不能只看平台名 —— 平台写对、url 写错照样起不来。
 */

import { describe, expect, it } from 'vitest'
import { parseManifest, type ManifestIssue, type ManifestView } from './bot-manifest'
import {
  botHealth,
  exportsHook,
  hasDefaultExport,
  healthCounts,
  worstState,
  type HealthInput,
  type HealthItem,
} from './bot-health'

/** 用真清单构造视图：手写 ManifestView 字面量会在加了字段之后悄悄失真。 */
function manifestOf(raw: Record<string, unknown>): ManifestView {
  const parsed = parseManifest(JSON.stringify(raw))
  if (!parsed.ok) throw new Error('清单解析失败：' + parsed.reason)
  return parsed.view
}

const ID = '2f3a4b5c-6d7e-4f80-9a1b-2c3d4e5f6a7b'

const READY = {
  name: '客服助手',
  entry: 'src/main.ts',
  platform: { kind: 'local' },
  capabilities: { state: { kv: true } },
}

const SOURCE = 'export function onMessage(ctx) { ctx.reply(1) }'

/** 一份能被核心读起来的 bots.json（onebot11 + ws 地址 + 规范 id）。 */
const CHANNELS = JSON.stringify({ bots: [{ id: ID, url: 'ws://127.0.0.1:3001' }] })

function find(items: readonly HealthItem[], id: string): HealthItem {
  const item = items.find((candidate) => candidate.id === id)
  if (item === undefined) throw new Error('没有这一项：' + id)
  return item
}

/** 齐全的项目：六项都该通过。 */
function readyInput(overrides: Partial<HealthInput> = {}): HealthInput {
  return {
    manifest: manifestOf(READY),
    manifestError: null,
    manifestIssues: [] as readonly ManifestIssue[],
    bots: [{ name: '客服一号', platform: 'onebot11' }],
    entrySource: SOURCE,
    channelsRaw: CHANNELS,
    ...overrides,
  }
}

describe('botHealth', function () {
  it('齐全的项目六项全通过', function () {
    const items = botHealth(readyInput())
    expect(items).toHaveLength(6)
    expect(items.map((item) => item.id)).toEqual(['manifest', 'entry', 'hooks', 'bots', 'capabilities', 'channels'])
    expect(healthCounts(items)).toEqual({ ok: 6, warn: 0, todo: 0, total: 6 })
    expect(worstState(items)).toBe('ok')
  })

  it('入口读盘未完成时先不报“入口还没读到”', function () {
    const pending = botHealth(readyInput({ entrySource: null, entryLoading: true }))
    expect(pending.some((item) => item.id === 'hooks')).toBe(false)
    expect(pending).toHaveLength(5)

    const settled = botHealth(readyInput({ entrySource: null, entryLoading: false }))
    expect(find(settled, 'hooks').label).toBe('入口还没读到')
  })

  it('清单读不出来是未完成，并且把原因原样带出来', function () {
    const items = botHealth({
      manifest: null,
      manifestError: '第 3 行不是合法 JSON',
      bots: [],
      entrySource: null,
    })
    const manifest = find(items, 'manifest')
    expect(manifest.state).toBe('todo')
    expect(manifest.detail).toBe('第 3 行不是合法 JSON')
    // 清单坏了就没有入口可谈，这一项也必须指向资源管理器而不是"能力"面。
    expect(find(items, 'entry').state).toBe('todo')
    expect(find(items, 'entry').goto).toBe('explorer')
    expect(worstState(items)).toBe('todo')
  })

  it('清单校验不过时不允许打对勾：核心会整份拒载（HBOT_MANIFEST_INVALID）', function () {
    const issue: ManifestIssue = { path: 'capabilities.device', message: '未知字段', suggestion: '' }
    const items = botHealth(readyInput({ manifestIssues: [issue] }))
    const manifest = find(items, 'manifest')
    expect(manifest.state).toBe('todo')
    expect(manifest.label).toContain('1 处')
    expect(manifest.detail).toContain('capabilities.device')
    expect(manifest.goto).toBe('capabilities')
  })

  it('入口读不到只给有隐患，不算失败', function () {
    // 清单可以先写、文件后建；判成失败会让新建项目一进来就是红的。
    const hooks = find(botHealth(readyInput({ entrySource: null })), 'hooks')
    expect(hooks.state).toBe('warn')
    expect(hooks.detail).toContain('src/main.ts')
  })

  it('没有 onMessage 但有 export default 时点名缺钩子', function () {
    const hooks = find(botHealth(readyInput({ entrySource: 'export default { onStart() {} }' })), 'hooks')
    expect(hooks.state).toBe('warn')
    expect(hooks.detail).toContain('没有 onMessage')
  })

  it('连 export default 都没有时说的是另一件事', function () {
    const hooks = find(botHealth(readyInput({ entrySource: 'const a = 1' })), 'hooks')
    expect(hooks.detail).toContain('没看到 export default')
  })

  it('没有 bot 声明是未完成（那才是真正启动不了的原因）', function () {
    const items = botHealth(readyInput({ bots: [], channelsRaw: null }))
    const bots = find(items, 'bots')
    expect(bots.state).toBe('todo')
    expect(bots.detail).toContain('bots.json')
    expect(worstState(items)).toBe('todo')
  })

  it('没声明能力只是有隐患：只用 reply 与 log 也能跑', function () {
    const items = botHealth(readyInput({ manifest: manifestOf({ ...READY, capabilities: {} }) }))
    expect(find(items, 'capabilities').state).toBe('warn')
  })

  it('能力与清单的修复入口指向能力面', function () {
    const items = botHealth(readyInput())
    expect(find(items, 'manifest').goto).toBe('capabilities')
    expect(find(items, 'capabilities').goto).toBe('capabilities')
    // 有可启动的 bot 时没有"去哪修"——没有专面，要在资源管理器里改 bots.json。
    expect(find(items, 'bots').goto).toBeNull()
  })
})

describe('exportsHook：只认导出，不认注释与字符串', function () {
  it('四种导出写法都认', function () {
    expect(exportsHook('export function onMessage(ctx) {}', 'onMessage')).toBe(true)
    expect(exportsHook('export async function onMessage(ctx) {}', 'onMessage')).toBe(true)
    expect(exportsHook('export const onMessage = (ctx) => {}', 'onMessage')).toBe(true)
    expect(exportsHook('const onMessage = 1\nexport { onMessage }', 'onMessage')).toBe(true)
  })

  it('默认导出的对象字面量里的键算导出', function () {
    expect(exportsHook('export default { onMessage() {} }', 'onMessage')).toBe(true)
    expect(exportsHook('export default { onMessage }', 'onMessage')).toBe(true)
  })

  it('工厂参数里的对象也算导出（hbot 的 defineBot 写法）', function () {
    expect(exportsHook('export default defineBot({ async onMessage(ctx) {} })', 'onMessage')).toBe(true)
    expect(exportsHook('export default hbot.defineBot({ onMessage })', 'onMessage')).toBe(true)
  })

  it('注释里的 onMessage 不算（旧实现用正则在全文里找，就是这条假绿）', function () {
    expect(exportsHook('// 处理 onMessage\nexport default { onStart() {} }', 'onMessage')).toBe(false)
    expect(exportsHook('/* onMessage 以后再说 */\nconst a = 1', 'onMessage')).toBe(false)
  })

  it('字符串字面量里的 onMessage 不算', function () {
    expect(
      exportsHook('const hint = "export function onMessage"' + String.fromCharCode(10) + 'const a = 1', 'onMessage'),
    ).toBe(false)
    expect(
      exportsHook(
        'const t = ' + String.fromCharCode(96) + 'onMessage' + String.fromCharCode(96) + '\nconst a = 1',
        'onMessage',
      ),
    ).toBe(false)
  })

  it('只是把 onMessage 当参数传进工厂不算导出', function () {
    expect(exportsHook('function onMessage(ctx) {}\nexport default makeBot(onMessage)', 'onMessage')).toBe(false)
  })

  it('没有这个名字的导出不算', function () {
    expect(exportsHook('export function onStart() {}', 'onMessage')).toBe(false)
  })

  it('hasDefaultExport 同样先剥注释', function () {
    expect(hasDefaultExport('export default {}')).toBe(true)
    expect(hasDefaultExport('// export default {}\nconst a = 1')).toBe(false)
  })
})

describe('channels：只有真解析过 bots.json 才可能给 ok', function () {
  it('拿不到 bots.json 时给有隐患并指向渠道面（不是默认通过）', function () {
    const channels = find(botHealth(readyInput({ channelsRaw: null })), 'channels')
    expect(channels.state).toBe('warn')
    expect(channels.label).toContain('没核对')
    expect(channels.goto).toBe('channels')
  })

  it('bots.json 读不出来是未完成，并把原因带出来', function () {
    const channels = find(botHealth(readyInput({ channelsRaw: '{ oops' })), 'channels')
    expect(channels.state).toBe('todo')
    expect(channels.detail).toContain('不是合法 JSON')
  })

  it('平台写对但缺 url 是未完成：这正是"界面 ✓、点启动 -32002"的那种假绿', function () {
    const raw = JSON.stringify({ bots: [{ id: ID }] })
    const channels = find(botHealth(readyInput({ channelsRaw: raw })), 'channels')
    expect(channels.state).toBe('todo')
    expect(channels.label).toContain('起不来')
    expect(channels.detail).toContain('bots[0]')
    expect(channels.detail).toContain('缺 url')
  })

  it('地址写在 ws 上同样判未完成', function () {
    const raw = JSON.stringify({ bots: [{ id: ID, ws: 'ws://127.0.0.1:3001' }] })
    const channels = find(botHealth(readyInput({ channelsRaw: raw })), 'channels')
    expect(channels.state).toBe('todo')
    expect(channels.detail).toContain('ws')
  })

  it('不认识的平台名是未完成（核心枚举里没有 telegram）', function () {
    const raw = JSON.stringify({ bots: [{ id: ID, platform: 'telegram', url: 'ws://x:1' }] })
    const channels = find(botHealth(readyInput({ channelsRaw: raw })), 'channels')
    expect(channels.state).toBe('todo')
    expect(channels.detail).toContain('telegram')
  })

  it('只有 local 是有隐患：能试跑，接不了真渠道', function () {
    const raw = JSON.stringify({ bots: [{ id: ID, platform: 'local' }] })
    const channels = find(botHealth(readyInput({ channelsRaw: raw })), 'channels')
    expect(channels.state).toBe('warn')
    expect(channels.label).toContain('本地')
  })

  it('真渠道配好时通过，并把地址显示出来', function () {
    const channels = find(botHealth(readyInput()), 'channels')
    expect(channels.state).toBe('ok')
    expect(channels.detail).toContain('onebot11')
    expect(channels.detail).toContain('ws://127.0.0.1:3001')
  })

  it('bots.json 里一条都没有时是有隐患而不是通过', function () {
    const channels = find(botHealth(readyInput({ channelsRaw: '{"bots": []}' })), 'channels')
    expect(channels.state).toBe('warn')
    expect(channels.detail).toContain('bots.json')
  })
})

describe('每一项都带上要改的文件（首页「去修」靠它直接打开）', function () {
  it('每项都有 file 字段（漏填会让按钮退回切面）', function () {
    for (const item of botHealth(readyInput())) {
      expect(item.file).not.toBeUndefined()
    }
  })

  it('清单与能力指 hbot.json，bot 与渠道指 bots.json', function () {
    const items = botHealth(readyInput())
    expect(find(items, 'manifest').file).toBe('hbot.json')
    expect(find(items, 'capabilities').file).toBe('hbot.json')
    expect(find(items, 'bots').file).toBe('bots.json')
    expect(find(items, 'channels').file).toBe('bots.json')
  })

  it('入口与钩子指清单声明的那份入口文件', function () {
    const items = botHealth(readyInput())
    // READY 的 entry 是 src/main.ts：打开它才能补钩子。
    expect(find(items, 'entry').file).toBe('src/main.ts')
    expect(find(items, 'hooks').file).toBe('src/main.ts')
  })

  it('清单缺失时入口退回 hbot.json —— 那正是要先建的文件', function () {
    const items = botHealth(readyInput({ manifest: null, entrySource: null }))
    expect(find(items, 'entry').file).toBe('hbot.json')
    expect(find(items, 'hooks').file).toBe('hbot.json')
  })

  it('给的是项目相对路径，不是绝对路径（核心路径守卫会拒掉绝对路径）', function () {
    for (const item of botHealth(readyInput())) {
      const file = item.file ?? null
      if (file === null) continue
      expect(file.startsWith('/')).toBe(false)
      expect(/^[A-Za-z]:/.test(file)).toBe(false)
    }
  })
})

describe('healthCounts 与 worstState', function () {
  const items: HealthItem[] = [
    { id: 'a', label: 'A', state: 'ok', detail: '', goto: null },
    { id: 'b', label: 'B', state: 'warn', detail: '', goto: null },
    { id: 'c', label: 'C', state: 'todo', detail: '', goto: null },
    { id: 'd', label: 'D', state: 'warn', detail: '', goto: null },
  ]

  it('三档分别计数', function () {
    expect(healthCounts(items)).toEqual({ ok: 1, warn: 2, todo: 1, total: 4 })
  })

  it('worst 取最差的一档：todo 压过 warn 压过 ok', function () {
    expect(worstState(items)).toBe('todo')
    expect(worstState(items.filter((item) => item.state !== 'todo'))).toBe('warn')
    expect(worstState(items.filter((item) => item.state === 'ok'))).toBe('ok')
    expect(worstState([])).toBe('ok')
    expect(healthCounts([])).toEqual({ ok: 0, warn: 0, todo: 0, total: 0 })
  })
})
