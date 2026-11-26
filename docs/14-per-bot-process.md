# 每项目独立进程（A 路线）

- 状态：**已选定 A，P0 已落地**（2026-11-26）
- 关联：[ADR-0006](adr/0006-execution-backend.md)、`docs/02-architecture.md` §6.1 / §9.1、`docs/03-directory.md` §3
- 一句话：**项目文件夹是运行边界，不是 Bot 登记行。一个项目一个库、一个 runtime 进程；一个项目只放一个 Bot 时，就是每 Bot 一个进程。**

---

## 1. 为什么不是 B

用户口径已经明确：

- 一个 Bot 就是一个 Bot 项目；
- 一个项目就是一个文件夹；
- 可以同时跑七八个，各自数据不同；
- 跨 Bot 共享的只应该是**插件 / 能力包**，不是某个项目的消息、KV、作业和日志。

所以不接受“所有项目共用 `<data_dir>/hbot.db`，再用 host API 代理去抢一个写者”的方案。那是给错误的数据边界打补丁，不是做进程隔离。

B 路线（每 Bot 一个 sandbox 子进程 + 16 个 host API 代理回宿主）只适用于“一个项目多个 Bot 共用一份库、一次只开一个项目”的旧模型；A 定案后，这条路不再作为主线。

### 当前实现与用户口径的差距

| 事实 | 位置 |
|---|---|
| 源码/清单按项目文件夹组织（`hbot.json`、`bots.json`、`src/`） | `docs/02-architecture.md` §6.1 |
| 桌面/无头的 `AppState::open(data_dir)` 打开 `<data_dir>/hbot.db`，所有项目共用一份 | `crates/hbot-rpc/src/app/mod.rs:138` |
| CLI 回放读 `<project>/.hbot/hbot.db`，与桌面/无头不是同一个文件 | `docs/03-directory.md:77` |
| `AppState` 只有一个 `project_root`；`open_project` 会先 `shutdown()` 旧项目 | `crates/hbot-rpc/src/app/mod.rs:359-390` |
| `bot_list` 只列当前项目 | `crates/hbot-rpc/src/app/commands/bots.rs:793-797` |
| `bots.json` 是数组，一个项目可登记多个 Bot | `crates/hbot-rpc/src/app/runtime/config.rs:678` |

A 路线要修的是前四行：**数据边界回到项目文件夹，进程边界跟着项目文件夹，宿主不再持有项目库。**

---

## 2. 目标形态

```text
BotDeck 宿主（Tauri 壳 / 项目启动台）
├─ ProjectSupervisor          只做：项目列表、进程启停、PID/状态、汇总
│  ├─ project-runtime(A)       hbot serve --project A
│  │   ├─ AppState(A)          <A>/.hbot/hbot.db、adapter、BotRegistry、Agent、sandbox
│  │   └─ QuickJS isolate      （项目里只放一个 Bot 时，就是 Bot 的执行进程）
│  ├─ project-runtime(B)       hbot serve --project B
│  └─ ...
└─ WebView                    通过 WS/项目连接读 A 或 B；不直接开任何 hbot.db

共享的只有：代码模板、插件/能力包、UI 组件、发布制品；不共享运行数据。
```

### 2.1 进程边界

- **项目**是运行边界：一个打开并运行的项目 = 一个 `project-runtime` 进程。
- 项目里只登记一个 Bot → 这个进程就是“每 Bot 独立进程”。
- 项目里登记多个 Bot → 它们属于**同一个项目**，共用一个项目库、一个 adapter 池、一个进程；项目内可以每 Bot 一个 isolate。不是“多个项目挤一个进程”。
- 宿主不再创建 `AppState`、不再打开 `hbot.db`、不再跑 adapter、不再跑 sandbox。
- 宿主只保留：窗口、托盘、项目目录选择、进程管理、跨项目状态汇总、UI。

### 2.2 数据边界

- 每个项目：`<project>/.hbot/hbot.db`、`<project>/.hbot/bot_sql/`、`<project>/.hbot/logs/`。
- 项目库只包含这个项目的 `project_id` 行；不复制、不读取别的项目。
- 全局 `<data_dir>` 只保留应用偏好、崩溃报告、安装身份；不再作为业务库。
- 旧全局库要迁移：按 `project_id` 把行导入各项目库；迁完保留只读备份，不删。
- 插件/能力包可以跨项目安装，但安装的是**代码/声明**；运行数据仍落各自项目库。

### 2.3 通信边界

- 宿主 ↔ 项目进程：复用 `hbot-rpc` 的 WebSocket 协议，不新造第二套 Command/Event。
- 项目进程由宿主用 `hbot serve --project <root>` 拉起：
  - 只绑 `127.0.0.1:0`；
  - token 随机生成，只走 stderr/父进程内存，不写前端；
  - stdout 一行 `{"type":"ready","addr":"…","pid":N}`；
  - 宿主读 ready 行后建立 WS 连接。
- **不需要 host API 代理**：`ctx.kv` / `ctx.sql` / `ctx.ai` / `ctx.send` 都在项目进程内，直接对着自己的库/自己的 adapter。
- 宿主只发命令、收事件；不碰项目库文件。

### 2.4 多项目同时运行

