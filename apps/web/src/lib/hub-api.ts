/**
 * 启动台 / 工坊的语义读入口（P0-08）。
 *
 * 这不是第二套契约：类型仍来自 `lib/ipc.ts`，底层仍是 `dispatch`。它只把
 * “启动台会用到哪几条读命令”收在一处，页面不各自拼 wire 命令名；写命令也先
 * 在这里过一遍，避免每个面板自己解释 `apiKey` / `envOverrides` 的语义。
 *
 * 不缓存、不持有 store：调用方拿返回值自己决定放进哪个 store。浏览器 dev 时
 * `dispatch` 自动走 `ipc-mock`，这些函数不需要另一套 mock 分支。
 */

import type {
  CommandInputs,
  AdapterView,
  AppInfo,
  BotChatMessage,
  BotChatReply,
  BotConnectionInput,
  BotKvSnapshotView,
  BotPlayerClearResult,
  BotPersona,
  BotProfileConfig,
  BotProfileView,
  BotManifestSaveResult,
  BotRoleplayBackupList,
  BotRoleplayCardDraft,
  BotRoleplaySaveResult,
  BotRoleplaySection,
  BotRoleplayTransferKind,
  BotRoleplayTransferResult,
  BotRoleplayView,
  BotModelTestView,
  BotSecretStatusView,
  BotSessionDeleteResult,
  BotSessionReply,
  BotSessionSummary,
  BotSessionView,
  BotProcessView,
  HostProcessView,
  HostSettingsPatch,
  HostSettingsView,
  InspectionAlertAction,
  InspectionSettingsPatch,
  InspectionSettingsView,
  InspectionSnapshot,
  MetricsSummary,
  MetricsTimeline,
  ReleaseView,
  StudioProjectView,
  StudioSurfaceView,
  TicketView,
  PlatformCatalogEntry,
  ProjectFeatureView,
  FeatureDefaultView,
  KnowledgeSearchResult,
  EvaluationCaseView,
  EvaluationCasesView,
  EvaluationReport,
  AgentRunLedger,
  AgentToolList,
  DeployResult,
  PluginCatalogEntryView,
  PluginInvokeResult,
  PluginView,
} from './ipc'
import { dispatch } from './ipc'

/** 当前项目每个 Bot 的适配器健康度（不联网、不读凭据）。 */
export function listAdapters(): Promise<AdapterView[]> {
  return dispatch({ type: 'adapter_list' })
}

/** 一个 Bot 的项目级资料：人设 + 已声明能力；清单读不了时带 `manifestError`。 */
export function getBotProfile(botId: string): Promise<BotProfileView> {
  return dispatch({ type: 'bot.profile', botId })
}

/**
 * 按前缀读当前 Bot 的原始 KV 快照（只读）。
 *
 * 这是项目读模型的底层入口，不解析业务语义；玩家数据面板在 feature 层把
 * `rpg:profile:` / `rpg:session:` 归一化。`limit` 由核心夹到 20000。
 */
export function listBotKv(
  botId: string,
  prefix: string,
  limit = 20_000,
): Promise<BotKvSnapshotView> {
  return dispatch({ type: 'bot_kv_list', botId, prefix, limit })
}

/**
 * 改一条人工工单的状态；`expectedStatus` 是操作前从快照里读到的旧值。
 *
 * 工单存在 `bot_kv` 的 `ticket:` 键里，不是核心表；核心只改 `status` 字段并保留
 * 其余字段与 TTL。状态只接受 `open` / `closed` / `cancelled`。
 */
export function setTicketStatus(
  botId: string,
  ticketId: string,
  status: string,
  expectedStatus: string,
): Promise<TicketView> {
  return dispatch({
    type: 'bot_ticket_set_status',
    botId,
    ticketId,
    status,
    expectedStatus,
  })
}

/**
 * 清理一个 RPG 玩家指定的对局记录（只删 `rpg:session:` 键，不动玩家档案）。
 *
 * 调用方传完整 key；核心会再校验前缀和 `:<senderId>` 后缀，避免误删别人的对局。
 */
export function clearPlayerSessions(
  botId: string,
  senderId: string,
  keys: string[],
): Promise<BotPlayerClearResult> {
  return dispatch({ type: 'bot_player_clear_sessions', botId, senderId, keys })
}

