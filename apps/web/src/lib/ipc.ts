/**
 * UI 与核心之间唯一的 IPC 入口（docs/06-ide.md §8：所有动作都是 dispatch(command)）。
 *
 * 契约的唯一真源是 `crates/hbot-rpc/src/dto/`（command.rs / event.rs），经 ts-rs 生成到 `src/generated/`。
 * 本文件是 UI 侧的命令表（`workspace.tree` 这类命令 wire 上还没有，属于 M0 手写层），
 * 两种后端的形状差异集中在 `ipc-tauri.ts` / `ipc-mock.ts` 两个适配层里，
 * `dispatch()` 本身不写第二份命令表。
 *
 * 三种运行形态，按优先级：
 * 1. `window.__TAURI_INTERNALS__` 存在 → 真桌面壳：`invoke('dispatch', …)` + `hbot://event` 事件；
 * 2. `window.__HBOT__` 存在 → 旧的注入式桥（`hbot serve` WS 桥，M0 遗留）；
 * 3. 都没有 → 纯浏览器 dev 走 `ipc-mock.ts` 的内存后端。
 *
 * 运行态一律由事件驱动：`bot.start` / `bot.stop` 只表示"命令被接受"，状态改由
 * `bot.status` 事件推进（`isRunningEvent` 那种"用返回值改状态"的路径已删除）。
 */

import type {
  AdapterView as AdapterViewDto,
  AgentSessionCursor as AgentSessionCursorDto,
  AgentSessionPruneResult as AgentSessionPruneResultDto,
  AgentSessionSummary as AgentSessionSummaryDto,
  AgentSessionView as AgentSessionViewDto,
  AppInfo as AppInfoDto,
  BotChatMessage as BotChatMessageDto,
  BotChatReply as BotChatReplyDto,
  BotChatContextMessageView as BotChatContextMessageViewDto,
  BotChatContextView as BotChatContextViewDto,
  BotConnectionInput as BotConnectionInputDto,
  BotHistoryMessage as BotHistoryMessageDto,
  BotModelTestView as BotModelTestViewDto,
  BotManifestSaveResult as BotManifestSaveResultDto,
  BotPersona as BotPersonaDto,
  BotProfileConfig as BotProfileConfigDto,
  BotProfileView as BotProfileViewDto,
  BotRoleplayView as BotRoleplayViewDto,
  BotRoleplayCardDraft as BotRoleplayCardDraftDto,
  BotRoleplaySaveResult as BotRoleplaySaveResultDto,
  BotRoleplayBackupList as BotRoleplayBackupListDto,
  BotRoleplayBackupView as BotRoleplayBackupViewDto,
  BotRoleplaySection as BotRoleplaySectionDto,
  BotRoleplayTransferKind as BotRoleplayTransferKindDto,
  BotRoleplayTransferResult as BotRoleplayTransferResultDto,
  BotSecretStatusView as BotSecretStatusViewDto,
  BotSessionDeleteResult as BotSessionDeleteResultDto,
  BotSessionOrigin as BotSessionOriginDto,
  BotSessionReply as BotSessionReplyDto,
  BotSessionSummary as BotSessionSummaryDto,
  BotSessionView as BotSessionViewDto,
  BotProcessView as BotProcessViewDto,
  BotRuntimeView as BotRuntimeViewDto,
  BotStatus as BotStatusDto,
  BotSummary as BotSummaryDto,
  ConversationSummary as ConversationSummaryDto,
  DebugBreakpoint as DebugBreakpointDto,
  DeployResult as DeployResultDto,
  DeviceSettings as DeviceSettingsDto,
  DeviceStatus as DeviceStatusDto,
  Diagnostic as DiagnosticDto,
  DirListing as DirListingDto,
  Event as CoreEventDto,
  FixtureRunReport as FixtureRunReportDto,
  FeatureDefaultView as FeatureDefaultViewDto,
  FeatureView as FeatureViewDto,
  HostProcessView as HostProcessViewDto,
  HostSettingsPatch as HostSettingsPatchDto,
  HostSettingsView as HostSettingsViewDto,
  InspectionBotView as InspectionBotViewDto,
  InspectionSnapshot as InspectionSnapshotDto,
  InspectionAlertAction as InspectionAlertActionDto,
  InspectionAutoRecoveryView as InspectionAutoRecoveryViewDto,
  InspectionRecoveryView as InspectionRecoveryViewDto,
  InspectionSettingsPatch as InspectionSettingsPatchDto,
  InspectionSettingsView as InspectionSettingsViewDto,
  JobView as JobViewDto,
  MetricsSummary as MetricsSummaryDto,
  MetricsTimeline as MetricsTimelineDto,
  MetricPoint as MetricPointDto,
  ProjectOpenResult as ProjectOpenResultDto,
  ProjectSummary as ProjectSummaryDto,
  ReleaseView as ReleaseViewDto,
  ReplayReport as ReplayReportDto,
  RunLog as RunLogDto,
  SavedFixture as SavedFixtureDto,
  StepKind as StepKindDto,
  EvaluationCaseView as EvaluationCaseViewDto,
  EvaluationCasesView as EvaluationCasesViewDto,
  EvaluationReport as EvaluationReportDto,
  KnowledgeSearchResult as KnowledgeSearchResultDto,
  PlatformCatalogEntry as PlatformCatalogEntryDto,
  PluginCatalogEntryView as PluginCatalogEntryViewDto,
  PluginInvokeResult as PluginInvokeResultDto,
  PluginView as PluginViewDto,
  ProjectFeatureView as ProjectFeatureViewDto,
  AgentRunLedger as AgentRunLedgerDto,
  AgentToolList as AgentToolListDto,
  AgentToolView as AgentToolViewDto,
  StudioProjectView as StudioProjectViewDto,
  StudioSurfaceView as StudioSurfaceViewDto,
  StudioLimitItem as StudioLimitItemDto,
  StudioPlanItem as StudioPlanItemDto,
  StudioArtifactItem as StudioArtifactItemDto,
  StudioCheckItem as StudioCheckItemDto,
  TicketView as TicketViewDto,
  BotKvSnapshotView as BotKvSnapshotViewDto,
  BotPlayerClearResult as BotPlayerClearResultDto,
  WaitView as WaitViewDto,
} from '../generated'
import { dispatchViaTauri, isTauriRuntime, subscribeCoreEvents } from './ipc-tauri'
import { log } from './log'
import { subscribeMockEvents } from './mock-events'

export { IpcError, isUnimplementedError } from './ipc-tauri'
export {
  type ProjectRuntimeView,
  type RoleplaySavedExport,
  type RoleplayStagedImport,
  listProjectRuntimes,
  pickRoleplayImport,
  revealProjectFolder,
  saveRoleplayExport,
  stopProjectRuntime,
} from './ipc-tauri'

export type FileNodeKind = 'file' | 'dir'

/** 项目文件树节点；`path` 是项目内相对路径，统一用 `/`。 */
export interface FileNode {
  name: string
  path: string
  kind: FileNodeKind
  children?: FileNode[]
}

export interface ReadFileResult {
  path: string
  content: string
  /** 磁盘版本号，用于检测外部改动（M1 接入 watcher）。 */
  version: number
}

export interface WriteFileResult {
  path: string
  version: number
}

/**
 * 日志面板的级别（四档）。
 *
 * 契约里的 `LogLevel` 有五档（多一个 `trace`）；面板没有 trace 档，
 * 事件接入时把 `trace` 折成 `debug`（见 `run-store.ts` 的 `ingestEvent`）。
 */
export type LogLevel = 'debug' | 'info' | 'warn' | 'error'

/** 运行日志的一行；`at` 是 epoch 毫秒。 */
export interface LogLine {
  level: LogLevel
  source: string
  message: string
  at: number
}

/** bot 列表的一行（`bot_list` 的 `data`；生成物，勿手改）。 */
export type BotSummary = BotSummaryDto

/**
 * 平台适配器健康度（`adapter_list` 的 `data` 元素；生成物，勿手改）。
 *
 * `connected: null` = 这个平台没有连接概念，不是“断开”。
 */
export type AdapterView = AdapterViewDto

/**
 * 一个 bot 的运行态读模型（wire `bot_runtime` / 事件 `bot.runtime`；生成物，勿手改）。
 *
 * 可空字段是"核心没有这份数据"（未运行或当前平台不采集），不是 0：界面显示 `—`。
 */
