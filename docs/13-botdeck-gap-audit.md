# 13 BotDeck 单壳迁移缺口审计（2026-11-26）

> 目的：纠正“P0 已落地”被读成“迁移已做完”的误读。本文只审计
> [`docs/12-hub-ui-migration.md`](12-hub-ui-migration.md) 的 BotDeck 单壳迁移，
> 不把 hbot 核心的其他未决项混进这个数字。
> **功能 1:1 对齐另见 [`docs/15-botdeck-parity-audit.md`](15-botdeck-parity-audit.md)**；本文的“闭环”是迁移任务口径。

## 结论

- **单壳骨架已完成**：唯一根 `BotDeckShell`、四视图 `hub / studio / project / code`、
  三态侧栏、共用顶栏 / 状态栏 / Agent 栏 / 命令面板 / 项目对话框。
- **迁移任务已收口，功能对齐未收口**。按 `docs/12` 的 P0–P5 共 32 个任务计：
  **32 个完整闭环，0 按口径不适用，0 半成品，0 未开工**；这是任务口径，不是与 BotDeck 的功能 1:1。
  （2026-11-26 第六批：适配器端点/连接数/最近活动/连接耗时/协议心跳 RTT、宿主 PID、启动自动重开、删除旧 IDE 壳、390 抽屉 + Agent 底浮层 + 表格转卡片、Agent Diff 逐块接受；此前第五批补 P1-06 真机矩阵、P5-02 截图、P5-04 Tauri E2E、P5-05 无 Node 子进程记录并修掉 Tauri 事件 payload 解包）。
- 用户可见面：启动模式 10 页里 **巡检已接真实快照 + 告警确认/静默、角色库可填 Agent / 可写回人设、设置已接模型/沙箱、平台页已接适配器连接状态、启动台有宿主进程指标**；
  平台已有适配器端点 / 端口 / 连接数 / 最近活动 / 启动握手耗时 / 协议心跳 RTT；开发 8 个 surface **都有真实来源，但多数是只读/派生**，不是参考项目那种可编辑 surface；模板 11 **可创建**、角色 6 **可写回**。
- 后端：`InspectionSnapshot` / `HostSettingsView` / `AdapterView` / `BotProfileView` / `HostProcessView` / `StudioProjectView` / `ReleaseView` / 插件与进程模式读模型 / Bot 试聊已落地（命令数 **75**、生成物 **101**）；发布走本地版本化（ADR-0010）+ `hbot.deploy/v1` 远端推送（token 只从 `HBOT_DEPLOY_TOKEN` 读）。
- 验收：DoD 16 项**全部勾选**；未启用 `node` 插件时，生产运行时子进程树只有 `msedgewebview2.exe` / `conhost.exe`，无 `node.exe`；显式 `node` 插件 + 项目 `.hbot/agent.json` 的 `pluginNode` 授权时，由 `CommandRunner` 拉起外部 `node`，宿主自身仍不链接 Node。
  web 全量 **79 文件 / 944 用例**、`vite build`、`fmt` / workspace `clippy` / `cargo test --workspace --tests` / `deps` 与 `gen --check` 已绿；
  完整 `cargo test --workspace --doc` 已在本机全绿（adapters 5、code 1、command 1、core 4、rpc 1、store 1，desktop 0）；此前 `os error 206` 未再复现。
