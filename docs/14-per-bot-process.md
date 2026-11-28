# 每项目独立进程（A 路线）

- 状态：**A 已选定；P0/P1/P2 落地，P3 主体落地，P4 收口中**（2026-11-26）
- 关联：[ADR-0006](adr/0006-execution-backend.md)、`docs/02-architecture.md` §6.1 / §9.1 / §17.3、`docs/03-directory.md` §3
- 一句话：**项目文件夹是运行边界，不是 Bot 登记行。一个项目一个库、一个 runtime 进程；一个项目只放一个 Bot 时，就是每 Bot 一个进程。**

> 2026-11-27 补充：`bots.json` 根的 `processMode` 已把这个口径做成可校验的策略。
> `project`（默认）允许一个项目承载多个 Bot（同进程多 isolate）；`bot` 要求项目**恰好一个 Bot**，
> 此时该 runtime 进程就是这个 Bot 的独占 OS 进程。切 `bot` 前必须停止所有 Bot；`bot` 模式下
> `bot_create` 拒绝添加第二个 Bot。多 Bot 项目每 Bot 一个 OS 进程仍未实现，核心会拒绝 `bot` 模式，
> 不假装支持。见 [`docs/16`](16-runtime-plugins-process-and-deploy.md) §2。

---

## 1. 为什么不是 B

用户口径已经明确：

- 一个 Bot 就是一个 Bot 项目；
- 一个项目就是一个文件夹；
- 可以同时跑七八个，各自数据不同；
- 跨 Bot 共享的只应该是**插件 / 能力包**，不是某个项目的消息、KV、作业和日志。

所以不接受“所有项目共用 `<data_dir>/hbot.db`，再用 host API 代理去抢一个写者”的方案。那是给错误的数据边界打补丁，不是做进程隔离。

B 路线（每 Bot 一个 sandbox 子进程 + 16 个 host API 代理回宿主）只适用于“一个项目多个 Bot 共用一份库、一次只开一个项目”的旧模型；A 定案后，这条路不再作为主线。

### P0 前的实现（已修复，留作证据）

| 事实 | 位置 |
|---|---|
| 源码/清单按项目文件夹组织（`hbot.json`、`bots.json`、`src/`） | `docs/02-architecture.md` §6.1 |
| 桌面/无头的 `AppState::open(data_dir)` 打开 `<data_dir>/hbot.db`，所有项目共用一份 | `crates/hbot-rpc/src/app/mod.rs:138` |
| CLI 回放读 `<project>/.hbot/hbot.db`，与桌面/无头不是同一个文件 | `docs/03-directory.md` §3 |
| `AppState` 只有一个 `project_root`；`open_project` 会先 `shutdown()` 旧项目 | `crates/hbot-rpc/src/app/mod.rs:359-390` |
| `bot_list` 只列当前项目 | `crates/hbot-rpc/src/app/handlers/bots.rs:793-797` |
| `bots.json` 是数组，一个项目可登记多个 Bot | `crates/hbot-rpc/src/app/runtime/config/schema.rs` |

P2 之后前四行已经不再是事实：桌面壳不打开业务库，项目 runtime 由 `hbot serve --project` 拉起，切项目不 `shutdown()` 旧进程。剩下的差异只有“项目可登记多个 Bot”（这是项目内多 isolate，不是多项目共库）。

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
- 宿主被强杀时不能留孤儿写者：Windows 上项目 runtime 放在宿主持有的 Job Object 里（`KILL_ON_JOB_CLOSE`）；`hbot serve` 另持 `<data_dir>/runtime.lock`（Windows `LockFileEx` / Unix `flock`），第二个同目录 runtime 在迁移/开库前就被拒绝。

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

### P1（已完成，2026-11-26）

- `hbot-store::project_migration::migrate_project_from_legacy`：旧 `<data_dir>/hbot.db` → 项目库，只读旧库、写新库。
- 只搬 `projects.path` 匹配的项目行（原始字符串或 canonicalize 后路径）；搬 `projects` / `bots` / `conversations` / `inbound` / `outbound` / `logs`（仅 `bot_id IS NOT NULL`）/ 设备表 / 作业与 KV / 巡检告警。
- `logs.bot_id IS NULL` 的 Agent 行没有项目列，无法判定归属：明确跳过，报告 `skipped_agent_logs`。
- 旧 `bot_sql/<bot_id>.db` 连同 `-wal`/`-shm` 只复制该项目 bot 的文件。
- 目标库先写 `.hbot-project-migrating-<pid>.db`，成功后再原子 rename；失败清理临时文件，不会留下“已存在但半个项目”的目标库。
- 重复打开幂等（目标库已存在 → `None`）；旧库不存在 / 未登记该项目时不创建目标库。
- `hbot serve --project` 在 `AppState::open` 前调用迁移；迁移失败拒绝启动。桌面壳不执行迁移（它只 spawn 项目 runtime）。
- 测试：`project_migration` 3 条（只搬匹配项目 + 跳过 Agent 日志；未登记不建库；失败清理临时库）+ `serve_project` 4 条真进程。

### P2（已完成，2026-11-26）