export type BotRuntimeView = BotRuntimeViewDto

/** 一个 Bot 的项目级资料（`bot_profile` / `bot_persona_set` 的 `data`；生成物，勿手改）。 */
export type BotProfileView = BotProfileViewDto

/** 保存 `hbot.json` 能力/授权的返回；运行中保存时 `restartRequired=true`。 */
export type BotManifestSaveResult = BotManifestSaveResultDto

/**
 * 当前 Bot 的角色扮演只读视图（`bot_roleplay` 的 `data`；生成物，勿手改）。
 *
 * `active: false` 是合法空态：没有角色卡时不补默认角色；`preview` 是空扫描
 * system，不等于带历史与记忆的完整编译结果。
 */
export type BotRoleplayView = BotRoleplayViewDto

/** 角色扮演编辑区（`card` / `config` / `variables` / `memory`）。 */
export type BotRoleplaySection = BotRoleplaySectionDto

/** 首张角色卡向导提交的字段；只用于新建，不覆盖已有卡。 */
export type BotRoleplayCardDraft = BotRoleplayCardDraftDto

/** 一次保存的结果；`backupPath` 是写前快照目录。 */
export type BotRoleplaySaveResult = BotRoleplaySaveResultDto

/** 一份可恢复的角色扮演备份。 */
export type BotRoleplayBackupView = BotRoleplayBackupViewDto

/** 当前 Bot 的备份清单。 */
export type BotRoleplayBackupList = BotRoleplayBackupListDto

/** 角色卡 / 世界书导入导出的对象类型。 */
export type BotRoleplayTransferKind = BotRoleplayTransferKindDto

/** 一次导入导出的结果（含新视图、目标路径与写入哈希）。 */
export type BotRoleplayTransferResult = BotRoleplayTransferResultDto

/** 每 Bot key 的只写状态（`bot_secret_set` / `bot_secret_status` 的 `data`）；不含正文。 */
export type BotSecretStatusView = BotSecretStatusViewDto

/** 一次 Bot 模型探针结果（`bot_model_test` 的 `data`）。 */
export type BotModelTestView = BotModelTestViewDto

/** 清单里的 `persona` 读模型；只描述身份与边界，不授予能力。 */
export type BotPersona = BotPersonaDto

/** 每 Bot 配置档（`bots.json` 的 `profile` 块）；不授予沙箱能力。 */
export type BotProfileConfig = BotProfileConfigDto

/** 已安装运行时插件（`plugin_list` / `plugin_install` / `plugin_set_enabled`）。 */
export type PluginView = PluginViewDto

/** 插件目录里的一项（`plugin_catalog`）。 */
export type PluginCatalogEntryView = PluginCatalogEntryViewDto

/** 一次插件工具试跑结果（`plugin_invoke_tool`）。 */
export type PluginInvokeResult = PluginInvokeResultDto

/** 一次远端部署结果（`release_deploy`）；2xx 不代表远端健康。 */
export type DeployResult = DeployResultDto

/** 项目进程模式（`bot_process_model` / `bot_process_mode_set`）。 */
export type BotProcessView = BotProcessViewDto

/** Bot 详情试聊的一条消息；历史只由 UI 持有。 */
export type BotChatMessage = BotChatMessageDto

/** 一次 Bot 试聊回复。 */
export type BotChatReply = BotChatReplyDto
export type BotChatContextView = BotChatContextViewDto
export type BotChatContextMessageView = BotChatContextMessageViewDto

/** 正式 Bot 会话的列表摘要 / 完整视图 / 回复结果。 */
export type BotSessionSummary = BotSessionSummaryDto
export type BotSessionView = BotSessionViewDto
export type BotSessionOrigin = BotSessionOriginDto
export type BotSessionReply = BotSessionReplyDto
export type BotSessionDeleteResult = BotSessionDeleteResultDto

/** 新建 / 更新 Bot 时的连接参数；密钥只写不读。 */
export type BotConnectionInput = BotConnectionInputDto

/** 宿主进程指标（`host_process`）；Bot 与桌面壳同进程，不是每个 Bot 一个 PID。 */
export type HostProcessView = HostProcessViewDto

/**
 * 宿主模型/沙箱设置的安全投影（`settings_get` / `settings_set` 的 `data`；生成物，勿手改）。
 *
 * `apiKey` 只给存在性与来源（`apiKeyStorage`），`envOverrides` 只给变量名：界面不得尝试
 * 从这些字段里还原密钥值。`file` 表示当前平台没有系统密钥保护，页面必须明确提示。
 */
export type HostSettingsView = HostSettingsViewDto

/**
 * 设置页可写字段；`apiKey` 是只写字段（`None` 不改，空串清除，非空写入），
 * 读回的 `HostSettingsView` 只给存在性与来源。密钥值不写日志、不进错误。
 */
export type HostSettingsPatch = HostSettingsPatchDto

/**
 * 本地最小指标集（`metrics_summary` 的 `data`；生成物，勿手改）。
 *
 * 只含计数、毫秒与 token：不含 prompt/回复正文，也不上传。
 */
export type MetricsSummary = MetricsSummaryDto

/** 应用与运行时信息（`app_info` 的 `data`；生成物，勿手改）。 */
export type AppInfo = AppInfoDto

/** 启动台消息曲线（`metrics_timeline` 的 `data`；生成物，勿手改）。 */
export type MetricsTimeline = MetricsTimelineDto

/** 消息曲线单个桶。 */
export type MetricPoint = MetricPointDto

/**
 * 巡检快照（`inspection_snapshot` 的 `data`；生成物，勿手改）。
 *
 * 聚合：`window` 是每个 bot 参与统计的最近日志条数，`failing` 包含“有 error 日志
 * 但没在跑”的 bot；`alertPhase` 是已持久化的确认/静默状态，不是自动恢复。
 */
export type InspectionSnapshot = InspectionSnapshotDto

/** 工坊项目页的聚合读模型（`studio_project` 的 `data`；生成物，勿手改）。 */
export type StudioProjectView = StudioProjectViewDto

/** 工坊预算说明的一行；不是运行时限额。 */
export type StudioLimitItem = StudioLimitItemDto
/** 工坊计划的一步。 */
export type StudioPlanItem = StudioPlanItemDto
/** 工坊制品登记。 */
export type StudioArtifactItem = StudioArtifactItemDto
/** 工坊检查项（手工维护，不自动执行）。 */
export type StudioCheckItem = StudioCheckItemDto

/** 写入后的工坊工作面与文件哈希（`studio_surface_set` 的 `data`）。 */
export type StudioSurfaceView = StudioSurfaceViewDto

/** 平台目录的一行：`native` 真有适配器，`catalog` 只登记、运行时不可用。 */
export type PlatformCatalogEntry = PlatformCatalogEntryDto

/** 当前 Bot 的知识检索结果（含不可读的知识源）。 */
export type KnowledgeSearchResult = KnowledgeSearchResultDto

/** 知识评测报告（逐条真查知识源）。 */
export type EvaluationReport = EvaluationReportDto

/** 评测用例编辑器的一条用例。 */
export type EvaluationCaseView = EvaluationCaseViewDto

/** 评测用例文件内容 + 乐观并发哈希。 */
export type EvaluationCasesView = EvaluationCasesViewDto

/** Agent 运行账本（按日志里的会话短前缀聚合）。 */
export type AgentRunLedger = AgentRunLedgerDto

/** Agent 回合会装配的工具表（内置 + 已启用插件；只读）。 */
export type AgentToolList = AgentToolListDto

export type AgentToolView = AgentToolViewDto

/** 本地发布版本（`release_*` 的 `data`；不是远端发布记录）。 */
export type ReleaseView = ReleaseViewDto

/** 巡检快照里的单 bot 行；`null` 的运行指标表示“核心没有这份数据”，不是 0。 */
export type InspectionBotView = InspectionBotViewDto

/** 告警处置动作（`inspection_alert_set` 的 `action`）。 */
export type InspectionAlertAction = InspectionAlertActionDto

/** 自动恢复的总开关与冷却/次数配置（`.hbot/inspection.json`）。 */
export type InspectionAutoRecoveryView = InspectionAutoRecoveryViewDto

/** 巡检设置读模型；`hash` 用于冲突检测，不落盘。 */
export type InspectionSettingsView = InspectionSettingsViewDto