- 本批实机验收：`examples/chat` 与临时 `botdeck-acceptance` 两个项目在 Tauri 2 真壳里走通启动台 → 工坊 → 项目 → 代码 → 编辑/保存 → 启动 Bot → 返回启动台；全局搜索命中的 `file.search` 事件终于能到 UI（此前被事件外层形状吞掉）。
- **2026-11-27 Agent 前端六缺口收口 + 真实桌面 UI 验收**：回合生命周期（`agent.turn`）/ 停止、工具卡历史、只写 API key、会话落盘与下拉恢复/删除、真实 Tauri 窗口全流程都已跑通。真机用 WebView2 CDP（Node 内置 WebSocket，脚本 `cdp.mjs`）驱动：慢速流式中点“停止”得到 `（本轮已取消）`；`创建文件` 走审批 → Diff → 接受，`agent-ui.txt` 落盘 `hello desktop ui`；设置页轮换 / 清除 / 恢复 `fake-ui-key` 后文件与状态一致，DOM 不回显 key；重启后自动打开项目并列出历史会话，恢复出消息与工具卡，删除后 JSON 文件消失。**验收中抓到一个真 bug**：`dispatchViaTauri` 没接 `agent_sessions` / `agent_session_load` / `agent_session_delete`，也没接 `studio_project` / `release_publish` / `release_list` / `release_rollback`，桌面端这 7 条命令返回 `undefined`，会话下拉一直显示“未落盘”；已补齐并加 `never` 兜底（漏一条命令编译期就红），`AgentPanel` 改为项目根变化时重读会话列表。
- **2026-11-27 P0 安全边界**：Windows 上 API key 迁到当前用户 DPAPI 的 `<data_dir>/agent.key`，旧 `agent.json` 明文启动时自动迁移；会话 JSON 整体 DPAPI 密封（文件头 `HBOT-SESSION-DPAPI-V1`），旧明文加载即重写。`HostSettingsView.apiKeyStorage` 明确区分 `missing/env/dpapi/file`，非 Windows 显示 `file` 并提示“无系统密钥保护”，不假装加密。真实 Tauri 重启后设置页显示 DPAPI、历史会话仍可恢复；证据见 `docs/HANDOFF.md` 同日段。
- **2026-11-27 P1 会话持久化**：`history_at` 与 `history` 对齐落盘，用户消息记发送时刻、助手回答记收尾时刻，旧文件按 `updated_at` 回填；取消收尾持久化 `last_turn_cancelled`，回放末尾补系统行「（本轮已取消）」且不进入模型上下文；`summaries` 先扫盘补登内存里没有的会话，跨 runtime 新建的会话也能出现在列表。同日 P1-4 又把 `record_tool` 改为异步合并写，并进一步把写线程改为在写盘前直接读共享会话状态：回合线程只更新工具卡、不再复制整份历史；回合边界仍同步写且先放锁再 flush（避免与后台快照互等）；回合结束停掉写线程，删除前先 flush。新增 3 个快照合并/顺序/删除测试，另加 `tool_writer_stops_after_turn_and_restarts_on_the_next_tool` 钉住写线程生命周期。P1 后在真实 Tauri 窗口复验：重启后逐条时间仍分开、取消系统行仍在、工具卡恢复、删除后 JSON 消失。会话列表上限已从 50 提到 200（`SESSION_LIST_LIMIT`）；本轮又补 `agent_sessions_page`（`updatedAt + sessionId` 稳定游标、limit 封顶 200）与 `agent_sessions_prune`（按条数/天数、`dryRun` 默认 true、busy 跳过）；`agent.json` 的 `maxSessions` / `maxSessionAgeDays` 是 opt-in 启动清理，不写不删。前端下拉已接 `agent_sessions_page`（“更多”按钮按 `updatedAt + sessionId` 游标追加，去重；`agent_sessions_prune` 映射已接，UI 清理入口待补）。
- 文档：P0-01 视觉基线、P0-02 契约矩阵、P0-08 `hub-api`、ADR-0008 单壳决策、ADR-0010 本地发布均已补；ADR-0009 标记为 Superseded（远端仍不做）。

## 1. 按计划任务的量化

| 阶段 | 任务数 | 完整闭环 | 按口径不适用 | 半成品 | 未开工 |
|---|---:|---:|---:|---:|---:|
| P0 单壳骨架 | 8 | 8 | 0 | 0 | 0 |
| P1 运行面 | 7 | 7 | 0 | 0 | 0 |
| P2 配置面 | 5 | 5 | 0 | 0 | 0 |
| P3 巡检面 | 3 | 3 | 0 | 0 | 0 |
| P4 工坊完整面 | 4 | 4 | 0 | 0 | 0 |
| P5 全端与验收 | 5 | 5 | 0 | 0 | 0 |
| **合计** | **32** | **32** | **0** | **0** | **0** |

