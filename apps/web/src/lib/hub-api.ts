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
  BotPersona,
  BotProfileConfig,
  BotProfileView,
  BotModelTestView,
  BotSecretStatusView,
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
  PlatformCatalogEntry,
  KnowledgeSearchResult,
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

/** 把角色库选中的人设写回 `hbot.json`；`baseHash` 用来拒绝覆盖外部改动。 */
export function setBotPersona(
  botId: string,
  persona: BotPersona,
  baseHash: string | null = null,
): Promise<BotProfileView> {
  return dispatch({ type: 'bot.persona-set', botId, persona, baseHash })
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

/** 在当前 Bot 登记的知识源里检索；不建索引，返回段落原文与路径。 */
export function searchKnowledge(
  botId: string,
  query: string,
  limit = 5,
): Promise<KnowledgeSearchResult> {
  return dispatch({ type: 'knowledge_search', botId, query, limit })
}

/** 跑 `<path>` 里的知识评测用例（默认 `.hbot/eval/cases.json`）。 */
export function runEvaluation(
  botId: string,
  path: string | null = null,
): Promise<EvaluationReport> {
  return dispatch({ type: 'evaluation_run', botId, path })
}

/** Agent 运行账本：从 `source = 'agent'` 的日志按会话短前缀聚合。 */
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