/** 巡检设置 patch；`null`/缺省 = 不改。 */
export type InspectionSettingsPatch = InspectionSettingsPatchDto

/** 一次真实自动恢复尝试（来源 `inspection_recoveries`）。 */
export type InspectionRecoveryView = InspectionRecoveryViewDto

/**
 * 某个 bot 已登记的会话（`bot_conversations` 的 `data` 元素；生成物，勿手改）。
 *
 * `kind` 是**开放字符串**（`private` / `group` / `channel`），不要按枚举穷举。
 * 试跑要用的是 `conversationId`（`bot_inject` 的目标），不是平台侧的 `externalId`。
 */
export type ConversationSummary = ConversationSummaryDto

/**
 * 一个功能包在某个会话里的状态（`bot_features` 的 `data` 元素；生成物，勿手改）。
 *
 * `enabled` 是**生效值**（本会话覆盖 > Bot 默认 > 清单默认），`defaultEnabled` 是清单
 * 兜底值，`botEnabled` / `botUpdatedAt` 描述当前 Bot 默认层；`updatedAt` 为 `null`
 * 表示这个会话从未改过它。`config` 是原样 JSON 对象。
 */
export type FeatureView = FeatureViewDto

/**
 * 一个功能包在当前 Bot 默认层里的状态（`bot_feature_defaults` 的 `data` 元素；生成物，勿手改）。
 *
 * `updatedAt === null` 表示没有 Bot 默认、仍跟随项目清单的 `defaultEnabled`。
 */
export type FeatureDefaultView = FeatureDefaultViewDto

/**
 * 一个项目功能包的只读目录项（`project_features` 的 `data` 元素；生成物，勿手改）。
 *
 * 这层不依赖会话：`defaultEnabled` 只是新会话默认值，不代表某个会话的实际开关。
 * 某个会话的状态仍看 `FeatureView`；目录里的 `manifestPath` / `sourcePath` 是项目相对路径。
 */
export type ProjectFeatureView = ProjectFeatureViewDto

/**
 * 一个会话的一条真实收发记录（`bot_history` 的 `data` 元素；生成物，勿手改）。
 *
 * `direction` 是 `inbound` / `outbound`；`outbound` 行带 `state`（`pending` / `sent` / `failed`），
 * `pending` 只代表已入队，`sent` 才是平台接受了这次发送。时间按升序返回，UI 直接按聊天顺序渲染。
 */
export type BotHistoryMessage = BotHistoryMessageDto

/**
 * 一条后台作业的只读快照（`bot_jobs` 的 `data` 元素；生成物，勿手改）。
 *
 * `state` 是**开放字符串**（`pending` / `running` / `done` / `failed` / `cancelled`）：
 * 状态集合还会长，面板遇到不认识的值按原样显示，不能 throw。
 */
export type JobView = JobViewDto

/**
 * 一条会话等待的只读快照（`bot_waits` 的 `data` 元素；生成物，勿手改）。
 *
 * `state` / `scope` 与 `JobView.state` 同一口径：开放字符串，不认识的按原样显示。
 */
export type WaitView = WaitViewDto

/**
 * 一条人工工单的只读快照（`bot_tickets` 的 `data` 元素；生成物，勿手改）。
 *
 * 工单来自 chat / workflow 模板写入的 `bot_kv`（`ticket:` 前缀），不是核心表；
 * `status` 是开放字符串，面板遇到不认识的值按原样显示。
 */
export type TicketView = TicketViewDto

/**
 * 按前缀读到的原始 KV 快照（`bot_kv_list` 的 `data`；生成物，勿手改）。
 *
 * `valueJson` 不在核心解析：项目自己的读模型（例如 RPG 玩家档案）在 feature 层
 * 解析并跳过坏行。`truncated` 只表示被上限截断，不是错误。
 */
export type BotKvSnapshotView = BotKvSnapshotViewDto

/**
 * 清对局的结果（`bot_player_clear_sessions` 的 `data`；生成物，勿手改）。
 *
 * `cleared` 是实际删掉的 `rpg:session:` 键数；重复调用是 0，不是错误。
 */
export type BotPlayerClearResult = BotPlayerClearResultDto

/**
 * 一条诊断（问题面板的一行）。
 *
 * `path` 为空串表示项目级诊断（没有具体文件），这类条目**不能跳转**；`line` 为 0
 * 表示核心不知道位置（见 `crates/hbot-rpc/src/app/handlers/files.rs` 的 `diagnostics`）。
 */
export type Diagnostic = DiagnosticDto

/** 诊断的严重级；顺序即问题面板的排序优先级（越靠前越严重）。 */
export const DIAGNOSTIC_SEVERITY_ORDER: readonly DiagnosticDto['severity'][] = [
  'error',
  'warning',
  'info',
  'hint',
]

/**
 * bot 运行状态。
 *
 * 直接复用生成的枚举（`stopped | starting | running | stopping | degraded`）：
 * 契约里**没有** `error` 态 —— 出错由 `bot.status` 事件的 `error` 文本表达，
 * 状态本身仍是一个合法的运行态（启动失败即 `stopped` + 错误原因）。
 */
export type BotStatus = BotStatusDto

/** `agent.send` 的返回：核心新建会话时回传 ID，UI 必须存下来续用同一个会话。 */
export interface AgentSendResult {
  /** 会话 ID：命令里传了就回显，传 `null` 时由核心分配。 */
  sessionId: string
}

/**
 * 全局搜索没有"结果类型"：`search_start` 的返回是 `data: null`，命中由
 * `file.search { searchId, matches }` 事件推来，所以在 `CommandOutputs` 里是 `null`，
 * 累加与分组在 `stores/search-store.ts`（事件经 `app/use-core-events.ts` 扇出）。
 */

/**
 * `project_open` 的结果（生成物 `src/generated/ProjectOpenResult.ts`，勿手改）。
 *
 * **只有路径**：打开一个已存在的目录不要求它已经有 `hbot.json`（脚手架是
 * `project_create` 的事），所以核心不回 `name` / `entry` —— 需要摘要的是
 * `project.create` 的 `ProjectSummary`，别在这里编造项目名。
 *
 * 核心现在回 `{ path }` 对象；旧后端/旧快照可能仍回裸字符串，那一档的兼容由
 * `ipc-tauri.ts` 的 `projectOpenResult` 归一，本文件只认归一后的形状。
 */
export type ProjectOpenResult = ProjectOpenResultDto

