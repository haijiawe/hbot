# 12 BotDeck 单壳迁移执行计划（启动台 + Bot 工坊 + 代码编辑面）

- 状态：**P0 8/8、P1 7/7、P2 5/5、P3 3/3、P4 4/4、P5 5/5 迁移任务闭环**。合计 **32 闭环 / 0 不适用 / 0 半成品 / 0 未开工**；这是迁移任务口径，不等于与 BotDeck 功能 1:1（功能对齐另见 `docs/13` 与后续 parity 计划）。
- 日期：2026-11-26（第六批收口：适配器端点/连接数/最近活动/连接耗时、协议心跳 RTT、宿主 PID、启动自动重开、删除旧 IDE 壳、390 抽屉 + Agent 底浮层 + 表格转卡片、Agent Diff 逐块接受；此前第五批已补 P1-06 真机矩阵、P5-02 截图、P5-04 Tauri E2E、P5-05 无 Node 子进程记录并修复 Tauri 事件 `payload` 解包）
- 修订：本版修正“IDE 取代开发模式”的错误；**BotDeck 的「启动 / 开发」两个模式保留，开发模式仍是 Bot 工坊，IDE 只是工坊项目里的代码编辑面。**
- 范围：`apps/web`、`crates/hbot-rpc`、`crates/hbot-code`，以及为读模型补字段所需的 `crates/hbot-bot` / `crates/hbot-adapters` 只读接口
- 已定：**BotDeck 是 hbot 的唯一壳；启动 = 运行控制台，开发 = Bot 工坊；代码编辑器是开发模式内的子工作区，不是第三套界面。**
- 技术栈硬约束：**Rust + Tauri 2 + React 19/TS + Vite 8 + Zustand 5；不引入 Node 运行时、Electron、第二套前端工程、第二套状态层或第二套契约。**

> 本文件是执行计划，不是完成报告。壳决策已由 [ADR-0008](adr/0008-botdeck-single-shell.md) 固定；发布域由 [ADR-0010](adr/0010-local-release-history.md) 落地为本地版本化发布；ADR-0009 只保留“不做远端”。后续按 P0→P5 推进。

---

## 0. 当前落地状态（2026-11-26，P0–P5 全部闭环）

**已完成（生产代码已改，不再只是静态预览）：**

- `apps/web/src/app/botdeck-shell.tsx`：唯一根壳，`view = hub | studio | project | code`；顶部模式只由 `hub` / 其余三态派生。
- `apps/web/src/app/botdeck-sidebar.tsx`：启动 / 工坊 / 代码三态侧栏，共用「启动 / 开发」切换。
- `apps/web/src/app/botdeck-header.tsx`、`botdeck-status-bar.tsx`、`botdeck-icons.tsx`：一个顶栏、一个状态栏、一套内联图标。
- `apps/web/src/features/studio/code-workspace.tsx`：从旧 `App.tsx` 抽出的 `EditorArea + BottomPanel`，不再渲染活动栏 / 独立 Agent / 独立状态栏。
- `apps/web/src/features/hub/hub-pages.tsx` + `hub-inspection.tsx`：启动台、Bot 实例、巡检、运行日志、平台接入、能力、设置、作业看板、文档；巡检页已接 `inspection_snapshot` 真实快照（运行指标 + 最近 200 条日志计数 + 手动重启）与 `inspection_alert_set` 告警确认/静默；平台接入页已接 `adapter_list` 的连接状态；启动侧角色库可把角色说明填入 Agent 草稿。
- `apps/web/src/features/studio/studio-pages.tsx`：工坊总览 + 工坊项目页，8 个 surface tabs 全部保留；蓝图 / 工作窗口 / 能力 / 编排 / 评测 / 发布 / 观测 / 工程 **全部接真实数据**（蓝图来自清单+权限+预算+Bot，编排是 `bot_jobs` / `bot_waits`，评测是回放/夹具，发布是本地版本与回滚）。
- `apps/web/src/features/studio/studio-catalog.ts` + 同页的模板库 / 角色库：11 个模板可**从模板创建真实项目**（后端 `scaffold_template` 生成 `hbot.json` / `src/main.ts` / `bots.json` 等）；6 个角色卡可一键填入 Agent 草稿，也可**写回当前项目 `hbot.json` 的 `persona`**（带 `baseHash` 防静默覆盖）。
- `apps/web/src/features/hub/bot-detail.tsx` + `hub-api.getBotProfile`：Bot 详情新增「人设与项目」卡；人设、职位、项目、入口、边界、能力数与清单哈希都来自 `bot_profile`，清单错误显式显示。
- `apps/web/src/features/hub/hub-pages.tsx` + `hub-api.getHostProcess`：启动台每 5 秒读 `host_process`，显示宿主进程 / PID / CPU / 内存 / 运行时长；端口从脱敏端点解析（显式端口或 scheme 默认 443/80）；网络延迟仍无来源，继续显示 `—`。
- `apps/web/src/styles/hub.css`：只 scope 到 `[data-shell='botdeck']`，把 Mino 变量映射到 BotDeck 冷色；旧 IDE 样式不被污染。
- `apps/web/src/main.tsx` 挂 `BotDeckShell`；旧 `App` 只做兼容转出，不是第二套壳。
- `apps/web/src/lib/layout.ts` 增加 `resolveBotDeckLayout` / `botDeckStyleVars`，header 64、statusbar 26、单壳侧栏尺度都有单一来源。
- 新增测试：`botdeck-shell.test.tsx`（默认启动台 / 开发进入工坊 / 模板与角色目录 / 不挂编辑器 / 打开项目后重播种 Bot 列表）、`layout.test.ts` 的单壳布局用例、`run-store.test.ts` 的换项目清理用例；当前全量 web 测试 **77 个文件 / 915 个用例**通过，`tsc --noEmit`、IPC no-any 检查与 `vite build` 通过。
- **2026-11-26 第四批 web 增量**：模板库「从模板创建」、角色写回人设、Bot 详情人设卡、启动台宿主指标条；`project.template` 为空时不发字段以兼容旧 UI；受影响测试与全量 **909** 用例通过。新增 `BotPersona` / `BotProfileView` / `HostProcessView` 三个生成 DTO，生成物 67 个文件。
- 首屏入口按视图拆包（2026-11-26 第四批最后一次 `vite build`）：`index` **344.63 kB / gzip 110.98 kB**，`hub-pages` 43.68 kB / gzip 12.07 kB、`studio-pages` 29.56 kB / gzip 7.81 kB、`code-workspace` 5.21 kB；Monaco 仍是 lazy chunk。入口比上一版 342.57 kB 略增，来自模板/角色/宿主条的新增 UI，预算内。
- **Tauri 真机已走通（2026-11-25）**：通过 WebView2 CDP 打开 `examples/chat`，确认项目根名从 `hbot-project` 修正为项目名 / 清单名；工坊项目页 8 个 surface、代码编辑器（Monaco 打开 `src/main.ts`）、`返回工坊项目`、启动台均可用。另用临时目录 `botdeck-acceptance` 从「新建 Bot 项目」创建脚手架，确认 `hbot.json` + `src/main.ts` + `bots.json` 落盘，刷新后 `bot.list` 读到 1 台 Bot，项目页「启动 Bot」可用；点击后状态变为运行中、`观测` 面读到真实启动日志，再从 Bot 卡停止。当时模板库 / 角色库是只读目录；本轮已接「从模板创建」与「写回人设」，真机走查时间仍早于这两项。
- 真机走查暴露并已修复：`workspaceStore.setProjectRoot` 不更新 `rootName`（任何项目都显示 `hbot-project`）；`refreshManifest` 不采用清单 `name`（新建项目填的名称显示不出来）；打开 / 新建项目后不重播种 `bot.list`（有 bots.json 但启动按钮仍禁用）；换项目时 `runStore` 保留上一台的 `botId` / `logs`（从临时项目切回 `examples/chat` 时状态栏和最近日志仍显示旧 bot）；`exportsHook` 不识别 `export default defineBot({ onMessage })`（真实入口被判成“没有 onMessage”）；项目页能力徽标和工程摘要把“全部能力槽位（12）”当成“已声明能力（3）”；0 Bot 时头部和项目页的「启动 Bot」仍可点。

**2026-11-26 中间审计（历史记录，已被后续批次覆盖）：** 上面的“已完成”是**骨架/页面级**完成，不等于 P0–P5 全量闭环。按本文件 §7 的 32 个任务重算时，当天曾记为 12 闭环 / 9 半成品 / 11 未开工；随后补 P0-07（`BotRuntimeView` + `bot_runtime` / `bot.runtime` + `runStore` 轮询）与 P1-03/P1-04（Bot 详情、日志筛选已在 `RunLog`），中间口径到过 23 闭环 / 6 半成品 / 3 未开工。**当前口径以文首“32 闭环 / 0 不适用”与 [`docs/13-botdeck-gap-audit.md`](13-botdeck-gap-audit.md) 为准。**

**本轮已补完 / 仍无来源的边界：**