/** 读取当前 Bot 的角色扮演只读视图；没有角色卡时返回空态，不补默认角色。 */
export function getBotRoleplay(botId: string): Promise<BotRoleplayView> {
  return dispatch({ type: 'bot.roleplay', botId })
}

/** 保存一个角色扮演编辑区；`baseHash` 来自当前视图，防止覆盖外部改动。 */
export function saveBotRoleplay(
  botId: string,
  section: BotRoleplaySection,
  patch: unknown,
  baseHash?: string | null,
): Promise<BotRoleplaySaveResult> {
  return dispatch({ type: 'bot.roleplay-save', botId, section, patch, baseHash })
}

/** 列出当前 Bot 的写前备份。 */
export function listBotRoleplayBackups(botId: string): Promise<BotRoleplayBackupList> {
  return dispatch({ type: 'bot.roleplay-backups', botId })
}

/** 从备份恢复；调用方必须先停止 Bot。 */
export function restoreBotRoleplay(
  botId: string,
  backupId: string,
): Promise<BotRoleplaySaveResult> {
  return dispatch({ type: 'bot.roleplay-restore', botId, backupId })
}

/** 为还没有角色卡的 Bot 创建第一张卡；已有卡会被后端拒绝。 */
export function createBotRoleplayCard(
  botId: string,
  draft: BotRoleplayCardDraft,
  baseHash?: string | null,
): Promise<BotRoleplaySaveResult> {
  return dispatch({ type: 'bot.roleplay-card-create', botId, draft, baseHash })
}

/** 从项目内文件导入角色卡/世界书；目标自动取唯一文件名，不覆盖已有素材。 */
export function importBotRoleplay(
  botId: string,
  kind: BotRoleplayTransferKind,
  path: string,
  baseHash?: string | null,
): Promise<BotRoleplayTransferResult> {
  return dispatch({ type: 'bot.roleplay-import', botId, kind, path, baseHash })
}

/** 把当前角色卡/世界书导出到项目内文件；目标存在时只有 overwrite 才替换。 */
export function exportBotRoleplay(
  botId: string,
  kind: BotRoleplayTransferKind,
  path: string,
  overwrite: boolean,
): Promise<BotRoleplayTransferResult> {
  return dispatch({ type: 'bot.roleplay-export', botId, kind, path, overwrite })
}

/** 写这个 Bot 的模型 API key；空串清除。返回只含 present/storage 的状态。 */
export function setBotSecret(botId: string, apiKey: string): Promise<BotSecretStatusView> {
  return dispatch({ type: 'bot.secret-set', botId, apiKey })
}

/** 读 key 状态；正文永不进 UI。 */
export function getBotSecretStatus(botId: string): Promise<BotSecretStatusView> {
  return dispatch({ type: 'bot.secret-status', botId })
}

/** 用这个 Bot 当前路由发一次最小探针，确认真能连通。 */
export function testBotModel(botId: string): Promise<BotModelTestView> {
  return dispatch({ type: 'bot.model-test', botId })
}

/** 在 Bot 详情试聊一次；历史由调用方携带，后端不落会话库。 */export function chatBot(botId: string, messages: BotChatMessage[]): Promise<BotChatReply> {
  return dispatch({ type: 'bot.chat', botId, messages })
}

/** 当前 Bot 的正式会话，按最后更新时间降序。 */
export function listBotSessions(botId: string): Promise<BotSessionSummary[]> {
  return dispatch({ type: 'bot.session-list', botId })
}

/** 新建一份正式会话；`greeting` 为空串时建空白会话，缺省则写角色卡 first_mes。 */
export function createBotSession(
  botId: string,
  title?: string | null,
  greeting?: string | null,
): Promise<BotSessionView> {
  return dispatch({ type: 'bot.session-create', botId, title, greeting })
}

/** 读取一份正式会话的完整轮次。 */
export function getBotSession(botId: string, sessionId: string): Promise<BotSessionView> {
  return dispatch({ type: 'bot.session-get', botId, sessionId })
}

