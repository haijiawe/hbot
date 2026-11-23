# 工作台交接：Mino 形态 → HBot-Next（已落地，commit 2af0679；2026-11-23 增补见文末）

> 把 `D:\Downloads\Mino-Bot` 里做好的 bot 工作台（十面 + Agent 栏）交接到本仓。
> 技术栈保持本仓的 React 19 + TS strict + Vite + zustand；数据仍走 `dispatch`，不直接 fetch。

## 状态：已完成

- 十面导航已接入（新增 `overview` / `templates` 两面，补进 layout 类型/标题表/偏好白名单/活动栏/App 渲染）。
- 12×7 描述性矩阵已进能力面主区（`src/lib/scaffold-matrix.ts`），侧栏只放声明摘要。
- 闸门全绿：`tsc --noEmit` 0 错、`vitest run` 70 文件 854 测试通过、`vite build` 成功、`check-ipc-no-any` 通过。
- 已更新 `workspace-store.navigation.test.ts`：能力面从「侧栏面」改为「整页面」是有意的语义变更，测试断言同步。

## 本轮未做的（明确边界）

- 会话面的 action 折叠、幂等 event_id、粘性绑定提示：2026-11-23 已先补只读活动/等待摘要
  （`bot_conversations` 扩字段 + `xtask gen`），但 action 折叠与幂等/粘性仍没做，因为
  那边还没有 traces 命令；三者不能拿"会话面有数据了"当已完成。
- 7 篇 kit 原文文档：那边 `docs-view` 读项目内文件，与 Mino 版的内嵌副本语义不同，本轮未替换。
- 原生 AI 面板/模板命令：均未新增，避免动核心。

## 决策（已与用户确认）

1. **整体形态换成 Mino 工作台**：左侧分组文字导航 + 主内容区 + 右侧 Agent 栏。
2. **不丢 IDE 能力**：Monaco 编辑器、底部面板、Agent 审批/Diff、试跑、调试等设备面板全部保留，作为主区的"编辑器入口"存在——点资源管理器里的文件就切过去。
3. **Agent 栏保留本仓版本**：它有审批/Diff/撤销，比 Mino 版的 canned 回答强；把 Mino 版的"读 traces · 不替你改东西"限制语与引用块理念融进去。
4. **数据走命令入口**：不新增强依赖；能复用 `bot.list` / `bot_jobs` / `bot_waits` / `bot_conversations` / `workspace.tree` / `fs.read` 的就用，缺的按本仓规矩加 DTO + `xtask gen`。

## 对照：`D:\Downloads\Mino-Bot` → 本仓

| 面（Mino） | 本仓落点 | 做法 |
|---|---|---|
| 首页 `bot-home.js` | `features/workbench/home-view.tsx` | 已有，补：4 统计里的真冒烟/健康态、实例卡健康点 |
| 概览 `bot-overview.js` | **新建** `features/workbench/overview-view.tsx` | 单 bot：manifest 六项 + memory/observability、预算四项、三端点、进行中会话、待批准 |
| 会话 `bot-sessions.js` | `features/workbench/conversations-view.tsx` | 已有，补：消息数/最后活动/待回复（2026-11-23 已落地）；action 折叠、只读输入区、幂等 event_id、粘性绑定仍未 |
| 作业看板 `bot-jobs.js` | `features/workbench/jobs-board-view.tsx` | 已有，补：右侧抽屉（channel/实例/trace_id/耗时） |
| 能力 `bot-caps.js` | `features/workbench/capabilities-view.tsx` | 已有，补：scaffold-matrix 的 12×7 描述性形态（19 种状态文案） |
| 渠道 `bot-channels.js` | `features/workbench/channels-view.tsx` | 已有，补：credential_ref 脱敏、归一化字段、重连按钮 |
| 模板 `bot-scaffold.js` | **新建** `features/workbench/templates-view.tsx` | 7 张模板卡 + `disabled` 的"用它新建" |
| 设计文档 `bot-docs.js` + `botdocs.js` | `features/workbench/docs-view.tsx` | 已有，补：7 篇 kit 原文、分组、表格渲染 |
| 资源管理器 `bot-explorer.js` | `features/explorer/explorer-view.tsx` | 已有，保留（本仓接的是真项目文件，比 Mino 版强） |
| 设置 `bot-settings.js` | `features/settings/settings-view.tsx` | 已有，补：真 limits/脱敏规则来源 |
| 右侧 Agent `botkit.js` | `features/agent/agent-panel.tsx` | 保留本仓版，融入限制语与引用块 |

