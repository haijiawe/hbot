# `apps/web` — BotDeck 前端

这是 BotDeck 的整套 UI：启动台、Bot 实例、巡检告警、运行日志、平台接入、能力中心、设置，以及「开发」模式下的 Bot 工坊、模板库、角色库和项目详情。HBot 原来的 IDE 外壳（ActivityBar / 编辑器 / Agent 栏 / 底部面板）已不再挂载。

## 命令

```bash
cd apps/web
pnpm install
pnpm run dev        # http://localhost:1420
pnpm run build      # 生产构建
pnpm run check      # tsc --noEmit && vite build
```

## 目录

```text
src/
  App.tsx          根壳：Sidebar + Header + 内容区 + AgentPanel
  pages/           11 个页面（启动台 / 实例 / 巡检 / 工坊 / 角色 / 平台 / 能力 / 日志 / 设置 / Bot 详情 / 工坊项目）
  components/      21 个共享组件与 6 个弹窗
  styles/          7 个 CSS：tokens / base / app / runtime / studio / surfaces / inspection
  ui-mock/         浏览器内 mock 数据层，拦截 /api 与 /studio-api
  store.ts         zustand 单 store
```

## 数据层

当前是 **mock 优先**：`src/ui-mock/install.ts` 在 `main.tsx` 启动时替换 `window.fetch`，所有 `/api`、`/studio-api` 请求都返回静态夹具，因此不启动 Node 后端也能完整点击。

默认夹具已对齐 P2.10：9 个实例、8 在线、1 抖动、0 严重、4 警告、6 待配置，巡检快照 19:59:16，supervisor PID 41612。

要接 HBot 的 Rust/Tauri 后端时，不要改页面组件，只替换 `ui-mock` 这一层：把 mock 的 `window.fetch` 换成向 `window.__HBOT__.dispatch` 发命令的适配器，页面与 store 不需要动。

## 与 HBot 后端的关系

- 保留：`crates/` 的 Rust/Tauri 后端、SQLite、RPC。
- 不再挂载：`apps/web` 里原先的 IDE 外壳、Monaco 编辑器、会话/审批/调试面板。
- 数据契约目前尚未接通：BotDeck 的 `/api/bots`、`/api/logs`、`/api/inspection`、`/studio-api/*` 还是 mock。接真实数据属于下一阶段的数据适配，不是 UI 重构。