/** 在正式会话里发一条消息；后端成功后落盘 user + assistant。 */
export function chatBotSession(
  botId: string,
  sessionId: string,
  text: string,
): Promise<BotSessionReply> {
  return dispatch({ type: 'bot.session-chat', botId, sessionId, text })
}

/** 重新生成最后一条助手回复；失败不改会话文件。 */
export function regenerateBotSession(botId: string, sessionId: string): Promise<BotSessionReply> {
  return dispatch({ type: 'bot.session-regenerate', botId, sessionId })
}

/** 重命名一份正式会话。 */
export function renameBotSession(
  botId: string,
  sessionId: string,
  title: string,
): Promise<BotSessionSummary> {
  return dispatch({ type: 'bot.session-rename', botId, sessionId, title })
}

/** 删除一份正式会话；文件不存在时 `deleted: false`。 */
export function deleteBotSession(
  botId: string,
  sessionId: string,
): Promise<BotSessionDeleteResult> {
  return dispatch({ type: 'bot.session-delete', botId, sessionId })
}

/** 把角色库选中的人设写回 `hbot.json`；`baseHash` 用来拒绝覆盖外部改动。 */
export function setBotPersona(
  botId: string,
  persona: BotPersona,
  baseHash: string | null = null,
): Promise<BotProfileView> {
  return dispatch({ type: 'bot.persona-set', botId, persona, baseHash })
}

/** 保存清单声明的能力与授权；服务端会完整校验，运行中保存需重载生效。 */
export function saveBotManifest(
  botId: string,
  capabilities: unknown,
  permissions: unknown,
  baseHash: string | null = null,
): Promise<BotManifestSaveResult> {
  return dispatch({ type: 'bot.manifest-set', botId, capabilities, permissions, baseHash })
}

/** 新建配置化 Bot（写 `bots.json`，不启动）；连接参数只写。 */
export function createBot(input: {
  name: string
  platform?: string | null
  profile?: BotProfileConfig | null
  connection?: BotConnectionInput | null
  baseHash?: string | null
}): Promise<BotProfileView> {
  return dispatch({ type: 'bot.create', ...input })
}

/** 改名字 / 平台 / 配置档 / 连接参数；只发给出的字段。 */
export function updateBot(input: {
  botId: string
  name?: string | null
  platform?: string | null
  profile?: BotProfileConfig | null
  connection?: BotConnectionInput | null
  baseHash?: string | null
}): Promise<BotProfileView> {
  return dispatch({ type: 'bot.update', ...input })
}

/** 删除一个停止中的 Bot；运行中由核心拒绝。 */
export function deleteBot(botId: string, baseHash: string | null = null): Promise<null> {
  return dispatch({ type: 'bot.delete', botId, baseHash })
}

/** 写某个 Bot 的“随项目打开自动启动”开关；返回最新档案。 */
export function setBotAutostart(
  botId: string,
  autostart: boolean,
  baseHash: string | null = null,
): Promise<BotProfileView> {
  return dispatch({ type: 'bot_autostart_set', botId, autostart, baseHash })
}

/** 只写每 Bot 配置档（人设 / 系统提示 / 模型 / 知识 / 工具策略）。 */
export function setBotProfile(
  botId: string,
  profile: BotProfileConfig,
  baseHash: string | null = null,
): Promise<BotProfileView> {
  return dispatch({ type: 'bot.profile-set', botId, profile, baseHash })
}

/** 宿主进程指标；Bot 与桌面壳同进程，没有每 Bot 的 PID。 */
export function getHostProcess(): Promise<HostProcessView> {
  return dispatch({ type: 'host_process' })
}

/** 宿主模型/沙箱设置的安全投影（`apiKey` 只给存在性）。 */
export function getHostSettings(): Promise<HostSettingsView> {
  return dispatch({ type: 'settings_get' })
}

/** 应用与运行时信息（版本 / 构建号 / 许可证 / 数据目录）。 */
export function getAppInfo(): Promise<AppInfo> {
  return dispatch({ type: 'app_info' })
}

/** 写宿主模型/沙箱设置；只发允许字段，密钥不在 patch 类型里。 */
export function setHostSettings(settings: HostSettingsPatch): Promise<HostSettingsView> {
  return dispatch({ type: 'settings_set', settings })
}