口径说明：“页面能打开”只算半成品或已闭环的最低档；只有计划验收条件也满足，
才计“完整闭环”。P5-01 的桌面 1440/1024 断点已实测；390×844 在**真实 Tauri 小窗**走通
启动台 / 工坊导航、Bot 查看、Agent 底浮层发消息、巡检表转卡片，桌面 Tauri `minWidth=390`。
P5-02 的 390 截图也来自这条路径。

## 2. 用户可见的未实现项

### 2.1 启动模式（10 页）

| 页面 | 状态 | 实际缺口 |
|---|---|---|
| 启动台 | 基本可用 | 四张统计卡（在线 / 接入 / 状态 / 文件）、Bot 卡与宿主进程指标来自真实 store；**没有消息曲线和平台分布**（参考的吞吐曲线本身是示意，hbot 不伪造）；Bot 卡的运行时长 / 队列 / 已发来自 `bot.runtime`，宿主 PID 随 `bot.runtime`；单 Bot 平均 CPU 来自 isolate 线程从启动到当前累计 CPU / uptime（含模块求值 / onStart / 命令）；宿主 CPU/内存/运行时长来自 `host_process`，端口从脱敏端点解析，网络延迟仍无数据源 |
| Bot 实例 | 基本可用 | 列表、筛选、启停可用；详情页有概览 / 配置 / 对话 / 插件 / 能力 / 作业等待 / 会话 / 日志八个页签，并接 `bot_profile` 的人设与项目卡与运行态宿主 PID（注明进程范围）/隔离内存/平均 CPU（含启动 / 模块求值 / 命令）；插件页签接项目级安装/启停/试跑；对话页签按 profile 调宿主模型；进程模式卡接 `bot_process_model`；端口从端点解析，网络延迟仍无来源 |
| 巡检告警 | 基本可用 | `inspection_snapshot` 只读聚合 + 5s 轮询 + 手动重启；告警确认/静默已持久化（`inspection_alert_states`），没有自动恢复 |
| 运行日志 | 基本可用 | `RunLog` 自带级别开关 + 关键词过滤 + 跟随最新；与底部日志共用 `runStore.logs`，没有第二个订阅 |
| 平台接入 | 基本可用 | `adapter_list` 给每个 Bot 的适配器连接状态 + 脱敏端点 / 连接数 / 最近活动 / 启动握手耗时 / 协议心跳 RTT；QQ 不报连接数，local 没有心跳读数；没有的读数明确写“不适用”。凭据内容仍不进读模型 |
| 能力中心 | 基本可用 | 来自真实 `hbot.json`，展示声明 / 授权 / 装配三层 |
| 启动侧角色库 | 基本可用 | 角色卡可把说明填入 Agent 草稿，也可带 `manifestHash` 写回项目 `hbot.json` 的 `persona`；写回冲突显式报错 |
| 设置 | 基本可用 | 主题 + 模型/沙箱表单（`settings_get/settings_set`）；布局只读值与设备设置仍分散在其他面 |
| 作业看板 | 基本可用 | 来自 job snapshot；可人工重试 `failed` / `cancelled`、取消 `pending`，`done` 不重放、`running` 只走停 Bot |
| 工单 / 玩家运营 | 基本可用 | 工单可结束 / 撤销 / 重新打开（`expectedStatus` 并发保护，保留未知字段与 TTL）；RPG 玩家可清理卡住的对局（只删 `rpg:session:`，档案不动，删档仍走聊天命令） |
| 设计文档 | 基本可用 | 来自现有 DocsView |

对应证据：
`apps/web/src/features/hub/hub-inspection.tsx`（巡检快照 / 轮询 / 重启）、
`apps/web/src/features/hub/hub-pages.tsx`（平台订阅态、日志页直接嵌 `RunLog`、Bot 卡运行指标）、
`apps/web/src/features/hub/bot-detail.tsx`（Bot 详情：运行摘要 / 能力 / 作业等待 / 会话 / 日志）、
`apps/web/src/features/settings/settings-view.tsx`（主题 + 模型/沙箱表单）、
`apps/web/src/features/studio/studio-pages.tsx`（角色卡填入 Agent 草稿）。

