# `apps/web` — BotDeck 前端（React/TS）

这是 BotDeck 的桌面 UI，产品面是**项目库 + Bots 运行面 + 设置（只读）+ 项目代码 Agent**。界面本身是 React/TS；
所有数据和动作都经 `__TAURI_INTERNALS__.invoke` 进 Rust，不再请求 Node 的 8787/8788。

## 命令

```bash
cd apps/web
pnpm install
pnpm run dev        # http://localhost:1420，浏览器预览没有 Tauri IPC
pnpm run build      # 生成 dist/，由桌面壳内嵌
pnpm run check      # tsc --noEmit && no-any 检查 && vitest && vite build
```

浏览器预览只用于看样式：项目库会明确显示“只在 Rust 桌面端可用”，不会回退到 mock 数据，也不会显示假按钮。

## 数据层

- `src/rustRpc.ts`：唯一的 Tauri IPC 底座，统一 `invokeRust` / `dispatchRust` / `dispatchRustData`。
- `src/projectContext.ts`：记住 Rust 最近一次确认打开的项目路径；同一项目不重复发 `project_open`
  （该命令会停 Bot、清 Agent 回合与待审 Diff）。
- `src/projectsApi.ts`：`botdeck_projects` / `botdeck_project_create` / `botdeck_project_start` /
  `botdeck_project_stop` / `botdeck_project_log`。
- `src/botsApi.ts`：`dispatch` 的 `bot_list` / `bot_start` / `bot_stop` / `bot_inject` /
  `bot_conversations` / `bot_jobs` / `bot_waits` / `logs_tail`。
- `src/nativeAgentApi.ts`：`dispatch`（`project_open` / `agent_send` / `agent_cancel` /
  `agent_approve` / `edit_apply` / `edit_reject`）与 `botdeck_agent_events` 事件轮询。
- `src/settingsApi.ts`：`settings_get`；只读模型/沙箱状态与密钥存在性，不返回密钥明文。
- `src/uiStore.ts`：只放 UI 状态（当前页面、Agent 面板开合、命令面板、主题、toast），不放服务端数据。

没有 `VITE_RUNTIME_API` / `VITE_STUDIO_API`，没有 `fetch` 到 localhost，也没有 UI mock。

## 项目库

每个项目是 `projects/<文件夹>/`，清单是 `hbot.json`：

- `runtime.kind = "process"`：Rust 用 `runtime.command` 拉起任意语言（Python / Node / Go / …）的子进程；
- `runtime.kind = "quickjs"`（或只有 `entry`）：Rust 核心用 `project_open` + `bot_start` 在宿主内运行 TypeScript；
  QuickJS 项目需要在 `bots.json` 里声明至少一个 bot，缺配置时启动会明确报错。

前端展示真实路径、运行时、语言、平台、bot 数、PID 与进程日志；QuickJS 在线状态由 Rust 项目库登记，
不伪造 PID。

## Bots 运行面

Bots 页面只读当前 Rust workspace 的快照，不另开连接：

- 项目选择：同一项目只发 `bot_list`；切换项目才 `project_open`，并明确提示会停掉旧项目 Bot；
- Bot 卡片：`bot_list` 合并 `bots.json` 声明与库内状态，未落库的 `updatedAt=0` 会显示为“未落库”；
- 启停：`bot_start` / `bot_stop` 走真实 supervisor，失败原样展示，不把错误吞成“已启动”；
- 会话 / 作业 / 等待：`bot_conversations` / `bot_jobs` / `bot_waits`，5 秒轮询；
- 日志：`logs_tail`（`source=bot|agent`），不读 Node 日志文件；
- 测试注入：`bot_inject` 写真实入站队列，仅对已有会话开放。

未落库的声明 Bot 没有库行，会话/作业/等待会返回 not found；页面在这类 Bot 上不请求详情，而是提示先启动。

## 设置（只读）

设置页读的是宿主真实配置快照，不是可编辑表单：

- 模型：`settings_get` 返回 provider、baseUrl、model、maxSteps 和 `modelConfigured`；缺字段时同时返回诊断；
- API Key：只显示 `apiKeySet`（已配置 / 未设置）；**值永远不返回页面**，也不写日志；
- 沙箱：当前档位（`read_only` / `workspace_write` / `danger`）与命令白名单；空名单明确提示命令工具会拒绝；
- 配置文件：`<dataDir>/agent.json` 的路径与是否存在；环境变量只列变量名，不列值；
- 配置源仍是 `agent.json` / 环境变量，页面不写配置；修改后点“重新读取”。

配置不完整不是 IPC 失败：命令成功返回，页面把 `modelError` / `sandboxError` 呈现为可修诊断，而不是白屏。

## 与旧 Node 运行层的关系

旧 `botdeck-runtime/`（`supervisor.mjs` 8787 + `studio-api.mjs` 8788）已从仓库删除。
它留下的 JSON 数据副本在 `%APPDATA%\hbot\legacy-botdeck-data-2026-11-24`，只用于迁移参考，不参与构建与运行。

旧 Studio / 巡检 / 设置 / Bot 实例 / 平台 / 能力页面也随 Node 一起移除；这些功能没有 Rust 等价实现之前，
不会再以“点得动但没效果”的形式出现在产品里。后续要做，必须在 Rust 侧先建命令与数据模型。
当前的“设置”是 2026-11-24 新建的**只读宿主快照**，不是旧 Node `Settings.tsx` 的恢复。

## 目录

```text
src/
  App.tsx             根壳：Sidebar + Header + 页面（项目库 / Bots / 设置）+ Agent
  main.tsx            入口；只加载 tokens / base / app 三个样式
  rustRpc.ts          Tauri IPC 唯一底座
  projectContext.ts   当前 Rust 项目路径记忆与切换事件
  projectsApi.ts      Rust 项目库传输层
  botsApi.ts          Rust Bot 运行面传输层
  settingsApi.ts      Rust 设置只读传输层
  nativeAgentApi.ts   Rust Agent 传输层
  uiStore.ts          轻量 UI store
  pages/Projects.tsx  项目库
  pages/Bots.tsx      Bots 运行面
  pages/Settings.tsx  设置只读快照
  components/         Sidebar / Header / CommandPalette / NativeAgentPanel / Icon
  generated/          Rust DTO 生成物（`cargo xtask gen`，不手改）
```