/** 本地最小指标集（固定 30 天窗口）：只读本地表，不上传。 */
export function getMetricsSummary(): Promise<MetricsSummary> {
  return dispatch({ type: 'metrics_summary' })
}

/** 启动台消息曲线（按小时真实分桶）；只返回有消息的桶。 */
export function getMetricsTimeline(hours = 24): Promise<MetricsTimeline> {
  return dispatch({ type: 'metrics_timeline', hours })
}

/** 巡检快照：只读聚合，页面不需要自己拼 `bot_list` + 日志。 */
export function getInspectionSnapshot(): Promise<InspectionSnapshot> {
  return dispatch({ type: 'inspection_snapshot' })
}

/** 确认 / 静默 / 清除一个 Bot 的巡检告警；结果由下一次快照读回。 */
export function setInspectionAlert(
  botId: string,
  action: InspectionAlertAction,
  silenceMinutes: number | null = null,
): Promise<null> {
  return dispatch({ type: 'inspection_alert_set', botId, action, silenceMinutes })
}

/** 读巡检设置（阈值、通知、自动恢复）；文件不存在时后端返回默认值。 */
export function getInspectionSettings(): Promise<InspectionSettingsView> {
  return dispatch({ type: 'inspection_settings_get' })
}

/** 改巡检设置；`baseHash` 用读到的 hash，冲突时后端拒绝 `-32003`。 */
export function setInspectionSettings(
  patch: InspectionSettingsPatch,
  baseHash: string | null,
): Promise<InspectionSettingsView> {
  return dispatch({ type: 'inspection_settings_set', patch, baseHash })
}

/** 工坊项目页的聚合快照：项目根 / 文件数 / 清单摘要 / Bot 摘要 + 运行态。 */
export function getStudioProject(): Promise<StudioProjectView> {
  return dispatch({ type: 'studio_project' })
}

/** 记住工坊当前工作面（写 `.hbot/studio.json`）；未知值会被后端拒绝。 */
export function setStudioSurface(
  surface: string,
  baseHash: string | null = null,
): Promise<StudioSurfaceView> {
  return dispatch({ type: 'studio_surface_set', surface, baseHash })
}

/** 写工坊项目元数据（patch 语义；`null`/缺省字段不改）。 */
export function patchStudioProject(
  patch: CommandInputs['studio_project_set'],
): Promise<StudioSurfaceView> {
  return dispatch({ type: 'studio_project_set', ...patch })
}

/** 平台能力目录：`native` 真有适配器，`catalog` 只登记、运行时不可用。 */
export function getPlatformCatalog(): Promise<PlatformCatalogEntry[]> {
  return dispatch({ type: 'platform_catalog' })
}

/** 项目功能包只读目录：只读 `src/features/<id>/feature.json`，不依赖会话。 */
export function listProjectFeatures(): Promise<ProjectFeatureView[]> {
  return dispatch({ type: 'project_features' })
}

/** 当前 Bot 的功能包默认层：跨会话共享；`updatedAt=null` 表示仍跟随清单。 */
export function listBotFeatureDefaults(botId: string): Promise<FeatureDefaultView[]> {
  return dispatch({ type: 'bot_feature_defaults', botId })
}

/** 改当前 Bot 的功能包默认开关/配置；`config=null` 保留原默认配置。 */
export function setBotFeatureDefault(
  botId: string,
  featureId: string,
  enabled: boolean,
  config: Record<string, unknown> | null,
): Promise<FeatureDefaultView[]> {
  return dispatch({
    type: 'bot_feature_default_set',
    botId,
    featureId,
    enabled,
    config,
  })
}

/** 删除当前 Bot 的功能包默认，恢复清单 `defaultEnabled`；不存在时幂等成功。 */
export function resetBotFeatureDefault(
  botId: string,
  featureId: string,
): Promise<FeatureDefaultView[]> {
  return dispatch({ type: 'bot_feature_default_reset', botId, featureId })
}

/** 在当前 Bot 登记的知识源里检索；不建索引，返回段落原文与路径。 */
export function searchKnowledge(
  botId: string,
  query: string,
  limit = 5,
): Promise<KnowledgeSearchResult> {
  return dispatch({ type: 'knowledge_search', botId, query, limit })
}

