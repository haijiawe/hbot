/**
 * 颜色令牌的对比度守卫（`styles/theme.css`）。
 *
 * 为什么要有这一条：令牌文件里的注释写着「哪个对哪个是 4.69 / 5.19 / 4.61」，
 * 但注释不会因为有人改了一格色值而变红。这里把那些话变成断言 ——
 * 只改一个十六进制值，`pnpm -C apps/web test` 就会指出是哪一对组合掉到线下。
 *
 * 判据（WCAG 2.1）：
 * - 正文与文字类令牌 >= 4.5（1.4.3 AA）；
 * - 边框 / 图形等非文字 UI >= 3.0（1.4.11）；
 * - 半透明令牌先按「叠在它真实的底色上」算，再取对比度 ——
 *   直接拿 rgba 的三个分量算，会得出纸面上好看、屏幕上不成立的值
 *   （`--border-strong` 是 0.6 的线，`--accent-soft` 是 0.13 的底，都属于这一类）。
 *
 * 两套主题跑同一张表：浅色是 `:root`，深色是 `html[data-theme='dark']`。
 * 只认 `#hex` / `rgb()` / `rgba()` 与指向它们的 `var()`：出现别的写法就直接抛错，
 * 而不是悄悄跳过某一条断言。
 */

import { describe, expect, it } from 'vitest'

type Rgba = {
  readonly r: number
  readonly g: number
  readonly b: number
  readonly a: number
}

type Tokens = ReadonlyMap<string, string>

/** 底色链的一层：给定令牌名，或「某个令牌按指定透明度叠上去」（10% 的 tag 底就是这么来的）。 */
type Layer = string | { readonly token: string; readonly alpha: number }

type Case = {
  readonly label: string
  readonly fg: string
  readonly over: readonly Layer[]
  readonly min: number
}

type Theme = {
  readonly name: string
  readonly selector: RegExp
}

const TEXT_MIN = 4.5
const UI_MIN = 3

type ReadFileSync = (path: URL, encoding: 'utf8') => string

/**
 * 按原文读样式文件。
 *
 * 不走 `?raw` 导入：vitest 默认把 CSS 打桩成空模块，`import css from './x.css?raw'`
 * 拿到的是空字符串（断言会「通过」得毫无意义）。
 * 也不直接 `import { readFileSync } from 'node:fs'`：本包没装 `@types/node`，
 * tsconfig 的 `types` 里也只有 `vite/client`，加了这一行 tsc 就报 TS2591。
 * 所以从 `globalThis.process` 取内置模块 —— 全程不用 `any`，真读不到就抛错而不是静默跳过。
 */
function readStyle(file: 'theme.css' | 'app.css' | 'mino.css'): string {
  const host = globalThis as {
    readonly process?: { readonly getBuiltinModule?: (id: string) => unknown }
  }
  const fs = host.process?.getBuiltinModule?.('node:fs') as
    | { readonly readFileSync?: ReadFileSync }
    | undefined
  const readFileSync = fs?.readFileSync
  if (readFileSync === undefined) {
    throw new Error('拿不到 node:fs（测试必须跑在 Node 环境里），样式断言不能跳过')
  }
  return readFileSync(new URL(`../styles/${file}`, import.meta.url), 'utf8')
}

const THEME_SOURCE = readStyle('theme.css')