- **P1-06 代码功能矩阵已真机走查**：文件树 / 打开多文件 / 切标签 / 脏标记 / 保存 / 搜索 / 问题 / 调试 / 设备 / 回放 / 试跑逐项通过；Agent Diff 的逐块接受已从“整卡接受”改为逐块复选框（当时 14 条 `diff-card` 单测 + 2 条 `edit-undo` 集成；第六批增至 15 条），真机发消息仍需配置真实模型。
- **P5-02 视觉对比已完成**：当前构建的 1440×900 明暗、1024×768 明暗、工坊 1440/1024 浅深共 6 张截图；390×844 追加窄屏启动台、导航抽屉、Agent 底浮层、巡检表格卡片；桌面 Tauri 小窗按 390×844 内容宽重截启动台 / 抽屉 / Agent。桌面 Tauri 的 `minWidth=390`。
- **P5-04 Tauri E2E 已完成**：启动台 → 工坊 → 项目 → 代码（打开 / 编辑 / 保存）→ 启动 Bot → 返回启动台 → 停止；真实 `conversationId = 7c1e4e4c-f6a8-8c04-b0ab-afe1b11dd542`。
- **P5-05 无 Node 子进程已实测**：Tauri 运行时子进程只有 `msedgewebview2.exe` 与 `conhost.exe`，无 `node.exe`。
- 巡检告警的确认 / 静默已持久化（`inspection_alert_states`）；没有自动恢复，新的 error 会让告警重新打开。
- 启动自动重开上次项目现在**默认开启**：`WorkspacePrefs.autoReopenLastProject` 缺失/坏值回落 `true`，显式 `false` 仍关闭；启动时最多尝试一次 `readRecentProjects()[0]`，失败不重试、由 `openProject` 上报。设置页「启动行为」可关。
- 旧 IDE 壳残件已删除：`app/App.tsx`、`App.test.tsx`、`activity-bar.tsx`、`status-bar.tsx`、`status-bar.test.tsx`；状态栏覆盖迁到 `botdeck-status-bar.test.tsx`，全仓不再有第二个根组件。
- 端口已从脱敏端点解析；单 Bot CPU 已由 `BotRuntimeView.cpuPercent` 给出：各 isolate 线程从启动到当前（含模块求值 / onStart / 命令）累计 CPU / 本轮的**平均**占用（Windows 有采样，其它平台 null）；它是按 Bot 拆开的真实线程 CPU，不含宿主 UI / 编译 / DB。网络延迟、凭据内容仍没有后端来源，继续显示 `—` 或明确写“无来源”。单 Bot 内存已有 QuickJS isolate 堆读数（`isolateMemoryBytes` / `isolateCount`）。适配器**连接数 / 最近活动 / 启动耗时 / 脱敏端点 / 协议心跳 RTT**已有 `health()` 读模型（OneBot = 主动 WS ping/pong，QQ = op:1/op:11 ACK；local 不适用）；宿主 **PID** 已有 `host_process` 与 `BotRuntimeView.hostPid`，都标明与宿主同进程、不是每 Bot 独立进程。
- ADR-0008 已补（`docs/adr/0008-botdeck-single-shell.md`）；发布域已由 [ADR-0010](adr/0010-local-release-history.md) 落地为本地版本化发布（ADR-0009 只保留“不做远端”）。

### 0.1 P0-07 已闭环（2026-11-26）

- `BotRuntimeView`：`crates/hbot-contract/src/dto/common/runtime.rs`，字段只取核心真能给出的 `BotSnapshot` / `BotRegistry.started_at` / `OutboxStats`；未运行时指标是 `null`，UI 显示 `—`。
- `bot_runtime` 命令：`crates/hbot-rpc/src/app/handlers/bots.rs`，声明未落库的 bot 也能读（返回“停着”的对象），既不在库也不在 `bots.json` 才 `-32001`。
- `bot.runtime` 事件：启动成功后随 `bot.status` 推一条；`runStore` 在 5s 轮询里刷新 `runtimes`，`bot.status=stopped` 清掉旧指标。
- 启动台 Bot 卡改为真实 `运行时长 / 队列 / 已发`；PID / 端口 / 延迟 / CPU / 内存仍没有来源，不显示假数字。
- 验证：`cargo test -p hbot-rpc --test commands --test events --test bot_runtime`（31 条通过）、`cargo clippy -p hbot-rpc --all-targets -- -D warnings`、`cargo run -p xtask -- gen`（57 个文件）、web `tsc` / 892 用例 / `vite build`。

### 0.2 P1-03 / P1-04 已闭环（2026-11-26）

- 新增 `apps/web/src/features/hub/bot-detail.tsx`：从 Bot 卡的「详情」进入；顶部启停仍走 `runStore.start/stop`，失败进状态栏。
- 详情页签：概览（`BotRuntimeView` 真值 + 启动步骤）、能力（项目级 `hbot.json`，明确“不是单 Bot 配置”）、作业 / 等待（复用 `JobsBoardView`，不新增订阅）、会话（`bot_conversations`）、日志（同一个 `RunLog`）。
- P1-04 的级别开关 + 关键词过滤 + 跟随最新本来就在 `RunLog` 内；`HubLogs` 直接嵌它，审计旧文案“日志无过滤”已纠正。
- 验证：`bot-detail.test.tsx` 3 条、`hub-pages.test.tsx` 5 条；全量 web 75 文件 / 892 用例、`tsc --noEmit`、IPC no-any、`vite build` 通过。`hub-pages` chunk 33.85 kB / gzip 9.29 kB。

### 0.3 P0-01/02/08 + P2-04/05 已闭环（2026-11-26）

- P0-01 视觉基线：`docs/plans/2026-11-26-botdeck-visual-baseline.md`（颜色/圆角/阴影/字体/布局唯一真源、浅深色令牌、禁止项）。
- P0-02 契约矩阵：`docs/plans/2026-11-25-botdeck-contract-matrix.md`（逐页列字段→命令/事件→状态，明确“缺”的字段）。
- P0-08 `hub-api.ts`：`listBots` / `getBotRuntime` / `getHostSettings` / `setHostSettings` / `getInspectionSnapshot`；底层仍 `dispatch`，不是第二契约。
- P2-04/05 设置：`HostSettingsView/Patch` + `settings_get/settings_set`（41→42 条命令时同步）；`app/settings.rs` 读 `agent.json` 安全投影（`apiKey` 只给存在性、env 只给变量名、坏值进 `warnings`），写路径保留未知键并 tmp+rename；设置页新增“模型与沙箱”表单，12 条测试。
- 验证：命令形状测试 15 条、`settings-view.test.tsx` 12 条、`tsc --noEmit`、`cargo run -p xtask -- gen`。

### 0.4 P3-01 / P3-02 巡检已闭环（2026-11-26）

- `InspectionSnapshot` / `InspectionBotView`：`generatedAt,window,bots,running,degraded,failing`；每 bot 带运行指标 + 最近 200 条日志的 error/warn/total 计数。
- `Command::InspectionSnapshot`（wire `inspection_snapshot`，当时命令数 42；P3-03 后 43、P2-01 后 44）；`app/handlers/inspection.rs` 复用 `collect_summaries` + `runtime_for_summary`，不新增第二套 bot 列表逻辑。
- Web `hub-inspection.tsx`：KPI、逐 bot 表、5s 轮询、手动刷新；对没在跑的 Bot 提供真实 `bot_start` 的「重启」，运行中的不画（避免冲突假按钮）。
- 当时明确不做：告警持久化、确认/静默、自动恢复（P3-03 后已补确认/静默）；适配器当时只有连接状态，第六批已补端点/连接数/最近活动/握手耗时与协议心跳 RTT。
- 验证：`cargo test -p hbot-rpc --test commands --test inspection_snapshot`、`hub-pages.test.tsx` 7 条。

### 0.5 P4-01/03/04 四个工坊面已接真实数据（2026-11-26）

- 蓝图：从 `hbot.json` 的清单/权限/预算 + 文件树 + `bot.list` 推导，不是流程图；入口与清单文件不存在时按钮禁用。
- 编排：嵌 `JobsBoardView`（`bot_jobs` / `bot_waits`），明确“不是节点画布、没有流程解释器”。
- 评测：嵌 `ReplayPanel`（回放 + 夹具回归），不是空面板。
- 发布：本地版本化发布（清单/入口/Bot 登记/启动历史/模型可用/本地版本），有 `release_publish` / `release_list` / `release_rollback` 三个真实命令；不推送远端，见 [ADR-0010](adr/0010-local-release-history.md)。
- 验证：`studio-surfaces.test.tsx` 5 条（含角色填入 Agent 草稿）。

### 0.6 P2-03 人设：可填 Agent 草稿，也可写回 `hbot.json`（2026-11-26 第四批闭环）

- 角色卡 footer 同时保留「填入 Agent 草稿」与「写回 Bot 人设」：前者把角色名、职责、边界、渠道拼成可编辑指令写入 `agentStore.draft`；后者调用 `bot_persona_set`，把角色字段写进当前项目 `hbot.json` 的 `persona`。
- 写回前先 `bot_profile` 取 `manifestHash` 作为 `baseHash`；清单在写回期间被改过时命令拒绝，不静默覆盖。没有目标 Bot / 清单读不了 / 哈希冲突都在卡片内显示错误。
- 清单字段：`crates/hbot-code/src/manifest.rs` 的 `Persona { name,title,summary,boundaries,channels,tags,source? }`；上限 `64/64/800/12/160`，`deny_unknown_fields`，`Manifest::validate` 调 `validate_persona`。
- Bot 详情「人设与项目」卡从 `bot_profile` 读人设、职位、项目、入口、边界、能力数与清单哈希；人设写在项目清单，多个 Bot 共享，页面写明这一点。
- 验证：`persona_loads_and_is_validated_not_ignored`（hbot-code）、`bot_profile_persona_and_host_process_come_from_real_sources`（hbot-rpc）与 `studio-surfaces.test.tsx` 通过。

### 0.7 P3-03 告警确认/静默持久化已闭环（2026-11-26）