/** 读默认评测用例文件；文件不存在时返回空列表，不创建空文件。 */
export function readEvaluationCases(): Promise<EvaluationCasesView> {
  return dispatch({ type: 'evaluation_cases_read' })
}

/** 整体保存默认评测用例文件；`baseHash` 是读取时拿到的版本。 */
export function saveEvaluationCases(
  cases: EvaluationCaseView[],
  baseHash: string | null,
): Promise<EvaluationCasesView> {
  return dispatch({ type: 'evaluation_cases_save', cases, baseHash })
}

/** 跑 `<path>` 里的知识评测用例（默认 `.hbot/eval/cases.json`）。 */
export function runEvaluation(
  botId: string,
  path: string | null = null,
): Promise<EvaluationReport> {
  return dispatch({ type: 'evaluation_run', botId, path })
}

/** Agent 运行账本：从 source=agent 的日志按会话短前缀聚合。 */
export function getAgentRunLedger(limit = 20): Promise<AgentRunLedger> {
  return dispatch({ type: 'agent_run_ledger', limit })
}

/** 本轮 Agent 会装配的工具表（内置 + 已启用插件）；只读，不执行。 */
export function listAgentTools(): Promise<AgentToolList> {
  return dispatch({ type: 'agent_tool_list' })
}

/** 本地发布版本列表（从新到旧）；不是远端发布。 */
export function listReleases(): Promise<ReleaseView[]> {
  return dispatch({ type: 'release_list' })
}

/** 把当前项目源文件冻结成本地版本；运行中的 Bot 会拒绝。 */
export function publishRelease(): Promise<ReleaseView> {
  return dispatch({ type: 'release_publish' })
}

/** 校验制品哈希后写回项目；运行中的 Bot 会拒绝。 */
export function rollbackRelease(version: string): Promise<ReleaseView> {
  return dispatch({ type: 'release_rollback', version })
}

/** 把本地版本推到一个 HTTPS 目标（`hbot.deploy/v1`）；token 只从环境变量读。 */
export function deployRelease(version: string, target: string): Promise<DeployResult> {
  return dispatch({ type: 'release_deploy', version, target })
}

/** 项目进程模式：`project`（多 Bot 共享一个 runtime 进程）/ `bot`（唯一 Bot 独占）。 */
export function getBotProcessModel(): Promise<BotProcessView> {
  return dispatch({ type: 'bot_process_model' })
}

/** 切进程模式；`bot` 模式要求项目恰好一个 Bot，否则核心拒绝。 */
export function setBotProcessMode(mode: string, baseHash?: string | null): Promise<BotProcessView> {
  return dispatch({ type: 'bot_process_mode_set', mode, baseHash: baseHash ?? null })
}

/** 已安装的运行时插件（坏清单也会列出，`valid: false`）。 */
export function listPlugins(): Promise<PluginView[]> {
  return dispatch({ type: 'plugin_list' })
}

/** 项目内 `.hbot/plugin-catalog` 的可安装插件。 */
export function listPluginCatalog(): Promise<PluginCatalogEntryView[]> {
  return dispatch({ type: 'plugin_catalog' })
}

/** 从项目内目录安装插件；目标已存在会失败。 */
export function installPlugin(pluginId: string): Promise<PluginView> {
  return dispatch({ type: 'plugin_install', pluginId })
}

/** 卸载插件：只删 `.hbot/plugins/<id>`。 */
export function uninstallPlugin(pluginId: string): Promise<null> {
  return dispatch({ type: 'plugin_uninstall', pluginId })
}

/** 启停插件：只改清单 `enabled`，保留未知字段。 */
export function setPluginEnabled(pluginId: string, enabled: boolean): Promise<PluginView> {
  return dispatch({ type: 'plugin_set_enabled', pluginId, enabled })
}

/** 试跑插件工具；命令插件按 danger 执行，且程序仍必须在 `hbot.json` 白名单里。 */
export function invokePluginTool(
  pluginId: string,
  toolId: string,
  args: Record<string, unknown> = {},
): Promise<PluginInvokeResult> {
  return dispatch({ type: 'plugin_invoke_tool', pluginId, toolId, args })
}
