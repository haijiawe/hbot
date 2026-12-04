use super::*;
use hbot_core::*;
use serde::{Deserialize, Serialize};

/// 一个本地发布版本（`release_publish` / `release_list` / `release_rollback` 的 `data` 元素）。
///
/// 这是**本地版本库**，不是远端发布：制品留在 `<data_dir>/releases/<project>/vN/`，
/// 不推送、不托管、没有渠道/灰度/签名。`artifactHash` 覆盖发布时的源文件（不含
/// `bots.json` 等配置），回滚会先重算哈希再写回，避免拿被篡改的包覆盖项目。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseView {
    /// 版本号，单调递增的 `v1`、`v2`……
    pub version: String,
    /// 发布时间。
    pub created_at: Timestamp,
    /// 制品内容哈希（相对路径 + 文件字节的 blake3）。
    pub artifact_hash: String,
    /// `hbot.json` 内容哈希；清单文件不存在时为空串。
    pub manifest_hash: String,
    /// 制品中的文件数。
    pub file_count: u32,
    /// 制品总字节数。
    pub size_bytes: u64,
    /// 发布时 Bot 登记身份的 blake3 指纹（id / name / platform）；旧记录或没有
    /// 配置时为空串。
    ///
    /// 只记登记指纹，不复制文件：发布制品仍不含 token / clientSecret，指纹也
    /// 不覆盖这些凭据，避免成为密钥的离线校验器。
    #[serde(default)]
    pub bots_hash: String,
    /// 发布时 `bots.json` 声明的 Bot 数；旧记录为 0。
    #[serde(default)]
    pub bots_count: u32,
}

/// 工坊项目预算说明的一行（`.hbot/studio.json` 的 `limits`）。
///
/// **不是运行时限额**：它只是项目自己的预算说明，后端不改写、不执行；真正的
/// 权限与预算仍以 `hbot.json` 的 `permissions` 为准。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioLimitItem {
    /// 预算项名，例如 `日 token` / `并发会话`。
    pub key: String,
    /// 预算值（自由文本；后端不解析成数字）。
    pub value: String,
}

/// 工坊计划的一步（`.hbot/studio.json` 的 `plan`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioPlanItem {
    /// 稳定 id（UI 生成；同一项目内唯一）。
    pub id: String,
    /// 步骤标题。
    pub title: String,
    /// `todo` / `doing` / `done` / `blocked`。
    pub status: String,
    /// 备注。
    pub note: String,
}

/// 工坊制品登记（`.hbot/studio.json` 的 `artifacts`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioArtifactItem {
    /// 稳定 id。
    pub id: String,
    /// 项目内相对路径。
    pub path: String,
    /// 制品类型，例如 `release` / `source` / `fixture`。
    pub kind: String,
    /// 备注。
    pub note: String,
}

/// 工坊检查项（`.hbot/studio.json` 的 `checks`）。
///
/// **手工维护**：这些状态不是执行结果，后端没有 runner；UI 必须写清“手工维护”。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioCheckItem {
    /// 稳定 id。
    pub id: String,
    /// 检查项名。
    pub name: String,
    /// `unknown` / `pass` / `fail` / `skip`。
    pub status: String,
    /// 详情。
    pub detail: String,
}

/// 一个 Agent 执行步骤的只读投影（`StudioProjectView.agentSteps`）。
///
/// 来源是已落盘的工具调用历史，不是另造一份“计划”：每个步骤就是一次真实工具调用，
/// `status` 取 `ToolCallStatus` 的 wire 值。它**不写回** `.hbot/studio.json`，因此不会
/// 覆盖人工维护的 `plan`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioAgentStepView {
    /// 工具调用 id（同一会话内稳定）。
    pub id: String,
    /// 所属 Agent 会话。
    pub session_id: String,
    /// 工具名，例如 `write_file` / `edit_file`。
    pub title: String,
    /// `pending` / `awaiting_approval` / `running` / `succeeded` / `failed` / `cancelled`。
    pub status: String,
    /// 只读摘要；只放项目内相对路径或状态说明，不放参数正文。
    pub detail: String,
    /// 结束时间；未结束时用开始时间。
    pub at: Timestamp,
}