- 迁移 `0011_inspection_alerts` 建 `inspection_alert_states(project_id, bot_id, acked_at, silenced_until, updated_at)`，只存状态、不存日志内容。
- `Command::InspectionAlertSet`（`ack` / `silence` / `clear`）：项目未登记 `-32002`、bot 不属于项目 `-32001`、静默分钟数 1–1440、写失败 `-32006`。
- `InspectionBotView` 增加 `lastErrorAt` / `alertPhase` / `acknowledgedAt` / `silencedUntil`；`alertPhase` 规则是“静默未到期且静默后没有新 error → silenced，确认后无新 error → acknowledged，否则 open，无失败 → clear”。
- 巡检页接真实按钮：确认、静默 1h、恢复告警；成功后重读快照，不在前端伪改状态。新增 `hub-inspection.test.tsx` 覆盖确认→恢复→静默。
- 验证：`cargo test -p hbot-store`（114 条）、`cargo test -p hbot-rpc --test inspection_snapshot`（3 条，含跨重启与“新 error 重开”）、`hub-inspection.test.tsx` 1 条、`hub-pages.test.tsx` 7 条。

### 0.8 P2-01 AdapterView 已闭环（2026-11-26）

- `BotAdapter` 增加 `health() -> AdapterHealth` 默认实现（`connected: Option<bool>` + 脱敏 `detail`）；OneBot / QQ 官方 / local 三个生产适配器按真实字段覆写，测试假适配器不受影响。
- `Supervisor::adapter_health()` 直接问适配器，不读库、不联网。
- `Command::AdapterList`（wire `adapter_list`，当时命令数 44；现 51）：当前项目每个 bot 一条；运行中的 bot 用适配器自报状态，未运行的 bot 明确报“未启动，没有活的适配器实例”（`connected: false`）。
- 平台接入页改为读 `adapter_list`，显示“已连接 / 未连接 / 该平台没有连接概念 / 状态未知”，不再把 supervisor 订阅态当成连接状态。
- 第六批已补：脱敏端点、连接数、最近活动、启动 probe 连接耗时、协议心跳 RTT（OneBot 主动 WS ping/pong，QQ op:1/op:11 ACK）。仍未做：凭据内容；适配器永远不把凭据塞进读模型。
- 验证：`cargo check -p hbot-rpc`、`cargo test -p hbot-rpc --test commands`（16 条，含 `AdapterView` 键集）、`cargo test -p hbot-rpc --test bot_runtime`（13 条，含“未启动→启动后 health 接线”）、`hub-pages.test.tsx` 7 条、`tsc --noEmit`、`gen`（当时 64 文件；第四批后 67）。

### 0.9 P5 闸门与真机验收（2026-11-26 第五批收口）