- 宿主维护 `ProjectSupervisor`：`root -> {child, addr, token, state, pid}`。
- 打开项目 = 确保 runtime 进程存在；切到另一个项目 = 连另一个 WS，**不停旧项目**。
- 关项目/退出应用 = 逐个发 shutdown，等超时再 kill。
- 启动台显示每个项目的 PID、运行中 Bot 数、消息计数；这些从各自 WS 的 `bot_list`/事件汇总，不从共享库读。
- 崩溃：某个项目进程挂了，只影响该项目；宿主把该项目标为 `degraded`，可重启，其它项目不受影响。

### 2.5 指标

- `host_pid`：BotDeck 宿主 PID（仅说明控制面）。
- `worker_pid` / `project_pid`：承载该项目的 runtime 进程 PID。
- `cpu_percent`：该项目进程的 CPU，不再混入宿主 UI/其它项目。
- `isolate_memory_bytes` / `isolate_count`：项目进程内 QuickJS 读数。
- 进程数 = `ProjectSupervisor` 中运行中的项目数；一个项目只放一个 Bot 时等于 Bot 进程数。

### 2.6 不变量

- 同一 `(bot_id, conversation_id)` 仍串行；项目内多 isolate 的调度规则不变。
- 每个项目库仍是单写者：只有该项目进程写它。
- 跨项目没有共享事务、没有共享 inbound 去重表；项目之间互不影响。
- 生成代码仍无 `fs/net/process/require/import`；审批/设备/路径/HTTP 判据仍在项目进程内。
- 发布制品仍排除 `bots.json` / `.env`，只带源码与登记指纹。

---

## 3. 分阶段

### P0（已完成，2026-11-26）

- `hbot serve` 新增 `--project <root>`。
- 没给 `--data-dir` 时，数据目录默认 `<project>/.hbot`；`--data-dir` 仍可显式覆盖。
- `serve` 启动时 `AppState::open(<project>/.hbot)` 后 `open_project(root)`，项目库/`bot_sql/` 都在项目内。
- 测试：
  - `serve_project_defaults_its_data_dir_to_the_project_folder`
  - `explicit_data_dir_wins_over_the_project_folder`
  - `a_project_serve_opens_its_own_database_under_the_project_folder`
  - `two_project_runtimes_do_not_share_the_same_database_file`
- 未做：桌面宿主还没改成“项目进程管理器”；旧全局库迁移还没做；UI 还是一次一个项目。

### P1：旧库迁移 + 项目库边界

- 给 `hbot-store` 增加按 `project_id` 导出/导入的迁移工具。
- 打开项目时：若 `<project>/.hbot/hbot.db` 不存在，创建并从旧 `<data_dir>/hbot.db` 导入该项目行；
- 迁移后旧库保留只读备份，不删；重复打开幂等。
- 项目库内只保留本项目行；`bot_sql/` 同样按项目目录。
- 验收：同一旧库拆两个项目，各自库行数/内容独立；互相查不到。

### P2：桌面壳改成项目进程管理器

- Tauri `run()` 不再 `AppState::open`；改为 `ProjectSupervisor`。
- 宿主用 `hbot serve --project` 拉起项目进程，读 ready 行，建立 WS 客户端。
- `project_open` 改成“确保项目进程存在并连上”，不再 `shutdown()` 旧项目。
- 文件/编辑器/Agent 命令仍走项目 WS；宿主不直接读写项目库。
- 验收：开 A、开 B，两个 PID 不同；切到 A 不停 B；杀 A 不影响 B 和宿主。

### P3：多项目 UI 与指标

- 启动台项目列表显示每个项目状态/PID/Bot 数；当前项目编辑器只连一个 WS。
- `BotRuntimeView` 的 PID/CPU/内存改为项目进程读数。
- 日志/巡检/发布按项目库读；跨项目只做摘要。
- 验收：同时跑 7–8 个项目；每个项目独立库；UI 能列出全部 PID；一个项目崩溃只它自己变红。

### P4：收口

- 移除桌面/无头的全局业务库默认路径；只保留兼容入口。
- 更新 `docs/02-architecture.md` §9.1 / §17.1、`docs/03-directory.md`、`HANDOFF`、`AGENTS`。
- 全量 `scripts/check.sh`、桌面真机、7–8 项目压力测试。
- 没有“第二个核心”：项目进程跑的是同一个 `hbot serve`，不是新协议/新 DTO。

---

## 4. 验收（不做假）

1. 两个项目进程：`project_pid` 不同，`<A>/.hbot/hbot.db` 与 `<B>/.hbot/hbot.db` 都存在，互不包含对方行。
2. 旧全局库迁移后，项目 A 的 `bot_kv` / inbound / logs 在 A 库；B 查不到。
3. 开 A 再开 B，A 的 Bot 仍在跑（不是“切项目就停旧项目”）。
4. kill A 的 runtime 进程：宿主存活，B 继续跑；A 标 degraded，可重启。
5. `ctx.kv` / `ctx.sql` / `ctx.send` 在项目进程内直接执行，不回宿主代理。
6. 同时 7–8 个项目：进程数、PID、CPU、内存都能在启动台看到。
7. 全量闸门绿；Rust/web 测试数不低于当前基线。

---

## 5. 还没做 / 不要冒充

- P0 只证明“项目 runtime 能用项目自己的库”；桌面壳仍是旧的进程内 `AppState`，还没有多项目 supervisor。
- 旧全局库到项目库的迁移还没写，不能声称“已有数据自动分家”。
- 多项目 UI、跨项目汇总、7–8 项目并发还没验。
- 热重载/崩溃重启在项目进程模型下的 PID 变化还没定；按项目进程重启是自然候选，但要在 P2 一次定。
