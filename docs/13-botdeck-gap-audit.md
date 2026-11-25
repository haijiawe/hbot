# 13 BotDeck 单壳迁移缺口审计（2026-11-26）

> 目的：纠正“P0 已落地”被读成“迁移已做完”的误读。本文只审计
> [`docs/12-hub-ui-migration.md`](12-hub-ui-migration.md) 的 BotDeck 单壳迁移，
> 不把 hbot 核心的其他未决项混进这个数字。

## 结论

- **单壳骨架已完成**：唯一根 `BotDeckShell`、四视图 `hub / studio / project / code`、
  三态侧栏、共用顶栏 / 状态栏 / Agent 栏 / 命令面板 / 项目对话框。
- **完整迁移没有完成**。按 `docs/12` 的 P0–P5 共 32 个任务计：
  **完整闭环 23 个，半成品 6 个，完全未开工 3 个**（2026-11-26 第三批后：P3-03 告警持久化与 P2-01 AdapterView 已补）。
- 用户可见面：启动模式 10 页里 **巡检已接真实快照 + 告警确认/静默、角色库可填入 Agent、设置已接模型/沙箱、平台页已接适配器连接状态**；
  平台仍无适配器心跳；开发 8 个 surface **8 个都有真实数据**（四个原未接入面已补齐）；
  模板 11 只读、角色 6 可填入 Agent 草稿。
- 后端：`InspectionSnapshot` / `HostSettingsView` / `AdapterView` 已落地（命令数 44、生成物 64）；
  仍缺 **2 个读模型**（bot profile / studio-project），以及模板建项、角色写 `hbot.json`、发布域。
- 验收：DoD 16 项中 **4 项未勾**（代码功能矩阵、生产无 Node、Tauri 完整 E2E、三档截图）；
  web 全量 904 用例、`vite build`、`fmt` / workspace `clippy` / `cargo test --workspace --tests` / `deps` 与 `gen --check` 已绿；
  完整 `cargo test --workspace` 仍受 Windows rustdoc 路径长度限制（`hbot-desktop` doctest 报 `os error 206`，无实际用例）；桌面二进制仍早于本轮 web 改动。
- 文档：P0-01 视觉基线、P0-02 契约矩阵、P0-08 `hub-api`、ADR-0008 单壳决策均已补。

## 1. 按计划任务的量化

| 阶段 | 任务数 | 完整闭环 | 半成品 | 未开工 |
|---|---:|---:|---:|---:|
| P0 单壳骨架 | 8 | 8 | 0 | 0 |
| P1 运行面 | 7 | 5 | 2 | 0 |
| P2 配置面 | 5 | 4 | 1 | 0 |
| P3 巡检面 | 3 | 3 | 0 | 0 |
| P4 工坊完整面 | 4 | 3 | 1 | 0 |
| P5 全端与验收 | 5 | 0 | 2 | 3 |
| **合计** | **32** | **23** | **6** | **3** |

口径说明：“页面能打开”只算半成品或已闭环的最低档；只有计划验收条件也满足，
才计“完整闭环”。因此 23 个不是“功能完成度 72%”，而是“计划任务级验收闭环数”。
P5 的 P5-03 已重新实测构建数字、P5-05 的核心闸门已绿，但 Tauri E2E、当前构建截图与生产无 Node 证据未补，所以 P5 仍按 0 / 2 / 3 计，不提前改总数。

## 2. 用户可见的未实现项

### 2.1 启动模式（10 页）

| 页面 | 状态 | 实际缺口 |
|---|---|---|
| 启动台 | 部分 | 统计卡、平台分布、Bot 卡来自真实 store；Bot 卡的运行时长 / 队列 / 已发来自 `bot.runtime`，PID/端口/延迟/CPU 仍无数据源 |
| Bot 实例 | 基本可用 | 列表、筛选、启停可用；详情页有概览 / 能力 / 作业等待 / 会话 / 日志五个页签；PID/端口/延迟仍无来源 |
| 巡检告警 | 基本可用 | `inspection_snapshot` 只读聚合 + 5s 轮询 + 手动重启；告警确认/静默已持久化（`inspection_alert_states`），没有自动恢复 |
| 运行日志 | 基本可用 | `RunLog` 自带级别开关 + 关键词过滤 + 跟随最新；与底部日志共用 `runStore.logs`，没有第二个订阅 |
| 平台接入 | 基本可用 | `adapter_list` 给每个 Bot 的适配器连接状态；心跳、连接数、凭据内容仍由适配器私有，没有读模型 |
| 能力中心 | 基本可用 | 来自真实 `hbot.json`，展示声明 / 授权 / 装配三层 |
| 启动侧角色库 | 基本可用 | 角色卡可把说明填入 Agent 草稿；写入 Bot 人设需要清单 persona 字段（未定） |
| 设置 | 基本可用 | 主题 + 模型/沙箱表单（`settings_get/settings_set`）；布局只读值与设备设置仍分散在其他面 |
| 作业看板 | 基本可用 | 来自 job snapshot |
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
| 发布 | 部分 | 发布前自检清单；没有发布 command/DTO，不提供假发布按钮 |

