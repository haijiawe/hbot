# `apps/web` — BotDeck 前端

这是 BotDeck 的整套 UI：启动台、Bot 实例、巡检告警、运行日志、平台接入、能力中心、设置，以及「开发」模式下的 Bot 工坊、模板库、角色库和项目详情。HBot 原来的 IDE 外壳（ActivityBar / 编辑器 / Agent 栏 / 底部面板）已不再挂载。

## 命令

```bash
cd apps/web
pnpm install
pnpm run backend    # 先起 BotDeck 运行层：8787 + 8788
pnpm run dev        # http://localhost:1420
pnpm run build      # 生产构建
pnpm run check      # tsc --noEmit && vite build
```

`pnpm run backend` 实际执行仓库根目录的 `botdeck-runtime/start.mjs`，同时拉起：

- `runtime/supervisor.mjs` → `127.0.0.1:8787`：Bot 进程管理、`/api/bots`、`/api/logs`、`/api/inspection`、`POST /api/agent`
- `server/studio-api.mjs` → `127.0.0.1:8788`：Bot 工坊项目、文件、Agent 运行账本

两个服务都允许跨域，前端直接请求本地端口，不依赖 Vite 代理。

## 数据层

默认是 **真实运行层**，不再安装 mock：

```dotenv
VITE_BOTDECK_BACKEND=1
VITE_RUNTIME_API=http://127.0.0.1:8787
VITE_STUDIO_API=http://127.0.0.1:8788
```

- `src/store.ts` 的 `/api/*` 请求走 `VITE_RUNTIME_API`；启动台、实例、日志、Bot 对话、Agent 都是真实数据。
- `src/inspectionApi.ts` / `src/adaptersApi.ts` / `src/studioApi.ts` 的 `/api`、`/studio-api` 同样指向本地运行层。
- 右侧「Agent 控制台」调用 `POST /api/agent`，返回的是 BotDeck 原版集群控制 Agent：能解析「重启 / 停止 / 启动 / 巡检」意图，并给出真实 PID、端口、延迟、重启与崩溃次数；不是 HBot 的代码编辑 Agent。
- 想回到浏览器内 mock：把 `VITE_BOTDECK_BACKEND` 设为 `0`，`src/ui-mock/install.ts` 会重新安装 `window.fetch` 拦截器。

## 与 HBot 后端的关系

- 保留：`crates/` 的 Rust/Tauri 后端、SQLite、RPC；它们是 HBot 原有的项目/文件/代码 Agent 能力，BotDeck UI 目前不调用。
- 新增：仓库根目录 `botdeck-runtime/`，是 BotDeck 的 Node 运行层；`crates/hbot-desktop/src/botdeck.rs` 在桌面端启动时自动拉起它，退出时按进程树收掉。
- 桌面端需要本机 Node 22+；可用 `HBOT_NODE` 指定 `node` 可执行文件路径。
- 打包时 `botdeck-runtime` 会作为 Tauri resource 一起进安装包，但安装包不包含 Node 本体、平台凭据和模型 Key。

## 目录

```text
src/
  App.tsx          根壳：Sidebar + Header + 内容区 + AgentPanel
  pages/           11 个页面（启动台 / 实例 / 巡检 / 工坊 / 角色 / 平台 / 能力 / 日志 / 设置 / Bot 详情 / 工坊项目）
  components/      21 个共享组件与 6 个弹窗
  styles/          7 个 CSS：tokens / base / app / runtime / studio / surfaces / inspection
  ui-mock/         可选的浏览器内 mock 数据层
  store.ts         zustand 单 store
```
