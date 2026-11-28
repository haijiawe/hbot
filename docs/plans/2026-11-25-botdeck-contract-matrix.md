# BotDeck ↔ hbot 契约矩阵（P0-02）

> 日期：2026-11-26（第五批收口）。目的：BotDeck 每个页面上的字段，必须能指出 hbot 的哪条命令/事件/本地文件是来源；没有来源的写“缺”，不用假数据补位。
>
> 当前契约：`Command` 51 条、`Event` 点分事件、生成物 `apps/web/src/generated` 71 个文件；唯一真源 `crates/hbot-contract/src/dto/`。改字段的顺序固定：`dto` → `cargo xtask gen` → `apps/web` 消费点。

## 1. 启动台（hub）

| 页面 / 字段 | hbot 来源 | 状态 |
|---|---|---|
| 项目根 / 名称 | `workspaceStore.projectRoot`（`project_open` 返回 `ProjectOpenResult.path`；名称由 `projectPath()` 取目录名） | 已有 |
| 最近项目 | 本地 `localStorage` `hbot.recent-projects.v1`（`lib/recent-projects.ts`） | 已有（本地） |
| Bot 列表（id/name/platform/status/updatedAt） | `bot_list` → `BotSummary` | 已有 |
| Bot 运行指标（运行时长 / 队列 / 已发 / 重试 / 失败 / 启动步骤 / 连续失败 / 降级 / 恢复待发） | `bot_runtime` → `BotRuntimeView`；`bot.runtime` 启动成功推一次，之后 UI 5s 轮询 | 已有 |
| PID / CPU / 内存 / 运行时长（宿主进程） | `host_process` → `HostProcessView`（同进程，5s 轮询） | 已有 |
| Bot 端口 / 网络延迟 | 端口由适配器脱敏端点解析（`adapter_list.endpoint`）；网络延迟无来源 | 端口已有；延迟显示 `—` |
| 消息流 | `run.log` / `logs_tail` → `RunLog` | 已有 |
| 平台分组 | `BotSummary.platform` + `adapter_list` 的适配器连接状态 | 已有；第六批补了脱敏端点 / 连接数 / 最近活动 / 启动握手耗时 / 协议心跳 RTT |
| 预览模式 / 只看失败 | `RunLog` + `lib/log-filter.ts`（纯前端） | 已有 |

## 2. 巡检告警（inspection）

| 字段 | 来源 | 状态 |
|---|---|---|
| 告警列表 / 错误率 / 恢复状态 | `inspection_snapshot`（运行指标 + 最近 200 条日志计数 + `alertPhase`）；心跳仍缺 | 已有 |
| 告警确认 / 静默 | `inspection_alert_set` → `inspection_alert_states`（SQLite，跨重启） | 已有；自动恢复仍不做 |

## 3. Bot 实例 / 详情

| 页面 / 字段 | 来源 | 状态 |
|---|---|---|
| Bot 卡（name/platform/status/updatedAt） | `BotSummary` | 已有 |
| 启停 | `bot_start` / `bot_stop`（`data:null`），状态由 `bot.status` 推进 | 已有 |
| 详情概览 | `BotRuntimeView` + `bot.status` | 已有 |
| 启动步骤 | `BotRuntimeView.startupSteps` | 已有（未运行空数组） |
| 能力 | 当前项目 `hbot.json`（`CapabilitiesView`） | 已有；项目级共享，不是单 Bot 配置 |
| 作业 / 等待 | `bot_jobs` / `bot_waits` → `JobView` / `WaitView` | 已有 |
| 会话 | `bot_conversations` → `ConversationSummary` | 已有 |
| 日志 | `logs_tail` / `run.log` → `RunLog`（级别 + 关键词 + 跟随） | 已有 |
| 单 Bot 人设 / 模型 / 知识 / 工具配置 | `bot_profile` → `BotProfileView`（人设来自项目 `hbot.json`，多 Bot 共享；模型仍是宿主级 `agent.json`） | 人设已有；单 Bot 模型/知识/工具仍缺，不伪造 |

## 4. 平台接入（platforms）

| 字段 | 来源 | 状态 |
|---|---|---|
| 平台 id / 平台名 | `BotSummary.platform` + `lib/project-facts.platformLabel` | 已有 |
| Bot 数 / 订阅中数 | `bot_list` + `runStore.runtimes` | 已有（本进程 supervisor 订阅） |
| 运行时长 / 队列 | `BotRuntimeView` | 已有 |
| 适配器连接状态 | `adapter_list` → `AdapterView.connected/detail`（`BotAdapter::health()`） | 已有；未运行 = 未连接 |
| 最近心跳 / 连接数 / 凭据是否存在 | 适配器私有实现，没有读模型 | **缺**：不画 |
| 禁用未实现平台 | 无适配器目录读模型 | **缺**：不列表就不谎称支持 |

## 5. 能力中心 / 角色 / 文档