/** 每个命令的入参（不含 `type` 字段）。 */
export interface CommandInputs {
  'workspace.tree': { root?: string }
  'fs.read': { path: string }
  'fs.write': { path: string; content: string }
  /** 新建文件（wire `file_create`）；目标已存在时核心报冲突，不覆盖。 */
  'file.create': { path: string; content: string }
  /** 重命名 / 移动文件（wire `file_rename`）。 */
  'file.rename': { from: string; to: string }
  /** 删除文件（wire `file_delete`）；`toTrash=false` 为永久删除。 */
  'file.delete': { path: string; toTrash: boolean }
  /**
   * 开始一次全局搜索。
   *
   * 返回 `data: null`：命中**不**经返回值，而是 `file.search` 事件；`searchId` 也只随
   * 该事件到达（命令本身不回传 ID）。`globs` 是 gitignore 语义的 override 列表
   * （`*.ts` 只搜 TS、`!vendor/**` 排除），由 `stores/search-store.ts` 的 `parseGlobs` 拆。
   */
  'search.start': { query: string; regex: boolean; globs: string[] }
  /** 取消一次搜索（best-effort；核心随即停止推事件，不会补一条"结果"）。 */
  'search.cancel': { searchId: string }
  /**
   * 请求诊断（问题面板的数据来源）。
   *
   * `path: null` = 整个项目；核心随后**必定**推一条 `diagnostics` 事件
   * （`items` 为空也推），`data` 里则是同一批条目。UI 以事件为准
   * （`stores/workspace-store.ts` 的 `ingestEvent`），命令的返回值只用于
   * 首帧兜底，避免"命令成功但事件丢了"时面板永远空着。
   */
  diagnostics: { path: string | null }
  /** 列出当前项目的 bot（无字段；`data` 是 `BotSummary[]`）。 */
  'bot.list': Record<never, never>
  /**
   * 读一个 bot 的运行态读模型（wire `bot_runtime`）。
   *
   * 未运行也返回对象（状态/名字/平台必填，指标字段为 `null`）；只有既不在库里、
   * 也不在 `bots.json` 声明里的 id 才报 `-32001`。
   */
  'bot.runtime': { botId: string }
  /**
   * 读一个 bot 的项目级资料（wire `bot_profile`）。
   *
   * 身份来自 `bot_list`，人设与能力来自当前项目 `hbot.json`。清单读不了时
   * `manifestError` 有值、`persona` 为 `null`，不会伪造默认人设。
   */
  'bot.profile': { botId: string }
  /** 读当前 Bot 的角色扮演只读视图（wire `bot_roleplay`）；没有角色卡返回空态，不报错。 */
  'bot.roleplay': { botId: string }
  /**
   * 保存一个角色扮演编辑区（wire `bot_roleplay_save`）。
   *
   * `baseHash` 来自上次 `bot.roleplay` 的对应文件哈希；磁盘被外部改动时后端
   * 返回冲突，不覆盖新内容。
   */
  'bot.roleplay-save': {
    botId: string
    section: BotRoleplaySection
    patch: unknown
    baseHash?: string | null
  }
  /** 列出当前 Bot 的角色扮演备份（wire `bot_roleplay_backups`）。 */
  'bot.roleplay-backups': { botId: string }
  /** 恢复一份备份（wire `bot_roleplay_restore`）；Bot 运行中会被拒绝。 */
  'bot.roleplay-restore': { botId: string; backupId: string }
  /** 为还没有角色卡的 Bot 创建第一张 JSON 卡（wire `bot_roleplay_card_create`）。 */
  'bot.roleplay-card-create': {
    botId: string
    draft: BotRoleplayCardDraftDto
    baseHash?: string | null
  }
  /** 从项目内文件导入角色卡/世界书（wire `bot_roleplay_import`）。 */
  'bot.roleplay-import': {
    botId: string
    kind: BotRoleplayTransferKindDto
    path: string
    baseHash?: string | null
  }
  /** 把当前角色卡/世界书导出到项目内文件（wire `bot_roleplay_export`）。 */
  'bot.roleplay-export': {
    botId: string
    kind: BotRoleplayTransferKindDto
    path: string
    overwrite: boolean
  }
  /** 写这个 Bot 的 API key（wire `bot_secret_set`）；空串清除，只回 present/storage。 */
  'bot.secret-set': { botId: string; apiKey: string }
  /** 读这个 Bot 的 key 状态（wire `bot_secret_status`）；正文永不返回。 */
  'bot.secret-status': { botId: string }
  /** 用这个 Bot 当前路由发一次最小探针（wire `bot_model_test`）。 */
  'bot.model-test': { botId: string }
  /** 在 Bot 详情试聊一次（wire `bot_chat`）；按 profile 人设，history 由 UI 携带。 */
  'bot.chat': { botId: string; messages: BotChatMessageDto[] }
  /** 列出当前 Bot 的正式会话（wire `bot_session_list`）。 */
  'bot.session-list': { botId: string }
  /** 新建一份正式会话（wire `bot_session_create`）；`greeting` 空串建空白会话。 */
  'bot.session-create': { botId: string; title?: string | null; greeting?: string | null }
  /** 读取一份正式会话（wire `bot_session_get`）。 */
  'bot.session-get': { botId: string; sessionId: string }
  /** 在正式会话里发一条消息（wire `bot_session_chat`）。 */
  'bot.session-chat': { botId: string; sessionId: string; text: string }
  /** 重新生成最后一条助手回复（wire `bot_session_regenerate`）。 */
  'bot.session-regenerate': { botId: string; sessionId: string }
  /** 重命名一份正式会话（wire `bot_session_rename`）。 */
  'bot.session-rename': { botId: string; sessionId: string; title: string }
  /** 删除一份正式会话（wire `bot_session_delete`）。 */
  'bot.session-delete': { botId: string; sessionId: string }
  /** 新建一个配置化 Bot（写 `bots.json`，不启动）。 */
  'bot.create': {
    name: string
    platform?: string | null
    profile?: BotProfileConfigDto | null
    connection?: BotConnectionInputDto | null
    baseHash?: string | null
  }
  /** 改名字 / 平台 / 配置档 / 连接参数；只改给出的字段。 */
  'bot.update': {    botId: string
    name?: string | null
    platform?: string | null
    profile?: BotProfileConfigDto | null
    connection?: BotConnectionInputDto | null
    baseHash?: string | null
  }
  /** 删除一个停止中的 Bot；运行中拒绝（先 stop）。 */
  'bot.delete': { botId: string; baseHash?: string | null }
  /** 只写每 Bot 配置档。 */
  'bot.profile-set': { botId: string; profile: BotProfileConfigDto; baseHash?: string | null }
  /**
   * 把角色库选中的人设写回 `hbot.json`（wire `bot_persona_set`）。
   *
   * `baseHash` 是上次 `bot.profile` 返回的 `manifestHash`；带上它时外部改动会被拒绝。
   */
  'bot.persona-set': {
    botId: string
    persona: BotPersona
    baseHash?: string | null
  }
  /** 保存清单的 capabilities / permissions（wire `bot_manifest_set`）。 */
  'bot.manifest-set': {
    botId: string
    capabilities: unknown
    permissions: unknown
    baseHash?: string | null
  }
  /** 宿主进程 CPU / 内存 / 运行时长（wire `host_process`）；未提供端口与延迟。 */
  host_process: Record<never, never>
  /** 当前项目每个 bot 的适配器连接状态（wire `adapter_list`）；不联网、不读凭据。 */
  adapter_list: Record<never, never>
  'bot.start': { botId: string }
  'bot.stop': { botId: string }
  /**
   * 列出某个 bot 已登记的会话（wire `bot_conversations`）。
   *
   * 键名直接用 wire 的 snake_case（`generated/Command.ts` 的 `"bot_conversations"`）：
   * 试跑这条链路是照着契约新加的，没有再绕一层点号别名。
   *
   * **空数组是合法结果**（这个 bot 还没有会话），所以它走 `callWire` 而不是
   * `callWireVoid` —— 与 `diagnostics` 同一个先例：能返回数据的调用不能吞掉 `data`。
   */
  bot_conversations: { botId: string }
  /**
   * 列当前项目的全部功能包（wire `project_features`）。
   *
   * 只读项目清单，不依赖 bot / conversation；`defaultEnabled` 只是新会话默认值。
   */
  project_features: Record<never, never>
  /**
   * 列出某个会话里全部功能包及本会话状态（wire `bot_features`）。
   *
   * 项目没有 `src/features/` 时返回空数组；坏清单在编译/加载时报错，不会被静默跳过。
   */
  bot_features: { botId: string; conversationId: string }
  /**
   * 打开/关闭一个功能包，或改它的配置（wire `bot_feature_set`）。
   *
   * `config: null` = 保留原配置；传对象则整体覆盖。返回写入后的完整列表。
   */
  bot_feature_set: {
    botId: string
    conversationId: string
    featureId: string
    enabled: boolean
    config: Record<string, unknown> | null
  }
  /**
   * 删除本会话的功能包覆盖（wire `bot_feature_reset`）。
   *
   * 覆盖不存在时也成功；返回删除后的完整列表。功能包 id 仍须存在于项目清单。
   */
  bot_feature_reset: { botId: string; conversationId: string; featureId: string }
  /**
   * 列当前 Bot 的功能包默认开关与配置（wire `bot_feature_defaults`）。
   *
   * 跨会话共享；`updatedAt === null` 表示仍跟随项目清单的 `defaultEnabled`。
   */
  bot_feature_defaults: { botId: string }
  /**
   * 改当前 Bot 的功能包默认开关或配置（wire `bot_feature_default_set`）。
   *
   * `config: null` = 保留原默认配置；传对象则整体覆盖。返回默认层完整列表。
   */
  bot_feature_default_set: {
    botId: string
    featureId: string
    enabled: boolean
    config: Record<string, unknown> | null
  }
  /**
   * 删除当前 Bot 的一条功能包默认，恢复清单 `defaultEnabled`（wire `bot_feature_default_reset`）。
   *
   * 默认不存在时也成功；返回删除后的完整列表。
   */
  bot_feature_default_reset: { botId: string; featureId: string }
  /**
   * 读一个会话的真实收发历史（wire `bot_history`）。
   *
   * 这是平台账本（`inbound` + `outbound`），不是本地试聊文件；时间升序，空数组是合法结果。
   * `outbound.state` 是逐条送达状态；聚合计数仍看 `bot_runtime`。
   */
  bot_history: { botId: string; conversationId: string; limit: number }
  /**
   * 往某个会话注入一条模拟消息（wire `bot_inject`）。
   *
   * 本地平台（`platform: "local"`）不联网、`subscribe()` 永不发事件：bot 代码的
   * `ctx.reply(text)` 会被**逐行**写成 run log，每行前缀 `[reply] `（真源是
   * `crates/hbot-adapters/src/platforms/local/mod.rs` 的 `REPLY_PREFIX`），所以这条
   * 命令只回 `data: null`，试跑的"回复"要从 `run.log` 事件里读（见 `features/tryrun/replies.ts`）。
   */
  bot_inject: { botId: string; conversationId: string; text: string }
  /**
   * 列出某个 bot 最近的**后台作业**（wire `bot_jobs`）。
   *
   * 这是一份**只读快照**：新→旧、`limit` 由核心夹到 200（`MAX_VIEW_LIMIT`），
   * 不派发作业、不改状态、也不结算超时 —— 所以轮询它是安全的。
   * **空数组是合法结果**（这个 bot 还没跑过作业），不能当成"没有数据"的错误。
   */
  bot_jobs: { botId: string; limit: number }
  /**
   * 人工重试一条 failed / cancelled 作业（wire `bot_job_retry`）。
   *
   * 只把这一条改回排队、`attempts` 归零；`done` 不允许重放。
   */
  bot_job_retry: { botId: string; jobId: string }
  /**
   * 人工取消一条 pending 作业（wire `bot_job_cancel`）。
   *
   * 运行中的作业拒绝取消；要停的是 Bot 本身。
   */
  bot_job_cancel: { botId: string; jobId: string }
  /**
   * 列出某个 bot 最近的**会话等待**（wire `bot_waits`）。口径与 `bot_jobs` 完全一致。
   */
  bot_waits: { botId: string; limit: number }
  /**
   * 列出某个 bot 的人工工单（wire `bot_tickets`），**新的在前**。
   *
   * 只读快照：从 `bot_kv` 的 `ticket:` 前缀读取，不改单、不改人工状态。
   * `limit` 由核心夹到 200；坏 JSON 会被跳过，空数组是合法结果。
   */
  bot_tickets: { botId: string; limit: number }
  /**
   * 改一条工单的状态（wire `bot_ticket_set_status`）。
   *
   * `status` 只接受 `open` / `closed` / `cancelled`；`expectedStatus` 是操作前读到的
   * 旧状态，用来挡住并发覆盖。成功后返回完整 `TicketView`。
   */
  bot_ticket_set_status: {
    botId: string
    ticketId: string
    status: string
    expectedStatus: string
  }
  /**
   * 清理一个 RPG 玩家明确列出的对局记录（wire `bot_player_clear_sessions`）。
   *
   * 只删 `rpg:session:` 前缀且以 `:<senderId>` 结尾的键；玩家档案不动。幂等。
   */
  bot_player_clear_sessions: { botId: string; senderId: string; keys: string[] }
  /**
   * 按前缀读当前 Bot 的原始 KV 快照（wire `bot_kv_list`）。
   *
   * 只读，不解析值、不写库；`prefix` 必须非空，`limit` 由核心夹到 20000。
   * 项目自己的读模型（RPG 玩家数据）在 feature 层做归一化。
   */
  bot_kv_list: { botId: string; prefix: string; limit: number }
  /**
   * 读巡检快照（wire `inspection_snapshot`）。
   *
   * 只读聚合：当前项目的 bot 列表 + 每个 bot 的运行指标 + 最近 200 条日志的错误/警告
   * 计数。不派发恢复、不写告警；没有打开项目时 `-32002`。
   */
  inspection_snapshot: Record<never, never>
  /**
   * 处置一个 Bot 的巡检告警（wire `inspection_alert_set`）。
   *
   * `ack` 记录确认时间；`silence` 必须带 1–1440 分钟；`clear` 同时清掉两者。
   * 状态落 `inspection_alert_states`，重启后仍在；新的 error 会让确认/静默重新打开。
   */
  inspection_alert_set: {
    botId: string
    action: InspectionAlertAction
    silenceMinutes?: number | null
  }
  /** 读巡检设置（wire `inspection_settings_get`）；文件不存在返回默认值。 */
  inspection_settings_get: Record<never, never>
  /** 改巡检设置（wire `inspection_settings_set`）；旧 hash 冲突 -32003。 */
  inspection_settings_set: {
    patch: InspectionSettingsPatch
    baseHash?: string | null
  }
  /** 读工坊项目聚合快照（wire `studio_project`）；没有打开项目时 -32002。 */
  studio_project: Record<never, never>
  /** 写工坊当前工作面（wire `studio_surface_set`）；未知值 -32002，`baseHash` 冲突 -32003。 */
  studio_surface_set: {
    surface: string
    baseHash?: string | null
  }
  /** 写工坊项目元数据（wire `studio_project_set`）；patch 语义，`null`/缺省不改。 */
  studio_project_set: {
    brief?: string | null
    success?: string | null
    version?: string | null
    channels?: string[] | null
    limits?: StudioLimitItemDto[] | null
    policy?: string | null
    plan?: StudioPlanItemDto[] | null
    artifacts?: StudioArtifactItemDto[] | null
    checks?: StudioCheckItemDto[] | null
    baseHash?: string | null
  }
  /** 平台能力目录（wire `platform_catalog`）；项目无关、不联网。 */
  platform_catalog: Record<never, never>
  /** 在当前 Bot 的知识源里检索（wire `knowledge_search`）；路径越界/不可读会进 sources.error。 */
  knowledge_search: {
    botId: string
    query: string
    limit: number
  }
  /** 读默认评测用例文件（wire `evaluation_cases_read`）。 */
  evaluation_cases_read: Record<never, never>
  /** 整体保存默认评测用例文件（wire `evaluation_cases_save`）。 */
  evaluation_cases_save: {
    cases: EvaluationCaseViewDto[]
    baseHash: string | null
  }
  /** 跑知识评测用例（wire `evaluation_run`）；`path` 缺省为 `.hbot/eval/cases.json`。 */
  evaluation_run: {
    botId: string
    path?: string | null
  }
  /** 读 Agent 运行账本（wire `agent_run_ledger`）；`limit` 是会话条数。 */
  agent_run_ledger: {
    limit: number
  }
  /** 读本轮 Agent 工具表（wire `agent_tool_list`）；无输入。 */
  agent_tool_list: Record<never, never>
  /** 读项目进程模式（wire `bot_process_model`）；一项目一 runtime 进程。 */
  bot_process_model: Record<never, never>
  /** 写进程模式（wire `bot_process_mode_set`）；`bot` 模式要求项目恰好一个 Bot。 */
  bot_process_mode_set: { mode: string; baseHash?: string | null }
  /** 发布本地版本（wire `release_publish`）；运行中的 Bot 会拒绝。 */
  release_publish: Record<never, never>
  /** 列已安装运行时插件（wire `plugin_list`）；坏清单也会列出（`valid: false`）。 */
  plugin_list: Record<never, never>
  /** 列 `.hbot/plugin-catalog` 里可安装的插件（wire `plugin_catalog`）。 */
  plugin_catalog: Record<never, never>
  /** 从项目内目录安装插件（wire `plugin_install`）；目标已存在 -32003。 */
  plugin_install: { pluginId: string }
  /** 卸载插件（wire `plugin_uninstall`）；只删 `.hbot/plugins/<id>`。 */
  plugin_uninstall: { pluginId: string }
  /** 启停插件（wire `plugin_set_enabled`）；只改清单 `enabled`。 */
  plugin_set_enabled: { pluginId: string; enabled: boolean }
  /** 试跑插件工具（wire `plugin_invoke_tool`）；命令插件按 danger 执行且仍需程序白名单。 */
  plugin_invoke_tool: { pluginId: string; toolId: string; args?: Record<string, unknown> | null }
  /** 列本地版本（wire `release_list`），从新到旧；空数组合法。 */
  release_list: Record<never, never>
  /** 回滚到某个本地版本（wire `release_rollback`）；版本不存在 -32001。 */
  release_rollback: { version: string }
  /** 推到远端 HTTPS 目标（wire `release_deploy`）；token 只从环境变量读。 */
  release_deploy: { version: string; target: string }
  /**
   * 读宿主模型/沙箱设置（`agent.json` 的安全投影）。
   *
   * 文件不存在不是错误：返回默认值 + 空字段，设置页据此显示“未配置”。`apiKey`
   * 只返回存在性；环境变量覆盖只返回变量名。
   */
  settings_get: Record<never, never>
  /** 应用与运行时信息（wire `app_info`）；只读。 */
  app_info: Record<never, never>
  /**
   * 读本地最小指标集（wire `metrics_summary`），固定 30 天窗口。
   * 只读本地表，不联网、不上传；设置页用它做展示与 CSV 导出。
   */
  metrics_summary: Record<never, never>
  /**
   * 读启动台消息曲线（wire `metrics_timeline`），按小时真实分桶。
   * `hours` 允许 1..=168；只返回有消息的桶，不补 0 点。
   */
  metrics_timeline: { hours: number }
  /**
   * 设置某个 Bot 是否随项目打开自动启动（wire `bot_autostart_set`）。
   * 只改 `bots.json` 顶层清单，不立即启动/停止；返回最新 profile。
   */
  bot_autostart_set: { botId: string; autostart: boolean; baseHash?: string | null }
  /**
   * 写宿主模型/沙箱设置。只改给出的字段；校验失败 `-32002`，不会就近取合法值。
   *
   * `settings.apiKey` 是只写字段：新值会写入 `agent.json`，空串删除文件里的值；
   * 返回值仍只给 `apiKeyPresent`，不回显密钥。
   */
  settings_set: { settings: HostSettingsPatchDto }
  /**
   * 读运行日志。
   *
   * `botId: null` = 全项目日志（含没有 bot 归属的 Agent 行，`source: 'agent'`）；
   * 传具体 bot ID 时只看该 bot 的行。
   */
  'logs.tail': { botId: string | null; limit: number }
  /**
   * 发一条消息给 Agent。
   *
   * `sessionId: null` = 新建会话（核心分配 ID 并回传）；之后必须一直带同一个 ID，
   * 否则每句话都会开一个新会话（历史清零）。
   */
  'agent.send': { text: string; sessionId: string | null }
  'agent.cancel': { sessionId: string }
  'agent.approve': { approvalId: string; decision: 'approve' | 'deny'; always: boolean }
  /** 最近 Agent 会话（wire `agent_sessions`）；空数组合法。 */
  agent_sessions: Record<never, never>
  /** 回放一个已落盘的 Agent 会话（wire `agent_session_load`）。 */
  agent_session_load: { sessionId: string }
  /** 删除一个 Agent 会话的持久化文件（wire `agent_session_delete`）；幂等。 */
  agent_session_delete: { sessionId: string }
  /** 按游标翻会话列表（wire `agent_sessions_page`）；`cursor` 为上一页最后一行。 */
  agent_sessions_page: { cursor?: AgentSessionCursorDto | null; limit?: number | null }
  /** 按条数/天数清理会话（wire `agent_sessions_prune`）；默认 dryRun。 */
  agent_sessions_prune: {
    maxCount?: number | null
    maxAgeDays?: number | null
    dryRun?: boolean | null
  }
  'edit.apply': { editId: string; acceptHunks: number[] }
  'edit.reject': { editId: string }
  /**
   * 同步一个文件的断点（**全量覆盖**语义）。
   *
   * `breakpoints` 是该文件当前全部断点（行号 1-based，`condition` 为同步 JS 表达式
   * 或 `null`；空数组 = 移除该文件的断点）。契约见 docs/02-architecture.md §6.5.1
   * 的 `Breakpoints::set`。
   */
  'debug.set-breakpoints': { botId: string; file: string; breakpoints: DebugBreakpointDto[] }
  /** 继续运行到下一个断点（暂停期间核心阻塞等这一条）。 */
  'debug.resume': { botId: string }
  /** 单步：`over` 跳过 / `into` 进入 / `out` 跳出。 */
  'debug.step': { botId: string; kind: StepKindDto }
  /**
   * 打开一个已存在的项目（wire `project_open`）。
   *
   * `path` 是用户粘贴的绝对路径；核心负责规范化并切换 workspace，成功后
   * `workspace.tree` / `fs.read` 立刻指向新项目。失败：`-32002`（路径空 / 不存在 /
   * 不是目录）。**不改变任何磁盘内容**。
   */
  'project.open': { path: string }
  /**
   * 新建项目（wire `project_create`）。
   *
   * 目录不存在就连父目录一起建、空目录直接用；非空目录或同路径已登记 → `-32003`；
   * `name` / `path` 为空、目标是文件 → `-32002`。
   */
  'project.create': { path: string; name: string; template?: string | null; preset?: string | null }
  /**
   * 连接一个已在运行的远程 runtime（wire `project_connect_remote`）。
   *
   * `url` 支持 `ws(s)://`（`http(s)://` 由宿主换协议），`token` 用于 auth 首帧。
   * 成功后返回 `remote://<url>` 连接键；宿主后续把普通命令转发到这条 WS。
   */
  'project.connect_remote': { url: string; token: string }
  /**
   * 列宿主目录（wire `dir_list`）：「打开项目 / 新建项目」的目录选择器用。
   *
   * 与 `workspace.tree` 的区别是**不挂在项目上** —— 选项目的时候还没有项目。所以
   * `path` 是绝对路径、`null` / 空串表示「起点列表」（家目录 / 当前工作目录）；
   * 只读一层、不递归、不读文件内容。`parent` 为 `null` 表示已经在根上。
   */
  'dir.list': { path: string | null }
  /**
   * 读设备会话状态（wire `device_status`，docs/09-device-capability.md §8.1）。
   *
   * `botId` 是设备会话的归属单位；读到的是核心的快照，之后以 `device.status` 事件为准。
   */
  deviceStatus: { botId: string }
  /**
   * 开始一次设备会话（wire `device_grant`）。
   *
   * `sub` 是子能力（`screen` / `ocr` / `input` / `window` / `clipboard`，开放字符串），
   * `allowedApps` 是进程名白名单（**空数组 = 全拒**，不是"无限制"），`minutes` 为 `null`
   * 时用核心默认值，上限 30 分钟（不合法的 sub 或 minutes 超出范围 → `-32002`）。
   */
  deviceGrant: { botId: string; sub: string[]; allowedApps: string[]; minutes: number | null }
  /** 撤销当前 bot 的设备会话（wire `device_revoke`，幂等；没有会话时也算成功）。 */
  deviceRevoke: { botId: string }
  /**
   * Agent 主动请求设备能力（wire `device_request`）。
   *
   * 只落库 + 推 `device.request` 事件给界面，**不**发放任何权限：用户在界面上点「允许」
   * 之后才会走 `deviceGrant`。
   */
  deviceRequest: { botId: string; sub: string[]; reason: string }
  /**
   * 读**宿主级**设备设置（wire `device_settings_get`）。
   *
   * 没有 `botId`：设置属于这台机器（`<data_dir>/device.json`），不属于某次会话；
   * 另一个窗口改了之后以 `device.settings` 事件为准。
   */
  deviceSettingsGet: Record<never, never>
  /**
   * 写宿主级设备设置（wire `device_settings_set`，**全量覆盖**而不是补丁）。
   *
   * 契约里校验失败一律 `-32002`（不认识的能力名、`maxMinutes` 超 30、
   * `defaultMinutes > maxMinutes`、应用名空串），核心不会"就近取一个合法值"响应用户。
   */
  deviceSettingsSet: { settings: DeviceSettingsDto }
  /**
   * 用当前代码重跑历史入站事件（wire `replay_run`）。
   *
   * 回放**不联网、不写库**：核心另起一个全新 isolate 逐条 dispatch，回复只收集在内存里。
   * `from` 是 Unix 毫秒下限（`null` = 不限），`limit` 是条数上限（`null` = 全量；
   * **`0` 是 `-32002`，不等于"全量"**，界面上要自己先拦住，别把 0 发给核心）。
   */
  replay_run: { botId: string; from: number | null; limit: number | null }
  /**
   * 把一批历史入站存成夹具文件（wire `replay_save_fixture`）。
   *
   * 夹具 = 一个 JSON 数组，元素就是 isolate 收到的那份事件（`botId` / `externalId` /
   * `text` / `receivedAt` … 十个键）。存下来之后 `fixtureRun` 可以在**不查库**的情况下
   * 重跑同一批事件，所以它是回归用例：改了 handler 再跑一遍，看回复还在不在。
   *
   * `path` 按项目根解析，**只能落在项目内**（`..`、盘符、项目外绝对路径都是 `-32002`）；
   * 默认位置是 `.hbot/fixtures/<bot>-<时间>.json`（`.hbot/` 是运行数据目录，夹具放那儿
   * 不会被当成源码）。`from` / `limit` 与 `replay_run` 同义，`limit: 0` 同样是 `-32002`。
   */
  replaySaveFixture: { botId: string; from: number | null; limit: number | null; path: string }
  /**
   * 把一份夹具从头跑一遍（wire `fixture_run`）。
   *
   * **不查库、不写库、不联网**：只读 `path` 那个文件，拿当前代码逐条 dispatch，
   * 回复收集在内存里。所以库里没有这个 bot 也照样能跑 —— 这正是它作为回归用例的用处。
   * `botId` 只是日志里的归属标记，不参与任何查询；路径校验与 `replaySaveFixture` 同一套。
   */
  fixtureRun: { botId: string; path: string }
}

