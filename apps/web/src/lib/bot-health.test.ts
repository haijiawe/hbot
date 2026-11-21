/**
 * 「能不能跑」判据的回归测试。
 *
 * 六项判据各自有"通过 / 有隐患 / 未完成"三档，测试逐项钉住 —— 这些结论会直接显示在首页
 * 第一屏，判错就是给用户指错方向（说能跑、点下去报 HBOT_* 是最糟的一种）。
 */

import { describe, expect, it } from 'vitest'
import { parseManifest, type ManifestView } from './bot-manifest'
import { botHealth, healthCounts, worstState, type HealthItem } from './bot-health'

/** 用真清单构造视图：手写 ManifestView 字面量会在加了字段之后悄悄失真。 */
function manifestOf(raw: Record<string, unknown>): ManifestView {
  const parsed = parseManifest(JSON.stringify(raw))
  if (!parsed.ok) throw new Error('清单解析失败：' + parsed.reason)
  return parsed.view
}

const READY = {
  name: '客服助手',
  entry: 'src/main.ts',
  platform: { kind: 'qq' },
  capabilities: { state: { kv: true } },
}

const SOURCE = 'export function onMessage(ctx) { ctx.reply(1) }'

function find(items: readonly HealthItem[], id: string): HealthItem {
  const item = items.find((candidate) => candidate.id === id)
  if (item === undefined) throw new Error('没有这一项：' + id)
  return item
}

describe('botHealth', function () {
  it('齐全的项目六项全通过', function () {
    const items = botHealth({
      manifest: manifestOf(READY),
      manifestError: null,
      bots: [{ name: '客服一号', platform: 'qq' }],
      entrySource: SOURCE,
    })
    expect(items).toHaveLength(6)
    expect(items.map((item) => item.id)).toEqual(['manifest', 'entry', 'hooks', 'bots', 'capabilities', 'channels'])
    expect(healthCounts(items)).toEqual({ ok: 6, warn: 0, todo: 0, total: 6 })
    expect(worstState(items)).toBe('ok')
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

  it('入口读不到只给有隐患，不算失败', function () {
    // 清单可以先写、文件后建；判成失败会让新建项目一进来就是红的。
    const hooks = find(
      botHealth({
        manifest: manifestOf(READY),
        manifestError: null,
        bots: [{ name: 'a', platform: 'qq' }],
        entrySource: null,
      }),
      'hooks',
    )
    expect(hooks.state).toBe('warn')
    expect(hooks.detail).toContain('src/main.ts')
  })

  it('没有 onMessage 但有 export default 时点名缺钩子', function () {
    const hooks = find(
      botHealth({
        manifest: manifestOf(READY),
        manifestError: null,
        bots: [{ name: 'a', platform: 'qq' }],
        entrySource: 'export default { onStart() {} }',
      }),
      'hooks',
    )
    expect(hooks.state).toBe('warn')
    expect(hooks.detail).toContain('没有 onMessage')
  })

  it('连 export default 都没有时说的是另一件事', function () {
    const hooks = find(
      botHealth({
        manifest: manifestOf(READY),
        manifestError: null,
        bots: [{ name: 'a', platform: 'qq' }],
        entrySource: 'const a = 1',
      }),
      'hooks',
    )
    expect(hooks.detail).toContain('没看到 export default')
  })

  it('没有 bot 声明是未完成（那才是真正启动不了的原因）', function () {
    const items = botHealth({
      manifest: manifestOf(READY),
      manifestError: null,
      bots: [],
      entrySource: SOURCE,
    })
    const bots = find(items, 'bots')
    expect(bots.state).toBe('todo')
    expect(bots.detail).toContain('bots.json')
    expect(worstState(items)).toBe('todo')
  })

  it('只有 local 平台是有隐患，接了真渠道才通过', function () {
    const local = find(
      botHealth({
        manifest: manifestOf(READY),
        manifestError: null,
        bots: [{ name: 'a', platform: 'local' }],
        entrySource: SOURCE,
      }),
      'channels',
    )
    expect(local.state).toBe('warn')

    const real = find(
      botHealth({
        manifest: manifestOf(READY),
        manifestError: null,
        bots: [{ name: 'a', platform: 'local' }, { name: 'b', platform: 'telegram' }],
        entrySource: SOURCE,
      }),
      'channels',
    )
    expect(real.state).toBe('ok')
    expect(real.detail).toContain('telegram')
  })

  it('没声明能力只是有隐患：只用 reply 与 log 也能跑', function () {
    const items = botHealth({
      manifest: manifestOf({ ...READY, capabilities: {} }),
      manifestError: null,
      bots: [{ name: 'a', platform: 'qq' }],
      entrySource: SOURCE,
    })
    expect(find(items, 'capabilities').state).toBe('warn')
  })

  it('能力与清单的修复入口指向能力面', function () {
    const items = botHealth({
      manifest: manifestOf(READY),
      manifestError: null,
      bots: [{ name: 'a', platform: 'qq' }],
      entrySource: SOURCE,
    })
    expect(find(items, 'manifest').goto).toBe('capabilities')
    expect(find(items, 'capabilities').goto).toBe('capabilities')
    // 有可启动的 bot 时没有"去哪修"——没有专面，要在资源管理器里改 bots.json。
    expect(find(items, 'bots').goto).toBeNull()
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