| 字段 | 来源 | 状态 |
|---|---|---|
| 能力清单 | 项目 `hbot.json` → `Manifest.capabilities`（`CapabilitiesView`） | 已有 |
| 12 个能力槽位 / 声明状态 / 未装配原因 | 清单 + 宿主装配错误码（`HBOT_*_NOT_DECLARED` / `HBOT_*_UNAVAILABLE`） | 已有 |
| 角色库 6 卡（名字 / 分类 / 边界 / 渠道 / 标签） | `features/studio/studio-catalog.ts` 静态目录 | 可填 Agent 草稿、可写回 `persona` |
| 应用角色到 Bot | `bot_persona_set`（带 `baseHash`）→ 当前项目 `hbot.json` 的 `persona` | 已有；冲突显式报错 |
| 设计文档 | 项目 `docs/` 下 Markdown（`DocsView`） | 已有 |

## 6. 设置（settings）

| 字段 | 来源 | 状态 |
|---|---|---|
| 主题 | `lib/theme.ts` + `workspaceStore.theme`（本地存储） | 已有 |
| 布局范围 | `lib/layout.ts`（只读展示） | 已有 |
| 运行时后端 | `runtimeMode()`（tauri / mock） | 已有 |
| Base URL / 模型 / provider / maxSteps | `settings_get` → `HostSettingsView`（`agent.json` 安全投影） | 已有 |
| 沙箱档 / 命令白名单 | 同上 | 已有 |
| agent.json 路径 | `HostSettingsView.agentConfigPath`（只读） | 已有 |
| API key 存在性 | `HostSettingsView.apiKeyPresent`（不返回值） | 已有 |
| 环境变量覆盖 | `HostSettingsView.envOverrides`（只给变量名） | 已有 |
| 写设置 | `settings_set` → `HostSettingsPatch`（六个可写字段，不含 apiKey） | 已有 |
| 设备设置 | `device_settings_get` / `device_settings_set`（设备页签） | 已有（与宿主模型设置不同层） |

## 7. 工坊总览 / 项目页（studio）

| 页面 / 字段 | 来源 | 状态 |
|---|---|---|
| 项目身份 / 路径 | `workspaceStore.projectRoot` + `projectPath()` | 已有 |
| 文件数 / 能力数 / Bot 数 | `workspaceStore.files` / `hbot.json` / `bot_list` | 已有 |
| 8 个 surface 卡 | `features/studio/studio-pages.tsx` 本地导航 | 已有 |
| 模板库 11 卡 | `studio-catalog.ts` 静态目录 + `project_create.template` / `scaffold_template` | 可创建真实项目 |
| 角色库 6 卡 | 同上 + `bot_persona_set` | 可填草稿 / 可写回人设 |
| 蓝图 / 编排 / 评测 3 个面 | 清单 + `bot.list` / `bot_jobs` / `bot_waits` / 回放与夹具 | 已有；不是假画布 |
| 发布面 | 本地版本化发布：`release_publish` / `release_list` / `release_rollback` + `ReleaseView` | 已有；不推送远端，ADR-0010 |
| 工作台（workbench）/ 能力 / 观察 / 工程 | 现有 IDE 面板与 store | 基本可用 |
| 项目健康 / 6 步 stepper | `project-facts` 本地计算 + `bot_list` | 已有 |

## 8. 代码子工作区（code）

| 字段 | 来源 | 状态 |
|---|---|---|
| 文件树 | `file_list` → `DirEntry`；`workspace.tree` 由 `ipc-tauri` 递归 | 已有 |
| 读写 / 原子写 / hash | `file_read` / `file_write` → `FileContent`（`baseHash` 并发保护） | 已有 |
| 搜索 | `search_start` / `file.search` / `search_cancel` → `SearchMatch` | 已有 |
| 诊断 | `diagnostics` → `Diagnostic` | 已有 |
| Agent 编辑 | `agent.*` + `edit_apply` / `edit_reject` → `EditFile` / `DiffHunk` | 已有 |
| 调试 / 回放 / 试跑 / 设备 | `debug_*`、`replay_*`、`bot_inject`、`device_*` | 已有 |

## 9. 明确没有来源的字段（汇总）

1. 网络延迟 / 进程树仍缺；Bot 端口由适配器端点解析；宿主 PID / CPU / 内存 / 运行时长已有 `host_process`，单 Bot 内存已有 `isolateMemoryBytes` / `isolateCount`，单 Bot CPU 仍缺。
2. 平台适配器凭据内容 / 适配器目录仍缺；连接状态、连接数、最近活动、启动耗时与心跳 RTT 已由 `adapter_list` 给出。
3. 巡检心跳；告警确认/静默已落地，自动恢复仍不做。
4. 单 Bot 的模型 / 知识 / 工具配置（项目级人设已由 `bot_profile` / `bot_persona_set` 提供）。
5. 远端发布域（ADR-0010 明确不做）；`StudioProjectView` 已新增聚合命令，本地版本化发布已有命令。
6. 代码功能矩阵的逐项验收记录（P1-06）。

这些字段在 UI 上一律显示“未接入 / 缺”或 `—`，不得用 0、假对象、假成功顶替。

## 10. 变更纪律

- 新增字段：先改 `crates/hbot-contract/src/dto/`，再 `cargo run -p xtask -- gen`，再改 `apps/web/src/lib/ipc*.ts` 与消费点；`docs/12` / 本表同步。
- 新增命令：`Command` 变体 + `as_str` + `dispatch` 路由 + 命令层 + `tests/commands.rs` 形状/数量 + 生成物。
- 新增页面字段但没有后端来源时：先在本表写“缺”，再决定是否做读模型；不要先在 UI 里编。
