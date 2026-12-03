# 项目约定（给人和 Agent 看）

- 入口：`src/main.ts`，`export default defineBot({ onMessage })`。
- 依赖：只能相对 import（`./lib`、`../lib/x`）；裸包名只有 `'hbot'` 合法。
- 没有 fs / net / process / require / eval / 动态 import()。
- 类型：`hbot.d.ts` 由核心生成，**不要手改**；改了 `hbot check` 会报不一致。
- 预算：`hbot.json` 的 `limits` 只能调低，不能超过宿主硬上限。
- 基础命令：所有模板与 blank 项目自带 `/ping`、`/关于`、`/我的ID`；`/我的ID` 只在私聊显示平台 ID。
- 出口：所有副作用都经 `ctx.reply` / `ctx.log`，没有隐式 IO。
