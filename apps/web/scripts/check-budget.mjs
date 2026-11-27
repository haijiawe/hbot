// 首屏体积闸：JS raw / JS gzip / 入口单块 / 首屏 CSS 四条口径。
//
// 「首屏」= index.html 直接加载的入口 + 它渲染启动台时真正会拉的 chunk：
//   index（壳与 Agent 面板） + jsx-runtime + react + hub-pages + hub-api
// 其余（editor.api / editor-surface / studio-pages / bot-detail / run-log …）
// 都是点进对应视图才加载，不计入。
//
// 为什么不用 dist/index.html 的 modulepreload 列表：hub-pages 是 `lazy()`，
// 由 React 在首帧后自己发请求，HTML 里看不到它 —— 只看 HTML 会漏掉它。
//
// 阈值来源：`audit/C-量化性能与容量.md` C-01（2026-11-27 实测 510 → 427.8 kB）。
// 2026-11-27 增加分块口径：入口单块 ≤ 350 kB、gzip ≤ 140 kB；首屏 CSS 按页面
// 功能段拆到懒加载 CSS 后，从 110 kB 收紧到 60 kB（实测 58.4 kB，达到报告 R-06 目标）。
// 报告 R-06 的 gzip ≤ 130 kB 目标尚未达成（当前 ~137 kB），先按 140 kB 守住不退化。

import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { gzipSync } from 'node:zlib'

const TOTAL_BUDGET_BYTES = 430_000
const ENTRY_BUDGET_BYTES = 350_000
const GZIP_BUDGET_BYTES = 140_000
const CSS_BUDGET_BYTES = 60_000
const ASSETS = join(import.meta.dirname, '..', 'dist', 'assets')

const groups = {
  entry: /^index-[A-Za-z0-9_-]+\.js$/,
  jsx: /^jsx-runtime-[A-Za-z0-9_-]+\.js$/,
  react: /^react-[A-Za-z0-9_-]+\.js$/,
  hub: /^hub-pages-[A-Za-z0-9_-]+\.js$/,
  hubApi: /^hub-api-[A-Za-z0-9_-]+\.js$/,
}

const files = readdirSync(ASSETS)
const picked = []
let total = 0
let gzipTotal = 0
for (const [label, pattern] of Object.entries(groups)) {
  const matches = files.filter((name) => pattern.test(name))
  if (matches.length !== 1) {
    console.error(`首屏 chunk 期望恰好 1 个，${label} 命中 ${matches.length} 个：${matches.join(', ')}`)
    process.exit(1)
  }
  const path = join(ASSETS, matches[0])
  const size = statSync(path).size
  const gzip = gzipSync(readFileSync(path)).length
  picked.push({ label, name: matches[0], size, gzip })
  total += size
  gzipTotal += gzip
}

for (const { label, name, size, gzip } of picked) {
  console.log(
    `${label.padEnd(7)} ${String(size).padStart(9)} B  gzip ${String(gzip).padStart(7)} B  ${name}`,
  )
}
console.log(`首屏 JS 合计 ${total} B（预算 ${TOTAL_BUDGET_BYTES} B）`)
console.log(`首屏 JS gzip 合计 ${gzipTotal} B（预算 ${GZIP_BUDGET_BYTES} B）`)

const css = files.filter((name) => /^index-[A-Za-z0-9_-]+\.css$/.test(name))
if (css.length !== 1) {
  console.error(`首屏 CSS 期望恰好 1 个，命中 ${css.length} 个：${css.join(', ')}`)
  process.exit(1)
}
const cssSize = statSync(join(ASSETS, css[0])).size
console.log(`首屏 CSS ${cssSize} B（预算 ${CSS_BUDGET_BYTES} B）`)

const entry = picked.find((item) => item.label === 'entry')
let failed = false
if (total > TOTAL_BUDGET_BYTES) {
  console.error(`首屏 JS 超预算 ${total - TOTAL_BUDGET_BYTES} B：把新页面/面板改成 lazy()。`)
  failed = true
}
if (entry.size > ENTRY_BUDGET_BYTES) {
  console.error(`入口单块超预算 ${entry.size - ENTRY_BUDGET_BYTES} B：检查入口是否静态引入了新模块。`)
  failed = true
}
if (gzipTotal > GZIP_BUDGET_BYTES) {
  console.error(`首屏 JS gzip 超预算 ${gzipTotal - GZIP_BUDGET_BYTES} B。`)
  failed = true
}
if (cssSize > CSS_BUDGET_BYTES) {
  console.error(`首屏 CSS 超预算 ${cssSize - CSS_BUDGET_BYTES} B：把功能样式挪进对应 lazy 视图。`)
  failed = true
}
if (failed) process.exit(1)