- Tauri `run()` 不再 `AppState::open`；`DesktopHost` 只有应用级 data_dir + `ProjectSupervisor` + active 项目根。
- `ProjectSupervisor`：`ensure_project` / `create_project` / `stop_project` / `shutdown_all` / `running`。
- 项目 runtime：`hbot serve --bind 127.0.0.1:0 --project <root>`，token 只经 `HBOT_TOKEN` 环境变量；stdout 读 ready JSON；stderr 转 tracing；20s ready 超时、90s RPC 超时。
- 优雅停止：宿主创建 `<project>/.hbot/desktop.stop`，CLI 走与 Ctrl-C 相同的收尾（`state.shutdown()`），10s 超时才强杀。
- 宿主生命周期：项目 runtime 加入宿主持有的 Windows Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）；宿主被强杀时内核收子进程。项目库另有 `<project>/.hbot/runtime.lock`，第二个 runtime 在同目录迁移/开库前失败，`serve_project` 真进程测试覆盖“同项目第二个被拒、第一个退出后可重开”。
- `WsClient`：auth 第一帧 → 写任务 / 读任务 → 按 JSON-RPC id 配对；事件帧按项目根广播；断线后所有在飞请求返回 `-32006`。
- `dispatch_on` 只本地处理 `app_info` / `project_open` / `project_create`；其余转发 active 项目 WS；`project_open` 不再 shutdown 旧项目。
- 事件泵按 active 项目过滤：切到 B 后 A 的后台事件不会串进 B 面板。
- 桌面崩溃摘要不再写全局 `logs` 表；`--logs-tail` 改读 `<data_dir>/logs/crash-*.log`。
- 验收测试 `opens_two_project_runtimes_without_a_global_database`：真进程开 A/B、两份 `.hbot/hbot.db`、宿主 data_dir 无 `hbot.db`、切 B 后 A 仍在、`bot_list` 走 active 项目、单独停 A 不影响 B、停 active 清空指针。`hbot-desktop` 51 条测试通过。

### P3（主体已完成，2026-11-26）

- 启动台“运行中的项目”：每个项目 PID / CPU / 内存 / 当前标记；3s 刷新；可切换、可停止后台项目。
- `project_runtimes` / `project_stop` 是宿主级 Tauri 命令；`project_runtimes` 用 `sysinfo` 采项目子进程 `cpu_usage` / `memory`。
- 前端 `listProjectRuntimes` / `stopProjectRuntime` 只在 `lib/ipc-tauri.ts` 说 Tauri 原始协议，hub 不直接 `invoke`。
- 单 Bot 的 `BotRuntimeView` CPU 仍是项目进程内 isolate 线程口径；项目级 CPU 是子进程口径，两者不混。
- **已验**：`eight_project_runtimes_run_together` 真进程同时开 8 个项目：8 个 PID、8 份 `.hbot/hbot.db`、每个 runtime 都有真实内存读数、宿主无全局库，全部停止后表为空。
- **未验**：7–8 个真实项目的长时压力/消息吞吐。

### P4（主体已完成，2026-11-26）

- 已移除 `hbot serve` 的隐式全局库默认：没有 `--project` 时必须显式 `--data-dir`；桌面壳永不打开业务库。
- 已更新 `docs/02-architecture.md` §2 / §17.3 / §17.4、`docs/03-directory.md` §3、ADR-0002 进程形态、`S5` 打包前置、`HANDOFF` 与 `AGENTS`。
- 已配置 Tauri `bundle.externalBin = ["binaries/hbot"]`；`scripts/build-desktop.mjs` 先构建 release CLI 并复制成 `binaries/hbot-<target-triple>(.exe)`；`ProjectSupervisor` 在宿主 exe 同目录（含 `resources/`）找带 triple 的 sidecar；`scripts/check-tauri-conf.mjs` 检查 sidecar 实物。
- 已实跑 `node scripts/build-desktop.mjs --skip-web`：release CLI + sidecar + 桌面 exe 产出，配置校验 64 项通过；`verify-crash-report.ps1` A/B/C 全 PASS。
- 崩溃恢复：宿主保留 degraded 条目并给退出原因；启动台“项目进程”显示“已退出 / 原因 / 重启”。新增 `crashed_project_is_reported_as_degraded_and_can_restart` 真进程测试。
- 闸门：`cargo test --workspace --tests` 2107 passed / 14 ignored / 0 failed（2121 条 / 117 bins）；web 78 文件 / 922 用例；fmt / workspace clippy / deps / gen 全绿。
- **未做**：真实 `cargo tauri build` / NSIS 安装后启动项目 runtime 的真机走查；7–8 项目长时压测；真机升降级/迁移演练。
- **环境限制**：含 doctest 的 `cargo test --workspace` 仍有 4 条 `hbot-core` redact doctest 在受限令牌下 `CreateProcess` 拒绝访问；不是断言失败。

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

- P3 只证明“启动台能看到/切换/停止多个项目，Rust 测试证明 8 个项目同时存活、库分开、停 A 不影响 B”。**没有**做 7–8 个真实项目的长时消息吞吐压测。
- 项目进程崩溃后宿主保留 degraded 条目（`alive=false` + `last_error`），启动台标“已退出”、显示退出原因并提供“重启”；`crashed_project_is_reported_as_degraded_and_can_restart` 真进程覆盖 kill → degraded → project_open 重拉、PID 变化。验收第 4 条现已成立。
- 安装包 sidecar 已配置、构建前置与配置校验已通过，但**没有真跑 bundler/NSIS 安装后在干净机器上启动项目**；这条只能算“打包输入就绪”，不能算“安装包验收通过”。
- 旧全局库 `logs.bot_id IS NULL` 的 Agent 行仍留在旧库备份，没有只读 UI 入口。
- 热重载/崩溃重启在项目进程模型下的 PID 变化还没定；按项目进程重启是自然候选。
- 没有“第二个核心”：项目进程跑的是同一个 `hbot serve`，不是新协议/新 DTO。