export type CommandType = keyof CommandInputs

/** 可分发命令的判别联合：`{ type: 'fs.read', path: '...' }`。 */
export type Command = {
  [K in CommandType]: { type: K } & CommandInputs[K]
}[CommandType]

/** 每个命令的结果。 */
export interface CommandOutputs {
  'workspace.tree': FileNode[]
  'fs.read': ReadFileResult
  'fs.write': WriteFileResult
  /** 新建后的内容；UI 只需要路径与版本，版本沿用 M0 的 0。 */
  'file.create': ReadFileResult
  'file.rename': null
  'file.delete': null
  /** 搜"启停"只回 `data: null`；命中见 `file.search` 事件（上面的说明）。 */
  'search.start': null
  'search.cancel': null
  /** 诊断条目；条目为空表示"没有诊断"，与"命令失败"是两件事（失败会抛 `IpcError`）。 */
  diagnostics: Diagnostic[]
  'bot.list': BotSummary[]
  /** 单个 bot 的运行指标；未运行时的可空字段见 `BotRuntimeView`。 */
  'bot.runtime': BotRuntimeViewDto
  'bot.profile': BotProfileViewDto
  /** 角色扮演只读视图；`active: false` 是正常空态。 */
  'bot.roleplay': BotRoleplayViewDto
  'bot.roleplay-save': BotRoleplaySaveResultDto
  'bot.roleplay-backups': BotRoleplayBackupListDto
  'bot.roleplay-restore': BotRoleplaySaveResultDto
  'bot.roleplay-card-create': BotRoleplaySaveResultDto
  'bot.roleplay-import': BotRoleplayTransferResultDto
  'bot.roleplay-export': BotRoleplayTransferResultDto
  'bot.secret-set': BotSecretStatusViewDto
  'bot.secret-status': BotSecretStatusViewDto
  'bot.model-test': BotModelTestViewDto
  'bot.chat': BotChatReplyDto
  'bot.session-list': BotSessionSummaryDto[]
  'bot.session-create': BotSessionViewDto
  'bot.session-get': BotSessionViewDto
  'bot.session-chat': BotSessionReplyDto
  'bot.session-regenerate': BotSessionReplyDto
  'bot.session-rename': BotSessionSummaryDto
  'bot.session-delete': BotSessionDeleteResultDto
  'bot.create': BotProfileViewDto
  'bot.update': BotProfileViewDto
  'bot.delete': null
  'bot.profile-set': BotProfileViewDto
  'bot.persona-set': BotProfileViewDto
  'bot.manifest-set': BotManifestSaveResultDto
  host_process: HostProcessViewDto
  /** 适配器健康度；`connected: null` = 该平台没有连接概念。 */
  adapter_list: AdapterViewDto[]
  /** 启停只回"命令已接受"（`data: null`）；状态看 `bot.status` 事件。 */
  'bot.start': null
  'bot.stop': null
  /** 会话列表；**空数组是合法结果**（还没登记过会话），不能当成"没有数据"的错误。 */
  bot_conversations: ConversationSummary[]
  /** 项目功能包只读目录；**空数组是合法结果**（项目没有 `src/features/`）。 */
  project_features: ProjectFeatureViewDto[]
  /** 功能包列表；**空数组是合法结果**（项目还没写 `src/features/`）。 */
  bot_features: FeatureView[]
  /** 写入后的完整功能包列表。 */
  bot_feature_set: FeatureView[]
  /** 删除覆盖后的完整功能包列表。 */
  bot_feature_reset: FeatureView[]
  /** 当前 Bot 的功能包默认层；**空数组是合法结果**（项目没有 `src/features/`）。 */
  bot_feature_defaults: FeatureDefaultView[]
  /** 写入后的完整 Bot 默认层列表。 */
  bot_feature_default_set: FeatureDefaultView[]
  /** 删除 Bot 默认后的完整列表。 */
  bot_feature_default_reset: FeatureDefaultView[]
  /** 真实收发历史（时间升序）；**空数组是合法结果**。outbound 不代表已送达。 */
  bot_history: BotHistoryMessageDto[]
  /** 注入只回"命令已接受"（`data: null`）；bot 的回复走 `run.log` 事件。 */
  bot_inject: null
  /** 作业快照（新→旧）；**空数组是合法结果**。 */
  bot_jobs: JobViewDto[]
  /** 重试后的这一条作业。 */
  bot_job_retry: JobViewDto
  /** 取消后的这一条作业。 */
  bot_job_cancel: JobViewDto
  /** 等待快照（新→旧）；同样空数组合法。 */
  bot_waits: WaitViewDto[]
  /** 人工工单快照（新→旧）；来自 KV，不是核心表；空数组合法。 */
  bot_tickets: TicketViewDto[]
  /** 改状态后的这一条工单。 */
  bot_ticket_set_status: TicketViewDto
  /** 实际清掉的对局数；0 表示这些键已经不在了（幂等）。 */
  bot_player_clear_sessions: BotPlayerClearResultDto
  /** 按前缀的原始 KV 快照；坏行由 feature 层跳过，截断看 `truncated`。 */
  bot_kv_list: BotKvSnapshotViewDto
  /** 巡检快照（只读聚合）；`bots: []` 是合法结果（项目里还没有 bot）。 */
  inspection_snapshot: InspectionSnapshotDto
  /** 告警处置只回"命令已接受"（`data: null`）；状态看下一次 `inspection_snapshot`。 */
  inspection_alert_set: null
  /** 巡检设置读模型（含 hash，用于冲突检测）。 */
  inspection_settings_get: InspectionSettingsViewDto
  /** 写入后的完整设置视图（含新 hash）。 */
  inspection_settings_set: InspectionSettingsViewDto
  /** 工坊项目聚合快照；没有项目时命令失败（不是返回空对象）。 */
  studio_project: StudioProjectViewDto
  studio_surface_set: StudioSurfaceViewDto
  studio_project_set: StudioSurfaceViewDto
  platform_catalog: PlatformCatalogEntryDto[]
  knowledge_search: KnowledgeSearchResultDto
  evaluation_cases_read: EvaluationCasesViewDto
  evaluation_cases_save: EvaluationCasesViewDto
  evaluation_run: EvaluationReportDto
  agent_run_ledger: AgentRunLedgerDto
  /** Agent 工具表只读视图；不含执行结果。 */
  agent_tool_list: AgentToolListDto
  /** 发布返回新版本记录；制品在应用数据区，不在项目里。 */
  release_publish: ReleaseViewDto
  bot_process_model: BotProcessViewDto
  bot_process_mode_set: BotProcessViewDto
  plugin_list: PluginViewDto[]
  plugin_catalog: PluginCatalogEntryViewDto[]
  plugin_install: PluginViewDto
  plugin_uninstall: null
  plugin_set_enabled: PluginViewDto
  plugin_invoke_tool: PluginInvokeResultDto
  release_list: ReleaseViewDto[]
  /** 回滚返回被写回的版本记录；写入后项目源码变更经 `project.changed` 通知。 */
  release_rollback: ReleaseViewDto
  /** 部署只表示目标端回了 2xx；不代表远端已启动或健康。 */
  release_deploy: DeployResultDto
  /** 日志行（核心按从旧到新返回，最新一行在末尾；面板按原顺序渲染）。 */
  'logs.tail': RunLogDto[]
  'agent.send': AgentSendResult
  'agent.cancel': null
  'agent.approve': null
  /** 最近会话（新→旧）；空数组合法。 */
  agent_sessions: AgentSessionSummaryDto[]
  /** 旧会话回放：用户/助手文本 + 工具卡历史。 */
  agent_session_load: AgentSessionViewDto
  /** 删除持久化文件；文件不存在也成功。 */
  agent_session_delete: null
  /** 下一页会话（新→旧）；空数组合法。 */
  agent_sessions_page: AgentSessionSummaryDto[]
  /** 清理预演/结果；默认 `dryRun` 不删文件。 */
  agent_sessions_prune: AgentSessionPruneResultDto
  'edit.apply': null
  'edit.reject': null
  'debug.set-breakpoints': null
  'debug.resume': null
  'debug.step': null
  /** 规范化后的项目根（见 `ProjectOpenResult`：核心只回路径）。 */
  'project.open': ProjectOpenResult
  /** 新建出来的项目摘要（`path` 是规范化根，`entry` 形如 `src/main.ts`）。 */
  'project.create': ProjectSummaryDto
  /** 远程连接键 `remote://<url>`（与 `project.open` 同形状）。 */
  'project.connect_remote': ProjectOpenResult
  /** 一层目录 + 往上走的路（`path` 空串 = 起点列表，此时 `parent` 为 `null`）。 */
  'dir.list': DirListingDto
  /**
   * 当前会话状态。`state: 'none'`（从未开始）是**正常返回值**，不是错误；
   * `remainingMs` 是倒计时的唯一起点（别用 `deadline` 减本机时钟）。
   */
  deviceStatus: DeviceStatusDto
  /** 授权成功后的会话（拿它覆盖 `status`，不必再等一次 `device.status`）。 */
  deviceGrant: DeviceStatusDto
  /** 撤销只回"命令已接受"（`data: null`）；状态以随后的 `device.status` 事件为准。 */
  deviceRevoke: null
  /** 请求只回"已经转给用户"（`data: null`）；结果走 `device.request` 事件与后续授权。 */
  deviceRequest: null
  /**
   * 宿主级设置。`capabilities` 空 = 全拒、`allowedApps` 空 = **不设上限**（语义故意相反）。
   */
  deviceSettingsGet: DeviceSettingsDto
  /**
   * 写入后的**生效设置**（`DeviceSettings` 的 dto 注释写明了它是 set 的 `data`）：
   * 核心可能沿用默认值或规范化大小写，界面用它覆盖本地那份，不再猜。
   */
  deviceSettingsSet: DeviceSettingsDto
  /** 宿主模型/沙箱设置的安全投影（密钥只给存在性）。 */
  settings_get: HostSettingsViewDto
  /** 本地最小指标集；`windowDays` 恒为 30。 */
  metrics_summary: MetricsSummaryDto
  /** 启动台消息曲线；没有消息时 `points` 为空。 */
  metrics_timeline: MetricsTimelineDto
  /** 自动启动开关写回后的最新 Bot 档案。 */
  bot_autostart_set: BotProfileViewDto
  /** 应用与运行时信息；只读。 */
  app_info: AppInfoDto
  /** 写入后的设置视图；有环境变量覆盖时以 `envOverrides` 为准。 */
  settings_set: HostSettingsViewDto
  /**
   * 回放报告：`entries` 是逐条事件的对账结果，`*Events` / `same` / `extra` / … 是它的汇总。
   * 报告是**一次性**返回值（回放没有事件流），所以失败只可能是一条 `IpcError`。
   */
  replay_run: ReplayReportDto
  /**
   * 存好的夹具：`path` 是核心回显的（规范化后的）项目内路径，`events` 是写进去的事件条数。
   * 界面拿 `events` 告诉用户"存了几条"，不要自己数 —— 截断（`limit`）发生在核心那边。
   */
  replaySaveFixture: SavedFixtureDto
  /**
   * 夹具重跑报告：`entries` 是逐条明细（`index` / `externalId` / `replies` / `error`），
   * `errors` 是抛错条数。与 `ReplayReport` 不同，它**没有历史可比**（夹具里只有入站），
   * 所以只有"回了什么"和"哪条炸了"，没有一致/有差异这一档。
   */
  fixtureRun: FixtureRunReportDto
}

