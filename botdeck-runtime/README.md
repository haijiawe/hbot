# `botdeck-runtime` — BotDeck Node 运行层

从 BotDeck 主工程原样搬入的运行层，不是 HBot Rust 后端的替代实现：

- `runtime/supervisor.mjs`：Bot 进程管理、探活、日志、巡检、`POST /api/agent`
- `runtime/adapters/`：QQ / 飞书 / Discord / Telegram / Slack / 钉钉 / 企微 / Minecraft 适配器
- `runtime/plugins/`：插件宿主与 Bot 级插件实例
- `server/studio-api.mjs`：Bot 工坊项目、文件、试跑、Agent 运行账本

## 启动

```bash
node botdeck-runtime/start.mjs
# 或
pnpm --dir apps/web backend
```

启动后：

- `http://127.0.0.1:8787`：`/api/bots`、`/api/logs`、`/api/inspection`、`POST /api/agent`
- `http://127.0.0.1:8788`：`/studio-api/*`

两个服务都允许跨域，前端直接请求本地端口。

## 依赖

只依赖 Node 22+ 与内置模块；Minecraft 适配器需要额外安装 `mineflayer`，未安装时该实例显示适配器异常，不影响其他实例。

## 状态

`runtime/bots.json`、`runtime/plugins/installed/`、`server/data/studio-store.json` 是初始演示夹具。运行后产生的 `runtime/.run/`、`runtime/runtime.log`、`server/data/*` 变更属于本地状态。
