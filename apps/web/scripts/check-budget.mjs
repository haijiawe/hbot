// 首屏体积闸：JS raw / JS gzip / 入口单块 / 首屏 CSS 四条口径。
//
// 「首屏」= index.html 直接加载的入口 + 它渲染启动台时真正会拉的 chunk：
//   index（壳与 Agent 面板） + jsx-runtime + react + hub-pages + hub-api
// 其余（editor.api / editor-surface / studio-pages / bot-detail / run-log …）
// 都是点进对应视图才加载，不计入。
//
// CSS 也必须按同一口径算：`index-*.css` 之外，启动台首帧会加载 `hub-pages-*.css`
// （HubPageView 的页面壳样式）。只统计 index 会把真实的 92 kB 首屏 CSS 报成 59 kB。
//
// 阈值来源：`audit/C-量化性能与容量.md` C-01（2026-11-27 实测 510 → 427.8 kB）。
// 2026-11-27 增加分块口径：入口单块 ≤ 350 kB；首屏 CSS 按页面功能段拆到懒加载
// CSS 后，从 110 kB 收紧到 60 kB（当时只算 index）。2026-12-03 把 `hub-pages-*.css`
// 纳入首屏口径后实测 92.7 kB；随代码工作区样式拆成 lazy CSS 降到 91.8 kB，预算收紧到 94 kB。

import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { gzipSync } from 'node:zlib'

const TOTAL_BUDGET_BYTES = 400_000
const ENTRY_BUDGET_BYTES = 350_000
const GZIP_BUDGET_BYTES = 130_000
const CSS_BUDGET_BYTES = 94_000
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

const cssPatterns = [
  ['entry', /^index-[A-Za-z0-9_-]+\.css$/],
  ['hubPages', /^hub-pages-[A-Za-z0-9_-]+\.css$/],
]
const cssPicked = []
let cssSize = 0
for (const [label, pattern] of cssPatterns) {
  const matches = files.filter((name) => pattern.test(name))
  if (matches.length !== 1) {
    console.error(`首屏 CSS 期望恰好 1 个，${label} 命中 ${matches.length} 个：${matches.join(', ')}`)
    process.exit(1)
  }
  const path = join(ASSETS, matches[0])
  const size = statSync(path).size
  cssPicked.push({ label, name: matches[0], size })
  cssSize += size
}
for (const { label, name, size } of cssPicked) {
  console.log(`${(label + ' CSS').padEnd(10)} ${String(size).padStart(9)} B  ${name}`)
}
console.log(`首屏 CSS 合计 ${cssSize} B（预算 ${CSS_BUDGET_BYTES} B）`)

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