/// 自动汇总的制品（`StudioProjectView.derivedArtifacts`）。
///
/// 来源只有 `release_list` 的真实版本记录与 Agent 成功写文件的工具历史；
/// `path` 为空表示不是项目文件（例如本地发布版本），UI 不应把它当可打开路径。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioDerivedArtifactView {
    /// 稳定 id。
    pub id: String,
    /// 项目内相对路径；发布版本等非文件制品为空串。
    pub path: String,
    /// `release` / `agent-edit`。
    pub kind: String,
    /// 来源标签，例如 `release_list` / `agent`。
    pub source: String,
    /// 一行摘要。
    pub note: String,
    /// 来源记录时间。
    pub at: Timestamp,
}

/// 自动汇总的检查结果（`StudioProjectView.derivedChecks`）。
///
/// 健康检查来自当前 `bot_runtime` 读模型；评测来自 `evaluation_run` 成功后的
/// `.hbot/evaluations.json` 摘要。没有 runner 的检查不会在这里伪造 `pass`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioDerivedCheckView {
    /// 稳定 id。
    pub id: String,
    /// 检查项名。
    pub name: String,
    /// `unknown` / `pass` / `fail`。
    pub status: String,
    /// 来源标签，例如 `health` / `evaluation`。
    pub source: String,
    /// 一行证据说明。
    pub detail: String,
    /// 记录时间。
    pub at: Timestamp,
}

/// 一个工坊项目页的聚合读模型（`studio_project` 的 `data`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectView {
    /// 规范化后的项目根（显示用，不参与路径守卫）。
    pub project_root: String,
    /// 项目展示名：优先清单 `name`，否则目录名。
    pub project_name: String,
    /// 源文件数（排除 `.git` / `.hbot` / `node_modules` / `target` 等）。
    pub file_count: u64,
    /// 清单摘要；清单不存在或读不了时为 `null`，原因在 `manifestError`。
    pub manifest: Option<StudioManifestView>,
    /// 清单读取错误；成功时为 `null`。
    pub manifest_error: Option<String>,
    /// 当前项目的 Bot 摘要 + 运行态，一条一个对象，UI 不必再逐 Bot 拉取。
    pub bots: Vec<StudioProjectBotView>,
    /// 上次在工坊里停留的工作面（`.hbot/studio.json` 持久化）；没有记录时为 `workbench`。
    pub surface: String,
    /// 项目简述（`.hbot/studio.json`）；旧文件没有时为空串。
    #[serde(default)]
    pub brief: String,
    /// 验收标准。
    #[serde(default)]
    pub success: String,
    /// 项目版本说明。
    #[serde(default)]
    pub version: String,
    /// 渠道说明（列表，不按逗号拆）。
    #[serde(default)]
    pub channels: Vec<String>,
    /// 项目预算说明。
    #[serde(default)]
    pub limits: Vec<StudioLimitItem>,
    /// 项目策略说明。
    #[serde(default)]
    pub policy: String,
    /// 计划步骤。
    #[serde(default)]
    pub plan: Vec<StudioPlanItem>,
    /// 制品登记。
    #[serde(default)]
    pub artifacts: Vec<StudioArtifactItem>,
    /// 检查项（手工维护）。
    #[serde(default)]
    pub checks: Vec<StudioCheckItem>,
    /// Agent 工具步骤（只读；来自已落盘的工具历史）。
    #[serde(default)]
    pub agent_steps: Vec<StudioAgentStepView>,
    /// 自动汇总的制品（release 版本 + Agent 文件变更）。
    #[serde(default)]
    pub derived_artifacts: Vec<StudioDerivedArtifactView>,
    /// 自动汇总的检查（健康态 + 最近一次评测）。
    #[serde(default)]
    pub derived_checks: Vec<StudioDerivedCheckView>,
    /// 工作室状态文件的内容哈希；写 `studio_surface_set` 时作为 `baseHash`。
    pub studio_hash: Option<String>,
    /// 工作室状态文件读取错误；没有文件或成功时为 `null`。
    pub studio_error: Option<String>,
}

/// `studio_surface_set` 的返回：写入后的工作面与文件哈希。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioSurfaceView {
    /// 规范化后的工作面 id。
    pub surface: String,
    /// 写入后的 `.hbot/studio.json` 内容哈希；用于下一次写回的冲突检测。
    pub studio_hash: String,
}