### 2.2 开发模式（8 个 surface）

| Surface | 状态 | 实际缺口 |
|---|---|---|
| 工作窗口 | 基本可用 | 项目清单、入口、文件摘要来自 workspace |
| 能力 | 基本可用 | 复用 CapabilitiesView 的真实清单 |
| 观测 | 基本可用 | 复用 RunLog，无独立运行时聚合 |
| 工程 | 基本可用 | 文件、清单、Bot 登记等真实信息 |
| 蓝图 | 基本可用 | 从清单/权限/预算/文件树/`bot.list` 推导；不是流程图 |
| 编排 | 基本可用 | `bot_jobs` / `bot_waits` 的真实队列；明确不是节点画布 |
| 评测 | 基本可用 | 复用回放 + 夹具回归（`ReplayPanel`） |
| 发布 | 基本可用 | 本地版本化发布：`release_publish` / `release_list` / `release_rollback`；制品不含 `bots.json` 等凭据，但 `release.json` 记录 Bot 条数与指纹，运行中禁止发布/回滚；不推送远端（ADR-0010） |

模板库与角色库：`studio-catalog.ts` 有 11 个模板 + 6 个角色。模板卡可「从模板创建」真实项目（`scaffold_template`）；
角色卡可「填入 Agent 草稿」或「写回 Bot 人设」（`bot_persona_set`）。
证据：`apps/web/src/features/studio/studio-pages.tsx`（`StudioRoleLibrary` 的 `fillDraft` / `applyRole`、
`BlueprintSurface` / `OrchestrationSurface` / `EvaluationSurface` / `ReleaseSurface`）。

### 2.3 代码编辑子工作区

旧 IDE 的入口被收进一个代码面：文件树、Monaco、标签、搜索、问题、调试、设备、
回放、试跑、Agent Diff、会话恢复、主题、快捷键都有落点。2026-11-26 在 Tauri 2 真壳里逐项走查：

- 文件树展开 `src`、打开 `main.ts` / `hbot.json`、切标签、关闭标签、脏标记与保存均通过；保存后磁盘文件真的多出改动行，恢复备份后无残留。
- 全局搜索输入 `defineBot` 回车，底部面板显示 **3 处匹配 / 2 个文件**；这一步同时证明 `file.search` 事件通道接通（此前被 Tauri 事件外层形状吞掉，见坑 163）。
- 问题、调试、设备、回放、试跑五个页签都能打开并显示真实空态；`Ctrl+K` 行内编辑浮层与 Diff 卡片由 `inline-edit-popover.test.tsx` / `diff-card.test.tsx` 覆盖。
- Agent Diff 已从“整卡接受”改为逐块复选框：15 条 `diff-card` 单测 + 2 条 `edit-undo` 集成覆盖部分接受、空集不派发与缓冲区只变选中块；真机“发消息→流式→审批→Diff→接受”已于 2026-11-27 在 Tauri 窗口内跑通（截图与流程见 `docs/HANDOFF.md` 同日段），不再是环境前置。

## 3. 后端与契约缺口

当前 `apps/web/src/generated` 是 **160** 个生成文件（`gen --check` 已核对一致），已没有“发布/StudioProject 无命令”的缺口：

- `StudioProjectView`：`studio_project` 聚合项目根 / 文件数 / 清单摘要 / `manifestError` / Bot 摘要 + 运行态 / 上次工作面（`surface` / `studioHash` / `studioError`）；项目页首屏一次读回，失败回落到 store。`bots` 已用于项目页「Bot 登记」卡（快照摘要 + 宿主 PID / 隔离内存 / isolate 数 / 队列，实时 runtimes 覆盖）。切工作面经 `studio_surface_set` 写 `.hbot/studio.json`，下次打开项目恢复。
- 发布：`release_publish` / `release_list` / `release_rollback` + `ReleaseView`；本地版本目录、blake3 制品哈希、回滚前重算；`release.json` 另记 `botsHash` / `botsCount`，只核对 Bot 登记身份（`id` / `name` / `platform`），不复制凭据；ADR-0010。