/**
 * 旧的真实后端接入点（M0 遗留）：页面加载前挂 `window.__HBOT__ = { dispatch }`。
 *
 * Tauri 桌面壳不再走这条路径 —— 它由 `ipc-tauri.ts` 直接对 `__TAURI_INTERNALS__` 说话。
 */
export interface HbotBridge {
  dispatch(command: Command): Promise<unknown>
}

declare global {
  interface Window {
    __HBOT__?: HbotBridge
  }
}

/** 是否已接入真实后端（Tauri IPC 或 `hbot serve` 注入的桥）。 */
export function hasBridge(): boolean {
  if (isTauriRuntime()) return true
  return typeof window !== 'undefined' && window.__HBOT__ !== undefined
}

export function runtimeMode(): 'tauri' | 'mock' {
  return hasBridge() ? 'tauri' : 'mock'
}

/** 核心推送的事件（`crates/hbot-rpc/src/dto/event.rs` 的生成物，勿手改）。 */
export type CoreEvent = CoreEventDto

export type CoreEventHandler = (event: CoreEvent) => void

/**
 * 订阅核心事件（`hbot://event`），返回取消订阅函数。
 *
 * 消费者都在 `app/use-core-events.ts` 一处订阅后扇出：`run-store`（`bot.status` / `run.log`）、
 * `agent-store`（`agent.*` / `approval.request`）、`search-store`（`file.search`）——
 * store 之间不许互相 import（AGENTS.md §0.10）。
 *
 * 纯浏览器 dev 没有 `hbot://event` 通道，但 mock 后端有自己的事件总线（`search_start`
 * 会推 `file.search`），所以 mock 分支订阅的是它而不是空订阅 —— 否则搜索面板在唯一
 * 能跑的模式下永远是空的。旧桥（`window.__HBOT__`）本来就不产出事件，仍由 Tauri 分支
 * 之外的路径落到空订阅。
 * 订阅失败会 `log.error` 留痕，而不是让整个 IDE 静默失去实时性。
 */
