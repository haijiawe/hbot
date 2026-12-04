# HANDOFF —— 交接给下一个会话的 lead

> **本文件是快照，不是真源。** 真源永远是：
> `AGENTS.md`（坑与"改 X 去哪"）、`docs/04-implementation-plan.md`（里程碑与出口标准）、
> `docs/02-architecture.md`（架构与契约）。每次交接时更新本文件，冲突时以真源为准。
>
> 本快照时间：**2026-11-27**（Agent 前端六缺口收口与真实桌面 UI 验收见文中同日段；原 2026-11-22 能力面记录保留）；**最近补充 2026-11-29**（Web IPC 三层收敛与 mock 状态拆分见下方同日段）。`C4.jobs`、`C2.session`、`C3.send`/`C3.notify`（含附件 `ctx.sendImage` / `ctx.sendFile`）、`C1.webhook`、`onStart`/`onStop`（含 `shutdown` 触发点）、`C2.sql`、`C3.file`（含每 bot 磁盘配额）、`onSchedule`（= `onTimer` 的正式名）全部落地，另加 **`C6.device` 的按窗口截图**（`ctx.device.screen({ window })`）、`ctx.session.prompt` 的**超时重发提示**（`reminders`，2026-11-20）、`ctx.files.read` 的**按行范围读**（`startLine`/`endLine`，2026-11-20）、**作业与等待的只读面板**（底部面板「作业」页签 + `bot_jobs`/`bot_waits`，2026-11-20）—— **M7 第 1–5.5 步完成，能力面已无缺口**；`examples/` 三个无凭据示例 2026-11-20 入库，M7 出口标准里「三类示例项目」那一半变成可自动验证的；同日又补齐 **`C3.file` 的递归删除 / 二进制读 / 按行写**、**webhook 路由级超时 `timeoutMs`**、**作业池上限 `limits.maxPendingJobs`** 与 **三个示例的整体 e2e**（`crates/hbot-rpc/tests/examples_e2e.rs`）。同日又接上 **`onStop(crash)` 的触发点**：supervisor 的读循环意外结束（订阅被关 / 入队失败）会经 `ReadLoopExit` + `ReadExitSlot` 传出，rpc 侧按 `StopReason::Crash` 停机并跑 `onStop`（`crates/hbot-rpc/tests/crash_capability.rs`）—— `docs/07` §4.6 里「枚举与渲染就位、但没有可靠检测」的那个缺口已关闭。 同轮又收掉 `docs/07` 里最后两件原本记「还没做」的本地能力：**`ctx.sql` 的读走独立只读连接**（`PRAGMA query_only = ON`，长 SELECT 不再占写锁，`hbot-store/src/bot_sql.rs`）与 **`jobs` 的宿主级预算上限**（`bots.json` 的 `limits.jobBudgetMs`，判据只有 `hbot_core::effective_job_budget_ms` 一份）。 同轮开始做**桌面端的端到端验收（A）/ 长时稳定性压测（B）/ 五分钟上手指南（C）**：`scripts/verify-*.ps1` 五支全过、安装包冒烟 11 项 PASS（`docs/spikes/S14-desktop-acceptance.md`）；压测首轮抓到真 bug——`hbot serve` 少一条事件桥（业务 emit 到 `EventBus`，WS 只认 `event_sink()`，桌面壳靠 `spawn_event_pump` 所以只有无头宿主坏），已补 `forward_events` 并加回归测试；零配置上手也补了两处——`project_create` 现在自带一条 `local` 的 `bots.json` 条目、`bot_list` 合并 `bots.json` 的声明（否则「新建项目 → 点启动」必 -32002、「试跑」页签永远是空的），`docs/quickstart-desktop.md` 是配套的九节指南。压测的**长时轮也已经跑完**：`scripts/soak-serve.ps1 -Minutes 120` 九条判据全 PASS（内存斜率 0.17 MB/10 min、峰值 7.2 MB、p95 41 ms、max 136 ms、回复 1438/1438、error 行 0、db 1.6 MB、WAL 峰值 4.0 MB、强杀后 10 ms 消失），写进 `docs/spikes/S15-soak.md`；五个 commit 之后 CI 在 head `e5fdfad` 上**连续第九次全绿**（run `44808915396`，workflow 级 `success`）。 同轮还按 DSH 的形态补了**可读性基础设施**：17 个 crate、12 个 web feature 目录与 `apps/web/src` 各有一份 `README.md`（职责 / 关键文件 / 边界 / 上下游 / 测试），新增 [`docs/10-plugin-model.md`](10-plugin-model.md) 讲清编译期 seam 与组合根、以及为什么不做运行时 `dlopen`；`AGENTS.md` §2 的目录地图因此扩成四列（多一列「说明书」）。此外把 `docs/07` 里记成「未实测」的 Windows DPI 虚拟化补成了实测（150% 缩放下 Unaware 报 96/逻辑像素、PMv2 报 144/物理像素），并修掉了一条只在 100% 缩放下成立的假断言（坑 141）。

> **2026-11-29 补充：Web IPC 三层收敛与 mock 状态拆分。**
>
> - `54561f2`：72 条 UI 命令到 wire 的映射收成 `apps/web/src/lib/command-registry.ts`，`ipc-tauri.ts` 从 956 行降到 581 行，只留 7 条 custom；新增 `ALL_WIRE_COMMANDS_COVERED` 编译期闸门，生成物新增命令必须显式接或登记为未使用。
> - `fe0a820`：`wire` 名改为按 UI key 归一（`. / -` → `_`，例外进 `WireAliases`），`nullable` 也限定到该 wire 命令的真实入参键；写成同形但串了的命令（如 `bot.start` → `bot_stop`）会直接 `tsc` 失败。
> - `e83653a`：通用命令的 `CommandInputs` 与生成物 `Command` 做双向类型对齐，`void` 命令出参固定为 `null`；`ipc-mock.ts` 的 72 个 switch case 改为 `MOCK_HANDLERS`，漏一条 mock 编译失败。修正 `plugin_uninstall` / `inspection_alert_set` 把 `Response::ok()` 当“无返回数据”的假失败，以及 `agent_sessions_page` / `agent_sessions_prune` 比 wire 窄的 nullable 类型。
> - 本批：mock 的可变状态、演示数据与读模型拆到 `apps/web/src/lib/mock-state.ts`（1327 行），`ipc-mock.ts` 只留 694 行 handler + 分发；`mock-state.ts` 不是测试文件，Web 测试计数仍是 83 文件 / 968 用例。
> - 闸门：`apps/web` check 397,086 B raw / 126,777 B gzip / 59,023 B CSS / 入口 344,406 B；Rust 124 目标 / 2215 passed / 16 ignored / 0 failed；fmt / clippy / deps / gen 全绿。
> - 未做/边界：`CommandInputs` / `CommandOutputs` 仍是手写表（已有与生成物双向对齐的类型闸门，不追求再派生一遍）；`mock-state.ts` 按域继续拆是可选维护项，不是当前正确性边界；7 条 custom 的 Tauri 形状已有专门测试，但没有把每条 custom 再写一遍 mock 等形测试。


> **2026-11-27 补充：审计 33 条问题修复批次（#113）。** 按 `audit/实施计划.md` 的推荐默认执行（D1 绑定拒绝 / D2 UI 短 ID / D3 MSRV 1.100 / D4 首屏 ≤430 kB / D5 结构大拆单独立项）。数据一致性：`AppState` 新增 `bound_project`，`hbot serve --project` 启动即绑定，`project_open` 到其它路径返回 `-32003` 且不改状态（`crates/hbot-rpc/tests/project_binding.rs` 3 条）；`bots_doc` 同名创建/更新拒绝（-32003），Bot 卡显示 id 前 8 位。性能/UI：`hub-pages` 与 `botdeck-shell` 的次级页全改 `lazy()` + `<Suspense>`，首屏 5 chunk 合计 **427,803 B**（预算 430,000 B，`apps/web/scripts/check-budget.mjs` 已进 `pnpm check`）；390 宽首页两列 KPI 改 `minmax(0,1fr)` 后 `scrollWidth=390`、0 越界元素；首载骨架 `loading-rows.tsx`；术语统一为「当前项目 / Bot 列表 / Bot 实例」。工程：`rust-version` 1.85 → **1.100** 并清掉 MSRV 解锁的 clippy（let-chains / `as_chunks` / useless conversion）；`deny.toml`（advisories/bans/licenses/sources，16 个内部 crate 加 `publish = false`）；`scripts/check.{sh,ps1}` 与 CI 补 `xtask gen --check` + `cargo-deny`；`rusqlite` 0.32 → 0.43（RUSTSEC-2026-0459）、`url`/`cookie` 升级；新增 `.env.example`；`/healthz` 只回 status。**闸门（本轮实测）**：`fmt --check` / `clippy --workspace --all-targets -D warnings` / `xtask gen --check`（101 文件 + 3 示例）/ `cargo test --workspace --tests` **2183 passed / 15 ignored / 0 failed（119 二进制）** / web **944 用例 + build**；`cargo deny` 的 bans/licenses/sources ok，advisories 因本轮网络拉不到 RustSec DB 未重跑（上一轮四类 ok）。**未做**：覆盖率基线、桌面 Playwright E2E、sleep 归并、kill -9 重放、多 bot soak、gitleaks、本地指标集、`sandbox_handler` 拆分（D5）、macOS/Linux 安装包。详见 `audit/修复记录.md`。
>
> **2026-11-27 补充：配置化 Bot / 工坊 surface / 平台·知识·评测·账本（第八批）。** `61f3cf7` 落 `bots.json` 配置化 Bot（`bot_create` / `update` / `delete` / `profile_set`，每 Bot 人设优先、回落项目级）；`aef6b69` 落 `.hbot/studio.json` 的 surface 持久化（`studio_surface_set`）；本批新增 `platform_catalog`（9 条：3 `native` + 6 `catalog`，catalog 明确不可建 Bot）、`knowledge_search`（只读 profile 登记的项目内文本，关键词 + CJK bigram 打分，越界/不可读进 `sources.error`）、`evaluation_run`（`.hbot/eval/cases.json` 逐条真查，绝不按序号造 pass/fail）、`agent_run_ledger`（`source='agent'` 日志按会话短前缀聚合工具成功/失败、轮失败/取消与 token；`TurnSink::on_usage` 现在真的会被调用）。命令数 51 → **65**，生成物 71 → **93**；`cargo test -p hbot-rpc --lib` **384 passed**，web **79 文件 / 942 用例**，`fmt` / workspace `clippy -D warnings` / `deps`（57 条边 0 violation）/ `gen --check` 全绿。**本批未做**：巡检自动恢复状态机、embedding/重排、成本价目表、catalog 平台的实际 adapter。
>
> **2026-11-27 补充：运行时插件 / 进程模式 / 远端部署（第九批，#109）。** 插件走**声明式 v1**，不加载任意 JS（`crates/hbot-agent/src/plugins.rs`）：`.hbot/plugins/<id>/plugin.json` 与 `.hbot/plugin-catalog/<id>/plugin.json`，`hbot.plugin/v1`，工具 1–32 个，传输只有 `command` / `http`（`node` 显式拒绝并报“产品运行时不带 Node”）；命令工具要过项目 `.hbot/agent.json` 的 `allowedPrograms`，HTTP 只许 HTTPS（回环可 HTTP）且禁重定向；输出 64 KiB、清单 64 KiB、目录 8 MiB/200 文件、超时 1–30 s。`plugin_*` 六条命令 + Bot 详情“插件”页签（启停/卸载/显式试跑，试跑不进 Agent 审批）。**每 Bot 进程**落成 `bots.json` 根的 `processMode`（`project` / `bot`；`bot` 只允许项目恰好一个 Bot，切模式必须先停所有 Bot），`bot_process_model` / `bot_process_mode_set` 两条命令 + Bot 实例页进程卡；**没有**实现多 Bot 项目每 Bot 一个 PID。**远端部署**：`release_deploy` + `hbot.deploy/v1`（HTTPS/回环、Bearer 只从 `HBOT_DEPLOY_TOKEN` 读、禁重定向、上传前重算制品哈希、32 MiB 上限、2xx 只表示收到），发布面加部署目标与逐版本“部署”按钮；测试只到本地 loopback mock HTTP，**没有**真实目标端服务/签名/灰度/回滚确认。命令数 65 → **74**，生成物 93 → **99**；`cargo test --workspace --tests` **2169 passed / 15 ignored / 0 failed（118 个二进制）**，`cargo test -p hbot-agent --lib` **171 passed**、`-p hbot-rpc --lib` **391 passed**；web **79 文件 / 943 用例**；`fmt` / workspace `clippy -D warnings` / `deps`（57 条边 0 violation）/ `gen --check`（99 文件 + 3 示例）全绿。设计与边界见 [`docs/16-runtime-plugins-process-and-deploy.md`](16-runtime-plugins-process-and-deploy.md)。**本批未做**：插件签名/完整性、每 Bot 独立安装、`.mjs` 插件执行、多 Bot 项目拆 OS 进程、真实 HTTPS 部署端与回滚、本轮真实 Tauri 插件安装/部署点击验收。
>
> **2026-11-27 补充：每 Bot 人设进入提示词 + Bot 详情「对话」（#111）。** `BotScopedAiSource`（`crates/hbot-rpc/src/app/ai/mod.rs`）在每次起 isolate 时读该 Bot 的 `profile.persona` / `systemPrompt`，拼进 `ctx.ai.complete` 的 system 前缀；每 Bot 优先，旧项目回落到 `hbot.json` 的项目级 `persona`。新增 `bot_chat { botId, messages }`（`crates/hbot-rpc/src/app/bot_chat.rs`）：按 profile 的模型名/温度调宿主 provider，最多 50 条、合计 32k 字符，只允许 `user`/`assistant`，不带工具、不写文件、不落会话库；UI 在 Bot 详情新增「对话」页签，历史只在该页签持有。命令数 74 → **75**，生成物 99 → **101**；`cargo test -p hbot-rpc --lib` **395 passed**，全量 `cargo test --workspace --tests` **2173 passed / 15 ignored / 0 failed（118 个二进制）**，web **79 文件 / 944 用例**，`fmt` / workspace `clippy -D warnings` / `deps`（57 条边 0 violation）/ `gen --check`（101 文件 + 3 示例）全绿。**边界**：试聊不是平台消息链路；每 Bot 只覆盖模型名与温度，不提供独立 baseUrl/key；人设进入的是 `ctx.ai` 调用时的 system，不是自动回复引擎。
>
> **2026-11-27 补充：可选外部 Node 插件传输（#112）。** 按用户口径把“宿主不依赖 Node”和“插件可用 Node”拆开：`hbot-agent/src/plugins.rs` 新增 `node` 传输，清单必须声明 `command` 权限，并且项目 `.hbot/agent.json` 的 `pluginNode`（或 `HBOT_PLUGIN_NODE`）必须显式设置；`pluginNode` 与命令白名单是两条独立授权，`run_command` 仍不能直接跑 `node -e`。宿主经 `CommandRunner` 启动用户环境里的 `node`，入口限定插件目录内 `.mjs/.js/.cjs`（≤2 MiB、拒绝符号链接/路径逃逸），支持 `activate(ctx)` / `run(args, ctx)`，参数走环境变量，stdout/stderr 仍受 64 KiB 与 1–30 s 超时。Node 插件最低沙箱 `Danger`，明确不是 QuickJS 沙箱；每次调用一个进程，不是性能路径。新增 `examples/plugins/json-tool` 与 ADR-0011；`docs/05` G12、`docs/10` §5、`docs/16` §1 改口径。`cargo test -p hbot-agent --lib` **174 passed**，`-p hbot-rpc --lib` **398 passed**（新增 3 条 `pluginNode` 与命令白名单分离的配置测试），全量 **2179 passed / 15 ignored / 0 failed（118 个二进制）**；fmt / workspace clippy / deps（57 条边 0 violation）/ gen --check（101 文件 + 3 示例）/ web 944 全绿。**边界**：Node 插件仍是项目级、无签名；没有常驻 worker / 每 Bot 独立安装；Bot 代码默认仍 QuickJS，Node Bot 执行后端另议。