`BotProfileView`（2026-11-26 第四批）已落地：`bot_profile` 读 Bot 身份 + 当前项目清单的 `persona` / 能力 / 入口 / `manifestHash`，`bot_persona_set` 带 `baseHash` 写回 `hbot.json`。
`HostProcessView` 同批落地：`host_process` 返回宿主 PID / 名称 / CPU / RSS / 虚拟内存 / 运行时长；端口从脱敏端点解析，网络延迟仍没有来源。
`AdapterView`（2026-11-26 第三批，第六批扩展）已落地：`adapter_list` 从 `BotAdapter::health()` 取
连接状态 + 脱敏端点 + 连接数 + 最近活动 + 启动握手耗时 + 协议心跳 RTT；OneBot / QQ / local 三个生产适配器都覆写。
心跳 RTT 已有来源：OneBot 客户端主动 WS ping/pong，QQ op:1/op:11 ACK；local 与没有心跳的平台仍写“不适用”。凭据内容永远不进读模型。
`InspectionSnapshot`（第二批）与 `HostSettingsView/Patch` 已落地；
`BotRuntimeView` 已有 `bot_runtime` 命令与 `bot.runtime` 事件，核心只填
`BotSnapshot` / `started_at` / `OutboxStats` 真有的字段，并加 `host_pid = std::process::id()`（未运行 None，UI 明确写“与宿主同进程”）与 `isolateMemoryBytes` / `isolateCount`（QuickJS 堆与活 isolate 数；未运行 None，运行中未起 isolate 为 0）；单 Bot `cpuPercent` 由各 isolate 线程从启动到当前（含模块求值 / onStart / 命令）累计 CPU / uptime 计算（Windows 有采样，其它平台 null；UI 标“平均 CPU”），不再写“没有来源”。网络延迟仍没有来源；宿主 CPU/内存见 `host_process`，不是单 Bot 归属。`BotSummary` 仍只有 `botId / name / platform / status / updatedAt`。
`crates/hbot-contract/src/dto/command.rs` 已有 `inspection_snapshot` / `inspection_alert_set` /
`adapter_list` / `settings_get` / `settings_set` / `bot_profile` / `bot_create` / `bot_update` / `bot_delete` / `bot_profile_set` / `bot_persona_set` / `host_process` / `studio_project` / `studio_surface_set` / `platform_catalog` / `knowledge_search` / `evaluation_cases_read` / `evaluation_cases_save` / `evaluation_run` / `bot_job_retry` / `bot_job_cancel` / `bot_tickets` / `bot_ticket_set_status` / `bot_player_clear_sessions` / `bot_kv_list` / `agent_run_ledger` / `release_publish` / `release_list` / `release_rollback` / `agent_sessions_page` / `agent_sessions_prune`（命令数 **71**）；模板建项走 `project_create.template`，角色写每 Bot `bots.json` profile（`bot_profile_set`；旧项目仍可用 `bot_persona_set` 写项目级 `hbot.json`），发布走本地版本库。工单读模型同时接受 chat / workflow 的长字段与 support / voice 的 `sender` + `at` 短字段，缺 `text` 用 `reason` 兜底；状态写入只改 `ticket:` 记录里的 `status` 并保留未知字段与 TTL，同时清 / 补 `handoff:`、同步同 id 的 `tickets:` 台账行与 workflow `request:` 办理单（`cancelled` 在台账里映射成模板认识的 `closed`）。模板命令也会反向同步：`ticket` 的 `/认领工单`、`/关闭工单` 更新 `ticket:` 主记录，关闭当前单时清 `handoff:`；`support` 的 `/结束人工` 保留 `closed` 主记录供面板查看。玩家清理只删调用方列出的 `rpg:session:` 键，不改档案。

## 4. 文档、验收与工程前置