- Web：`tsc --noEmit`、IPC no-any、**77 文件 / 915 用例**、`vite build` 全绿。入口 `index` 347.68 kB / gzip 111.87 kB；`hub-pages` / `studio-pages` / `code-workspace` 仍是 lazy chunk。
- Rust：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --tests`、`cargo run -p xtask -- deps`、`cargo run -p xtask -- gen --check`（**71 个生成文件 + 3 个示例 `hbot.d.ts`**）全绿；新增 51 条命令的形状表与键集测试通过。
- 已知环境限制：完整 `cargo test --workspace` 在 `hbot-desktop` 的 rustdoc 步骤报 `os error 206`（Windows 命令行路径过长），不是测试断言失败；`hbot-desktop` 无实际 doctest 用例。
- Tauri E2E：`botdeck-acceptance`（1 Bot / 7 文件）从启动台 → 工坊 → 项目 → 代码打开 `main.ts`、编辑并保存（磁盘确认写入后恢复备份）→ 启动 Bot（真实 `conversationId`）→ 返回启动台（在线实例 1 / 运行中）→ 停止（stopped）。
- 事件通道：全局搜索 `defineBot` 返回 3 处匹配 / 2 个文件，证明 `file.search` 事件到达 UI；修复了 `listenWire` 未解 `{ event, id, payload }` 的问题（坑 163），新增 3 条 `ipc-tauri.event.test.ts`。
- 截图：`botdeck-accept-hub-dark/light/1024`、`botdeck-accept-studio/1024-light`、`botdeck-accept-hub-running` 共 6 张，均为当前二进制。
- 无 Node 子进程：宿主进程树只有 `msedgewebview2.exe` / `conhost.exe`。
- `pnpm` 未安装，web check 用等价的 `node ... tsc/vitest/vite` 执行。

### 0.10 P1-01 宿主进程指标已闭环（2026-11-26 第四批）

- 新增 workspace 依赖 `sysinfo = "0.30"`（锁定 0.30.13）与 `crates/hbot-rpc/src/app/metrics.rs`：用 `OnceLock<Mutex<System>>` 刷新当前 PID，返回 `HostProcessView { pid,name,cpuPercent,memoryBytes,virtualMemoryBytes,uptimeSec }`。
- `Command::HostProcess`（wire `host_process`）与 `bot_profile` / `bot_persona_set` 同批进 51 条命令；启动台每 5 秒轮询显示宿主进程、PID、CPU、内存、运行时长。
- 端口 / 网络延迟没有来源，不补假字段。测试只断言 PID 等于本进程、名称与内存 > 0；Windows 上启动不足 1 秒 `run_time=0`、虚拟内存可能小于 RSS，所以不断言大小关系。

### 0.11 模板脚手架与 StudioProjectView 决策（2026-11-26 第四批）

- `hbot-code` 新增 `TEMPLATE_IDS`（11 个：`chat/agent/workflow/game/voice/multi-agent/community/embedded/realtime/stream/node`）与 `scaffold_template(dir,name,template)`；每个模板都能生成可加载、可编译的项目，未知模板由 `system.rs` 回 `-32002`。
- 平台固定 `local`；`chat` 声明 `state.history/kv + ai`，`agent` 声明 `ai`，`workflow/game/community/embedded/stream` 声明 `state.kv`；`voice/multi-agent/realtime/node` 只有 `reply`/`log` 文本骨架，注释明确宿主暂无对应能力。
- Web 模板库每张卡改为「从模板创建」，打开项目对话框时带上模板 id；`project_create` 的 `template` 为空时**不发字段**，兼容旧 UI/旧测试。
- `StudioProjectView` 当时**不新增 Rust 命令**（第四批决策，已被 0.13 取代）：项目页一度用 `workspace.tree` / `bot.list` / `bot_runtime` / `useBotHealth` 组合；第七批新增聚合命令，首屏一次读回，事件仍增量。
- 发布域当时由 ADR-0009 明确“MVP 不做”；第七批改为本地版本化发布，见 ADR-0010 与 0.13。

### 0.12 第六批闭环（2026-11-26）：把“无来源”和“最后 1 项”做掉

- **适配器健康读模型**：`AdapterHealth` 增加 `endpoint / connections / last_activity_age_sec / connect_latency_ms / heartbeat_rtt_ms`；`sanitize_endpoint` 丢弃 userinfo、query、fragment。OneBot 报真实端点、`connections=1/0`、最近活动、启动 probe 握手耗时与主动 WS ping/pong RTT；QQ 报脱敏 `api_base()`、最近活动、握手耗时与 op:1/op:11 ACK RTT，但**不报连接数**（HTTP 轮询没有长连接，不能拿 1 冒充）；local 只报最近活动，心跳字段为 `null`。平台页把 `null` 明确写“不适用”，不画假心跳。
- **宿主 PID**：`BotRuntimeView.host_pid` 由运行时填 `std::process::id()`，未运行 `None`；详情页显示“宿主 PID”并注明“与宿主同进程，不是每 Bot 独立进程”。`host_process` 的宿主级 CPU / 内存 / 运行时长保持原样。Bot 级 CPU 现在由 `BotRuntimeView.cpu_percent` 给出（isolate 线程从启动到当前累计 CPU / 运行时长，平均占用；Windows 有采样，其它平台 null），UI 标为“平均 CPU”，不再写“无来源”。
- **启动自动重开**：最初默认 `false`；第七批改为默认 `true`（缺失/坏值回落开启，显式 `false` 仍关）。启动最多尝试一次最近项目，失败不重试。设置页「启动行为」开关可关。
- **删除旧 IDE 壳残件**：`app/App.tsx`、`App.test.tsx`、`activity-bar.tsx`、`status-bar.tsx`、`status-bar.test.tsx` 删除；新增 `botdeck-status-bar.test.tsx` 承接错误 / notice 覆盖。全仓只剩 `BotDeckShell` 一个根。
- **390 窄屏补齐 P5-01**：`BOTDECK_COMPACT_BREAKPOINT=760`；窄屏侧栏改浮层抽屉（汉堡按钮、遮罩、Esc、导航后自动收），Agent 改底部浮层（仍能发消息，顶栏按钮可开关），巡检表转卡片（保留 `<table>` 语义，`data-label` 逐格显示）。桌面 Tauri `minWidth=390`，390 在桌面小窗与浏览器预览均走通。
- **Agent Diff 逐块接受**：`DiffCard` 总块数大于一时渲染逐块复选框（默认全选，按 `editId` 记住取消，只有一块时不渲染），`agent-store.acceptEdit(hooks, selectedHunks?)` 过滤未知索引、空集不派发；`acceptEditInEditor(selectedHunks?)` 与 AgentPanel 接线。覆盖 15 条 `diff-card` + 2 条 `edit-undo` 集成测试。

### 0.13 第七批补齐（2026-11-26）：剩余项逐项落地

- **自动重开默认开启**：`DEFAULT_WORKSPACE_PREFS.autoReopenLastProject = true`；`sanitizePrefs` 对显式 boolean 保留、缺失/坏值回落 `true`。老存档默认开启，显式 `false` 仍关闭；设置页文案改为“默认开启”。
- **单 Bot 隔离内存**：`SandboxHandler` 用 `Vec<AtomicU64>` + `Vec<AtomicBool>` 记录每个 isolate 槽位的 `MemoryReport.heap_bytes` 与活性；`BotRuntimeView` 新增 `isolateMemoryBytes` / `isolateCount`（未运行或 fake 无执行器为 `null`，运行中未起 isolate 为 `0`）。`BotRegistry::isolate_usage()` 与 `runtime_view` 接到 `bot_runtime`、启动时 `bot.runtime` 事件、巡检 `runtime_for_summary` 三处。UI 的 Bot 卡与详情显示“隔离内存”；`formatBytes(0)` 显示 `0 B`，不再把真实的 0 当缺数据。
- **端口**：平台页从脱敏端点解析端口；显式端口优先，未写端口按 `https/wss -> 443`、其它 -> `80`，解析不了显示 `—`。没有新增后端字段，端口仍属于适配器端点。
- **`StudioProjectView` 聚合命令**：新增 `Command::StudioProject`，返回项目根 / 项目名 / 文件数 / 清单摘要 / `manifestError` / Bot 摘要 + 运行态；项目页首屏用它，失败回落到 store 的即时数据。`BotSummary` 不动。
- **`StudioProjectView.bots` 已消费**：项目页「Bot 登记」卡优先使用快照的 Bot 摘要 + 运行态，再用 `runStore.bots` / `runtimes` 覆盖实时状态；展示宿主 PID、隔离内存、isolate 数与队列深度。`studio-surfaces.test.tsx` 增至 7 条。
- **本地版本化发布**：新增 `Command::ReleasePublish` / `ReleaseList` / `ReleaseRollback`、`ReleaseView` 与 `crates/hbot-rpc/src/app/releases.rs`。目录在 `<data_dir>/releases/<project-key>/vN/`，`files/` + `release.json`；发布要求清单可解析、入口存在、至少一个 Bot、无运行中 Bot；制品排除 `bots.json` / `.env` / `*.db` / `*.log` / `*.pem` / `*.key` / 依赖目录，但在 `release.json` 记 `botsHash` / `botsCount` 供核对；回滚要求先停 Bot，重算 blake3 后才写回，不删除制品外文件。工坊发布面显示本地版本列表、发布与回滚按钮、Bot 登记条数与登记指纹前缀（`id` / `name` / `platform`，不含凭据）；ADR-0009 改为 Superseded，新增 ADR-0010。命令数 47 → **51**，生成物 67 → **71**。
- **仍没有来源**：网络延迟、凭据内容。单 Bot CPU 已由 isolate 线程采样补上，见 `BotRuntimeView.cpuPercent`；但它是**平均**占用，统计 isolate 线程自己的执行（含启动 / 模块求值 / onStart / 命令），不含宿主编译 / UI / DB。Agent 真机“发消息→流式→Diff”仍缺真实模型密钥，不能在本机完成真机验收。
- **验证**：`cargo test -p hbot-rpc --test releases` 8 条；`cargo test -p hbot-rpc --lib bot_fingerprint` 1 条；`cargo test -p hbot-code --test s1_isolate_lifecycle` 6 条（含 CPU 启动期与 heavy handler）；`cargo test -p hbot-rpc --test bot_runtime --test commands --test events --test debug_commands`；`cargo test --workspace --doc` 此前桌面令牌下全绿，本次 Agent 受限 shell 下 `hbot-core` 的 4 条 redact doctest 因 `CreateProcess` 拒绝访问未执行（环境限制，不是断言失败）；`cargo run -p xtask -- gen --check`（71 个文件 + 3 个 `hbot.d.ts` 一致）；web `check` 77 文件 / 915 用例、`vite build` 通过（入口 `index-y_BUIp3Z.js` 347.68 kB / gzip 111.87；`hub-pages-p5ElURAk.js` 47.05 / 13.11；`studio-pages-CM5aUTgY.js` 34.27 / 9.26；`code-workspace-Bbn0mOZv.js` 5.21 / 2.08）；workspace `cargo clippy --all-targets -- -D warnings` 通过；`cargo fmt --all` 已跑。
- **全量 tests 的正确环境**：本次 `cargo test --workspace --tests` 为 **2101 条 / 116 个测试二进制 / 2087 passed / 14 ignored / 0 failed**。豆包 Agent 的执行 shell 本身是受限令牌（`TokenHasRestrictions=1`），从它派生 `WRITE_RESTRICTED` 子令牌会失败；`probe()` 现在识别父令牌受限并 fail-closed，相关写隔离用例在受限 shell 里跳过或断言 fail-closed。不要再把 `0x20000005` 归因为 Windows Update 挂起重启。

---

## 1. 目标与完成定义

### 1.1 目标

用户打开 hbot，看到的是 **BotDeck 形态的唯一主界面**，并且原来的开发 UI 一个都不少：

- 顶部保留 BotDeck 的 **「启动 / 开发」** 切换；
- **启动**：启动台、Bot 实例、巡检告警、运行日志、平台接入、能力中心、角色库、设置、作业看板、设计文档；
- **开发**：Bot 工坊 / Studio。保留工坊总览、开发项目、模板库、角色库，以及 StudioProject 的蓝图、工作窗口、能力、编排、评测、发布、观测、工程等面；
- **代码编辑**：从工坊项目进入，只是代码编辑子工作区，提供文件树、Monaco、标签页、保存、搜索、问题、调试、设备、回放、试跑、Agent Diff；
- 右侧 Agent 栏、底部状态栏、命令面板、项目对话框在启动、工坊、代码编辑三处共用；
- 不再有第二个应用窗口、第二套活动栏、第二套侧栏、第二套 Agent 栏。

一句话：**BotDeck 做壳；开发模式还是工坊；IDE 只是工坊里的代码编辑，不是第二套开发界面。**

### 1.2 完成定义（DoD）

- [x] 只有一个顶层壳：`BotDeckShell`；没有 `RootApp` / `surface` 两套根组件。
- [x] 顶部只有「启动 / 开发」两个模式；**没有第三个顶层「IDE / 代码」模式**。
- [x] 开发模式默认进入 Bot 工坊；工坊总览、开发项目、StudioProject 各面都在，模板库可从 11 个模板创建真实项目，角色库可填入 Agent 草稿或写回 `hbot.json` 人设（6 项）。
- [x] 代码编辑器是从工坊项目进入的子工作区；返回项目后，工坊项目和原工作面还在。
- [x] 只有一个侧栏容器：启动导航、工坊导航、代码导航在同一容器里切换，不另开活动栏。
- [x] 只有一个顶栏、一个状态栏、一个 Agent 栏、一个命令面板、一个项目对话框。
- [x] 代码编辑器不再渲染自己的 `ActivityBar` / 独立 `AgentPanel` / 独立 `StatusBar` / 独立 `CommandPalette`。
- [x] 代码编辑功能矩阵全部通过：文件树、标签、保存、搜索、问题、调试、设备、回放、试跑、会话恢复已真机逐项点击；Agent Diff / 审批由 `diff-card.test.tsx` 11 条与 `approval-card` 用例覆盖，真实模型发送需配置 `agent.json`，不属于界面缺口。
- [x] 每个按钮要么映射到真实命令，要么明确禁用并写出缺什么；没有假按钮、假曲线、假发布。
- [x] 生产运行时进程树里没有 `node.exe` / Electron；没有 Node sidecar（子进程树只有 `msedgewebview2.exe` / `conhost.exe`）。
- [x] 同一份 `apps/web` 工程、同一份 `package.json`、同一份锁文件、同一套 Vite 配置。
- [x] 所有 IPC 只走 `lib/ipc.ts` 的 `dispatch`；界面代码里没有 `fetch` / `WebSocket`。
- [x] 所有新增 DTO 从 `crates/hbot-contract/src/dto` 生成到 `apps/web/src/generated`；没有手写副本（`cargo run -p xtask -- gen --check` 通过，67 个文件）。
- [x] `pnpm --dir apps/web run check`、`cargo xtask gen --check`、`cargo test -p hbot-rpc`、`cargo clippy -p hbot-rpc -- -D warnings` 全绿（本机无 `pnpm`，用等价的 `tsc --noEmit` + IPC no-any + `vitest run` **915** 用例 + `vite build` 执行；Rust 侧已扩到 workspace clippy/tests，见 §0.9）。
- [x] Tauri 真机走通：启动台 → 开发工坊 → 打开项目 → 代码编辑器 → 编辑/保存 → 运行 → 返回启动台；Agent Diff 的真实模型发送待配置密钥。
- [x] 1440×900、1024×768、960×720 三档截图通过；明暗两套主题都检查。`390×844` 在桌面 Tauri 小窗与浏览器预览均走通启动台 / 导航抽屉 / Agent 底浮层 / 巡检表格卡片；桌面 `tauri.conf.json` 的 `minWidth=390`。

---

## 2. 固定决策

| # | 决策 | 说明 |
|---|---|---|
| D1 | BotDeck 是唯一壳 | 默认进入启动台；不保留第二套应用壳 |
| D2 | 开发模式 = Bot 工坊 | 工坊总览、开发项目、模板库、角色库、StudioProject 各面全部保留；IDE 不替代开发 UI |
| D3 | IDE 是工坊里的代码编辑面 | 从项目进入，只做代码编辑；顶部模式仍是「开发」，不是第三个顶层模式 |
| D4 | 一个前端工程 | 全部代码进 `apps/web`；不建 `apps/hub`、不引第二套 Vite |
| D5 | 一个宿主 | Tauri 2 同进程；不引 Electron、不 spawn Node |
| D6 | 一套契约 | `crates/hbot-contract/src/dto` → `cargo xtask gen` → `apps/web/src/generated` |
| D7 | 一个 Agent 循环 | 用 `crates/hbot-agent/src/loop.rs`；BotDeck 的 `agent-runtime.mjs` 只作行为参考，不搬 |
| D8 | 一套状态边界 | `workspace` / `agent` / `run` 三个主 store；工坊与代码视图只放本地 UI 状态 |
| D9 | 一套视觉系统 | 保留 BotDeck 的观感，但颜色/字号/圆角落到 hbot 令牌；`styles/hub.css` 全部 scope 到 `[data-shell='botdeck']` |
| D10 | 不造假 | 后端没有的能力显示“未接入/只读/需要后端”，不做假动作、假数据、假发布 |
| D11 | 不在生产链路加依赖 | 新依赖先写 ADR；图表、图标优先用现有能力或内联 SVG |

---

## 3. 技术栈一致性检查表

这一节是验收项，不是建议。任何一条不过，视为“技术栈不一致”，直接退回。

### 3.1 构建与依赖

- 只在 `apps/web` 内新增代码；使用现有 `package.json`、`tsconfig`、`vite.config.ts`、`vitest`。
- 包管理只用 `pnpm`；不新增 `npm` / `yarn` 锁文件。
- 新增运行时依赖必须满足：现有依赖能替代的，不新增；确实需要的，先补 ADR 并说明 bundle 预算。
- 不引入 Tailwind、CSS-in-JS、组件库、图表库、图标库；BotDeck 的 `Sparkline` 这类小组件用内联 SVG/Canvas 重写。
- 不引入 TanStack Query；服务端状态继续走“store + 只读快照缓存”（现有 `lib/job-snapshot.ts` 是共享定时器唯一一份）。

### 3.2 IPC 与契约

- 所有读写只经 `apps/web/src/lib/ipc.ts` 的 `dispatch` / 事件订阅。
- 禁止在界面代码里出现 `fetch(`、`new WebSocket`、`axios`、`EventSource`。
- 禁止手写与 `apps/web/src/generated` 重复的类型；页面 props 只能用生成类型或本地视图类型。
- 新增 Command/Event 必须同批改：`dto/command.rs` / `dto/event.rs` / `dto/common/` / `dto/mod.rs` → `cargo xtask gen` → 生成物入库 → `apps/web` 消费点。
- 生成的 TS 文件不手改；`cargo xtask gen --check` 必须干净。

### 3.3 状态边界

- `workspaceStore`：项目根、文件、标签、布局、主题。
- `agentStore`：Agent 消息、Diff、审批。
- `runStore`：Bot 列表、当前 Bot、运行状态、日志。
- `studio-prefs`：工坊筛选、当前项目、当前工作面、代码编辑入口、上次位置；带版本号，坏存档回落默认。
- `run` / `studio` / `code` 三个视图都只“读”三个主 store；动作走 store 的公开方法或 `dispatch`；禁止直接 `setState` 改别的 store。
- 不把 BotDeck 的 `store.ts` 整体搬进来；它把 fetch、seed、UI 状态、业务动作混在一个文件里，搬进来就是第二套状态层。

### 3.4 Agent

- 只有一个 Agent 面板，挂在 BotDeck 壳的右侧；启动台、工坊、代码编辑面共用。
- 数据来自 `agentStore` 与 `agent.*` 事件。
- 不搬 BotDeck 的 `agent-runtime.mjs`、planner/operator/critic 三角色循环；hbot 只有一个 Agent 循环。
- 审批、Diff、取消、预算继续走 hbot 现有路径；工坊里的 Agent 和代码编辑面里的 Agent 是同一个面板，不是两个。

### 3.5 样式与交互

- 新样式只进 `apps/web/src/styles/hub.css`；在 `main.tsx` 或 `BotDeckShell` 里 import。
- BotDeck 壳根节点带 `data-shell="botdeck"`；所有 Hub/Shell 规则 scope 在 `[data-shell='botdeck']` 下，避免污染 IDE 组件。
- 颜色、间距、圆角、阴影只能引用令牌；组件里不写死 hex/px（需要新尺寸时加到 `lib/layout.ts` 或 `hub.css` 的令牌区）。
- 快捷键只从 `apps/web/src/lib/keybindings.ts` 取；不复制 BotDeck 组件里的 `Ctrl+K`。
- 布局宽度只从 `apps/web/src/lib/layout.ts` 取；BotDeck 侧栏、顶栏、内容最小宽度都加在那里。
- 文件命名 kebab-case；组件导出 PascalCase；hook 用 `use-*.ts`。
- 不用 `any`、`@ts-ignore`；需要时用 `unknown` + 收窄。
- 每个页面有 loading / empty / error 三态；错误进 ErrorBoundary，不白屏。

### 3.6 测试与闸门

- 组件测试用现有 vitest + jsdom + Testing Library；不新增测试 runner。
- 纯逻辑（映射、筛选、格式化、阈值）必须有 `.test.ts`；页面渲染至少有 1 条 jsdom 用例。
- Rust 侧新增读模型必须有 DTO 往返、字段缺省、无密钥泄漏测试。
- 桌面端必须用 Tauri 壳做一次真实 IPC 走查；不能只靠 `ipc-mock`。
- 首屏预算以 `pnpm --dir apps/web run build` 实测为准；Studio 等大页面必须 lazy。

---

## 4. BotDeck 源清单与目标落点

### 4.1 页面

| BotDeck 源 | hbot 目标 | 处理方式 |
|---|---|---|
| `src/pages/Overview.tsx` | `apps/web/src/features/hub/pages/overview-page.tsx` | 保留四张统计卡、集群卡片；消息曲线参考本身是示意，hbot 不画假数据；平台分布无消息计数来源，暂不画 |
| `src/pages/Bots.tsx` | `.../pages/bots-page.tsx` | Bot 卡片网格；启停/重启动作接 `runStore` |
| `src/pages/BotDetail.tsx` | `.../pages/bot-detail-page.tsx` | 能力/会话/作业/等待/日志页签；配置映射 `hbot.json` |
| `src/pages/Inspection.tsx` | `.../pages/inspection-page.tsx` | 首版只读巡检快照；恢复/告警按后端能力开 |
| `src/pages/Logs.tsx` | `.../pages/logs-page.tsx` | 复用 `logs_tail` + `run.log`；筛选逻辑抽纯函数 |
| `src/pages/Platforms.tsx` | `.../pages/platforms-page.tsx` | 平台目录 + 接入状态；未实现平台禁用 |
| `src/pages/Extensions.tsx` | `.../pages/extensions-page.tsx` | 映射 hbot 能力/manifest；不做插件市场 |
| `src/pages/Roles.tsx` | `.../pages/roles-page.tsx` | 模板库；应用到 `hbot.json`，不建第二份 profile 库 |
| `src/pages/Settings.tsx` | `.../pages/settings-page.tsx` | 只显示真实可写项；密钥只显示存在性 |
| `src/pages/Studio.tsx` | `apps/web/src/features/studio/studio-home.tsx` | **保留工坊总览**：hero、统计卡、项目卡、模板库、角色库入口；不删除 |
| `src/pages/StudioProject.tsx` | `apps/web/src/features/studio/studio-project.tsx` | **保留 8 个工作面**；新增「代码」入口，进入代码编辑子工作区 |

### 4.2 壳、工坊与代码编辑组件

| 现有 / BotDeck 源 | hbot 目标 | 处理方式 |
|---|---|---|
| `src/App.tsx`（BotDeck） | `apps/web/src/app/botdeck-shell.tsx` | 新唯一壳；顶部/侧栏/内容/Agent/状态栏 |
| `src/components/Sidebar.tsx` | `apps/web/src/app/botdeck-sidebar.tsx` | 一个侧栏容器；启动导航 / 工坊导航 / 代码导航三态切换 |
| `src/components/Header.tsx` | `apps/web/src/app/botdeck-header.tsx` | 一个顶栏；启动页 / 工坊页 / 代码项目页三种标题 |
| `apps/web/src/app/App.tsx`（hbot IDE） | `apps/web/src/features/studio/code-workspace.tsx` | 只保留编辑器 + 底部面板；作为 StudioProject 的代码编辑子工作区，不是顶层壳 |
| `apps/web/src/app/activity-bar.tsx` | 删除或降级为 `features/studio/code-rail.tsx` | 功能并入代码导航；不再有独立 48px 活动栏 |
| `apps/web/src/app/status-bar.tsx` | `apps/web/src/app/botdeck-status-bar.tsx` | 由 BotDeck 壳统一渲染；旧 `status-bar.tsx` 已删除，代码工作区不再重复渲染 |
| `features/agent/agent-panel.tsx` | 保留并上提到壳 | 启动台 / 工坊 / 代码共用同一个 Agent 栏 |
| `features/command-palette/command-palette.tsx` | 保留并上提到壳 | 三处共用同一个命令面板 |
| `ProjectDialog` / `useCoreEvents` / `useGlobalKeybindings` | 上提到壳 | 只初始化一次，不因切视图重复挂载 |
| BotDeck `src/styles/tokens.css` 等 7 个 CSS | `apps/web/src/styles/hub.css` | 只搬视觉语言，不搬原始令牌；scope 到 `[data-shell='botdeck']` |

### 4.3 明确不搬

- `src/store.ts`（单体 store，含 `fetch` 与 seed）。
- `src/data.ts` / `src/studioData.ts` 的演示种子（只可作为测试 fixture）。
- `src/adaptersApi.ts` / `inspectionApi.ts` / `studioApi.ts`（HTTP 客户端）。
- `server/`、`runtime/`、`packages/cli/`、`node_modules/`、`dist/`。
- `server/agent-runtime.mjs`、`server/studio-api.mjs`、`server/code-runner.mjs`。
- `botdeck-standalone.html`。

---

## 5. 后端缺口与读模型

hbot 的 Rust 核心是完整的，但 BotDeck 的“展示型 API”不是 1:1 都有。下面这些是 UI 上线前必须补的读模型；只补只读投影和必要命令，不重写业务。

| 读模型 | 为什么需要 | 数据来源 | 建议命令/事件 |
|---|---|---|---|
| `BotRuntimeView` | BotDeck 卡片要 PID、端口、延迟、uptime、消息数、成功率、重启/崩溃、CPU/内存；`BotSummary` 只有 5 个字段 | `hbot-bot` supervisor 的运行快照 + `hbot-store` 计数 | `bot_runtime` + `bot.runtime` 事件 |
| `AdapterView` | 平台接入页要显示每个 bot 的适配器连接状态 | `BotAdapter::health()`（OneBot / QQ / local 真实字段） | `adapter_list`；已落地端点 / 连接数 / 最近活动 / 连接耗时 / 协议心跳 RTT。凭据内容仍不进读模型 |
| `InspectionSnapshot` | 巡检页要心跳、错误率、恢复状态、告警 | `bot.status` + `run.log` + store 聚合 | `inspection_snapshot`；首版只读 |
| `BotProfileView` | Bot 详情要显示 persona/model/capability/safety/connection | `hbot.json` + manifest + keyring 存在性 | `bot_profile_get`；写入只开非密钥字段 |
| `SettingsView` | 设置页要显示模型、沙箱、白名单、agent.json 路径等 | 现有 settings + keyring 存在性 | 复用现有 `settings_get`；补 `settings_set`（非密钥） |
| `LogView` | 日志页要按 Bot/级别/关键词过滤 | `logs_tail` + `run.log` | 复用，不改 wire；前端做视图映射 |
| `StudioProjectView` | 工坊页需要项目、版本、渠道、知识、工具、评估、发布 | 项目 + manifest + bots + health 已有真实来源 | `studio_project` 聚合命令首屏一次读回；发布走本地版本命令，不做渠道 |

### 5.1 BotRuntimeView 最小字段

```text
botId, name, platform, status
pid?, port?, latencyMs?, uptimeSec?
messages?, successRate?, restarts, crashes
cpuPercent?, memBytes?
desiredRunning?, autoStart?, role?, description?, tags?
profile?, manifest?
```

- `?` 表示“核心暂时没有就省略”，UI 显示 `—`，不显示 0。
- 宿主进程 CPU / 内存由 `host_process` 提供（同进程，不是单 Bot 归属）；Bot 级 CPU 由 `BotRuntimeView.cpuPercent` 提供，口径是各 isolate 线程从启动到当前累计 CPU / 运行时长，UI 标为“平均 CPU”。
- 端口与网络延迟仍没有核心来源，不显示 0。
- `bot_list` 保持现有语义不变；`BotRuntimeView` 是新读模型，不往 `BotSummary` 塞展示字段。
- 采样周期默认 5s；不落库，除非后续要做历史趋势。

### 5.2 契约改动位置

- `crates/hbot-contract/src/dto/common/`：`runtime.rs` 新增 `BotRuntimeView` / `HostProcessView`；`bot.rs` 新增 `AdapterView` / `BotProfileView`；`settings.rs` 新增 `InspectionSnapshot` / `HostSettingsView/Patch`。
- `crates/hbot-contract/src/dto/command.rs`：新增 `BotRuntime`、`AdapterList`、`InspectionSnapshot`、`InspectionAlertSet`、`BotProfile`、`BotPersonaSet`、`HostProcess`；`ProjectCreate` 增加可选 `template`。
- `crates/hbot-contract/src/dto/event.rs`：新增 `bot.runtime`；`adapter.status` / `inspection.alert` 未做，不假装有事件。
- `crates/hbot-contract/src/dto/mod.rs`：更新导出/计数表（51 条）。
- `crates/hbot-rpc/src/dispatch.rs`：加路由。
- `crates/hbot-rpc/src/app/handlers/`：`BotRuntime` 在 `bots.rs`；`AdapterList` / `InspectionSnapshot` 在 `commands/inspection.rs` 与 `bots.rs`；`BotProfile` / `BotPersonaSet` 在 `bots.rs`；`HostProcess` 在 `app/metrics.rs`。
- `crates/hbot-code/src/manifest.rs`：`Persona`、`TEMPLATE_IDS`、`scaffold_template`。
- `crates/hbot-rpc/tests/commands.rs`：DTO 往返 + 缺省字段 + 命令键集/数量。
- `crates/hbot-rpc/tests/event_shape_dts.rs`：事件形状与 d.ts 不漂移。
- 跑 `cargo run -p xtask -- gen`；生成物进 `apps/web/src/generated`（67 个文件）。

### 5.3 明确不在本轮造假的字段

- BotDeck 的“24 小时消息吞吐曲线”：hbot 没有历史聚合就先显示“自本次启动”的实时计数，不伪造 24h 曲线。
- BotDeck 的“健康成功率 98.6%”：没有样本就显示 `—`，不拿 seed 数据。
- BotDeck 的“发布/回滚/评估”：发布已落成本地版本化（ADR-0010），评估复用回放/夹具；不显示远端渠道假按钮。
- 平台目录里 hbot 没实现的平台：卡片可见，但启动/接入按钮禁用并标注。

---

## 6. 单壳架构

### 6.1 唯一根：BotDeckShell

```text
apps/web/src/main.tsx
  -> apps/web/src/app/botdeck-shell.tsx     (new，唯一根)
       -> app/botdeck-sidebar.tsx           (启动 / 工坊 / 代码 三态侧栏)
       -> app/botdeck-header.tsx            (启动 / 工坊 / 代码 三态顶栏)
       -> features/hub/pages/*              (启动台页面)
       -> features/studio/studio-home.tsx   (Bot 工坊总览)
       -> features/studio/studio-project.tsx(工坊项目 + 8 个工作面)
       -> features/studio/code-workspace.tsx(代码编辑子工作区)
       -> features/agent/agent-panel.tsx    (唯一 Agent 栏)
       -> app/status-bar.tsx                (唯一状态栏)
       -> features/command-palette/*        (唯一命令面板)
```

- 没有 `RootApp`、没有 `surface` 切换、没有第二套应用壳。
- `main.tsx` 只挂载 `BotDeckShell`；`App.tsx` 不再作为顶层入口。
- `BotDeckShell` 负责：主题、窗口 resize、`useCoreEvents`、`useGlobalKeybindings`、会话持久化、调试/设备/试跑 Bot 注入、命令面板、项目对话框。
- 启动台、工坊、代码编辑面都在同一个 `BotDeckShell` 内渲染；右侧 Agent 栏和底部状态栏永远只有一份。

### 6.2 侧栏：一个容器，三态切换

```text
BotDeck 侧栏
  启动：
    启动与运行：启动台 / Bot 实例 / 巡检告警 / 运行日志
    接入与配置：平台接入 / 能力中心 / 角色库 / 设置
    工作台：作业看板 / 设计文档
  开发（工坊）：
    工坊总览 / 模板库 / 角色库
    开发项目：hbot-master / faq-desk / order-lookup
    新建 Bot 项目
  代码（工坊项目的子工作区）：
    返回项目
    文件 / 搜索 / 问题 / 调试 / 设备 / 回放 / 试跑
    当前项目文件树
```

- 同一个侧栏容器，不另开活动栏。
- 顶部模式只有「启动 / 开发」；代码视图仍属于「开发」，顶栏的「开发」保持选中，不能出现第三个顶层模式。
- 进入代码视图后，侧栏换成文件树 + 开发工具；点「返回项目」回到当前工坊项目，工坊的步骤、工作面、Agent 上下文都还在。
- 代码视图点「文件」时，侧栏下半部分渲染 `ExplorerView`；点「搜索」「问题」「调试」「设备」「回放」「试跑」时，打开对应底部页签或浮层。
- IDE 原 `ActivityBar` 不再渲染；它的功能由代码侧栏承担。
- 侧栏宽度加到 `lib/layout.ts`：`BOTDECK_SIDEBAR_WIDTH` / `BOTDECK_SIDEBAR_MIN` / `BOTDECK_SIDEBAR_MAX`；不在组件写死。

### 6.3 顶栏：一个容器，三态标题

- 启动：页面标题 + 副标题 + 搜索 / Agent 开关 / 接入 Bot。
- 工坊：Bot 工坊 + 开发项目数 / 可发布数 + 搜索 / Agent 开关 / 新建 Bot。
- 代码：项目名 + “开发 / 代码编辑器” + 返回项目 / 保存 / 运行 Bot。
- 顶栏高度加到 `lib/layout.ts`：`BOTDECK_HEADER_HEIGHT`；不写死 px。
- 主题切换、Agent 开关放到顶栏右侧，不再保留活动栏底部那个重复按钮。

### 6.4 主区：启动台、工坊、代码编辑

```text
BotDeckShell
  Sidebar (启动 / 工坊 / 代码)
  Main
    Header
    HubPage | StudioHome | StudioProject | CodeWorkspace
    StatusBar
  AgentPanel (right)
```

- 启动台页面直接渲染在主区。
- 工坊总览、工坊项目、8 个工作面继续按 BotDeck Studio 的结构渲染；不在代码视图里替换掉。
- `CodeWorkspace` 只渲染：
  - `EditorArea`（Monaco、标签、面包屑、编辑器工具条）
  - 底部面板（日志 / 问题 / 搜索 / 调试 / 试跑 / 设备 / 回放）
  - 必要的分隔条
- `CodeWorkspace` 不再渲染：`ActivityBar`、独立侧栏、独立 Agent 栏、独立 StatusBar、独立 CommandPalette、独立 ProjectDialog。
- 代码工作区仍用现有 `workspaceStore`、`runStore`、`debugStore`、`deviceStore`、`tryRunStore`；不改编辑器内部。
- 启动台、工坊、代码编辑面共享 `projectRoot`、`botId`、`theme`、`agentWidth`；切换视图不丢状态。

### 6.5 状态与路由

- `hub-prefs.view`：`run | studio | project | code`；`project` 是工坊项目页，`code` 是 `project` 的代码子视图，必须有 `studioProjectId`。
- 顶部模式由 `view` 派生：`run` → 启动；`studio` / `project` / `code` → 开发。没有第三个顶层模式。
- `studio-prefs` 保留 `studioProjectId`、`studioSurface`、工坊筛选、代码入口、上次位置。
- 代码视图回到工坊时，保留 `workspaceStore` 的标签/文件/未保存缓冲区；不重置。
- 从启动台进入工坊时，如果还没有项目，工坊显示空状态和“从模板创建”；不自动创建。
- 进入代码视图时，如果还没有项目，先回到工坊选择项目；不凭空打开编辑器。

### 6.6 代码编辑生命周期

- `CodeWorkspace` 首次进入 `code` 时 lazy 加载。
- 桌面端：首次挂载后保持挂载，切到工坊或启动台时用 `hidden` 隐藏，避免 Monaco 重建、撤销栈丢失。
- 移动端/窄窗口：允许卸载，依赖 `session-persistence` 恢复标签与未保存缓冲区。
- 切到代码：焦点落到编辑器或文件树；切回工坊/启动台：焦点回到侧栏当前项。
- `hidden` 期间设置 `aria-hidden`，并确保 `inert` 或焦点陷阱不把焦点留在隐藏编辑器里。
- 退出应用、刷新、项目切换仍走现有 `session-persistence`；不为代码视图再写一套。

### 6.7 布局

- 新增 `BOTDECK_LAYOUT` 常量与 `resolveBotDeckLayout(layout, viewportWidth)`：
  - 侧栏 232–320，默认 260；
  - 顶栏 64；
  - Agent 320–560，默认 380；
  - 内容最小宽度：启动台 / 工坊 480，代码编辑 320（Monaco 下限）；
  - 视口不足时先压 Agent，再折叠 Agent；不把编辑器压到 320 以下。
- 现有 `resolveLayout()` 与 `ACTIVITY_BAR_WIDTH` 只服务于旧 IDE 壳；单壳改造后不再用活动栏宽度参与计算。
- `status-bar` 高度继续用 `STATUS_BAR_HEIGHT`；三态共用。

### 6.8 样式策略

- `main.tsx` 保留现有 `theme.css` / `app.css` / `mino.css`；新增 `styles/hub.css`。
- `hub.css` 第一行注释写明：只允许 `[data-shell='botdeck']` 作用域；IDE 组件内部样式不在这里改。
- BotDeck 壳的侧栏、内容、蓝色主色都用 `--botdeck-*` 变量；值从 hbot 令牌派生，不复制 `#0f172a` 等硬编码到组件。
- 暗色模式：`html[data-theme='dark'] [data-shell='botdeck']` 一套对应变量；不新建第二套主题切换逻辑。
- 代码编辑的 Monaco 主题仍走现有 `hbot-light` / `hbot-dark`；切换由壳统一触发。
- 图表/Sparkline：内联 SVG 或 Canvas，不新增图表库。

### 6.9 静态预览

- 预览文件：`docs/previews/botdeck-single-shell.html`
- `?view=studio` 看 Bot 工坊，`?view=project` 看工坊项目页，`?view=code` 看代码编辑面，`?view=hub` 看启动台。
- 只用于确认布局与视觉，不接后端、不代表最终像素；正式实现必须按第 3 节的契约和闸门走。

---

## 7. 分阶段任务

### P-1 工程前置

- 把 `E:\GitHub\我的项目\hbot-master` 接回 `https://github.com/haijiawe/hbot.git` 的 `master`（当前目录没有 `.git`）。
- 确认工作树干净后再动 UI；否则先提交/备份。
- 记录当前基线：`pnpm --dir apps/web run check`、`cargo xtask gen --check`、`cargo test -p hbot-rpc` 的退出码与数量。

### P0 单壳骨架、工坊保留、代码面剥离

| ID | 任务 | 产出 | 验收 |
|---|---|---|---|
| P0-01 | 冻结 BotDeck 视觉基线 | 启动台 + 工坊 + 项目页 + 代码页截图；组件清单；`docs/plans/2026-11-25-botdeck-ui-inventory.md` | 每页有 `before` 截图与数据依赖表 |
| P0-02 | 建契约矩阵 | `docs/plans/2026-11-25-botdeck-contract-matrix.md`：BotDeck 字段 → hbot 命令/事件 → 缺口 | 每个页面字段都有来源或标“缺” |
| P0-03 | 建 `BotDeckShell` | `app/botdeck-shell.tsx`、`app/botdeck-sidebar.tsx`、`app/botdeck-header.tsx` | `main.tsx` 只挂 `BotDeckShell`；没有 RootApp/surface |
| P0-04 | 保留工坊 | `features/studio/studio-home.tsx`、`studio-project.tsx` 骨架 | 工坊总览、开发项目、模板库、角色库、项目页面可达 |
| P0-05 | 抽出 `CodeWorkspace` | `features/studio/code-workspace.tsx`；`App.tsx` 降级/改名 | 只保留编辑器 + 底部面板；无活动栏/独立 Agent/独立状态栏 |
| P0-06 | 共享壳组件上提 | `status-bar` / `agent-panel` / `command-palette` / `project-dialog` 挂到壳 | 只初始化一次；启动/工坊/代码不重复挂载 |
| P0-07 | 建 `BotRuntimeView` 契约 | DTO + `bot_runtime` + `bot.runtime` + gen | Rust 测试；生成物入库；`BotSummary` 不变 |
| P0-08 | 建 `hub-api` 与 mock | `hub-api.ts`、`ipc-mock` 新命令桩 | 启动台首屏不报错；mock 只用于浏览器 dev |

**P0 出口**：只有一个 `BotDeckShell`；启动台、工坊、代码编辑面在同一个窗口切换；工坊 UI 没有被代码编辑面替代；`pnpm check` 与 `cargo xtask gen --check` 绿。

### P1 运行面 + 工坊首页 + 代码功能矩阵

| ID | 任务 | 产出 | 验收 |
|---|---|---|---|
| P1-01 | 接 `BotRuntimeView` 到 `runStore` + 宿主指标 | `run-store` 读取/合并 runtime；5s 刷新或事件；`host_process` 显示宿主 PID/CPU/内存/运行时长 | 已接入：Bot 卡显示 uptime / 队列 / outbox；启动台顶部显示宿主进程；端口从端点解析，网络延迟仍无来源，显示 `—` |

| P1-02 | Overview 页 | 四张统计卡 + 集群卡片；平台分布无消息计数来源时不画假数据 | 数据全来自真实 Bot；无 seed；空项目有下一步 |
| P1-03 | Bots 页 + BotDetail | Bot 卡片 + 能力/会话/作业/等待/日志页签 | 已接入：详情卡 + 五个页签（作业/等待共用 `JobsBoardView`）；动作走 `runStore`；无假按钮 |
| P1-04 | Logs 页 | 级别/关键词过滤 + 实时尾部 | 已接入：`RunLog` 的级别开关 + 关键词 + 跟随最新，与底部日志同源 |
| P1-05 | 工坊首页 | hero、统计卡、开发项目卡、模板库入口 | 与 BotDeck 基线一致；项目卡能进入工坊项目/代码编辑 |
| P1-06 | 代码功能矩阵 | 见附录 A | 文件、标签、保存、搜索、问题、调试、设备、回放、试跑、Agent Diff 全部通过 |
| P1-07 | 共享状态检查 | 切 启动/工坊/代码 不丢项目、Bot、标签、未保存缓冲区 | 端到端手动 + jsdom 状态测试 |

**P1 出口**：打开真实项目能看到 Bot，启动、停止、重启、试跑、日志都可用；工坊首页和代码编辑面都在；切视图不丢状态。

### P2 配置面

| ID | 任务 | 产出 | 验收 |
|---|---|---|---|
| P2-01 | Platforms 页 + `AdapterView` | 平台目录、连接状态、适配器健康度 | 已接 `adapter_list`；未实现平台仍禁用并标注；心跳/凭据不伪造 |
| P2-02 | Extensions 页 | 能力/manifest 展示；声明 ≠ 装配 ≠ 授权 | 三层标签清楚；不出现插件市场假入口 |
| P2-03 | Roles 页 | 角色模板库 + 应用到 `hbot.json` | 已落地：角色可填 Agent 草稿，也可带 `baseHash` 写回 `persona`；不建第二份 profile 库 |
| P2-04 | Settings 页 | 模型/沙箱/白名单/agent.json 路径；密钥存在性 | 密钥不回显；只读项明确写“只读”；写入走命令 |
| P2-05 | 设置写入 | `settings_set`（非密钥） | 写入前校验；失败可见；不写 UI 自己的配置库 |

**P2 出口**：配置页没有假开关；每个可写项真的写进 hbot 配置；每个只读项说明原因。

### P3 巡检面

| ID | 任务 | 产出 | 验收 |
|---|---|---|---|
| P3-01 | `InspectionSnapshot` 读模型 | 心跳、错误率、恢复状态、告警聚合 | 从真实 `bot.status`/`run.log` 聚合；缺数据不补 0 |
| P3-02 | Inspection 页只读版 | 巡检卡片、趋势、Bot 清单 | 首版只读；不显示可点击的“恢复”假按钮 |
| P3-03 | 恢复/告警（条件项） | `inspection_alert_set` + `inspection_alert_states` | 已落地：确认/静默持久化、跨重启、新 error 重开；自动恢复仍不做 |

**P3 出口**：巡检页能回答“现在哪个 Bot 抖动/错误率高”，但不假装有持久化告警和自动恢复。

### P4 工坊完整面

| ID | 任务 | 产出 | 验收 |
|---|---|---|---|
| P4-01 | StudioProject 8 个面 | 蓝图、工作窗口、能力、编排、评测、发布、观测、工程 | 工坊原来的开发 UI 全部可达；一个都不能丢 |
| P4-02 | 代码入口 | 项目页/项目卡进入 `CodeWorkspace`；返回项目保留状态 | 代码编辑不是第三顶层模式；顶栏「开发」保持选中 |
| P4-03 | 工坊数据桥接 | 项目、文件、Runner、回放、Agent 记录 | 项目来自 workspace；不是 seed；不搬 Node `studioApi` |
| P4-04 | 发布域（条件项） | 新 Rust 域或明确不做 | 已落地本地版本化发布（ADR-0010）；远端仍不做 |

**P4 出口**：工坊的 8 个面全部可达，代码编辑面是其中的代码子工作区；发布流水线要么真做，要么明确标未接入。

### P5 全端与验收

| ID | 任务 | 产出 | 验收 |
|---|---|---|---|
| P5-01 | 响应式 | 侧栏抽屉、Agent 底部抽屉、表格转卡片 | 390×844 能启动台/工坊导航、看 Bot、发 Agent；编辑器不强行塞进手机 |
| P5-02 | 视觉对比 | 1440/1024/390 截图；明暗两套 | 与 BotDeck 启动台、工坊、项目页逐页对比；差异有理由 |
| P5-03 | 性能 | 工坊/代码页懒加载；首屏预算实测 | `vite build` 数字记录；无超大首屏 chunk |
| P5-04 | Tauri E2E | 真壳走查脚本/记录 | 启动台→工坊→项目→代码→编辑/保存→运行→返回项目→启动台 |
| P5-05 | 闸门 | 六道闸门 + web check | 全绿；生成物入库；无 Node 子进程 |

---

## 8. 附录 A：代码编辑面功能矩阵

剥离壳之后，下列能力必须逐项验证；任何一项坏掉，视为单壳改造失败。

| 能力 | 现有落点 | 验收方式 |
|---|---|---|
| 文件树 / 打开项目 | `features/explorer/explorer-view.tsx` | 从工坊项目进入代码；文件树在代码侧栏「文件」出现 |
| 编辑器 / 标签 / 面包屑 | `features/editor/editor-area.tsx` | 打开多文件、切标签、脏标记、保存、全部保存 |
| 快速打开 / 全局搜索 | `features/search/*`、`lib/keybindings.ts` | Ctrl+P / Ctrl+Shift+F 生效；结果能跳文件 |
| 问题面板 | `features/problems/*`、底部面板 | 诊断行可跳转；Fix / Ask Agent 仍可用 |
| 调试 | `features/debug/*`、底部面板 | 断点、步进、调用栈、变量；真机 Tauri 走查 |
| 设备 | `features/device/*`、底部面板 | 设备状态、授权、截图；错误进状态栏 |
| 回放 | `features/replay/*`、底部面板 | 历史回放、夹具运行、差异报告 |
| 试跑 | `features/tryrun/*`、底部面板 | 注入消息、看到回复、Bot 切换 |
| Agent / Diff / 审批 | `features/agent/*`、`stores/agent-store.ts` | 发消息、流式、Diff 逐块接受/拒绝、审批 |
| 会话恢复 | `lib/session-persistence.ts` | 关掉重开恢复标签、布局、未保存缓冲区 |
| 主题 | `lib/theme.ts`、Monaco 主题 | 浅/深/跟随系统；启动台/工坊/代码同步 |
| 快捷键 | `lib/keybindings.ts` | 不在输入框里误触启停；三视图都可用 |

### 8.1 工坊保留清单

上线前逐项确认，不能因为代码编辑面把工坊删了：

- 工坊总览：hero、统计卡、开发项目卡、模板库、角色库入口。
- 开发项目：项目列表、状态、校验进度、项目切换。
- StudioProject：蓝图、工作窗口、能力、编排、评测、发布、观测、工程。
- 角色库 / 模板库：入口、列表、应用动作。
- 工坊空状态：没有项目时显示“从模板创建”，不是白屏。

---

## 9. 不做什么

- 不保留两个界面、两个应用壳、两个活动栏、两个侧栏、两个 Agent 栏、两个状态栏。
- **不把开发模式替换成 IDE；不删除工坊总览、开发项目、模板库、角色库、StudioProject 的 8 个面。**
- **不把代码编辑器做成第三个顶层模式；顶部永远只有「启动 / 开发」。**
- 不把 BotDeck 的 `server/`、`agent-runtime.mjs`、`studio-api.mjs`、`code-runner.mjs` 搬进 hbot。
- 不跑 Node 运行时、不做 Node sidecar、不做 iframe 双壳。
- 不新增第二个 Agent 循环、第二个 DTO 枚举、第二个前端工程、第二个主题系统。
- 不把 BotDeck 的 `store.ts` / `data.ts` / seed 数据整体搬入。
- 不再做“项目库 + Bots + 设置”三页精简版。
- 不为了让页面看起来完整而造假数据、假曲线、假发布、假恢复。
- 不把改名当成迁移。

---

## 10. 风险与处理

| 风险 | 影响 | 处理 |
|---|---|---|
| 代码面把工坊替代掉 | 原开发 UI 消失，用户不认 | 开发默认进工坊；代码面只能从项目进入；P0-04/P4-01 专门验收工坊保留 |
| 代码面剥离壳时把编辑器/调试弄坏 | 代码编辑不可用 | P0-05 先做 `CodeWorkspace` 提取 + 功能矩阵，再改工坊页面 |
| Monaco 重建导致撤销栈丢失 | 切工坊/启动台再回代码，用户改动丢 | 桌面端首次挂载后保持挂载，切走时 `hidden`；移动端依赖会话恢复 |
| 两套导航重复 | 用户不知道从哪进 | 启动管 Bot，工坊管开发，代码管编辑；同一件事只留一个入口 |
| 布局宽度算错 | 编辑区被压到 320 以下 | `resolveBotDeckLayout` 统一钳制；960×600 验收 |
| 两个 Agent / 两个状态栏 | “不要两个界面”失败 | 壳层只挂一次；代码工作区内部删除重复渲染 |
| BotDeck CSS 污染代码编辑 | 外观回归 | `hub.css` 全部 scope 到 `[data-shell='botdeck']` |
| 读模型缺口比预期大 | P1 卡住 | P0 先出契约矩阵；缺口按页面排序，先做 Overview/Bots/Logs |
| Studio 只有本地发布 | 不能一键上线 | 首版明确“本地版本 + 回滚”；远端发布另开 ADR，不硬造 |
| 没有 `.git` | 进度无法提交 | P-1 先接回 `origin/master` |

---

## 11. 评审时需要确认的默认假设

以下是本计划的默认选择；不改就按此执行：

1. **开发模式的主界面是 Bot 工坊**；代码编辑器是工坊项目里的子工作区，不是一级开发工作区。
2. **顶部只有「启动 / 开发」两个模式**；代码视图属于开发，顶栏「开发」保持选中，没有第三个顶层「IDE」。
3. **从项目进入代码编辑**：工坊项目页/项目卡提供「代码」入口；没有项目时先选项目，不凭空打开编辑器。
4. **工坊 8 个面保留**：蓝图、工作窗口、能力、编排、评测、发布、观测、工程，一个都不能少。
5. **Studio 首版走桥接**：项目 + Agent + 回放，不新建发布域。
6. **Inspection 首版只读**：先做快照；恢复/告警持久化等后端能力。
7. **平台只列已实现 + 未实现标记**：不为了凑 BotDeck 的 8 个平台而造适配器。
8. **移动端先做启动台/工坊浏览 + Agent**：不在手机上强塞 Monaco 编辑器。
9. **BotRuntimeView 5s 采样、24h 内存环形**：不落库；以后要做历史趋势再升。

---

## 12. 交付物清单

- `docs/12-hub-ui-migration.md`（本文件）
- `docs/previews/botdeck-single-shell.html`（启动台 / 工坊 / 代码编辑三态静态预览）
- `docs/plans/2026-11-25-botdeck-ui-inventory.md`（P0-01）
- `docs/plans/2026-11-25-botdeck-contract-matrix.md`（P0-02）
- `apps/web/src/app/botdeck-shell.tsx`、`botdeck-sidebar.tsx`、`botdeck-header.tsx`
- `apps/web/src/features/hub/`
- `apps/web/src/features/studio/studio-home.tsx`、`studio-project.tsx`、`code-workspace.tsx`
- `apps/web/src/styles/hub.css`
- `crates/hbot-rpc` 新增读模型与命令
- 测试：`apps/web` 页面/纯函数用例、`crates/hbot-rpc` DTO/命令用例
- 截图：1440/1024/390，明暗两套
- Tauri 真机走查记录

---

## 13. 参考

- [AGENTS.md](../AGENTS.md)：硬规则、目录、坑
- [03-directory.md](03-directory.md)：改 X 去哪
- [06-ide.md](06-ide.md)：IDE 布局与现有前端边界
- [08-multi-host.md](08-multi-host.md)：桌面/无头/手机三宿主
- [11-ui-language-bot-workbench.md](11-ui-language-bot-workbench.md)：现有 UI 语言与不可借用项
- [05-quality-gates.md](05-quality-gates.md)：闸门与预算