> **2026-11-26 补充：BotDeck 单壳迁移收口。** 单壳（启动台 / 工坊 / 项目 / 代码）32 个任务已全部闭环、0 按口径不适用。第五批补了 P1-06 代码矩阵真机走查、P5-02 三档截图、P5-04 Tauri E2E、P5-05 无 Node 子进程记录，并修复 Tauri 2 事件回调未解 `{ event, id, payload }` 导致 `file.search` 永远收不到的问题（坑 163）。第六批补了适配器端点/连接数/最近活动/启动握手耗时/协议心跳 RTT、`BotRuntimeView.hostPid`、启动自动重开上次项目（默认关闭的显式开关）、删除旧 IDE 壳残件、390×844 侧栏抽屉 + Agent 底浮层 + 巡检表转卡片（真实 Tauri 小窗，`minWidth=390`）、Agent Diff 逐块接受；新增坑 164/165/166。**第七批（2026-11-26）**：自动重开改默认开启；单 Bot 隔离内存（`isolateMemoryBytes` / `isolateCount`）与端口展示；`StudioProject` 聚合读模型；本地版本化发布/回滚（`release_publish` / `release_list` / `release_rollback`，ADR-0010；ADR-0009 标 Superseded，远端仍不做）；命令数 47 → **51**，生成物 67 → **71**。全量 Rust `cargo test --workspace --tests` 为 **2101 条 / 116 个测试二进制**（2087 passed / 14 ignored / 0 failed；Agent 受限父令牌下写隔离用例跳过或断言 fail-closed）；web **77 文件 / 915 用例**全绿；`fmt` / workspace `clippy -D warnings` / `deps` / `gen --check` 全绿；入口 `index-y_BUIp3Z.js` 347.68 kB / gzip 111.87，`hub-pages-p5ElURAk.js` 47.05 / 13.11，`studio-pages-CM5aUTgY.js` 34.27 / 9.26，`code-workspace-Bbn0mOZv.js` 5.21 / 2.08。详见 `docs/12` 与 `docs/13`。

> **2026-11-26 更正（不是 Windows Update）：** 之前把 9 条隔离红归因为「Windows Update 替换 DLL 后挂起重启」是错的。`Get-CimInstance Win32_OperatingSystem` 的 `LastBootUpTime` 是 2026-11-25 18:59:58，已在 18:52 的文件替换之后启动；用独立探针查当前进程令牌得到 `TokenHasRestrictions=1` —— 豆包 Agent 的执行 shell 本身就是受限令牌，从它再派生 `WRITE_RESTRICTED` 子令牌时 restricting SID 被取交集，`cmd.exe` 连读/执行检查都过不了，才统一返回 `0x20000005`。同一份代码用计划任务以普通桌面令牌跑，`hbot-command --lib` 87 条、`isolation` 11 条、`limits` 10 条、`hbot-redteam` b 10 / e 12 全部通过。`probe()` 现在先查 `TokenHasRestrictions` 并给出明确原因，相关测试在受限 shell 里跳过或断言 fail-closed；跑完整闸门请用普通桌面 PowerShell（不要在 Agent 的受限 shell 里跑）。
>
> **2026-11-26 项目页读模型收口：** `StudioProjectView.bots` 已用于项目页「Bot 登记」卡：快照给 Bot 摘要 + 打开时运行态，`runStore.bots` / `runtimes` 合并实时状态；展示宿主 PID、隔离内存、isolate 数与队列深度。web 全量 915 用例全绿。
>
> **2026-11-26 发布配置与单 Bot CPU 收口：** 发布制品仍不复制 `bots.json`（凭据不进包），但 `release.json` 新增 `botsHash` / `botsCount`，发布面和版本列表显示 Bot 登记条数与登记指纹前缀（指纹只覆盖 `id` / `name` / `platform`，不覆盖 token / clientSecret / url / appId / limits），回滚仍不碰项目现有 `bots.json`。单 Bot CPU 不再写“无来源”：每个 QuickJS isolate 本来就在独立 OS 线程上，`hbot-code` 从线程启动到 shutdown 用 `GetThreadTimes` 采本线程 CPU 增量（含模块求值 / onStart / 命令），`BotRuntimeView.cpuPercent` = 各活 isolate 累计 CPU / 本轮 uptime 的平均占用（Windows 有采样，其它平台 `null`）；UI 标为“平均 CPU”，`host_process` 仍是宿主总量。`host_pid` 同进程的事实不变。

> **2026-11-26 后续补丁：** `bot_start` 在源码从未编译成功时不再返回 Ok、库里也不再写 `running` —— 当场返回 `-32002`、状态落 `error`，错误同时进 `logs`；有 last-good 时启动仍继续服务上一版。回归用例在 `crates/hbot-rpc/tests/bot_runtime.rs` 与 `crates/hbot-rpc/tests/local_runtime.rs`。

> **2026-11-26 A 路线 P0：项目 runtime 带自己的库。** 用户确认“一个 Bot 就是一个项目文件夹，多个项目同时跑、数据各自独立；跨 Bot 共享只应是插件/能力包”。因此不再走 B 路线（全局 `<data_dir>/hbot.db` + 16 个 host API 代理），改为 A：项目文件夹是运行/数据边界，一个项目一个 `.hbot/hbot.db` + 一个 runtime 进程；项目只放一个 Bot 时就是每 Bot 一个进程。P0 已落地：`hbot serve` 新增 `--project <root>`，没给 `--data-dir` 时数据目录默认 `<project>/.hbot`，启动时打开项目；不存在的项目目录直接拒绝，不会静默创建。测试 `crates/hbot-cli/tests/serve_project.rs` 证明单项目库落在项目内、两个项目进程不共用同一个库文件；全量 Rust 变成 **2106 条 / 117 个测试二进制**（2092 passed / 14 ignored / 0 failed）。**未做**：旧全局库到项目库的迁移（P1）、桌面壳改成 `ProjectSupervisor` + 项目 WS（P2）、多项目 UI/PID/CPU（P3）。桌面今天仍是旧的进程内 `AppState`，不要把它当成 A 已完成。方案与阶段表见 [14-per-bot-process.md](14-per-bot-process.md)。

> **2026-11-26 A 路线 P1/P2/P3 主体：项目进程管理器落地。**
>
> - **P1 迁移**：`hbot-store/src/project_migration.rs` 把旧 `<data_dir>/hbot.db` 按 `projects.path` 搬到 `<project>/.hbot/hbot.db`；只读旧库、目标先写 `.hbot-project-migrating-<pid>.db` 再原子 rename，失败清理；`logs.bot_id IS NULL` 的 Agent 行无项目列，明确跳过并计入 `skipped_agent_logs`；旧 `bot_sql/<bot_id>.db` 只复制该项目文件。`serve --project` 启动前调用，失败拒绝启动。store 3 条测试。
> - **P2 桌面壳**：`DesktopHost` 不再持有 `AppState`；`ProjectSupervisor` 用 `hbot serve --project` 拉子进程，token 只走 `HBOT_TOKEN`，stdout ready 行给 addr/pid，WS 客户端 auth → id 配对 → 事件按项目根广播。`project_open` 不再 `shutdown()` 旧项目；`project_create` 先起临时 runtime 写脚手架再拉正式 runtime；退出用 `<project>/.hbot/desktop.stop` 让 CLI 走 Ctrl-C 同一条收尾，10s 超时才强杀。`app_info` / `project_open` / `project_create` 由宿主本地处理，其余命令全部转发 active 项目 WS；事件泵按 active 过滤。崩溃摘要不再写全局 `logs` 表，`--logs-tail` 改读 crash 文件。
> - **P3 UI/指标**：启动台新增“运行中的项目”区：PID / CPU / 内存 / 当前标记，3s 刷新；可切换、可停止后台项目；宿主级 `project_runtimes` / `project_stop` Tauri 命令，CPU/内存来自 `sysinfo` 的项目子进程。前端只在 `lib/ipc-tauri.ts` 说 Tauri 原始协议。
> - **8 项目长时压测（2026-11-27）**：新增 ignored 用例 `eight_project_runtimes_sustain_message_load`（`crates/hbot-desktop/src/lib.rs`），每个项目一个 `local` bot，按固定间隔注入。180s / 250ms 实测 **5392 条注入、5392 条 `[reply]`**，8 个不同 PID、8 份 `.hbot/hbot.db`（各 448,896 B，含 WAL/SHM），`queueDepth` 始终 0，宿主 data_dir 无全局库；内存 RSS 145.7 → 164.4 MiB（8 个 runtime 合计，峰时 158.0 MiB，更长时曲线与空闲回落仍未做，暂不判泄漏），停止后进程表清空。手动跑：`HBOT_SOAK_SECONDS=180 cargo test -p hbot-desktop eight_project_runtimes_sustain_message_load -- --ignored --nocapture`。
> - **验证**：全量 `cargo test --workspace --tests` = **2121 条 / 117 个测试二进制**（2107 passed / 14 ignored / 0 failed）；web **78 文件 / 922 用例**全绿。`hbot-desktop` 53 条测试（52 passed / 1 ignored）通过，其中 `opens_two_project_runtimes_without_a_global_database` 用真进程开 A/B、两份 `.hbot/hbot.db`、宿主 data_dir 无 `hbot.db`、切 B 后 A 仍在、停 A 不影响 B、停 active 清空指针；`eight_project_runtimes_run_together` 同时开 8 个项目，8 个不同 PID、8 份项目库、都有真实内存，宿主仍无全局库；`crashed_project_is_reported_as_degraded_and_can_restart` 覆盖 kill→degraded（原因+PID）→project_open 重拉。`closing_the_job_kills_the_assigned_child` 证明 Windows Job 句柄关闭会杀子进程。`hbot-cli` 项目 serve 4 条真进程测试通过（含同项目第二个 runtime 被 `runtime.lock` 拒绝）；`hbot-store` 迁移 3 条通过；`verify-crash-report.ps1` A/B/C 真机通过；`node scripts/build-desktop.mjs --skip-web` 产出 release CLI + sidecar + 桌面 exe，配置校验通过。
> - **打包与真机**：真实 `cargo tauri build`（npx CLI 2.12.4）已产出 NSIS **12.34 MiB**；静默安装后目录 3 个文件 / **38.55 MiB**（`hbot-desktop.exe` + `hbot.exe` sidecar + `uninstall.exe`），冒烟 **14/14 PASS**；安装版从开始菜单启动后自动打开最近项目，安装目录里的 `hbot.exe` 真拉起项目 runtime（PID 3704），项目内生成 `.hbot/hbot.db`（200,704 B）/`bot_sql/`/`runtime.lock`，宿主 data dir 只有迁移用的旧库（11-25 创建，未新建业务库）。卸载器普通 `/S` 在本机自动化环境里 exit 0 但 no-op；`_?=<InstallDir>` 原地运行时卸载段正常，文件/注册表/快捷方式全清。2026-11-27 用同一套 NSIS 编了一个只写 marker 的最小安装器，普通 `/S` 同样 no-op、`_?=` 正常，证明是环境里的 NSIS 临时副本执行链故障，不是 hbot/Tauri 缺陷；普通桌面双击仍需在干净机器上手工复核。详见 `docs/spikes/S5-packaging.md` §4.8。
> - **仍未做**：更长时内存曲线/空闲回落、真机升降级/迁移演练、干净机器上的普通双击卸载走查。项目崩溃 `degraded` UI/重启入口已补：宿主保留 `alive=false` + `last_error`，启动台显示“已退出 / 原因 / 重启”，`crashed_project_is_reported_as_degraded_and_can_restart` 覆盖 kill→degraded→重拉。

