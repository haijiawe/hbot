// 首屏 JS 体积闸（C-03）：预算 430 kB（未压缩）。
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

import { readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'

const BUDGET_BYTES = 430_000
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
for (const [label, pattern] of Object.entries(groups)) {
  const matches = files.filter((name) => pattern.test(name))
  if (matches.length !== 1) {
    console.error(`首屏 chunk 期望恰好 1 个，${label} 命中 ${matches.length} 个：${matches.join(', ')}`)
    process.exit(1)
  }
  const size = statSync(join(ASSETS, matches[0])).size
  picked.push({ label, name: matches[0], size })
  total += size
}

for (const { label, name, size } of picked) {
  console.log(`${label.padEnd(7)} ${String(size).padStart(9)} B  ${name}`)
}
console.log(`首屏 JS 合计 ${total} B（预算 ${BUDGET_BYTES} B）`)

if (total > BUDGET_BYTES) {
  console.error(
    `首屏 JS 超预算 ${total - BUDGET_BYTES} B：把新页面/面板改成 lazy()，或先跑 build 看是哪个 chunk 涨了。`,
  )
  process.exit(1)
}