const THEMES: readonly Theme[] = [
  { name: '浅色主题（:root）', selector: /:root\s*\{([\s\S]*?)\n\}/u },
  { name: '深色主题（html[data-theme=dark]）', selector: /html\[data-theme=['"]dark['"]\]\s*\{([\s\S]*?)\n\}/u },
]

/**
 * 断言表。左边是「谁压在谁上」，右边是下限。
 * 新增组件用法时在表里加一行，而不是在别处再写一遍色值。
 */
const CASES: readonly Case[] = [
  { label: '正文压在页面底', fg: '--fg', over: ['--bg'], min: TEXT_MIN },
  { label: '正文压在面板底', fg: '--fg', over: ['--bg-panel'], min: TEXT_MIN },
  { label: '次要文字压在页面底', fg: '--fg-dim', over: ['--bg'], min: TEXT_MIN },
  { label: '次要文字压在面板底', fg: '--fg-dim', over: ['--bg-panel'], min: TEXT_MIN },
  { label: '次要文字压在 hover 底', fg: '--fg-dim', over: ['--bg-hover'], min: TEXT_MIN },
  { label: '次要文字压在选中底', fg: '--fg-dim', over: ['--bg-active'], min: TEXT_MIN },
  { label: '弱文字压在页面底', fg: '--fg-muted', over: ['--bg'], min: TEXT_MIN },
  { label: '弱文字压在面板底', fg: '--fg-muted', over: ['--bg-panel'], min: TEXT_MIN },
  { label: '强调色文字压在页面底', fg: '--accent', over: ['--bg'], min: TEXT_MIN },
  { label: '强调色文字压在面板底', fg: '--accent', over: ['--bg-panel'], min: TEXT_MIN },
  { label: '选中态文字压在 accent-soft 底（面板上）', fg: '--accent-on-soft', over: ['--bg-panel', '--accent-soft'], min: TEXT_MIN },
  { label: '选中态文字压在 accent-soft 底（页面底）', fg: '--accent-on-soft', over: ['--bg', '--accent-soft'], min: TEXT_MIN },
  { label: 'ok 文字压在 10% ok 底', fg: '--ok-text', over: ['--bg-panel', { token: '--ok', alpha: 0.1 }], min: TEXT_MIN },
  { label: 'ok 文字压在面板底', fg: '--ok-text', over: ['--bg-panel'], min: TEXT_MIN },
  { label: 'danger 文字压在 10% danger 底', fg: '--danger-text', over: ['--bg-panel', { token: '--danger', alpha: 0.1 }], min: TEXT_MIN },
  { label: 'danger 文字压在面板底', fg: '--danger-text', over: ['--bg-panel'], min: TEXT_MIN },
  { label: '实底按钮的字压在填充色上', fg: '--accent-fg', over: ['--accent-fill'], min: TEXT_MIN },
  { label: '实底按钮的字压在 hover 填充色上', fg: '--accent-fg', over: ['--accent-fill-hover'], min: TEXT_MIN },
  { label: '控件边框压在页面底', fg: '--border-strong', over: ['--bg'], min: UI_MIN },
  { label: '控件边框压在面板底', fg: '--border-strong', over: ['--bg-panel'], min: UI_MIN },
  { label: '控件边框压在浮层底', fg: '--border-strong', over: ['--bg-elevated'], min: UI_MIN },
  { label: '强调色图形压在面板底', fg: '--accent', over: ['--bg-panel'], min: UI_MIN },
  { label: 'ok 图形压在面板底', fg: '--ok', over: ['--bg-panel'], min: UI_MIN },
  { label: 'danger 图形压在面板底', fg: '--danger', over: ['--bg-panel'], min: UI_MIN },
  { label: 'warn 图形压在面板底', fg: '--warn', over: ['--bg-panel'], min: UI_MIN },
]

function blockTokens(source: string, selector: RegExp): Tokens {
  const matched = selector.exec(source)
  const body = matched?.[1]
  if (body === undefined) {
    throw new Error(`theme.css 里找不到 ${String(selector)} 对应的令牌块`)
  }
  const tokens = new Map<string, string>()
  for (const line of body.split('\n')) {
    const declaration = /^\s*(--[\w-]+)\s*:\s*([^;]+);/u.exec(line)
    const name = declaration?.[1]
    const value = declaration?.[2]
    if (name === undefined || value === undefined) continue
    tokens.set(name, value.trim())
  }
  return tokens
}

function parseColor(raw: string, token: string): Rgba {
  const hex = /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/u.exec(raw)
  if (hex !== null) {
    const digits = hex[1] ?? ''
    const full = digits.length === 3 ? digits.split('').map((c) => c + c).join('') : digits
    return {
      r: Number.parseInt(full.slice(0, 2), 16),
      g: Number.parseInt(full.slice(2, 4), 16),
      b: Number.parseInt(full.slice(4, 6), 16),
      a: 1,
    }
  }
  const fn = /^rgba?\(([^)]+)\)$/u.exec(raw)
  if (fn !== null) {
    const parts = (fn[1] ?? '').split(/[,\s/]+/u).filter((part) => part.length > 0).map(Number)
    const r = parts[0]
    const g = parts[1]
    const b = parts[2]
    if (r === undefined || g === undefined || b === undefined) {
      throw new Error(`令牌 ${token} 的 rgb() 参数不够：${raw}`)
    }
    return { r, g, b, a: parts[3] ?? 1 }
  }
  throw new Error(`令牌 ${token} 的值 ${raw} 不是可计算的颜色（只认 #hex / rgb() / rgba()）`)
}

function resolve(token: string, tokens: Tokens, depth = 0): Rgba {
  if (depth > 8) throw new Error(`令牌 ${token} 的 var() 套得太深，疑似循环引用`)
  const raw = tokens.get(token)
  if (raw === undefined) throw new Error(`令牌 ${token} 没有定义`)
  const reference = /^var\(\s*(--[\w-]+)\s*\)$/u.exec(raw)
  if (reference !== null) return resolve(reference[1] ?? '', tokens, depth + 1)
  return parseColor(raw, token)
}

/** 把前景按 alpha 叠在不透明底上（WCAG 的对比度只对不透明色有意义）。 */
function blend(fg: Rgba, bg: Rgba): Rgba {
  return {
    r: fg.r * fg.a + bg.r * (1 - fg.a),
    g: fg.g * fg.a + bg.g * (1 - fg.a),
    b: fg.b * fg.a + bg.b * (1 - fg.a),
    a: 1,
  }
}

function surface(layers: readonly Layer[], tokens: Tokens): Rgba {
  let composed: Rgba | undefined
  for (const layer of layers) {
    const token = typeof layer === 'string' ? layer : layer.token
    const resolved = resolve(token, tokens)
    const color = typeof layer === 'string' ? resolved : { ...resolved, a: layer.alpha }
    composed = composed === undefined ? color : blend(color, composed)
  }
  if (composed === undefined) throw new Error('断言表至少要给一层底色')
  if (composed.a < 1) throw new Error('底色链的最里层必须是不透明色，半透明底算不出有意义的对比度')
  return composed
}

function relativeLuminance(color: Rgba): number {
  const channel = (value: number): number => {
    const scaled = value / 255
    return scaled <= 0.04045 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

function contrast(a: Rgba, b: Rgba): number {
  const la = relativeLuminance(a)
  const lb = relativeLuminance(b)
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05)
}

function describeColor(color: Rgba): string {
  const round = (value: number): number => Math.round(value)
  return `rgb(${round(color.r)}, ${round(color.g)}, ${round(color.b)})`
}

function tokensOfCase(): ReadonlySet<string> {
  const referenced = new Set<string>()
  for (const item of CASES) {
    referenced.add(item.fg)
    for (const layer of item.over) referenced.add(typeof layer === 'string' ? layer : layer.token)
  }
  return referenced
}

describe('theme.css 的颜色令牌对比度', () => {
  for (const theme of THEMES) {
    describe(theme.name, () => {
      const tokens = blockTokens(THEME_SOURCE, theme.selector)

      it('断言表引用的每个令牌都有定义', () => {
        const missing = [...tokensOfCase()].filter((token) => !tokens.has(token))
        expect(missing, `缺少令牌：${missing.join('、')}`).toEqual([])
      })

      for (const item of CASES) {
        it(item.label, () => {
          const backdrop = surface(item.over, tokens)
          const fg = blend(resolve(item.fg, tokens), backdrop)
          const ratio = contrast(fg, backdrop)
          expect(
            ratio >= item.min,
            `${theme.name} · ${item.label}：${describeColor(fg)} 压在 ${describeColor(backdrop)} 上只有 ${ratio.toFixed(2)}，要求 >= ${item.min}`,
          ).toBe(true)
        })
      }
    })
  }
})

describe('色值只准写在 theme.css', () => {
  for (const file of ['app.css', 'mino.css'] as const) {
    it(`${file} 里没有十六进制色值`, () => {
      const source = readStyle(file)
      const found = [...source.matchAll(/#[0-9a-fA-F]{3,8}\b/gu)].map((match) => match[0])
      expect(found, `组件样式里出现了色值 ${found.join('、')}；换主题时它会留在原地，改用令牌`).toEqual([])
    })
  }
})