export function onEvent(handler: CoreEventHandler): () => void {
  if (!isTauriRuntime()) return subscribeMockEvents(handler)

  let unsubscribe: (() => void) | undefined
  let cancelled = false

  void subscribeCoreEvents(handler)
    .then((off) => {
      if (cancelled) {
        off()
        return
      }
      unsubscribe = off
    })
    .catch((error: unknown) => {
      // 桌面端最常见的原因是 `crates/hbot-desktop/capabilities/default.json` 缺 `core:default`：
      // 那时 `plugin:event|listen` 被 ACL 拒，事件一条都到不了，而 UI 上一切看起来正常（坑 162）。
      log.error('[ipc] 订阅核心事件失败（桌面端通常是 capabilities 缺 core:default）', error)
    })

  return () => {
    cancelled = true
    unsubscribe?.()
  }
}

/**
 * 唯一分发入口。UI 任何动作都必须经这里，不直接 fetch / invoke / 改多个 store。
 *
 * 错误一律抛 `IpcError`（带 `code` / `detail`），调用方的 catch 会把它变成
 * 用户可见的错误条；**不存在"出错但返回空结果"的分支** —— 未实现的命令由
 * `ipc-tauri.ts` 抛「该功能未上线」，绝不返回空数据让界面显示成成功。
 */
export async function dispatch<T extends Command>(command: T): Promise<CommandOutputs[T['type']]> {
  const bridge = typeof window === 'undefined' ? undefined : window.__HBOT__
  if (bridge) {
    const result = await bridge.dispatch(command)
    return result as CommandOutputs[T['type']]
  }
  if (isTauriRuntime()) {
    return (await dispatchViaTauri(command)) as CommandOutputs[T['type']]
  }
  // 浏览器 mock 是几十 KB 的开发后端，只在真正走到这一步时才加载：
  // 桌面端有 bridge / Tauri 分支，首屏不必为它付体积。
  const { mockDispatch } = await import('./ipc-mock')
  // mock 返回的是命令结果联合类型；按 T 收窄由调用方的判别字段保证。
  return (await mockDispatch(command)) as CommandOutputs[T['type']]
}