/// `StudioProjectView` 里的清单摘要。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioManifestView {
    /// 清单里的项目名。
    pub name: String,
    /// 生效入口（相对路径）。
    pub entry: String,
    /// 平台标识。
    pub platform: String,
    /// `hbot.json` 内容哈希。
    pub manifest_hash: String,
}

/// `StudioProjectView` 里的一个 Bot。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectBotView {
    /// `bot_list` 的摘要。
    pub summary: BotSummary,
    /// `bot_runtime` 的运行态。
    pub runtime: BotRuntimeView,
}

/// 平台目录里的一行（`platform_catalog` 的 `data` 元素）。
///
/// `status` 只有两种：`native` 表示本项目里真有适配器实现，`catalog` 表示只做目录
/// 登记、当前运行时不可用。**目录可见不等于能连**：`catalog` 的条目在 `bots.json`
/// 里仍会被配置校验拒绝，UI 必须原样显示 `note`，不能把它画成可用平台。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCatalogEntry {
    /// 平台 id（与 `bots.json` 的 `platform` 同一套拼写）。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// `native` / `catalog`。
    pub status: String,
    /// 原生适配器名；`catalog` 时为 `null`。
    pub adapter: Option<String>,
    /// 建 Bot 时要填的连接字段名；没有连接概念时为空。
    pub connection_fields: Vec<String>,
    /// 适配器支持的能力标签（发送、接收、健康探测等）。
    /// `group:<action>` 是群管动作标签；没有该标签表示适配器没实现这个动作。
    pub capabilities: Vec<String>,
    /// 一行说明；`catalog` 必须写明“目录可见、运行时不可用”。
    pub note: String,
}

/// 一条知识源（`knowledge_search` 返回的 `sources` 元素）。
///
/// `path` 是项目内相对路径；`exists=false` 时 `error` 说明原因，检索会跳过它。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSourceView {
    /// 稳定 id（`bots.json` 的 `knowledge[].id`）。
    pub id: String,
    /// 项目内相对路径。
    pub path: String,
    /// 人写的说明。
    pub description: Option<String>,
    /// 文件当前是否存在且可读。
    pub exists: bool,
    /// 文件字节数；不存在时为 `null`。
    pub bytes: Option<u64>,
    /// 读取失败原因；正常为 `null`。
    pub error: Option<String>,
}

/// 一条知识命中。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeHit {
    /// 命中的知识源 id。
    pub source_id: String,
    /// 项目内相对路径。
    pub path: String,
    /// 命中段落原文（已按字符截断）。
    pub snippet: String,
    /// 关键词命中次数；越大越相关。
    pub score: u32,
}

/// `knowledge_search` 的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSearchResult {
    /// Bot ID。
    pub bot_id: BotId,
    /// 原样回显的查询。
    pub query: String,
    /// 这个 Bot 登记的全部知识源（含不可读的）。
    pub sources: Vec<KnowledgeSourceView>,
    /// 按相关度从高到低；最多 `limit` 条。
    pub hits: Vec<KnowledgeHit>,
    /// 实际扫描的段落数。
    pub scanned_chunks: u32,
}

/// 一条评测用例的执行结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationCaseResult {
    /// 用例名（缺省时用查询原文）。
    pub name: String,
    /// 查询。
    pub query: String,
    /// 是否通过：至少一条命中包含任一 `expect` 片段。
    pub passed: bool,
    /// 失败原因 / 跳过原因。
    pub reason: Option<String>,
    /// 实际命中（最多 3 条，便于界面核对）。
    pub hits: Vec<KnowledgeHit>,
}

/// 一条可编辑的评测用例。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationCaseView {
    /// 用例名；空串时界面按查询原文显示。
    #[serde(default)]
    pub name: String,
    /// 查询。
    pub query: String,
    /// 通过判据：命中片段需包含其中任意一项。
    #[serde(default)]
    pub expect: Vec<String>,
}

/// `evaluation_cases_read` / `evaluation_cases_save` 的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationCasesView {
    /// 实际使用的项目内相对路径。
    pub path: String,
    /// 用例列表；文件不存在时为空。
    pub cases: Vec<EvaluationCaseView>,
    /// 文件内容的 blake3 哈希；文件不存在时为空串。
    pub hash: String,
}