## 必改的耦合点（漏一个编译就红）

- `src/lib/layout.ts`：`SidebarView` 加 `overview` / `templates`，`SIDEBAR_VIEW_TITLES` 同步（Record 穷尽检查）
- `src/lib/layout-prefs.ts:52`：持久化白名单登记新面
- `src/app/activity-bar.tsx:108-185`：活动栏加条目（分组：运行与观测 / 构建与内容 / 契约与文档 / 设置）
- `src/app/App.tsx:54-75` `renderSidebar()`：加 case；`:85-99` `renderPage()` 判定整页面
- `src/stores/workspace-store.ts:332` `isFullPageView()`：新面是否占满编辑区
- `src/app/use-global-keybindings.ts`：快捷键穷尽检查（`never`）

## 数据缺口与处理

| 想要的数据 | 现状 | 处理 |
|---|---|---|
| 注册表 / manifest / 文件树 | `bot.list` / `fs.read` / `workspace.tree` 已有 | 直接复用 |
| 作业 / 会话 | `bot_jobs` / `bot_waits` / `bot_conversations` 已有 | 直接复用 |
| traces（事件流/幂等/粘性） | **无命令** | 优先从 `bot_jobs` + `logs.tail` 推导；确实需要再加 DTO（改 Rust + `xtask gen`） |
| 模板清单 | **无命令** | 先做静态常量（与 Mino 版一致），不加命令 |
| 冒烟结果 | **无命令** | 读项目内 `runtime/smoke.json`（若存在） |

## 样式规则

- 颜色/圆角/间距只用 `styles/theme.css` 的无前缀令牌，**不写颜色字面量**。
- 工作台视觉类名用 `.wb-*`，能力矩阵用 `.cap__*`；不引入 `--bf-*`。
- 布局数值从 `lib/layout.ts` 的 `resolveLayout()` 取，不在组件写 px。
- 深色由 `<html data-theme>` 顶层覆盖，组件不写深色分支。

## 验收闸门

```bash
cd apps/web
./node_modules/.bin/tsc --noEmit
./node_modules/.bin/vitest run
./node_modules/.bin/vite build
node scripts/check-ipc-no-any.mjs
```

四个全绿 + 逐面截图对比 `D:\Downloads\Mino-Bot\shots\`，才算交接完成。

## 2026-11-23 增补：会话面只读可观测性

- 存储新增 `ConversationSnapshot` / `ConversationWaitBrief` 与
  `Store::list_conversation_snapshots_for_bot`：一次取齐会话行、入站/出站条数与最后时间、
  当前 `state='pending'` 的 `ctx.session.prompt`。没有扩 `Conversation` 结构体字面量，
  既有调用方零改动。
- `ConversationSummary` 增补 `inboundCount` / `outboundCount` / `lastInboundAt` /
  `lastOutboundAt` / `pendingWait`；`bot_conversations` 改读快照，`xtask gen` 同步
  `ConversationSummary.ts` 与新增 `ConversationWaitSummary.ts`。
- 会话面显示 `入 N · 出 N · 最后活动 MM-DD HH:MM`；有待回复时单独一行贴 prompt 与截止时间，
  右侧 `待回复` / `已超时` 徽标。`已超时` 只是 UI 判据（库里仍是 pending），不代替等待状态机。
- 明确未做：action 折叠、只读输入区、幂等 `event_id` 标签、粘性绑定提示 —— 仍缺 traces 命令。