> **2026-11-27 Agent 真机流式验收已跑通（宿主 runtime + 真实模型；桌面 UI 截图仍未补）。**
>
> - **真实模型**：用户提供的 OpenAI Chat Completions 端点 + `deepseek-v4.1-flash`。项目 `.hbot/agent.json` 写 `baseUrl` / `apiKey` / `model` / `maxSteps` / `provider=openai` / `sandbox=workspace_write`；`hbot serve --project <temp>` 启动真实项目 runtime，WS 客户端发 `agent_send`。端点先用 `curl -N` 探测：HTTP 200、SSE 分块、`[DONE]` 与 usage 正常。
> - **真实回合结果**：session `68d7f79f-d6ac-4a71-baa0-f63cb97279c5`；首段 3 条 `agent.delta`（`I'll create the file now.`）→ `write_file` 审批（`agent-live.txt`，内容 `hello from deepseek`）→ `agent.diff`（hunk 0）→ `edit_apply`；落盘文件 19 B，内容逐字节为 `hello from deepseek`。工具结果回填后第二段 52 条 `agent.delta`，证明工具结果后仍能继续流式生成。
> - **时序说明**：模型第二段看到的是工具结果「待审编辑，等待 `edit_apply`」，所以最终话术说“尚未真正写入”；客户端在同一时刻执行了 `edit_apply`，文件确实已落盘。这不是落盘失败，但 UI 若希望模型在下一句确认“已写入”，需要在 apply 后再发一轮或把 apply 结果回填给模型。
> - **边界**：本轮是宿主 runtime 层的消息 / SSE / 审批 / Diff / apply 真机验收；桌面 UI 的事件渲染截图仍未补。不依赖外网的 `crates/hbot-rpc/tests/agent_stream_e2e.rs` 仍保留，作为可重复的宿主链路回归；它不替代真实 provider/模型验收。
> - **真实模型复现入口**：项目 runtime 读 `<project>/.hbot/agent.json`（或进程环境 `HBOT_LLM_*`），不读宿主 `%APPDATA%\hbot`；临时项目已清理，key 未入库。