/// `evaluation_run` 的结果。
///
/// 评测是**真跑**：逐条查询当前 Bot 的知识源，按 `expect` 片段判定，不按序号造结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationReport {
    /// Bot ID。
    pub bot_id: BotId,
    /// 用例总数。
    pub total: u32,
    /// 通过数。
    pub passed: u32,
    /// 失败数。
    pub failed: u32,
    /// 逐条结果。
    pub cases: Vec<EvaluationCaseResult>,
}

/// Agent 运行账本的一行：按会话前缀聚合日志。
///
/// 日志表没有完整的 `session_id` 列，只有 `[session 3f2a1b9c…]` 前缀，所以这里
/// `session` 是**短前缀**，不是可直接传给 `agent_send` 的会话 ID。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunLedgerEntry {
    /// 日志里的会话短前缀（8 字符）。
    pub session: String,
    /// 最近一条日志时间（Unix 毫秒）。
    pub last_at: Timestamp,
    /// 参与聚合的日志行数。
    pub lines: u32,
    /// 工具成功次数。
    pub tool_ok: u32,
    /// 工具失败次数。
    pub tool_failed: u32,
    /// 整轮失败次数。
    pub turn_failures: u32,
    /// 整轮取消次数。
    pub cancellations: u32,
    /// 累计 prompt token。
    pub prompt_tokens: u64,
    /// 累计 completion token。
    pub completion_tokens: u64,
    /// 累计 token。
    pub total_tokens: u64,
    /// 最近一条失败原因；没有为 `null`。
    pub last_error: Option<String>,
}

/// `agent_run_ledger` 的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunLedger {
    /// 按最近活动从新到旧。
    pub entries: Vec<AgentRunLedgerEntry>,
    /// 实际扫描的 Agent 日志行数（`limit` 只限制条目数，不限制扫描量）。
    pub scanned: u32,
}

/// 一个运行时插件工具（`plugin_list` 的 `data` 元素里的 `tools`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginToolView {
    /// 插件内工具 id。
    pub id: String,
    /// 展示名。
    pub label: String,
    /// 说明。
    pub description: String,
    /// 风险：`read` / `write` / `command` / `network` / `external`。
    pub risk: String,
    /// 传输：`command` / `http` / `node`。
    pub transport: String,
    /// 单次超时毫秒。
    pub timeout_ms: u64,
    /// 是否声明了参数 schema。
    pub has_schema: bool,
}

/// 一个已安装的运行时插件（`plugin_list` / `plugin_install` / `plugin_set_enabled` 的 `data`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    /// 插件 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 版本。
    pub version: String,
    /// 说明。
    pub description: String,
    /// 是否启用。
    pub enabled: bool,
    /// 清单是否合法。
    pub valid: bool,
    /// 清单错误；合法为 `null`。
    pub error: Option<String>,
    /// 工具列表；清单坏时为空。
    pub tools: Vec<PluginToolView>,
    /// 插件目录（项目内相对路径）。
    pub dir: String,
}

/// 可安装目录里的一项（`plugin_catalog` 的 `data` 元素）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginCatalogEntryView {
    /// 插件 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 版本。
    pub version: String,
    /// 说明。
    pub description: String,
    /// 是否已安装。
    pub installed: bool,
    /// 目录里的清单错误；合法为 `null`。
    pub error: Option<String>,
}

/// 一次插件工具试跑结果（`plugin_invoke_tool` 的 `data`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginInvokeResult {
    /// 插件 id。
    pub plugin_id: String,
    /// 工具 id。
    pub tool_id: String,
    /// 是否成功。
    pub ok: bool,
    /// 墙钟耗时。
    pub duration_ms: u64,
    /// 工具输出（最多 64 KiB）。
    pub output: String,
    /// 失败原因；成功为 `null`。
    pub error: Option<String>,
}

/// 一次远端部署的结果（`release_deploy` 的 `data`）。
///
/// 只表示**目标端回了 2xx**；它不代表远端已经启动或健康。远端返回体最多读 64 KiB 用于报错。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DeployResult {
    /// 被部署的本地版本号。
    pub version: String,
    /// 规范化后的目标 URL。
    pub target: String,
    /// 目标端 HTTP 状态码。
    pub status: u16,
    /// 上传文件数。
    pub file_count: u32,
    /// 上传字节数（解码后）。
    pub size_bytes: u64,
    /// 上传前核对过的制品哈希。
    pub artifact_hash: String,
    /// 请求墙钟耗时。
    pub duration_ms: u64,
}
