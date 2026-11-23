# `apps/web` — BotDeck 前端（React/TS）

这是 BotDeck 的桌面 UI，只有一个产品面：**项目库 + 项目代码 Agent**。界面本身是 React/TS；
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

- `src/projectsApi.ts`：`botdeck_projects` / `botdeck_project_create` / `botdeck_project_start` /
  `botdeck_project_stop` / `botdeck_project_log`。
- `src/nativeAgentApi.ts`：`dispatch`（`project_open` / `agent_send` / `agent_cancel` /
  `agent_approve` / `edit_apply` / `edit_reject`）与 `botdeck_agent_events` 事件轮询。
- `src/uiStore.ts`：只放 UI 状态（Agent 面板开合、命令面板、主题、toast），不放服务端数据。

没有 `VITE_RUNTIME_API` / `VITE_STUDIO_API`，没有 `fetch` 到 localhost，也没有 UI mock。

## 项目库

每个项目是 `projects/<文件夹>/`，清单是 `hbot.json`：

- `runtime.kind = "process"`：Rust 用 `runtime.command` 拉起任意语言（Python / Node / Go / …）的子进程；
- `runtime.kind = "quickjs"`（或只有 `entry`）：Rust 核心用 `project_open` + `bot_start` 在宿主内运行 TypeScript；
  QuickJS 项目需要在 `bots.json` 里声明至少一个 bot，缺配置时启动会明确报错。

前端展示真实路径、运行时、语言、平台、bot 数、PID 与进程日志；QuickJS 在线状态由 Rust 项目库登记，
不伪造 PID。

## 与旧 Node 运行层的关系

旧 `botdeck-runtime/`（`supervisor.mjs` 8787 + `studio-api.mjs` 8788）已从仓库删除。
它留下的 JSON 数据副本在 `%APPDATA%\hbot\legacy-botdeck-data-2026-11-24`，只用于迁移参考，不参与构建与运行。

旧 Studio / 巡检 / 设置 / Bot 实例 / 平台 / 能力页面也随 Node 一起移除；这些功能没有 Rust 等价实现之前，
不会再以“点得动但没效果”的形式出现在产品里。后续要做，必须在 Rust 侧先建命令与数据模型。

## 目录

```text
src/
  App.tsx             根壳：Sidebar + Header + 项目库 + Agent
  main.tsx            入口；只加载 tokens / base / app 三个样式
  projectsApi.ts      Rust 项目库传输层
  nativeAgentApi.ts   Rust Agent 传输层
  uiStore.ts          轻量 UI store
  pages/Projects.tsx  项目库
  components/         Sidebar / Header / CommandPalette / NativeAgentPanel / Icon
  generated/          Rust DTO 生成物（`cargo xtask gen`，不手改）
```