> **2026-11-27 Agent 前端六缺口收口 + 真实桌面 UI 验收（本轮）。**
>
> - **回合生命周期与取消**：`dto/event.rs` 新增 `AgentTurnState` / `Event::AgentTurn`；`agent_send` 只表示“已接受”，前端 `sending` 只由 `agent.turn running` 置真、由 `finished/cancelled/failed` 解除。停止按钮只发 `agent_cancel`，`cancelled` 收口；`sessionId` 尚未返回时点停止给可见错误，不静默 return。真机慢速 SSE 中点“停止”显示“（本轮已取消）”。
> - **工具卡历史**：`agentStore.tools` 按 call id 累积，面板渲染“工具调用历史（N）”；`EventTurnSink` 同时写 `SessionState`，重启恢复后工具卡仍在。
> - **模型密钥入口**：`HostSettingsPatch.api_key` 只写（`None` 不改 / 空串清除 / 非空写入），`HostSettingsView` 只回 `apiKeyPresent`。设置页 password 输入 + 清除复选框，文案改成“当前项目 `.hbot/agent.json`，A 路线每个项目独立”。`AppState::open` 给 `<data_dir>/.gitignore` 写 `*` / `!.gitignore` 保护运行数据；Windows 上 key 现已迁到 DPAPI 的 `agent.key`（见下方同日 P0 段）。
> - **会话历史**：`<data_dir>/agent_sessions/<session_id>.json` 原子落盘；启动扫描坏文件 warn 跳过；新增 `agent_sessions` / `agent_session_load` / `agent_session_delete` 与面板顶部“历史会话”下拉、恢复、删除。删除运行中会话先打 `AtomicBool` 墓碑再取消，`persist` 遇墓碑不写，修复“删了又回来”。
> - **真机 UI 验收（Tauri 2 + WebView2 CDP，不是浏览器预览）**：桌面壳用临时 `APPDATA`/`WEBVIEW2_USER_DATA_FOLDER` 启动，`--remote-debugging-port=9333`；用 Node 22 内置 `WebSocket` 写 `cdp.mjs` 直接 `Runtime.evaluate` 驱动 DOM（`require`/动态 import 在 Playwright server 里都不可用，这是可复现的替代路径）。跑通：慢速流式→停止、`创建文件`→审批→Diff→接受（项目内 `agent-ui.txt` 为 `hello desktop ui`）、设置页轮换/清除/恢复 `fake-ui-key`（文件与状态一致、DOM 不回显密码）、重启后自动打开项目并列出历史会话、恢复消息与工具卡、删除后 JSON 消失。截图在 `C:\Users\MSUser\AppData\Local\Temp\hbot-ui-accept\01-launch.png` … `14-settings-key-restored.png`（临时产物，不入库）。
> - **真机抓到的 bug（已修）**：`dispatchViaTauri` 漏接 `agent_sessions` / `agent_session_load` / `agent_session_delete`，以及 `studio_project` / `release_publish` / `release_list` / `release_rollback`，桌面端这 7 条命令返回 `undefined`；会话下拉一直显示“当前会话（未落盘）”，删除只改本地。现在全部接上，并在 switch 加 `const unhandled: never = command` 编译期兜底。`AgentPanel` 的 `loadSessions` 改为依赖 `projectRoot`，项目打开后会重读列表。新增 `ipc-tauri.agent-sessions.test.ts`、面板“先于项目挂载”测试、`cancelTurn` 无 sessionId 测试。
> - **闸门（本轮实测）**：`cargo test --workspace --tests` = **118 个测试二进制 / 2112 passed / 15 ignored / 0 failed**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- deps`（57 条内部边 0 violation）、`cargo run -p xtask -- gen --check`（76 个生成文件 + 3 个示例 `hbot.d.ts`）全绿；web `pnpm -C apps/web run check` = **79 文件 / 939 用例**，`vite build` 入口 `index-80GfvUk-.js` 352.40 kB / gzip 113.21，`editor-surface-DBFzWCfW.js` 1,324.75 / 336.06，`editor.api-DIoigJaF.js` 2,735.63 / 705.04。
> - **当时仍未做（后续变化）**：会话只列最近 50 条（2026-11-27 已提到 200，并补了游标分页与 opt-in 保留清理）；会话文件整份同步重写已在同日 P1-4 改为 `record_tool` 异步合并写（回合边界仍同步）。真实桌面验收是 CDP 驱动 DOM，不是人眼逐项点击；安装版仍按 `docs/spikes/S5-packaging.md` 的既有结论。

> **2026-11-27 P0 安全边界：API key 与会话文件静态保护（本轮）。**
>
> - **API key**：新增 `crates/hbot-rpc/src/app/secret.rs`。Windows 用当前用户作用域的 DPAPI（`CryptProtectData` / `CryptUnprotectData`，scope entropy 分开 API key 与会话），落 `<data_dir>/agent.key` 并带 `HBOT-SECRET-DPAPI-V1\0` magic；`agent.json` 不再保存明文 `apiKey`。`AppState::open` 启动时调 `settings::migrate_legacy_api_key`，把旧明文自动迁走；`ProviderConfig::resolve_with` 先读环境变量，再读 `agent.key`，失败**不回退**明文。非 Windows 没有系统密钥保护，`write_api_key` 明确返回 `Plaintext`，key 写回 `agent.json`，`HostSettingsView.apiKeyStorage = "file"`，设置页直接写“无系统密钥保护”，不假装加密。
> - **会话文件**：`SessionState::persist` 序列化后整份 DPAPI 密封，文件头 `HBOT-SESSION-DPAPI-V1\0`；`SessionRegistry::load` / `view` 统一走 `decode_session`，旧明文在第一次加载后立即重写为密文。会话里的 `ChatMessage::Tool` 完整结果仍在模型中，但落盘是密文，静态读取拿不到正文。
> - **真实桌面验收（Tauri 2 + WebView2 CDP）**：同一套临时项目启动后，旧 `agent.json` 的 `apiKey` 自动消失并生成 251 B 的 `agent.key`；两个旧明文会话（435 B / 2,300 B）在启动后变成 `HBOT-SESSION-DPAPI-V1` 头（684 B / 2,540 B）。重启后设置页显示“已配置 · Windows DPAPI 加密的 agent.key”，历史会话下拉仍列出两条并能恢复慢速会话的消息与“工具调用历史（1）”；在设置页写入新 key 后 `agent.json` 仍无明文，`agent.key` 仍为 DPAPI 头，提示为“已保存。API key 在 DPAPI 保护的 agent.key 中…”。截图 `15-settings-dpapi.png` / `16-history-dpapi.png`（临时产物，不入库）。
> - **闸门（本轮实测）**：`cargo test --workspace --tests` = **118 个测试二进制 / 2120 passed / 15 ignored / 0 failed**；web **79 文件 / 939 用例**；`cargo fmt --all`、`cargo clippy -p hbot-rpc --all-targets --all-features -- -D warnings`、`gen`（**77 个生成文件** + 3 个示例 `hbot.d.ts`）全绿。入口仍 `index-B8gOyWZi.js` 352.40 kB / gzip 113.21。
> - **仍未做/边界**：非 Windows 的 key 与会话仍是明文，只有 `file` 标记和 UI 提示；DPAPI 绑定当前 Windows 用户，复制项目到另一用户/机器后 `agent.key` 与会话文件解不开（设置页给 warning，provider 当场报错，不静默降级）；会话列表已从 50 提到 200（列表本身已会扫盘补登，见下段 P1），分页与 opt-in 保留清理见下方同日段；逐条时间、取消标记与工具卡异步合并写已持久化（见下段 P1）；CDP 脚本仍在 Temp；NSIS /安装包本轮未复跑。

> **2026-11-27 P1 会话持久化收口：逐条时间 / 取消标记 / 列表扫盘 / 工具卡异步写（本轮）。**
>
> - `SessionInner` / `PersistedSession` 增加 `history_at`，与 `history` 一一对应。`begin_turn` 给用户消息记发送时刻；`end_turn` 按同位置内容比较合并旧时间，只给新消息打收尾时刻。旧文件没有 `history_at` 时回退 `updated_at`，`AgentSessionView.at` 不再把所有消息都显示成同一时刻。
> - `PersistedSession.last_turn_cancelled` 落盘；取消收尾走 `guard.finish(history, cancelled=true)`，`view` 在末尾补 `System` 行「（本轮已取消）」，`begin_turn` 清掉。系统行不进入模型上下文，半截回答仍在。
> - `SessionRegistry::summaries` 先扫 `agent_sessions/*.json`，把内存里没有的会话读进来再排序；另一个 runtime 刚写出的会话能出现在列表里，也避免点开后被空会话覆盖。坏文件/无法解密直接跳过，不阻塞列表。
> - **会话列表上限（2026-11-27）**：`agent_sessions` 从固定 50 提到 `SESSION_LIST_LIMIT = 200`，按 `updated_at` 新的在前；超出上限的旧会话文件仍在磁盘上，不影响按 ID 单独加载。新增 `summaries_keep_the_newest_sessions_up_to_the_list_limit` 用 205 条会话钉住“只回 200、最旧不进列表”。
> - **游标分页与保留清理（2026-11-27）**：新增 `agent_sessions_page`（cursor `{updatedAt, sessionId}`，limit 缺省/封顶 200；排序次键用 `session_id`，同毫秒不跳行/重行）与 `agent_sessions_prune`（`maxCount` / `maxAgeDays`，`dryRun` 缺省 true，busy 跳过）。`agent.json` 写 `maxSessions` / `maxSessionAgeDays` 才在 `AgentManager::new` 启动时清理一次；两个都不写不删任何文件。`agent_sessions` 仍返回第一页，旧前端零改动。
> - **工具卡异步合并写（P1-4）**：`record_tool` 不再在回合线程里整份序列化 + DPAPI 密封 + 磁盘替换。`SessionInner` 改为 `Arc<Mutex<…>>`，每个会话懒建后台写线程；队列只保留“有新状态”的标志，写线程写盘前直接读当前状态生成快照。`begin_turn` / `end_turn` 仍是同步写，但必须先放掉会话锁再 `flush_async`（持锁 flush 会和后台快照互等，坑 176）；`end_turn` 收尾后停掉写线程，下回合第一次工具卡再懒建；`delete` 先打墓碑、取消回合、`flush_async`，再在同步写门下删文件。后台线程 `Drop` 最多等 2 秒（坑 19）。来源是 `crates/hbot-rpc/src/app/agent/session/` 的 `SessionState` / `SessionWriter` / `SessionRegistry`（`mod.rs` / `writer.rs` / `registry.rs`）。
> - 验证：`cargo test -p hbot-rpc --lib` **362 passed**；全量 `cargo test --workspace --tests` = **118 个测试二进制 / 2133 passed / 15 ignored / 0 failed**；`gen --check` 79 文件 + 3 示例一致；web **79 文件 / 939 用例**。新增 `messages_keep_their_own_timestamps_across_restart` / `cancelled_turn_leaves_a_persisted_system_line` / `summaries_pick_up_sessions_written_by_another_runtime` / `summaries_keep_the_newest_sessions_up_to_the_list_limit` / `summaries_page_walks_equal_timestamps_without_gaps_or_duplicates` / `prune_sessions_is_dry_run_by_default_and_respects_the_count` / `prune_sessions_skips_busy_and_honours_the_age_rule` / `session_retention_is_opt_in_and_rejects_zero` / `startup_prunes_only_when_agent_json_asks_for_it` / `tool_updates_are_coalesced_and_flushed_on_drop` / `end_turn_flushes_tool_snapshot_before_final_write` / `tool_update_after_delete_does_not_resurrect_the_file` / `tool_writer_stops_after_turn_and_restarts_on_the_next_tool`，覆盖重启回放、新轮清标记、跨 runtime 列表、列表上限、同毫秒游标、保留清理、busy 跳过、启动清理 opt-in、旧快照不覆盖同步写、删除后不复活与写线程生命周期。
> - **真实桌面复验（P1 后重建，Tauri 2 + WebView2 CDP）**：在临时项目里新建慢速回合并停止，`05:24:01` 的用户消息、`05:24:10` 的助手消息、`05:24:10` 的「（本轮已取消）」系统行都落盘；重启桌面与 runtime 后从纯密文恢复，时间仍分开、取消行仍在。再发“创建文件”触发 `write_file` 审批，工具卡在重启后仍显示 `工具调用历史（1）`；删除会话后对应 `agent_sessions/<id>.json` 立即消失。截图 `18-p1-running.png` / `19-p1-cancelled.png` / `20-p1-cancel-restored.png` / `21-p1-tool-restored.png`（临时产物，不入库）。
> - **仍保留**：会话列表默认仍返回第一页（固定 200），前端下拉未接“加载更多”；保留清理默认关闭，只有写 `agent.json` 或显式调 `agent_sessions_prune` 才执行；快照仍不是增量日志，崩溃时最多丢掉尚未 flush 的工具卡更新；真实桌面验收是 CDP 驱动 DOM，不是人眼逐项点击；安装版本轮未复跑。

> **2026-11-21 20:40 补充：界面改成 bot 工作台。** 用户要求按参考实现 Mino 的形态改，**右侧 Agent 栏不动**。活动栏上半段换成六个 bot 视角的面（概览 / Bot / 能力 / 会话 / 运行态 / 渠道，`apps/web/src/features/workbench/`），下半段保留原 IDE 视图；`SidebarView` 从 2 值扩成 8 值（`apps/web/src/lib/layout.ts`），默认面改成 `overview`。设计语言由 [11-ui-language-bot-workbench.md](11-ui-language-bot-workbench.md) 给判据（Q1–Q5 + 17 条不可借用项），顺手修掉它指出的三个可达性缺陷：主按钮白字压 accent 只有 3.22 → 拆成 `--accent`（文字 5.50）/ `--accent-fill`（白字 4.74）；`--fg-dim` 当正文 3.68/3.37 → 4.91/4.50；`.status-dot--stopping` 与 `--degraded` 同色同形 → 降级改成空心环。四个面只读，渠道面**压根不读** `bots.json` 的 `token` / `clientSecret`。同轮修掉一个真瑕疵：没打开项目时底部面板与文件树常驻挂载各发一条命令，首屏状态栏必须挂两条 `-32002` 红字 —— 现在 `projectRoot === null` 时一律不发。落地口径见 [06-ide.md](06-ide.md) §2.1；web 测试 47 文件 427 → **50 文件 443 用例**。老存档里的侧栏值来自只有两个面的 v1（那时 `explorer` 是唯一选项，不是用户挑的面），所以偏好存档加了版本号 `PREFS_VERSION = 2`：v1 只保留布局尺寸与底部页签，侧栏回落新默认的「概览」；之后用户再选什么就一直是那个（`apps/web/src/lib/layout-prefs.test.ts` 钉住这条迁移）。

> **2026-11-21 21:25 补充：外观整套换成 Mino（用户第二次要求）。** 第一版只在侧栏加了六个面、外观仍是旧的深色 IDE，用户看后明确说「你这没重写啊……不然就把这边的 UI 版过来后面再改造吗？」，于是把外观整套换成 Mino 的语言，**右侧 Agent 栏与底部面板的功能一行未动**。
>
> - 令牌：`apps/web/src/styles/theme.css` 整份重写 —— 默认**浅色暖调**（`--bg:#f6f3ee` / 卡 `#fffdf9` / 正文 `#211a14`），深色改成 `html[data-theme='dark']`；正文 13px → 14px/1.55；新增 `--radius-card:18px` / `--radius-control:11px` / `--shadow-card`。
> - 强调色拆两档：`--accent` 只当文字（浅底 4.69:1）、`--accent-fill` 只当实底（白字 5.19:1）。Mino 原色 `#e8742a` 叠白字只有 3.02:1，不达 AA，只留给品牌渐变。
> - 新样式全部写在新文件 `apps/web/src/styles/mino.css`（`app.css` 之后 import）：品牌块 H、34px 图标按钮、`--accent-soft` 选中态、`.wb-page`/`.wb-card`/`.wb-kbd`、底部页签改胶囊。
> - 主题切换：活动栏底部 ☀/☾，存进 `workspace-prefs` 的 `theme`（`apps/web/src/lib/theme.ts` 写 `documentElement.dataset.theme`），`main.tsx` 首帧前应用防闪白；Monaco 新增 `hbot-light` 主题，切换走 `monaco.editor.setTheme`（不重建编辑器）。
> - 空状态（编辑区与「没有打开项目」）改成 Mino 的 topbar+content 形态；`app.css` 里被取代的 `.welcome*` 与旧工作台块已删。
> - **刻意没搬**：侧栏宽度过渡、径向光晕、`rise` 逐条入场、webfont、封面图与插画空态、`backdrop-filter` 模糊（理由仍是 `docs/11` §4.2 的三条预算）。
> - 判据：六道闸门全绿（fmt / gen / deps / clippy 各 0，`cargo test --workspace` **128 suites / 2053 passed**，web **50 文件 / 443 用例**）；浅深两套都在 headless Edge 里截过图（`_recovery/mino-{1,2,3}-*.png`）。落地口径见 [06-ide.md](06-ide.md) §2.2，改判说明见 [11](11-ui-language-bot-workbench.md) 顶部。新坑 [pitfalls 143](pitfalls.md)。

> **2026-11-21 21:55 补充：按 Mino 源码逐页核对，补齐三个「整页面」。** 用户拿 `D:/星露游戏研习社-本地版 (1)/Mino与知识库-源码版/mino/` 的 `js/app.js` 逐视图问「这些都搞了吗」，核对结果：Mino 的六个视图里，概览 / 设置 / AI 助手在 HBot 有对应物（前两个已有面，助手就是右侧 Agent 栏），但**任务看板 / 设计文档 / 开发日志**只有数据、没有面。于是补三面，全部用真实数据、不建第二套真相：
> - `board` 作业看板：`bot_jobs` 只读快照分三列（排队 `pending` / 运行中 `running` / 已结束 `done·failed·cancelled`），不认识的状态进已结束但不丢行（`apps/web/src/lib/job-board.ts`）。**只读**：拖拽改状态会绕开调度真相。
> - `docs` 设计文档：`workspace.tree` 过滤 `.md/.markdown/.txt/.json`，选中走 `fs.read`、改完 `fs.write`（`lib/doc-list.ts`）。不建文档库 —— 硬规则 9「代码是唯一真源」；源码仍留给资源管理器 + Monaco。
> - `logs` 开发日志：直接用 `runStore` 那份 10000 行环形缓冲（与底部「日志」页签同一份，不另订阅），整页只多级别/子串过滤与四档计数。
> - 三面都是**整页面**（`SidebarView` 新增 `board`/`docs`/`logs`，正文由 `App.tsx` 的 `renderPage()` 渲染在编辑区位置，侧栏只放清单与统计）—— 三列看板在 420px 侧栏里会折成三条竖线。
> - 判据：`pnpm --dir apps/web run check` 绿（当时 **54 文件 / 471 用例**；次日 P0 收敛后为 53 / 472，见文首 2026-11-21 23:15 补充）；headless Edge 截图 `_recovery/face-{board,docs,logs}.png`，日志面另有一张走真流程（试跑注入 → `run.log` 落地）的 `_recovery/face-logs-live.png`。落地口径见 [06-ide.md](06-ide.md) §2.1，映射与理由见 [11](11-ui-language-bot-workbench.md) §2.1.1。
> - **pnpm 环境坑**：corepack 的 `AppData/Local/node/corepack/v1/pnpm/12.21.0/` 里只剩 `pnpm-native.exe`，`pnpm` shim 找不到 `bin/pnpm.mjs` 直接报 `Cannot find module`。改用 `D:\node_global\pnpm.cmd`（12.14.0）可正常跑。与本仓代码无关。
> **2026-11-21 23:15 补充：P0 收敛（用户问「为什么我的项目这么乱」后的减法）。** 拿 Mino 源码（1186 行 / 26 个可点入口 / 6 视图）与 `apps/web/src`（212 文件 / 31039 行 / 85 个 `<button>` / 16 个活动栏按钮 / 11 个 SidebarView）对账，结论是「乱」不来自代码量，来自**同一份数据有三个入口、同一件事有三个名字**。这一轮只删不加：
> - 删底部「作业」页签（`features/run/jobs-panel.tsx`）：作业与等待只在整页看板出现一次；看板补上「等待回应（`ctx.session.prompt`）」一栏。
> - 删整页「开发日志」面（`features/workbench/logs-view.tsx`）：日志只剩底部一个渲染器；原页面的级别/关键词筛选搬进底部工具栏（`lib/log-filter.ts` + `features/run/run-log.tsx`），这是**搬功能而不是删功能**。
> - 删活动栏的搜索 / 运行与日志 / 问题 / 调试四个镜像按钮：它们只重复底部页签，命令面板与 Ctrl+Shift+F / M / J 已覆盖。
> - 概览不再重复渲染「能力 / HTTP」两张卡（明细留在能力面，概览只报一个数并指路）；运行态面只留三个数字 + 「打开看板」，不再列最近作业与等待。
> - 结果：`SidebarView` 11 → 10 项（8 个 bot 面 + 资源管理器 + 设置），`BottomPanelTab` 8 → 7 项，活动栏 12 个按钮（11 面 + 主题）。`docs/06-ide.md` §2.1 新增**UI 预算表**（每个面的唯一职责 / 数据来源 / 允许入口数）—— 以后加面先过这张表。
> - 判据：`pnpm --dir apps/web run check` 绿（**53 文件 / 472 用例**；净删 2 个测试文件、新增 `lib/log-filter.test.ts` 9 例与 `run-log.test.tsx` 3 例）；headless Edge 实机确认七个页签、看板等待区、日志筛选工具栏（`_recovery/face2-{board,docs,logs-toolbar}.png`）。提交 `7d6463c`（24 files, +536 −1436）。新坑 [pitfalls 148](pitfalls.md)。
> **2026-11-21 23:45 补充：首页收口（IA 重排 + bot 体检 + Agent 栏）。** 用户问「首页显示什么？不同界面应该有哪些 UI 和哪些互动？别忘了我们搞的是 bot 开发，然后就是 bot 启动……我感觉架构没做好」，于是按「bot 开发 → bot 启动 → 观察」重排：
> - `SidebarView` 10 → **8 项**：`home`（新，整页面）/ `capabilities` / `docs`（整页面）/ `explorer` / `channels` / `conversations` / `board`（整页面）/ `settings`。删掉 `overview` / `bots` / `runtime` —— 它们分别在回答「能不能跑」「启停」「作业几个」，而新首页的四段正是这四个问题，留着就是同一问题三处回答（坑 149）。
> - **首页四段**：身份 + 启停（大按钮）→ 能不能跑（六项体检，每项带「去修」直路）→ 现在（4 个数字 + 最近 6 行日志）→ 下一步（跑起来后自己消失）。健康判据只有一份：`apps/web/src/lib/bot-health.ts`（声明≠装配、**读不到≠不合格**、每项必须能指路），首页与 Agent 建议 chips 共用 `lib/use-bot-health.ts`。
> - **启停只有两个入口**：首页大按钮 + 状态栏药丸（`app/status-bar.tsx` 的 bot 项改成 `<button>`，`starting`/`stopping`/`restarting` 三个过渡态禁用）；首页侧栏的 bot 列表只负责「选」。
> - 活动栏按生命周期分五组（首页｜编写｜运行｜观察｜工具），分隔线 + `title` 里的组名；`PREFS_VERSION` 2 → 3（旧存档的 `overview`/`bots`/`runtime` 回落 `home`）。
> - **Agent 栏**：header 加「＋ 新会话」（`agentStore.newSession()`，有 pending 审批或待审阅改动时拒绝并给文案）、上下文条（清单名 + 当前文件名）、建议 chips（`lib/agent-suggestions.ts`，点了只填不发，`started` 后消失）。
> - 判据：`pnpm --dir apps/web run check` 绿（**55 文件 / 491 用例**）；headless Edge 实测状态栏药丸两次点击 `已停止 → 运行中 → 已停止`、hero 按钮同步变「停止 bot」、chips 点击填满 draft、新会话 hint 变「新会话」；截图 `_recovery/face3-home.png` / `face3-home-lower.png` / `face3-home-running.png`。落地口径见 [06-ide.md](06-ide.md) §2.1（含更新后的 UI 预算表），新坑 [pitfalls 149](pitfalls.md)。


> **2026-11-22 01:30 补充：UI 一致性第一轮（执行计划八批中的 1/2/3/5）。** 按 [plans/2026-11-22-ui-ux-audit.md](plans/2026-11-22-ui-ux-audit.md) 派四路子代理并行改 `apps/web`，lead 合流：
> - **启停单一真源**（P0-2）：新增 `apps/web/src/lib/bot-action.ts`（`BOT_STATUS_LABEL` / `isRunning`（含 `degraded`）/ `isBusy` / `canStart` / `canStop` / `primaryAction` / `statusDotClass` + 13 例），首页大按钮与状态栏药丸都从它取；删 `features/run/run-controls.tsx` 及其样式与 README 行。
> - **试跑幂等 + 整页跳转**（P0-1/3）：`stores/tryrun-store.ts` 的 `start()` 先查 `bot.list`，已在跑就不再发 `bot.start`（`-32003` 只当「已在跑」，不再是永久禁用输入的死锁）；`stores/workspace-store.ts` 加 `FULL_PAGE_VIEWS`/`isFullPageView()`，`openFile` **打开成功后**才切回 `explorer`，`refreshAfterSave()` 统一在保存后刷清单与诊断。
> - **消灭假绿灯**（P0-6/4/5）：`lib/bot-manifest.ts` 170 → 1077 行，`validateManifest()` 逐条镜像核心（`deny_unknown_fields`、`limits` 四条上界、timer/jobs/webhook 规则），返回 `ManifestIssue{path,message,suggestion}`；`lib/bots-file.ts` 62 → 371 行，按核心读 `url`（不再是 `ws`）；能力面拆「声明 / 授权 / 装配」三层，设备授权改读 `permissions.device`。
> - **可达性**（P1-4/5/6/7）：`theme.css` 调 `--border-strong` / `--fg-dim`、新增 `--ok-text`/`--danger-text`/`--accent-on-soft`（浅深各 23 项对比度 0 失败）；`app.css` 删 6 处 `outline:none`、彩色 `rgba` 改 `color-mix`；`status-dot` 的 `starting` 改成空心环；`activity-bar.tsx` 五个入口换成 16×16 内联 SVG 图标。
> - **顺带修的真 bug**：`docs-view.tsx` 的 `pickDocs` 每渲染新建对象导致反复读文件；`lib/use-bot-health.ts` 没传 `channelsRaw` 让首页渠道项恒 warn；删死文件 `features/workbench/bot-status.ts`。
> - 判据：`pnpm --dir apps/web run check` 绿（**60 文件 / 662 用例**，基线 55/491）；首屏入口实测 **381.60 kB / gzip 119.21 kB**（文档旧值 258 kB/81 kB，两者之间还有前几轮的工作台面，未逐项归因；AGENTS §6 已改成「先实测再引用」）。新坑 [pitfalls 150–152](pitfalls.md)。
> - 剩余：批次 6 的 P1-2 首页轮询与 P1-10 尾部、批次 7（layout 钳制 / 快捷键守卫 / 命令面板兜底 / 文件选择器 / 设置面诚实）、批次 8（P2 打磨）。

> **2026-11-22 02:05 补充：批次 6 与批次 7 落地（八批中的 6/7）。** 两路子代理并行，lead 合流并复跑全量闸门。
> - **首页自更新**（P1-2）：`features/workbench/home-view.tsx` 快照改 5 s 轮询 + `busy` 防堆积，bot 状态变化立即重读；`snapshotReady` 把「加载中」与「真的 0」拆开（未就绪显示 `—` + `role="status"`「正在读取作业与等待…」），失败保留上一批真实数字只挂一行错。没有引入 react-query（不许加依赖）。
> - **术语统一**（P1-10）：`lib/log-filter.ts` 加 `LOG_LEVEL_MARKS`（·DEBUG / ▸INFO / ▲WARN / ■ERROR）——颜色之外的第二重编码，中文进 `aria-label`；看板空态「Bot 面」→「首页」；`lib/job-board.ts` 补 `waitStateLabel`/`waitScopeLabel`（未知值原样返回，不吞）。
> - **体检能指到文件**：`lib/bot-health.ts` 的 `HealthItem` 加 `file`，`fileOf()` 统一补齐（清单/能力 → `hbot.json`，渠道 → `bots.json`，入口/钩子 → 清单声明的入口）；首页「去修」先 `openFile(相对路径)`，打不开才退回 `item.goto` 切面。
> - **最小窗口**（P1-9）：`lib/layout.ts` 加 `EDITOR_MIN_WIDTH=320` 与 `freeWidthForPanels(viewportWidth, sidebarVisible)`，`resolveLayout(state, viewportWidth?)` 在「侧栏 + Agent」超出时先压 Agent、再折叠；`App.tsx` 只加 `window.innerWidth` 状态与 resize 监听。`lib/layout.test.ts` 钉住 960/1000/1280/1440/1920 下编辑区恒 ≥320。
> - **快捷键守卫**（P1-8）：`app/use-global-keybindings.ts` 的 `TYPING_GUARDED` 只含启停两条，输入焦点（input/textarea/contenteditable/编辑器）里不触发；`Ctrl+S` / `Ctrl+Shift+P` 仍照 VS Code 生效。
> - **命令面板兜底**：`features/command-palette/command-palette.tsx` 的 15 条键位全部从 `lib/keybindings.ts` 派生（`PaletteBoundId` 排除自身与格式化），补 F8 / Shift+F8；侧栏面清单由 `SIDEBAR_VIEWS` 生成。
> - **设置面诚实 + 三态主题**：删「M0 只读 / 主题 M1 接入 / 深色（固定）」三句假文案，改成浅色 / 深色 / **跟随系统**三选一（`lib/theme.ts` 的 `setThemePreference` 返回 `{preference, resolved, persisted}`，`onSystemThemeChange` 监听 `prefers-color-scheme`；偏好独立存 `hbot.ide.theme-preference`，老存档零迁移）；面板里如实写出「编辑器配色要等下一次主题切换」。
> - 判据：`pnpm --dir apps/web run check` 绿（**65 文件 / 756 用例**，基线 60/662），首屏入口 **388.18 kB / gzip 121.64 kB**（比批次 1/2/3/5 那次 381.60 kB 涨 6.58 kB，来自首页轮询、命令面板派生与设置面）。新增测试文件 `lib/layout.test.ts`(12) / `lib/keybindings.test.ts`(15) / `lib/theme.test.ts`(19) / `features/settings/settings-view.test.tsx`(9) / `features/workbench/jobs-board-view.test.tsx`(2)。
> - 剩余：批次 8（P2 打磨）。**文件选择器当时刻意不做**（后于 2026-11-22 03:05 以 `dir_list` + Web 目录浏览器落地，不用 `tauri-plugin-dialog`、不写 COM）：`crates/hbot-desktop` 没有 `tauri-plugin-dialog`，`src/lib.rs:409` 明确写过「不为失败路径多背一个插件依赖」，做它等于新增插件依赖或自己写 `IFileOpenDialog` 的 COM 代码，属「新依赖 / 新 unsafe」，等决定。
> - 已知风险（子代理自报，未修）：① `applyTheme` 的「回声 vs 明确选择」靠已渲染值判定，会话中途系统换色后点切换可能像没反应；② 行内级别列宽写死 44px（`app.css`），`·DEBUG` 在 10px 下可能贴边（批次 8 已改 52px）；③ 首页轮询只在首页挂载时跑，多面同时读作业不去重。

> **2026-11-22 02:17 补充：批次 8 落地 —— UI 审计八批全部完成。** 三路子代理并行（样式 / Agent 行为 / 空态），lead 合流复跑闸门。
> - **样式收口**：`theme.css` 圆角令牌从 2 个扩到 5 个（`--radius-sm` 4px / `--radius-control` 11px / `--radius-row` 12px / `--radius-card` 18px / `--radius-pill` 999px），`app.css` 与 `mino.css` 里八种零散值按角色归并（含 1 处 `@media` 写在基础规则之前导致窄屏字号从未生效）；`.button` 几何对齐 `.wb-btn`（padding 6/11、字重 600、底 `--bg-elevated`）—— 之前两套按钮长得不一样；`.icon-button` 与日志工具栏补 24×24 命中区；日志级别列 44 → 52px（`·DEBUG` 此前贴边）；全局 `@media (prefers-reduced-motion: reduce)` 落在 `theme.css` 末尾（0.01ms 而非 `animation:none`，`transitionend` 照常派发）；字重 800 全降 700（`Microsoft YaHei` 无 800，浏览器伪合成）；删 8 处 `text-transform: uppercase`（中文没大小写，混排下只对英文生效），字距 .06em → .04em；accent 收义（静态数字改 `--fg`、日志 INFO 去掉强调色改中性梯度、试跑回复左边框改 `--border-strong`）；补 `.wb-check--muted` 规则（组件用了、样式表从没有）。
> - **对比度守卫**：新增 `apps/web/src/lib/theme-contrast.test.ts`（54 例），读真 CSS 解析浅/深两套令牌算 WCAG 比值，覆盖 7 组组合（正文 15.52/15.99、dim 5.53/5.87、accent 4.69/8.31、`accent-on-soft` 4.99/5.59、`ok-text` 5.65/7.03、`danger-text` 5.63/5.35、`border-strong` 3.21/3.38）。**故意把 `--fg-dim` 改坏验证过会红（7 条失败）**，再改回。
> - **Agent 栏行为**（视觉不动）：「＋ 新会话」在「这一轮没结束 / 有审批待答 / 有待审阅改动」时**直接禁用**并给 title，`agentStore.newSession` 的拒绝分支保留作兜底；消息流加「跟随 + 上滚暂停 + 跳到最新」（判据直接复用 `lib/log-window.ts` 的 `isAtBottom`，没有第二套数学）；删掉恒假的空态分支（`messages` 初始就是欢迎语，没有任何路径清空它）；审批卡片 `role="alertdialog"`，**焦点只在用户没在打字时移进去**（异步审批抢焦点会吞字），打字态只播报；`diff-card` 加 24 行折叠预览 + 展开全部；新增 `lib/focus-trap.ts`（`focusableWithin` / `nextFocusIndex` / `useFocusTrap`）接到项目对话框与设备授权对话框，Esc 与焦点归还统一。
> - **空态与去重**：会话 / 渠道 / 看板 / 能力四面的空态都补「下一步动作」（去首页启动、打开 `hbot.json` / `bots.json`）；读取状态改成三态（未就绪 `—` + `role="status"` / 就绪 / 失败 `role="alert"` + 重试），渠道面还区分「读到 0 条」与「全是 problem」；`lib/bot-board.ts` 的 `clockOf` 删除，统一用 `lib/format.ts` 的 `formatClock`（并把 `0` 当「未设置」哨兵处理）；`lib/log-window.ts` 顶部写明「窗口数学必须脱离 DOM 才能在 node 里测」的豁免理由（`LOG_LIST_GUTTER` 实际在 `features/run/run-log-virtual.ts`）。
> - 判据：`pnpm --dir apps/web run check` **EXIT=0**（**69 文件 / 843 用例**，基线 65/756），首屏入口 **399.48 kB / gzip 124.25 kB**（+11.30 kB，来自 54 例对比度测试随 import 图进不了首屏的部分为零，主要涨在焦点陷阱与 agent 面板逻辑）。三路子代理自跑合计 54 + 45 + 31 例。
> - 新坑：[pitfalls 155–157](pitfalls.md)（媒体查询写在基础规则之前等于没写；守卫测试必须证明「改坏会红」；样式与行为分家时，行为侧引用的新类名没有样式落点）。
> - 八批至此全完成。① 打开项目的文件选择器已于 2026-11-22 03:05 落地（`dir_list` + Web 浏览器，见下方快照）；② 圆角从 3/4 提到 11/12 已在 headless Edge 真机截图复核（`_recovery/r8-{light,dark}-{home,capabilities,board}.png`，6 张），**结论：11/12/18 的观感成立，不回退到 6/8**。
> **2026-11-22 03:05 补充：打开/新建项目的目录选择器落地（`dir_list` + Web 浏览器）。** 八批之外追加的一项，起因是「新建项目只能粘贴绝对路径」这条硬门槛。
> - **不改桌面壳**：`crates/hbot-desktop/src/lib.rs:409` 明确写过「不为失败路径多背一个插件依赖」，所以不加 `tauri-plugin-dialog`；自己写 `IFileOpenDialog` 的 COM 要 unsafe，也不做。改成**新增一条宿主级只读契约命令** `dir_list` + Web 侧内联目录浏览器。
> - **不能用现成的 `file_list`**：`crates/hbot-rpc/src/app/handlers/files.rs:129-149` 的 `list()` 第一句是 `state.workspace()?`，范围被钉在**已打开项目根内**；而选项目时恰恰还没有项目。这条差别写进 [pitfalls](pitfalls.md) 158。
> - **Rust**：`crates/hbot-rpc/src/app/handlers/dirs.rs`（新建）的 `listing()` —— 空串给起点列表（`USERPROFILE` → `HOME` → `current_dir`），非绝对路径 `-32002`，不存在 `-32001`，末尾不是目录也是 `-32002`，`DirListing{path,parent,entries}`；**不枚举盘符**（逐个 `is_dir()` 在断连的网络盘上会把界面卡住），往上走靠 `parent`。`dto/command.rs` 加 `DirList { path: Option<String> }`、`dto/common/project.rs` 加 `DirListing`、`dto/mod.rs` 表加行、`dispatch.rs` 加路由、`tests/commands.rs` 加两条往返、新 e2e `crates/hbot-rpc/tests/dir_list.rs` 3 条。命令总数 **34→38**（`kind()` 臂数），三处早就漂移的计数（`dto/mod.rs` 34 / `dispatch.rs` 37 / `tests/commands.rs` 35）一次对齐。
> - **Web**：`features/command-palette/directory-browser.tsx`（新建，`requestSeq` ref 只认最后一次响应，连点不串目录；目录可点、文件灰显不可选）+ `project-dialog.tsx` 路径行加「浏览…」（`aria-expanded`），Esc **两级**先用例收起浏览器、再按才关对话框，已填路径不丢；`lib/ipc.ts` / `ipc-tauri.ts` / `ipc-mock.ts`（三层假目录）三处同步。粘贴路径仍然保留 —— 打盘符根比一层层点进去快。
> - 判据：六道闸门全绿（fmt / gen --check / deps / clippy 各 0，`cargo test --workspace` **129 target / 2061 passed / 0 failed**，基线 2053/128）；`pnpm --dir apps/web run check` 绿（**69 文件 / 845 用例**，基线 843）；首屏入口 **402.33 kB / gzip 124.93 kB**（+2.85 kB / +0.68 kB）。
> - 新坑：[pitfalls 158](pitfalls.md)（选项目要用宿主级只读命令）、[159](pitfalls.md)（Windows 上 `ReplaceFileW` 的 EIO/Win32 32 是别人占着文件，不是权限问题 —— 改 `apps/web` 时被 vite watcher 的锁咬过一次，停掉持有者立刻好）。
> - 仍未验证：「选盘符根 → 逐层点进项目」这条路径只在 mock 与单测里走过，**没有对真实文件系统点过一次**（`dir_list` 的 e2e 用的是临时目录，形态不同）。

> **2026-11-22 04:35 补充：补做「未做/换了方案」三项 + CDP 真机走查，抓到两个真 bug。** 上一轮交付表里标「未做 / 换了方案」的三项已全部做完：
> - **P1-2 首页陈旧 → 共享快照缓存**：新增 `apps/web/src/lib/job-snapshot.ts`（模块级**单定时器** + 订阅者计数 + `invalidate()`；最后一个退订即停表）。原实现是每挂载一份 `setInterval`，多面同时开着就重复读。首读只挂在「订阅者 0→1」与「换 botId」上 —— 第一版无条件 `reload()`，两个订阅者发 4 条命令，单测当场钉住（[pitfalls 161](pitfalls.md)）。仍**不引** TanStack Query（`apps/web/package.json` 里从来没装过，[pitfalls 160](pitfalls.md)）。
> - **`AGENTS.md` §6 的 TanStack Query 假描述**已改成现状（store + `lib/job-snapshot.ts` 共享缓存）。
> - **批次 2 / 4 的 CDP 真机走查（这次真在 Tauri 壳里点）**：`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` 起桌面壳，用 CDP 走完「新建项目 → 首页启动 bot → 试跑一条消息 → 看到 `[reply] 收到：你好，走查`」、docs 改字切走弹确认、启动失败进状态栏 `role=alert` 三条全过；顺带 sqlite 直查确认核心真跑了（`inbound` 2 / `outbound` 2 / `logs` 3）。
> - **真 bug ①：桌面端从来没收到过任何核心事件**。`crates/hbot-desktop` 没有 `capabilities/` 目录，`plugin:event|listen` 被 Tauri ACL 拒（`event.listen not allowed. Permissions … core:event:allow-listen`），而 UI 一片正常（那是 `run-store.refresh()` 的 `bot.list` 快照顶着）—— 修复是新增 `crates/hbot-desktop/capabilities/default.json`（`core:default`），复验同一页面里 `LISTEN_OK` 且真收到 `run.log`/`bot.status`。[pitfalls 162](pitfalls.md)。**S14 桌面冒烟 11 项全 PASS 也漏了这一环**：事件通道当时没有任何断言。
> - **真 bug ②：试跑面板的 bot 列表只在挂载时读一次**。面板早于项目打开就挂载（底部面板留着访问过的页签）→ 永远「还没有可试跑的 bot」，而首页明明有 bot 在跑。`tryrun-panel.tsx` 的 effect 依赖加 `projectRoot`，`tryrun-store.loadBots()` 换选中项时清掉 `conversationId`/`notice`/`lastInjected`（换项目不该让「发送」打到旧 bot）。
> - 顺手修：启动失败的 message 里带项目根绝对路径（`\\?\E:\…`），违反[坑 47](pitfalls.md)；`crates/hbot-rpc/src/app/runtime/config/` 的 11 处 `path.display()` 改成只给文件名的 `file_label()`。
> - 判据：六道闸门全绿（fmt / gen --check / deps / clippy 各 0，`cargo test --workspace` **129 target / 2061 passed / 0 failed**）；`pnpm --dir apps/web run check` 绿（**70 文件 / 854 用例**，基线 845）；首屏入口 **403.00 kB / gzip 125.21 kB**。
> - **已修（2026-11-26）**：源码从来没编译成功过的 bot，`bot_start` 现在当场返回 `-32002`、库里写 `status = error`，不再出现“界面运行中、错误只在 logs 表”。回归用例 `bot_start_rejects_source_that_never_compiled` 固定在 `crates/hbot-rpc/tests/local_runtime.rs`；有 last-good 时启动仍继续（坑 24 / 88）。
---

## 0. 决策权在父代理（最重要的一条）

- **父代理（lead）决策**：优先级、任务拆分、是否派发子代理、验收口径、什么时候算做完。
  **不要为了"先从哪一段开始"回来问用户。** 自己排序、自己开工、自己宣布下一步。
- 只有四种情况停下来问：**不可逆操作 / 安全敏感 / 工作区外副作用 / 需求歧义**。
- 子代理只执行不决策。任何子代理终报都必须由 lead **亲自复跑关键验收**，不过就打回重做。
- 用户明确说过：**"父代理是决策的"**、**"预算不设上限"**、**"先做完吧"**。
- 汇报格式：一张表（单元 / 状态 / 证据：命令 + 退出码 + 数量 / 未过原因）。
  状态汇报要短，不要自问自答式长文 —— 我犯过一次，用户直接叫停。

---

## 1. 项目是什么

Agent-first 的 **bot IDE**：用户在 IDE 里让 Agent 写 TypeScript bot 代码，核心用 Rust 跑这份代码，
目标是支持任何 bot（聊天 / 游戏 / 客服）、三平台桌面 + Linux 无头后台 + 手机（最后一段是设计稿）。

- 新仓库：`E:\HBot-Next`（commit 数见 `git rev-list --count HEAD`、remote = `https://github.com/haijiawe/hbot.git`（2026-11-21 起 public），CI 已连续十次全绿）。
- 旧项目：`E:\H Bot 制造` —— **只读，一个字节都不许改**，只在需要考古时参考（cwd 常常就是它，别手滑）。
- 技术栈（ADR-0002，状态仍 **Proposed**）：Rust 2024 + Tauri 2 同进程（无 sidecar）+
  React 19/TS 仅作 IDE 前端 + QuickJS（rquickjs）+ SQLite（rusqlite，单写者）+ SWC 去类型。
- **产品运行时零 Node、零 Go**。Node 只出现在 `apps/web` 的构建/测试链（vite / vitest / pnpm）。
- 规模：Rust 约 **124k 行**（16 crate + `xtask`）、web **22,667 行**；
  契约 **35 条命令 / 16 个事件 / 9 个 Agent 工具**；迁移 `0001`–`0010`。

---

## 2. 工作方式

1. **先冻结对接面**（签名 / 字段 / 事件名 / 写域）→ 切真正可并行的单元 → **一次性同时派发** →
   集成 → 联调验收 → 报表。契约不冻结就派发，子代理会互相踩。
2. 预算不设上限。
3. 子代理纪律（派发时逐条写进任务书）：
   - 各用独占 `CARGO_TARGET_DIR=E:\hbot-target\<name>`；
   - 长命令重定向到日志文件；
   - 只许 `cargo fmt -p <crate>`（**禁 `--all`**）；
   - 禁 `git add` / `git commit` / `git checkout` / `git stash`；
   - 禁新增依赖；禁 `#[ignore]`、禁删断言、禁放宽闸门；
   - 改 `hbot-core` 公开结构后先 `cargo check --workspace --all-targets` 找下游红点，
     **在终报里列清单交给 lead 补，自己不要改别人的 crate**。
4. **子代理会失败**（2026-11-18 那批：4 个无终报失败且零产物、1 个被在途中间态卡了 90 分钟）。
   所以：**冻结契约后先自己写核心那一侧**，子代理只在真正独立的部分派；拿到"failed"就
   亲自盘点产物、自己接手，别指望换个 prompt 就成功。

---

## 3. 六道闸门（改完必须全绿，缺一不算改完）

```powershell
cd E:\HBot-Next; $env:CARGO_TARGET_DIR='E:\hbot-target\gate'
cargo fmt --all -- --check
cargo run -q -p xtask -- gen --check     # 生成物一致；注意是 run -p xtask --，没有 cargo xtask 别名
cargo run -q -p xtask -- deps            # 依赖方向；当前 17 crate / 57 边 / 0 违规
cargo clippy -j 2 --workspace --all-targets -- -D warnings
cargo test -j 2 --workspace              # 当前 2574 passed / 0 failed / 130 target
pnpm --dir apps/web run check            # 当前 97 文件 / 1064 用例
```

现状：**六道全绿**（2026-12-03 实测，`rustc 1.100.1`，2574 passed / 130 target / web 97 文件 1064 用例；Node 26.14.0 / pnpm 12.25.1）。
**Rust 版本已钉死**：`rust-toolchain.toml` 的 `channel = "1.100.1"` 与 `ci.yml` / `nightly.yml` 的 `dtolnay/rust-toolchain@stable` + `toolchain: 1.100.1`
必须一起改（action 没有 `1.100.1` 的版本分支，`@1.100.1` 会在 checkout 阶段找不到 action；`@stable` 只是入口，工具链版本由 `toolchain` 输入钉死）。
**Node/pnpm 也钉死**：根 `.nvmrc` 写 `26.14.0`，`apps/web/package.json` 的 `engines` / `packageManager` 与 CI 的 `node-version` / pnpm `version` 一起改。
根 `.nvmrc` 与 `apps/web/pnpm-workspace.yaml` **都要入库**；后者承载 pnpm 12 的 `minimumReleaseAgeExclude`，漏提交会让干净安装报 `ERR_PNPM_MINIMUM_RELEASE_AGE_VIOLATION`。
`apps/web/src/generated/*.ts` **要入库**；
改 `dto` 后必须 `gen`（还要 `gen --check`）再提交。
纯文档提交不需要跑全闸，但要在提交信息里说明"仅文档"。

---

## 4. 代码地图

`crates/` 下 16 个（`deps` 报 17 个构建单元，多的是 `xtask`）：

| crate | 职责 |
|---|---|
| `hbot-core` | 纯契约与端口（`bot_state.rs` / `bot_ai.rs` / `bot_timer.rs` / `bot_sql.rs` / `device.rs` / `debug.rs` / `command.rs` / `ports.rs` / `redact.rs`） |
| `hbot-store` | SQLite、迁移（`0001`–`0007`）、仓储（每条 SQL 只出现在 `repositories/`）、每 bot 的 `bot_sql/*.db`（`bot_sql.rs`） |
| `hbot-workspace` | 项目文件、路径守卫、搜索、符号 |
| `hbot-code` | SWC 编译、QuickJS isolate、沙箱、宿主 API（`runtime/{host,state,ai,device,sql}_api.rs`）、插桩与调试 |
| `hbot-bot` | 事件 JSON、会话、有界队列、supervisor |
| `hbot-adapters` | 平台适配器（`onebot11` / `qq_official` / `local`） |
| `hbot-command` | 命令隔离（Windows Job/受限令牌、Linux Landlock、CPU/内存/进程数/IO 限额） |
| `hbot-device` | 截屏 / 多显示器 / 按窗口截图 / OCR（含中文）/ 输入 / 剪贴板 / 每屏 DPI（Windows 实现，其它平台 fail-closed） |
| `hbot-agent` | `ToolGateway`（八步，`Capability` 是第一步）+ 9 个工具 + 审批 |
| `hbot-replay` | 回放内核 + 夹具导出/不查库重跑 |
| `hbot-contract` | Command/Event DTO + TS 生成（`dto/` / `ts/`）；`hbot-rpc` re-export |
| `hbot-rpc` | `dispatch`（46 个分派臂）、`AppState` 装配、各能力的 `*Source`、宿主级只读 `commands/dirs.rs`（`dir_list`） |
| `hbot-parity` / `hbot-redteam` / `hbot-bench` | 行为对照 / 红队 / 基准 |
| `hbot-cli` / `hbot-desktop` | `hbot serve` / `replay` / `fixture` 等子命令 / Tauri 壳 |

- 契约唯一真源：`crates/hbot-contract/src/dto/{command,event,common}.rs`
  （serde `tag="type"`，type 值 snake_case、字段 camelCase）；错误码 `-32001`..`-32006`。
- 宿主 API 的唯一真源是四处同批改：`host_api.rs` 的 `HOST_BINDING_KEYS` → `install()` 的 `host.set`
  → `HOST_MODULE_SOURCE` 的 `export const X` + `export default {...}`（按逗号切、不许换行）
  → `HOST_DTS`；再进 `isolate/event.rs` 的 `build_event`。漏一处就红在别处。

### 各能力当前状态（一句话）

| 能力 | 状态 |
|---|---|
| `C1.message` / `C3.reply` / `C3.http` | 已实现（早于本轮交接） |
| `C2.kv` / `C2.history` | 已实现（2026-11-18，`docs/07` §5.0） |
| `C5.ai`（`ctx.ai.complete`） | 已实现（2026-11-18，`docs/07` §3.3） |
| `C1.timer`（`onTimer`） | 已实现（2026-11-18，`docs/07` §4.4） |
| `C6.device` | 窄版已实现（Windows，`docs/09`）；按窗口截图 2026-11-20 补齐 |
| `C4.jobs`（`ctx.jobs` / `onJob`） | **已实现（2026-11-19，`docs/07` §4.5）** |
| `C2.session`（`bot_waits`） | **已实现（2026-11-19，`docs/07` §5.2）；超时重发提示 `reminders` 2026-11-20 补齐** |
| `C3.send` / `C3.notify` | **已实现（2026-11-19，`docs/07` §3.4）；附件 `ctx.sendImage` / `ctx.sendFile`（OneBot `base64://` 段 + 宿主根内/存在/5 MiB 校验）2026-11-21 补齐，见 §3.4.1** |
| `C1.webhook` | **已实现（2026-11-19，`docs/07` §3.5）** |
| `onStart` / `onStop` | **已实现（2026-11-19，`docs/07` §4.6）；`shutdown` 原因 2026-11-20 接上** |
| `C2.sql`（`ctx.sql.query` / `ctx.sql.exec`） | **已实现（2026-11-20，`docs/07` §5.3；每 bot 一个库文件）** |
| `C3.file`（`ctx.files`） | **已实现（2026-11-20，`docs/07` §3.6；读写分开声明、路径钉项目根、每 bot 磁盘配额 `limits.quotaMb`）** |
| `onSchedule`（旧名 `onTimer`，同一条执行路径） | **已实现（2026-11-20，`docs/07` §4.4.1；两个名字只许写一个）** |
| `E1` npm 打包 / 云端宿主 | **未开始** |

---

## 5. 必须知道的坑（挑最贵的十二条，全表见 `docs/pitfalls.md` 的 168 条）

1. **PowerShell 改 Rust 源码会静默毁文件**。三类事故都发生过：
   `Get-Content -Raw` + `.Replace()` 时双引号里的反引号+字母被当转义（`` `r `` → 回车）；
   `-replace` 的正则/空白差异导致替换**静默不生效**（我做变异验证时没落地，差点误判"测试抓不到"）；
   数组按下标插删行时索引**漂移**（把 `pub mod debug;` 整行删掉、`Self {…}` 丢掉三个字段、
   插出重复的 `ai: None,`）。
   **规则**：改 Rust 源码一律用 `edit` 工具（按字面量匹配）；每次改完 `git diff` 逐 hunk 复查。
2. **新增 `Option<T>` 配置字段时 `new()` 必须从 `config` 取值**，照抄相邻字段的 `None`
   会静默丢掉整个能力接线（`state` 就整条丢过一次，5 条端到端测试全报 `UNAVAILABLE`）。
3. **`Ctx<'js>` 不许 clone 进 `Async` 闭包**，否则进程退出时撞
   `Assertion failed: list_empty(&rt->gc_obj_list)`、退出码 `0xc0000409`。
   绕法：把 `Ctx<'js>` 作**首参**取回（`FromParam` 的 `param_requirement()` 是 `none()`，不占位置参数）。
4. **`String(error)` 多一层 `Error: ` 前缀**，JS 侧断言要用 `error.message`。
5. **`MessageCtx` 里对象属性必须 ``readonly device: DeviceApi;``（名字含空格）**，
   两个 d.ts 扫描器靠"名字不是纯 alnum"跳过它；写成 `device: DeviceApi;` 会同时红两个 crate、
   而报错完全看不出原因。
6. **负向清单测试按字符串匹配**：`HOST_DTS` 里写"`onStart` 仍未实现"这句话本身就让
   `hbot_dts_does_not_promise_unimplemented_apis` 红。要说明没实现就换个说法。
7. **给 `SandboxHandler` 加能力要加五处**：`Config` 字段 / `new()` 里从 config 取 / `worker()`
   里 `set_*` / `start_bot` 字面量 / `hbot-parity/tests/support/mod.rs` 字面量。缺一处就"看着能用、
   其实没接上"。**判据**：每个能力都要有一条"没声明 → 报 `NOT_DECLARED` 而不是 `UNAVAILABLE`"的
   dispatch 级测试，它同时证明接线真的发生了。
8. **`BotRegistry` 里的后台循环必须登记进 `aux`**，`bot_stop` 会先 abort 辅助任务再发停止信号。
   不登记就是泄漏，且它每轮可能正持槽位锁、拖住 supervisor 排空。
9. **等效测"耗时应被抵账"必须用忙等，不能用 `ctx.sleep`** —— `sleep` 会被夹到剩余预算，测不出抵账。
   变异验证时删掉 `deadline.arm(left)` 那条测试必须立刻红。
10. **`include_str!` 的 SQL 做变异验证后复制还原会带回旧 mtime**，cargo 判 up-to-date，
    二进制里还是变异内容、下轮报假红。还原后必须刷 mtime + `cargo clean -p <crate>`。
11. **别用 `git rebase --onto` 当橡皮擦改非 HEAD 提交信息** —— 曾把一整个 commit 从历史里丢掉，
    靠 `git cherry-pick` 才救回。
12. **没真机证据就不要在文档里写"已验证"**。典型：Landlock 的 `handled_access_fs = 0` 意思是
    "什么都不管"，曾把放行掩码当接管掩码，限制层装上了等于没装，而所有测试都是绿的。

---

## 6. 已完成（不要重做）

| 段 | 进度 | 说明 |
|---|---|---|
| M0 地基 | 全绿 | 16 crate 骨架、单组合根、契约链、六道闸门、ts-rs 生成物入库 |
| M1 Agent + IDE | ~95% | Agent 写代码、Diff 逐块接受、编译回灌、崩溃不影响其它 bot、关窗继续跑 |
| M2 真实平台 | ~80% | QQ 官方适配器**真机端到端**（DB 有 4 入站 / 4 出站证据）；OneBot 只对假网关验过 |
| M3 IDE 深度与调试 | ~95% | 插桩调试 **4.64×**（上限 5×）、条件断点、日志点、回放、夹具导出与不查库重跑、行内编辑 `Ctrl+K`、问题面板 `Fix`/`Ask Agent to fix`、整组撤销 |
| M4 隔离与红队 | ~60% | 红队 8 条 findings 全修 + CPU/内存/进程数/IO 限额；Windows 有隔离；Linux 只交叉编译 |
| M5 打包与后台 | ~70% | Windows NSIS 9.14 MiB、冒烟 11/11；systemd/tray 未真跑 |
| C6 设备能力（窄版） | 完成 | 截屏 / 多显示器 / 原生 OCR（含中文）/ 输入 / 剪贴板 / 限时会话 / 一键撤销 / 审计 / 限速 / 每屏 DPI + Tauri 壳 PMv2 声明 |
| M7 第 1 步 | 完成 | `ctx.kv` / `ctx.history`（`bot_kv` 表、三道判据、参数闸唯一一份） |
| M7 第 2 步 | 完成 | `ctx.ai.complete`（四道判据、每事件 4 次 / 60 秒预算、等待抵账、key 不出核心） |
| M7 第 3 步 | 完成 | `C1.timer`（2026-11-18）+ `C4.jobs`（2026-11-19，`bot_jobs` 表 / `onJob` / 重试退避 / `bot_stop` 取消 / 重启恢复） |
| M7 第 4 步 | 完成 | `C2.session`（2026-11-19，`bot_waits` 表 / `ctx.session.prompt` / `onResume` / 超时结算 / `bot_stop` 取消） |
| M7 第 5 步 | 完成 | `C3.send` / `C3.notify`（2026-11-19）+ `C1.webhook`（2026-11-19，`WebhookServer` 手写 HTTP/1.1 / 三种鉴权失败统一 401 / 返回值即应答） |
| M7 第 5.5 步 | 完成 | `C3.file`（2026-11-20，`docs/07` §3.6，项目内文件读写 / 路径钉根 / 只删空目录）+ `onStart`/`onStop`（2026-11-19，`docs/07` §4.6，含 2026-11-20 接上的 `shutdown` 触发点）+ `C2.sql`（2026-11-20，`docs/07` §5.3，每 bot 一个 `<data_dir>/bot_sql/<bot_id>.db` / 运行时禁 DDL / 迁移不阻断启动）；同日补 `C3.file` 的递归删除 / `readBytes` / 按行写、webhook 路由级超时 `timeoutMs`、作业池上限 `limits.maxPendingJobs` |
| M7 出口标准（示例项目） | 自动化那一半完成 | `examples/chat` / `examples/game` / `examples/support`（无平台凭据，`platform.kind = local`）；`crates/hbot-cli/tests/examples.rs` 逐个跑 `check_project`（清单 → 编译 → `hbot.d.ts` 未漂移）并钉死名字；`cargo xtask gen` 刷新它们的 `hbot.d.ts`、`gen --check` 拦漂移。**整体 e2e 2026-11-20 补齐**：`crates/hbot-rpc/tests/examples_e2e.rs` 把 chat / game / support 三个示例复制进临时项目，走「启动 bot → 发消息 → 断言回复」（chat `/count` 只走 kv、game `/score`+`/top` 真跑 `migrations/0001_init.sql`、support `/ticket` 走 `ctx.session.prompt` → `onResume` → `ctx.sql`）；整条 `M7` 仍不标完成，因为 V10/V11/V15 归 M9/M10 |
| UI（bot 工作台） | 八面完成 + P0 收敛 + 首页收口 | 三个整页面（首页含体检与启停、作业看板含等待、设计文档）+ 五个侧栏面（能力/渠道/会话/资源管理器/设置）；日志只在底部一个渲染器（筛选工具栏 2026-11-21 搬入）；外观按 Mino 整套搬（浅色暖调默认、深色可切）；右侧 Agent 栏未动；`docs/06-ide.md` §2.1 有 UI 预算表 |

---

## 7. 剩余工作（按建议顺序，A 最优先）

### A. `C4.jobs` —— **已落地 2026-11-19**（不要再重做）

落地形状与设计决定写在 `docs/07` §4.5；这里只记"下一轮碰它时别再踩的六件事"：

- 派发**只许**走 `claim_due_jobs_for_bot`（全局 `claim_due_jobs` 会让 A 跑 B 的作业，见 `AGENTS.md` 坑 68）；
- 作业 tick 是 `SandboxHandler::tick_jobs`，**不能**复用 `tick`（它第一句是"没有计划就 return"，坑 69）；
- `tick_jobs` 里**先 `compiled()` 后 claim**（顺序反了，编译失败会把行钉在 `running` 里直到下次重启，坑 70）；
- 预算按**行**冻结、`retries` 按清单现读（坑 72）；
- `cancel_jobs_for_bot` 只动 `pending`/`running`，终态不碰（坑 73）；
- `hbot_core::JobId` 与 `hbot_store::JobId` 是两个类型，转换用 `from_uuid(*id.as_uuid())`（坑 71）。

**宿主级预算上限 2026-11-21 已落地**：判据只放在 `hbot_core::effective_job_budget_ms(row, ceiling)`（`0` = 不限、结果夹在 `MIN..=MAX`、返回两者较小的那个，**只收紧不放宽**），宿主取值来自 `bots.json` 的 `limits.jobBudgetMs`（`hbot-code::Limits::job_budget_ms()`，缺省 = `MAX_JOB_BUDGET_MS`，所以不写这个字段的部署行为不变）。
作业池"上限可配"**2026-11-20 已落地**：`hbot.json` 的 `limits.maxPendingJobs`（缺省 256 = `hbot_core::MAX_JOBS_PER_BOT`，硬上限 1024，越界报错不夹取），容量闸与预算查询共用同一次 `manifest::load`；e2e 在 `crates/hbot-rpc/tests/jobs_capability.rs` 的 `max_pending_jobs_in_the_manifest_caps_the_queue`。

> **测这条必须用忙等**：`ctx.sleep` 会被剩余预算夹短后**正常返回**，用它测预算会得到假绿（`docs/pitfalls.md` 坑 137）。两条 e2e：`the_host_job_budget_ceiling_cuts_a_longer_declared_job`（上限 1 秒掐断清单里 60 秒、忙等 3 秒的作业，落 `failed` 且不写结束行）与对照组 `a_job_within_the_default_host_budget_runs_to_completion`。

> **2026-11-20 补：作业状态面板已落地**（底部面板「作业」页签，数据来自只读命令 `bot_jobs`/`bot_waits`）。

### B. `C2.session` —— **已落地 2026-11-19**（不要再重做）

落地形状与设计决定写在 `docs/07` §5.2。下一轮碰它时先记住这五条：

- **`prompt` 是注册不是阻塞**（按字面的 `await` 写会把同会话队列死锁，坑 74）；
- 唯一性靠 `0007` 的**部分唯一索引**（坑 75）；
- `claim` / `expire` 各一条 `UPDATE … RETURNING`（坑 76）；
- `onResume` 的 ctx 是第三个上下文，不挂 `kv`/`history`/`device`/`jobs`/`session`（坑 77）；
- `IdGenerator` 加了 `wait_id`，三处测试替身要一起改（坑 78）。

**还没做的**：把等待转交给别的 bot。
> 等待状态面板 2026-11-20 已落地（与作业面板同一个「作业」页签，见上）。

**2026-11-20 补：超时重发提示已落地**（`reminders: 0..=3`，缺省 0 = 旧行为）。三个判据：额度与单轮超时落在行上（`0008` 的 `reminders_left` / `timeout_ms`）；新 `deadline` 从 **now** 起算（从旧值加会得到仍过期的时刻，下一拍立刻再发一遍）；`promote` 只认 `reminders_left > 0`、`expire` 带 `AND reminders_left = 0`，同一行不会在同一拍既重发又判超时。

### C. M7 第 5 步 —— **全部已落地 2026-11-19**（`C3.send`/`C3.notify` + `C1.webhook`，不要再重做）

`docs/07` §3.4（send/notify）与 §3.5（webhook）各有五层判据表与设计决定。下一轮碰它们时先记住这几条：

- `send` 复用 `replies` 通道、`reply_to` 恒 `None`；**必须先补建 `conversations` 行**（外键，坑 79），
  补建用 `INSERT OR IGNORE` 而不是嗅探错误文本（坑 80）；
- `notify` 的收件人钉在清单里，调用点改不了（坑 81）；
- webhook **不进 `inbound`**、handler 的返回值就是 HTTP 应答（坑 83）；
- webhook 鉴权的三种失败统一 401，密钥只写环境变量名（坑 84）；
- `Ctx::json_parse` 吃 `Value` 不吃 `String`（坑 85）；`WebhookServer` 的 listener 一旦 move 进接受循环，
  `addr()` 就得靠绑定时存下的 `SocketAddr`（坑 86）。

**2026-11-20 补：路由级超时已落地**。`capabilities.webhook[].timeoutMs`（10..=2000，缺省用
`limits.handlerTimeout`，**只能收紧不能放宽**）一路透传到 worker，取 `min(清单值, 宿主预算)`；
超时走既有 `WebhookError::Timeout` → 504。e2e 在 `crates/hbot-rpc/tests/webhook_capability.rs`
（`a_route_timeout_cuts_a_slow_handler_short`，用**忙等**测，`ctx.sleep` 测不出 —— 坑 109）。

**还没做的两件**（都不阻塞主线）：应答体流式（**刻意不做**：handler 的返回值本来就是 JS 内存里的
字符串，流式只省传输层缓冲，却要新开一套分块 API；上限 256 KiB 写进文档）、反向代理/公网暴露
（手机做不到，见 `docs/08` §4.4）。

**刚落地的那两件（`onStart` / `onStop`，`docs/07` §4.6）**：失败语义**相反** —— `onStart` 抛错就是
启动失败（回滚到 stopped），`onStop` 抛错只落一行 error 日志；预算也不同（`onStart` 用 `handlerMs`，
`onStop` 用 5 秒）。**编译失败时两个钩子都跳过**，绝不能让 `bot_start` 因此失败（坑 88）。
`shutdown` 触发点**已接**（2026-11-20）：切项目、`hbot serve` 收到 Ctrl-C、桌面端退出一律走
`AppState::shutdown()` → `stop_all_with_reason(Shutdown)`，绝不裸调 `bots().stop_all()`（那会跳过
`onStop` 与 webhook 注销，坑 94）。**`crash` 触发点已接（2026-11-20）**：`read_loop` 现在把退出原因
（正常停机 / 订阅断开 / 入站落库失败 / 入队失败）作为 `ReadLoopExit` 返回并写进 `ReadExitSlot`，
`Supervisor::wait_read_loop_exit()` 是唯一读口，`hbot-rpc` 的 `start_inner` 起一个收尾任务等它、
看到「意外」就落一行 error + 按 `StopReason::Crash` 停机（坑 132）。**isolate 崩溃仍然不算 crash**：
它有 last-good 兜底（坑 24）、bot 还活着，那一刻调 `onStop(crash)` 会让清理逻辑跑在活着的 bot 上。
真机侧还没验（OneBot 客户端断线是无限重连，造不出这个事件）。
还剩：`E1` 打包、设备完整版、云端宿主、`M6`。

**刚落地的 `C2.sql`（`docs/07` §5.3）**：隔离靠**一个 bot 一个库文件**（`<data_dir>/bot_sql/<bot_id>.db`），
不是 `WHERE bot_id = ?` —— 后者漏一处就是静默跨 bot 越权（坑 89）。运行时**禁 DDL**，表只能来自
项目 `migrations/*.sql`，在 `bot_start` 里、`onStart` 之前执行一次、按文件名去重（坑 90）；
迁移失败**不阻断启动**（坑 24/88 同一纪律）。`query` 只认 `SELECT`（`WITH … DELETE` 也算写，坑 91），
JS 数字绑定 SQLite 时整数/浮点要分开（坑 92），写超 10000 行先 `rollback()` 再报错（坑 93）。

**刚落地的 `C3.file`（`docs/07` §3.6）**：`capabilities.state.files.{read,write}` **读写分开**（坑 97），
路径判据只在槽位层（坑 96）、后端只补符号链接逃逸；四个动词 `read`/`write`/`list`/`remove` 不给裸 fs；
读超限截断并标 `truncated`、写超 1 MiB 报错、非 UTF-8 报错、`remove` 只删空目录（坑 98）。
2026-11-20 补：**递归删除 / 二进制读 / 按行写**都落地了 —— `remove(path, { recursive })`（返回条目数，
逐层 `symlink_metadata`、遇符号链接一律拒、先扫后删、≤1000 条，坑 107）、
`readBytes(path, { maxBytes })`（回来是原样字节的 base64，不做 UTF-8 校验）、
`write(path, text, { startLine, endLine })`（只替换那几行，未触碰行按字节原样复制、行尾不重写，
同目录 tmp + `sync_all` + `rename` 有界重试；坑 108 / 111）。
2026-11-20 晚补：**每 bot 磁盘配额**落地 —— 清单 `limits.quotaMb`（0 = 不限，缺省 0；只判上界不夹取），
账本表 `bot_file_usage`（迁移 `0009`，一个 bot 一行，减到 0 删行），判据是**一条 SQL**
（`ON CONFLICT … WHERE`，因为同一 bot 的会话是并行的，读-判-写三步会让两个写都通过，坑 130）；
`write` 按长度差、`write_range` 先按上界预留再按真实大小 `settle`、`remove` 先数再删再退账。
超限报 `HBOT_FILE_QUOTA`（与 `HBOT_FILE_TOO_LARGE` 是两个码）。
还没做：QQ 官方接口没有媒体上传（附件在 OneBot 已落地，见下面 `C3.send` 那行）；多个附件、音视频/表情分类都不做。（2026-12-04 已补：QQ 群/单聊附件上传 + `msg_type=7`、频道文本与频道图片、入站附件元数据；频道音频/普通文件仍未做。）

2026-11-20 补：**按行范围读**已落地 —— `ctx.files.read(path, { startLine, endLine })` 逐行流式读（不再整文件进内存），一次 ≤ 10000 行、行号 1 起、`endLine` 含；越界/逆序报错不夹取；`truncated` 表示「后面还有没给你的」（撞字节上限或范围后仍有行），据此翻页。顺带修掉整文件读的截断点可能切在 UTF-8 字符中间、导致合法文件被报「不是 UTF-8」的老洞。

### D. 其它未做（不阻塞主线）

- `onStart` / `onStop`（含 `shutdown` 与 `crash` 三个原因）—— **已落地（2026-11-19 / 2026-11-20，`docs/07` §4.6）**，别再重做；
  `crash` 只由「读循环意外结束」触发，**不把 isolate 崩溃算进来**是刻意的（理由见上面 §7 C 段末尾）；
- `C3.file`：主链路、按行读写、二进制读、递归删除、**每 bot 磁盘配额**（2026-11-20）都已落地，见 `docs/07` §3.6；**附件出站 `ctx.sendImage` / `ctx.sendFile` 也已落地（2026-11-21）**，见 `docs/07` §3.4.1；
- `onSchedule` —— **已落地（2026-11-20，`docs/07` §4.4.1）**：它就是 `onTimer` 的正式名，同一条派发路径、同一个 `capabilities.timer`；两个名字都写会启动失败。别再按「另起一条路径」实现；
- 设备完整版：混合 DPI 跨屏拼图、中文以外的 OCR 语言包（按窗口截图 2026-11-20 已落地，见 `docs/09` §11.1）；
- **Mino 对齐（2026-11-21）**：`tasks` → 作业看板、`docs` → 设计文档两个整页面已落地；`logs` 面同日被**删掉**并合并进底部日志页签的筛选工具栏（见文首 23:15 补充，理由是同一份缓冲的第二个渲染器）。没有遗留的「Mino 有、HBot 没有」的页面；
- `E1` npm 打包、云端执行宿主（`docs/08` §9 / ADR-0006）。

---

## 8. 外部依赖（这些拿不到就别硬等，能绕就绕）

| 需要什么 | 影响 | 现在怎么办 |
|---|---|---|
| ~~git remote~~ | 已有（`haijiawe/hbot`，**2026-11-21 起 public**），**CI 历史上连续十次全绿；最近四次（head `d0132d2` 的 run `44788353950`、head `bbb5914` 的 run `44789828206`、head `e5fdfad` 的 run `44808915396`、head `c84d04d` 的 run `44822773155`）都是 workflow 级 `success`**（macOS job 改手动后默认 `skipped`，不再把整轮记为 `cancelled`） | 最近五次：run `44730056833`（head `b9dc9ba`，首次全绿）、run `44735231807`（head `d0662e4`）、run `44738414777`（head `9648800`）、run `44747851031`（head `20caba5`，每 bot 磁盘配额）与 run `44756454957`（head `9a035b8`，`onStop(crash)` 触发点）。七个 job：`gates` / `web` / `bundle (ubuntu)` / `bundle (windows, nsis)` / `rust (ubuntu-latest)` / `rust (windows-latest)` 全 success（`bundle (macos, dmg)` 仍是 `cancelled` —— 矩阵里没有 macOS runner，属正常）。首跑抓到的 10 处红点全部修完：① CI clippy 1.100 的 `result_large_err`（装箱）；② 工具链钉死（`rust-toolchain.toml` + `ci.yml` 都写 `1.100.0`，见坑 115）；③ ubuntu-only `unused import`；④ 按窗口 OCR 夹具写死像素尺寸（坑 116）；⑤ ubuntu runner 磁盘耗尽（坑 118）；⑥ 设置 watcher 的 mtime 盲点（坑 117）；⑦ Linux 的 `RLIMIT_CPU` 软硬上限相等导致 `SIGXCPU` 永不出现、超限被杀当成正常退出（坑 119）；⑧ CI 上两条**测试自身的平台/时序假设**：把 Windows 的设备能力当跨平台契约（坑 120）、`wait_until` 只等「执行完」不等「落库完」（坑 121）；⑨ 安全用例把解释器写死成 `cmd`，Linux 上先撞 `ProgramNotFound`（坑 123）；⑩ 夹具窗口「按文本量宽度」仍超出 runner 的 1024 宽屏幕，被 `PrintWindow` 裁掉末尾字符（坑 124）；⑪ `create_dir("a.txt/sub")` 在 POSIX 给 `ENOTDIR`、Windows 给 `NotFound`，`io_error` 的兜底把「用户输入错」变成 `Internal`（坑 125，已给 `NotADirectory` 加 `Invalid` 分支）；⑫ `hot_reload_e2e` 的「时间下界」断言前提被 `bot_start` 自己那次 `stat` 满足掉（坑 126，预热前补 `sleep(TTL + 250ms)`）；⑬ `hbot-device` 的 `win32_probe` 断言绝对值 `count() == 0`，而它是进程级计数器、被并行用例抬到 6（坑 127，改成比增量）；⑭ `hbot-bot/tests/runtime.rs` 的 `wait_until` 只等「适配器发出去了」，而 `snapshot().outbox.sent` 是落库**之后**才 `fetch_add` 的（坑 128，等待条件补成「已投递 **且** 已记账」）。**push 必须带 `-c http.proxy=http://127.0.0.1:7897`**，直连 github.com:443 会被重置 |
| ~~GitHub Actions 计费~~ | 2026-11-21 00:23 曾因 private 仓库的 Actions 计费停摆（七个 job 2 秒内失败、无 runner、无日志，annotation 是 `The job was not started because recent account payments have failed or your spending limit needs to be increased`）| **已解决**：仓库改成 public（public 的 Actions 不计费），同一 run 的第 2 次尝试六个真实 job 全 success。判读这类失败用 `GET /repos/<owner>/<repo>/check-runs/<job_id>/annotations`，不用翻日志（会 `BlobNotFound`）|
| **macOS runner 容量** | ``CI 的 `bundle (macos, dmg)``` 未验：这台账号没有 macOS runner | 2026-11-21 读到真正原因（`check-runs/<job_id>/annotations`）：`The configuration 'macos-14-arm64-us-default' is not supported`；换 `macos-13` 后排队 35 分钟等不到 runner。该 job 已改成**手动触发**（Actions 页面 Run workflow，或 Variables 里设 `ENABLE_MACOS_BUNDLE=true`），默认 push 时是 `skipped`（≠ 通过）。有 Mac 机器或升级计划后再开 |
| **真 NapCat 扫码登录** | OneBot 11 只对假网关验过（真事件 JSON 形状、断线重连、`message_id` 语义、at 规则、去重键都没真机证据） | 实物在 `D:\机器人\QQ JQR\QQ JQR\napcat\NapCat.Shell.Windows.OneKey\`，坑与现状见 `docs/spikes/S11-napcat-local-fixture.md`；**二维码会过期、需先确认用户自己的 QQ 是否退出** |
| **Linux / macOS 机器** | Landlock 只交叉编译；macOS 命令隔离全无 | 交叉 `cargo check --target x86_64-unknown-linux-gnu`；别写"已验证" |
| **一份独立测试账号** | M6 迁移/影子（0%） | 跳过；M6 需要真实平台影子跑一周 |
| **有效 LLM key** | 20 条 Agent 评测集（`tests/real_llm_eval.rs`） | 已在 `%APPDATA%\hbot\agent.json`（Anthropic 契约，20/20 PASS，`docs/spikes/S10-llm-eval.md`）；换 key 只需改这个文件 |

**敏感信息位置（都不入库）**：LLM key 在 `%APPDATA%\hbot\agent.json`；QQ 官方凭据同在
`qq-official.json`。仓库里 `grep -r "sk-"` 必须为空。

---

## 9. 起手三步

```powershell
cd E:\HBot-Next
git log --oneline -5                                     # 确认 HEAD 是 shutdown 那一批或更新
$env:CARGO_TARGET_DIR='E:\hbot-target\gate'
cargo test -j 2 --workspace                              # 基线：2061 passed / 129 target（web：69 文件 845 用例）
```

1. 读 `docs/07-bot-runtime-blueprint.md` 的 **§3 能力表 + §3.4 send/notify + §3.5 webhook + §4.5 jobs + §4.6 lifecycle + §5.2 session + §5.3 sql + §11 落地顺序**（这是本轮的施工图）。
2. **M7 第 1–5.5 步已经全部完成**（`kv`/`history`/`ai`/`timer`/`jobs`/`session`/`sql`/`send`/`notify`/`webhook`/`onStart`/`onStop`），
   作业与等待的只读面板也已落地（底部面板「作业」页签，`bot_jobs`/`bot_waits`）。
   下一段按本文 §7 的 **D** 挑：**`E1` npm 打包已定为不做**（ADR-0007），别再把工期算到它上面；
   云端宿主（`M9`）与 `M6` 迁移需要有外部条件。先冻结 `hbot-core` 侧契约并写单测，
   再决定哪些部分派子代理 —— 参考 §2 第 4 条：**核心那一侧自己写**。
   注意子代理这条路的实测结果：2026-11-19 派的两个（`runlog-virtual` / `device-window`）一个没交终报、
   一个留下编译不过的残骸（`crates/hbot-device/src/windows/` 引用了不存在的类型，得 `git checkout` 回滚）。
   **给子代理的活要窄到"只加一个函数 + 它自己的测试"**，且必须在派之前就想清楚怎么验收。
3. 每做完一段：跑六道闸门 → 按 crate 拆 commit（`feat(core)` / `feat(code)` / `feat(rpc)` /
   `feat(web)` / `docs`，生成物并进相关 commit 让 `gen --check` 在每个 commit 都成立）
   → 回填 `docs/07` 对应小节的状态与「设计决定 + 理由」→ 更新 `README` 数字与 `AGENTS.md` 新坑
   → 回来更新本文件（§3 的数字、§4 能力状态、§7 剩余项）。
