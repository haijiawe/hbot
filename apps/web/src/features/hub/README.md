# hub

> 启动台（`启动` 模式）：项目/机器人总览、运行态、宿主进程指标与项目切换。

## 关键文件

| 文件 | 做什么 |
|---|---|
| `hub-pages.tsx` | 启动台主视图：Bot 卡片、项目信息、模型/平台/运行态、创建与启动动作 |
| `bot-detail.tsx` | 单个 Bot 的详情页：会话、日志、连接与运行信息 |
| `hub-inspection.tsx` | 巡检视图：异常 Bot、告警动作与状态 |
| `loading-rows.tsx` | 启动台骨架/加载行 |

## 边界

- 只读真实 store：`runStore`、`workspaceStore` 和 `ipc` 返回的数据；没有后端字段的卡片不画。
- 浏览器 dev 走 `ipc-mock` 时只用于看布局/文案，不代表真实项目、数据库或运行态。
- 不在这里写业务规则；创建/启动/停止都经 `lib/ipc.ts` 的命令。

## 测试

`hub-pages.test.tsx`、`bot-detail.test.tsx`、`hub-inspection.test.tsx`，覆盖启动台渲染、空状态、运行态与巡检动作。