- P0-01 视觉基线、P0-02 契约矩阵、P0-08 `hub-api`/mock、ADR-0008 单壳决策均已补。
- `docs/12` DoD 16 项**全部勾选**。
- 本轮实测（2026-11-26 第七批）：`cargo fmt --all`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test -p hbot-rpc --test releases`（8 条）、`cargo test -p hbot-rpc --test bot_runtime --test commands --test events --test debug_commands`、
  `cargo run -p xtask -- gen --check`（**当时 76 个生成文件 + 3 个示例 `hbot.d.ts`** 一致）、`cargo test --workspace --doc` 全绿；
  web `tsc --noEmit`、IPC no-any、`vitest run` **79 文件 / 942 用例**、`vite build` 通过。
- 全量 `cargo test --workspace --tests` 为 **2101 条 / 116 个测试二进制 / 2087 passed / 14 ignored / 0 failed**。此前误判为 Windows Update 挂起重启；实际是豆包 Agent shell 的 `TokenHasRestrictions=1`，从受限父令牌派生 `WRITE_RESTRICTED` 子令牌失败。`probe()` 已在受限父令牌下明确 fail-closed。
- 全量 `cargo test --workspace` 的 doctest 步骤已在本机全绿（adapters 5、code 1、command 1、core 4、rpc 1、store 1，desktop 0）；
  此前 `hbot-desktop` 的 `os error 206` 未再复现。
- Tauri 2 真壳 E2E：`botdeck-acceptance` 项目启动台 → 工坊 → 项目 → 代码（打开 / 编辑 / 保存）→ 启动 Bot（真实 `conversationId = 7c1e4e4c-f6a8-8c04-b0ab-afe1b11dd542`）→ 返回启动台（在线实例 1 / 运行中）→ 停止（回到 stopped）。
- 无 Node 子进程：运行时进程树只有 `msedgewebview2.exe` 与 `conhost.exe`，无 `node.exe`；产品后端仍是 Rust。
- 桌面二进制 `target/debug/hbot-desktop.exe` 已按最新 web 源码重打并走查，不再是“早于巡检/工坊”的旧包。

## 5. 建议的补课顺序

1. **P0 已补平**：视觉基线、契约矩阵、`hub-api`、ADR-0008 均已落地。
2. **运行面**：`BotRuntimeView`、BotDetail、日志过滤、共享状态测试已完成；
   平台 `AdapterView` 已补（`adapter_list` + 适配器 `health()` 的端点/连接数/最近活动/握手耗时/协议心跳 RTT）；凭据仍无来源且不应有来源。
3. **设置与巡检已完成**：`settings_get/settings_set`、`inspection_snapshot`、告警确认/静默
   （`inspection_alert_set` + `inspection_alert_states`）与页面都已接；没有自动恢复。
4. **工坊四面的真实数据已完成**：蓝图/编排/评测/发布都有真实来源；发布已从“自检”升级为本地版本化发布 + 回滚（ADR-0010）。
5. **模板建项与角色人设写回已完成**：11 个模板 `scaffold_template` 可生成可编译项目；角色写 `hbot.json` 的 `persona`。
6. **发布域已落地（本地）**：`release_publish` / `release_list` / `release_rollback`，制品不含凭据、回滚校验哈希；远端仍不做。
7. **P5 验收已收口**：代码功能矩阵、Tauri E2E、当前构建三档截图都已完成；fmt / workspace clippy / deps / gen / web 915 用例 / build 全绿；本次全量 tests 为 2087 passed / 14 ignored / 0 failed；Agent 受限父令牌下写隔离用例跳过或断言 fail-closed（见 §4）。390×844 的抽屉 / Agent 底浮层 / 表格卡片已在真实 Tauri 小窗实测；桌面 Tauri 最小宽度为 390。

## 6. 证据入口

- 计划与 DoD：`docs/12-hub-ui-migration.md:62`、`:383`、`:398`、`:412`、`:424`、`:434`、`:445`
- 启动页：`apps/web/src/features/hub/hub-pages.tsx`
- 工坊页：`apps/web/src/features/studio/studio-pages.tsx`
- 代码面：`apps/web/src/features/studio/code-workspace.tsx`
- 设置：`apps/web/src/features/settings/settings-view.tsx`
- 契约：`crates/hbot-contract/src/dto/command.rs`、`apps/web/src/generated/`
- 生成物核对：`cargo run -p xtask -- gen --check`