模板库与角色库：`studio-catalog.ts` 有 11 个模板 + 6 个角色。模板仍只读（“创建未接入”）；
角色卡 footer 改为「填入 Agent 草稿」，真实写入 `agentStore.draft`，不伪造“已应用到 Bot”。
证据：`apps/web/src/features/studio/studio-pages.tsx`（`StudioRoleLibrary` 的 `fillDraft`、
`BlueprintSurface` / `OrchestrationSurface` / `EvaluationSurface` / `ReleaseSurface`）。

### 2.3 代码编辑子工作区

旧 IDE 的入口被收进一个代码面：文件树、Monaco、标签、搜索、问题、调试、设备、
回放、试跑、Agent Diff、会话恢复、主题、快捷键都有落点。但“全部逐项通过”没有闭环：
`docs/12` 的代码功能矩阵仍未勾选，保存与 Agent Diff 的逐块接受/拒绝在真机上没有逐项点击。
这部分应算“已搬回、未全验收”，不能算“全部实现”。

## 3. 后端与契约缺口

当前 `apps/web/src/generated` 是 64 个生成文件（`gen --check` 已核对一致），仍没有：

- `BotProfileView`：Bot 详情所需的资料/会话/作业聚合；
- `StudioProjectView`：工坊项目页的统一读模型。

`AdapterView`（2026-11-26 第三批）已落地：`adapter_list` 从 `BotAdapter::health()` 取
连接状态，OneBot / QQ / local 三个生产适配器都覆写；心跳、连接数、凭据内容仍没有来源。
`InspectionSnapshot`（第二批）与 `HostSettingsView/Patch` 已落地；
`BotRuntimeView` 已有 `bot_runtime` 命令与 `bot.runtime` 事件，核心只填
`BotSnapshot` / `started_at` / `OutboxStats` 真有的字段；PID / 端口 / 延迟 /
CPU / 内存仍没有来源。`BotSummary` 仍只有 `botId / name / platform / status / updatedAt`。
`crates/hbot-rpc/src/dto/command.rs` 已有 `inspection_snapshot` / `inspection_alert_set` /
`adapter_list` / `settings_get` / `settings_set`（命令数 44）；模板建项、角色写
`hbot.json`、发布域仍无 command/DTO。

## 4. 文档、验收与工程前置

- P0-01 视觉基线、P0-02 契约矩阵、P0-08 `hub-api`/mock、ADR-0008 单壳决策均已补。
- `docs/12` DoD 16 项中 12 项勾选、4 项未勾：
  代码功能矩阵、生产进程无 Node、Tauri 完整 E2E、三档截图/主题。
- 本轮实测：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、
  `cargo test --workspace --tests`、`cargo test --workspace --exclude hbot-desktop --doc`、
  `cargo run -p xtask -- deps`、`cargo run -p xtask -- gen --check`（64 个生成文件 + 3 个示例
  `hbot.d.ts` 一致）全绿；web `tsc --noEmit`、IPC no-any、`vitest run` **904/904**、`vite build` 通过。
- 全量 `cargo test --workspace` 只在 `hbot-desktop` rustdoc 步骤失败（Windows `os error 206` 命令行过长），
  不是断言失败；`hbot-desktop` 没有实际 doctest。
- 仓库目录没有 `.git`，`git status` 报 not a git repository；本轮没有提交。
- 桌面二进制 `target/debug/hbot-desktop.exe` 早于 recent projects / 巡检 / 工坊四面的
  最新 web 改动；按“优先 web、别老去桌面”的偏好，本轮没有重打。

## 5. 建议的补课顺序

1. **P0 已补平**：视觉基线、契约矩阵、`hub-api`、ADR-0008 均已落地。
2. **运行面**：`BotRuntimeView`、BotDetail、日志过滤、共享状态测试已完成；
   平台 `AdapterView` 已补（`adapter_list` + 适配器 `health()`）；心跳/连接数/凭据仍无来源。
3. **设置与巡检已完成**：`settings_get/settings_set`、`inspection_snapshot`、告警确认/静默
   （`inspection_alert_set` + `inspection_alert_states`）与页面都已接；没有自动恢复。
4. **工坊四面的真实数据已完成**：蓝图/编排/评测/发布都有真实来源；发布仍无发布通道。
5. **模板建项与角色人设写回**需要产品决策：模板要脚手架生成命令，角色要 manifest
   persona 字段；不要先做假按钮。
6. **最后是 P5 验收**：代码功能矩阵、Tauri E2E、生产无 Node 证据、当前构建三档截图；
   闸门核心已绿（fmt / workspace clippy / tests / deps / gen / web 904 用例 / build），
   剩下的是真机逐项点击与截图，不要再用“页面可达”代替“流程通过”。

## 6. 证据入口

- 计划与 DoD：`docs/12-hub-ui-migration.md:62`、`:383`、`:398`、`:412`、`:424`、`:434`、`:445`
- 启动页：`apps/web/src/features/hub/hub-pages.tsx`
- 工坊页：`apps/web/src/features/studio/studio-pages.tsx`
- 代码面：`apps/web/src/features/studio/code-workspace.tsx`
- 设置：`apps/web/src/features/settings/settings-view.tsx`
- 契约：`crates/hbot-rpc/src/dto/command.rs`、`apps/web/src/generated/`
- 生成物核对：`cargo run -p xtask -- gen --check`
