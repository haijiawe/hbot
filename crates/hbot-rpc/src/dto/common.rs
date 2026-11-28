//! 命令与事件共用的载荷类型、结果类型，以及 `Response` / `ApiError`。
//!
//! 这些类型的字段全部 camelCase（`rename_all = "camelCase"`），枚举值全部
//! snake_case，与 [`super::Command`] / [`super::Event`] 的线上风格一致。
//!
//! 三类东西：
//!
//! - **事件载荷**：[`SearchMatch`]、[`Diagnostic`]、[`EditFile`]、[`DiffHunk`]、
//!   [`DebugScope`]、[`StackFrame`]、[`RiskLevel`]、[`LogLevel`]、[`FileChangeKind`]；
//! - **命令结果**：[`AppInfo`]、[`ProjectOpenResult`]、[`ProjectSummary`]、
//!   [`FileContent`]、[`DirEntry`]、[`RunLog`]，作为 [`Response::with_data`] 的
//!   `data`（形状对照见 [`super`] 的表格）；
//! - **传输包装**：[`Response`]、[`ApiError`]。

use std::collections::BTreeMap;

use hbot_core::{
    BotId, BotStatus, ConversationId, HbotError, JobId, SessionId, Timestamp, ToolCall, WaitId,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 调试步进方向（`DebugStep.kind`），语义见 `docs/02-architecture.md` §6.5。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// 同深度下一条语句（step over）。
    Over,
    /// 进入被调用函数（step into）。
    Into,
    /// 回到上一层（step out）。
    Out,
}

/// 审批风险等级（`approval.request.risk`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    /// 只读、项目内、可逆。
    Low,
    /// 写文件、外部只读访问。
    Medium,
    /// 执行命令、项目外写入、访问密钥。
    High,
}

/// 日志级别（`run.log.level`，对应 `tracing` 的五档）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// 追踪（默认不展示）。
    Trace,
    /// 调试。
    Debug,
    /// 信息。
    Info,
    /// 警告。
    Warn,
    /// 错误。
    Error,
}

/// 文件变化类型（`project.changed.kind`，由文件监听去抖后分类）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    /// 新建。
    Created,
    /// 内容或元数据变化。
    Updated,
    /// 删除。
    Deleted,
    /// 重命名 / 移动（旧路径与新路径各发一次）。
    Renamed,
}

/// 一条 bot 摘要（`bot_list` 的 `data` 元素）。
///
/// 字段只取库里真的有的列：`bots` 表提供 `id` / `name` / `platform`，
/// `bot_status` 表提供 `status` / `updated_at`（从未变更为 0）。`status` 是
/// **本进程的活跃态优先**：supervisor 在跑就是 `running`，占位中就是 `starting`；
/// 否则回落库里最后一次落盘的状态——崩溃残留的 `running` 行不会让 UI 以为它活着。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSummary {
    /// Bot ID。
    pub bot_id: BotId,
    /// 展示名（`bots.name`）。
    pub name: String,
    /// 平台（`bots.platform`，如 `onebot11`）。
    pub platform: String,
    /// 当前状态。
    pub status: BotStatus,
    /// 状态最后一次变更的时间（毫秒时间戳）；从未变更为 0。
    pub updated_at: Timestamp,
}

/// 一个 Bot 的平台适配器读模型（`adapter_list` 的 `data` 元素）。
///
/// `connected` 来自适配器自报的 [`hbot_bot::AdapterHealth`]：`true` 已连上、`false`
/// 明确断开、`null` 表示这个平台没有连接概念。`detail` 是一行脱敏说明。
///
/// 可观测字段按适配器能力出现：OneBot 能报端点、连接数、握手耗时与主动 WS ping/pong
/// 往返，QQ 只能报端点、握手耗时与 `op:1`/`op:11` ACK 往返，local 一个都没有。
/// `null` 是“不适用/没读到”，不是 0，也不是凭据；任何端点进这里之前都先脱敏。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AdapterView {
    /// Bot ID。
    pub bot_id: BotId,
    /// Bot 展示名。
    pub name: String,
    /// 平台（`bots.platform`，如 `onebot11`）。
    pub platform: String,
    /// `true` 已连接、`false` 明确断开、`null` 该平台没有连接概念。
    pub connected: Option<bool>,
    /// 脱敏的诊断说明。
    pub detail: Option<String>,
    /// 脱敏后的平台端点（不含 userinfo / query / token）；没有端点概念时为 `null`。
    #[serde(default)]
    pub endpoint: Option<String>,
    /// 当前活连接数；`null` 表示该平台没有这个读数，不是 0。
    #[serde(default)]
    pub connections: Option<u32>,
    /// 距离最近一次入站或成功出站的秒数；启动后还没活动过就是 `null`。
    #[serde(default)]
    pub last_activity_age_sec: Option<u64>,
    /// 最近一次连接/探测耗时（毫秒）；不是实时网络 RTT。
    #[serde(default)]
    pub connect_latency_ms: Option<u64>,
    /// 最近一次协议心跳往返（毫秒）；`null` 表示还没测到或该平台不适用。
    ///
    /// OneBot = 主动 WS `Ping`→`Pong`；QQ 官方 = `op:1`→`op:11` ACK。不是启动握手耗时。
    #[serde(default)]
    pub heartbeat_rtt_ms: Option<u64>,
}

/// 每 Bot 的模型覆盖项。`None` = 跟随宿主 `agent.json` 的模型设置。
///
/// 这不是密钥存储：provider / model 只做选择，API key 仍在系统密钥库。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotModelConfig {
    /// provider 名称；`None` = 跟随宿主。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// 模型名；`None` = 跟随宿主。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// 采样温度；`None` = 跟随宿主。有效范围 0.0..=2.0。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
}

/// 一条知识源引用。`path` 是项目内相对路径，不允许绝对路径或 `..`。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotKnowledgeRef {
    /// 稳定 id（同一 Bot 内唯一）。
    pub id: String,
    /// 项目内相对路径。
    pub path: String,
    /// 展示说明。
    #[serde(default)]
    pub description: String,
}

/// 每 Bot 的工具允许/拒绝清单（名字层面的策略；具体能力仍由 `hbot.json` 的
/// `capabilities` / `permissions` 决定，二者都要过）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotToolPolicy {
    /// 显式允许的工具名；空 = 不额外限制。
    #[serde(default)]
    pub allow: Vec<String>,
    /// 显式拒绝的工具名；优先于 `allow`。
    #[serde(default)]
    pub deny: Vec<String>,
}

/// 每 Bot 的配置档（`bots.json` 的 `profile` 块）。
///
/// 这些字段描述“这个 Bot 是谁、用什么模型、能碰哪些知识/工具”，
/// **不授予沙箱能力**；能力仍由项目的 `hbot.json` 与审批闸决定。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotProfileConfig {
    /// 人设；`None` = 没有配置。旧项目会回落到项目级 `persona`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<BotPersona>,
    /// 系统提示词；空串 = 没有额外提示。
    #[serde(default)]
    pub system_prompt: String,
    /// 模型覆盖项。
    #[serde(default)]
    pub model: BotModelConfig,
    /// 知识源引用。
    #[serde(default)]
    pub knowledge: Vec<BotKnowledgeRef>,
    /// 工具名清单（展示 + 策略）。
    #[serde(default)]
    pub tools: Vec<String>,
    /// 工具允许/拒绝策略。
    #[serde(default)]
    pub permissions: BotToolPolicy,
}

/// 新建 / 更新时的连接参数。密钥只进输入，不出现在任何读模型。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotConnectionInput {
    /// OneBot 11 正向 WebSocket 地址。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// OneBot access token（只写）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// QQ 官方 AppID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    /// QQ 官方 AppSecret（只写）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// 平台侧自身 id（QQ 号）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_id: Option<i64>,
}

/// 一个人设读模型（`hbot.json` 的 `persona`，由 `bot_profile` 返回、`bot_persona_set` 写入）。
///
/// 人设只描述身份与边界，不授予能力；能力仍由 `capabilities` / `permissions` 决定。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotPersona {
    /// 展示名。
    #[serde(default)]
    pub name: String,
    /// 一句话职位。
    #[serde(default)]
    pub title: String,
    /// 自我介绍 / 行为约束摘要。
    #[serde(default)]
    pub summary: String,
    /// 明确不做什么。
    #[serde(default)]
    pub boundaries: Vec<String>,
    /// 主要接入渠道（只做展示）。
    #[serde(default)]
    pub channels: Vec<String>,
    /// 检索标签。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 角色卡来源 id。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// 一个 Bot 的资料视图（`bot_profile` / `bot_create` / `bot_update` / `bot_profile_set` 的 `data`）。
///
/// 身份字段来自 `bot_list`，每 Bot 配置来自 `bots.json` 的 `profile`，已声明能力来自项目
/// `hbot.json`。`manifest_error` / `profile_error` 分别表示清单或每 Bot配置读不了；
/// 读不了的部分为空，不猜默认值。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotProfileView {
    /// Bot ID。
    pub bot_id: BotId,
    /// 展示名。
    pub name: String,
    /// 平台。
    pub platform: String,
    /// 当前状态。
    pub status: BotStatus,
    /// 当前项目根；没有打开项目时为 `null`。
    pub project_root: Option<String>,
    /// `hbot.json` 的项目名；没有清单时为 `null`。
    pub project_name: Option<String>,
    /// 入口模块（项目相对路径）；没有清单时为 `null`。
    pub entry: Option<String>,
    /// **生效**的人设：优先 `bots.json` 的每 Bot profile，缺省回落到项目级 `persona`。
    pub persona: Option<BotPersona>,
    /// `persona` 的来源：`bots`（每 Bot） / `project`（旧项目级） / `null`（没有）。
    pub persona_source: Option<String>,
    /// 每 Bot 配置档；旧项目没有时为 `null`。
    pub profile: Option<BotProfileConfig>,
    /// 每 Bot 配置的读取错误；成功或旧项目没有 profile 时为 `null`。
    pub profile_error: Option<String>,
    /// 已声明能力（`ai`、`kv`、`history`、`jobs:<name>` 等）；没有清单时为空。
    pub capabilities: Vec<String>,
    /// 清单读取错误；成功时为 `null`。
    pub manifest_error: Option<String>,
    /// 清单文件的内容哈希；没有清单时为 `null`。写回人设时作为 `baseHash`，防止覆盖外部改动。
    pub manifest_hash: Option<String>,
    /// `bots.json` 的内容哈希；写每 Bot 配置时作为 `baseHash`。
    pub bots_hash: Option<String>,
}

/// 宿主进程指标（`host_process` 的 `data`）。
///
/// Bot 与桌面壳在同一个进程里，所以这里给的是**宿主进程**的指标，不是每个 Bot
/// 各自一个 PID。端口 / 网络延迟没有通用来源，不在这个视图里伪造。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct HostProcessView {
    /// 宿主进程 PID。
    pub pid: u32,
    /// 进程名。
    pub name: String,
    /// CPU 占用百分比（首次采样可能为 0，下一次刷新才有区间值）。
    pub cpu_percent: f32,
    /// 常驻内存字节数。
    pub memory_bytes: u64,
    /// 虚拟内存字节数。
    pub virtual_memory_bytes: u64,
    /// 进程已运行秒数。
    pub uptime_sec: u64,
}

/// 一个 bot 的运行态读模型（`bot_runtime` 的 `data`，也随 `bot.runtime` 事件推送）。
///
/// 只放当前核心**真的能给出**的字段：`BotSnapshot` 的启动步骤、队列深度、连续失败、
/// 降级标记、outbox 计数，加 `BotRegistry` 的启动时刻、QuickJS isolate 堆占用与
/// isolate 线程 CPU。PID 是宿主进程 PID；CPU 是每个 isolate 自己的 OS 线程 CPU
/// 之和（按 Bot 拆分，不包含宿主 UI / 编译 / DB），不是宿主进程总量。端口由平台
/// 端点表达；**不要用 0 或假值补位**。UI 对 `null` 显示 `—`，表示"核心没有这份
/// 数据"，不是"值就是零"。
///
/// `name` / `platform` 是运行态快照的一部分，避免 UI 为了一张卡再查一次 `bot_list`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRuntimeView {
    /// Bot ID。
    pub bot_id: BotId,
    /// 展示名（`bots.name`；`bots.json` 声明但未落库时用声明值）。
    pub name: String,
    /// 平台（`bots.platform`；缺省按 `onebot11` 补）。
    pub platform: String,
    /// 当前状态（本进程活跃态优先，与 `BotSummary` 同源）。
    pub status: BotStatus,
    /// 本轮启动时刻；未运行时为 `null`。
    pub started_at: Option<Timestamp>,
    /// 已运行秒数；未运行时为 `null`。
    pub uptime_sec: Option<u64>,
    /// 承载这个 Bot 的宿主进程 PID；未运行时为 `null`。
    ///
    /// **不是每 Bot 独立进程**：所有 Bot 都在同一个 hbot 宿主里跑（QuickJS isolate
    /// 隔离，不是进程隔离），所以同时运行的多个 Bot 会看到同一个 PID。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub host_pid: Option<u32>,
    /// 这个 Bot 所有活 isolate 的 QuickJS 堆字节数（`malloc_size` 求和）。
    ///
    /// 未运行时为 `null`；运行中但还没起 isolate（例如刚启动、还没收到消息）为 `0`，
    /// 这是"确实没有活 isolate"，不是缺数据。不含宿主进程本身、WebView、Rust 堆等
    /// 共用内存，所以不能当成整机或整进程的 RSS。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub isolate_memory_bytes: Option<u64>,
    /// 这个 Bot 当前活 isolate 数（0..=2）；未运行时为 `null`。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub isolate_count: Option<u32>,
    /// 这个 Bot 自启动以来的平均 CPU 占用（单核百分比）。
    ///
    /// 分子是各 isolate 的 OS 线程 CPU 之和（只统计命令执行），分母是本轮
    /// `uptime_sec`；所以它是**平均**占用，不是瞬时值。单个 isolate 上限
    /// 100%，两个并发 isolate 可以到 200%，不 clamp。
    ///
    /// 未运行、没有活 isolate、非 Windows 平台为 `null`；不要补 0。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub cpu_percent: Option<f32>,
    /// 会话队列当前深度；未运行时为 `null`（0 是"在跑但队列空"，不是"没跑"）。
    pub queue_depth: Option<u64>,
    /// 最近一次启动的步骤名（供启动台显示进度）；未运行时为空数组。
    pub startup_steps: Vec<String>,
    /// 连续失败次数；未运行时为 `null`。
    pub consecutive_failures: Option<u32>,
    /// supervisor 是否处于降级态；未运行时为 `null`。
    pub degraded: Option<bool>,
    /// 本次启动恢复的 outbound 行数；未运行时为 `null`。
    pub restored_outbound: Option<u64>,
    /// outbox 已发送条数；未运行时为 `null`。
    pub outbox_sent: Option<u64>,
    /// outbox 重试条数；未运行时为 `null`。
    pub outbox_retried: Option<u64>,
    /// outbox 失败条数；未运行时为 `null`。
    pub outbox_failed: Option<u64>,
}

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

/// 一个工坊项目页的聚合读模型（`studio_project` 的 `data`）。
///
/// 只聚合**已经在核心里有真源**的字段：项目根 / 文件数、清单摘要、Bot 摘要与
/// 运行态。评测、发布等面继续用各自的命令，不把不同刷新频率的数据硬塞进一张快照。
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

/// 会话列表里的一行（`agent_sessions`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionSummary {
    /// 会话 ID；继续对话时原样传回 `agent_send`。
    pub session_id: SessionId,
    /// 标题（第一条用户消息截断；当前没有重命名命令）。
    pub title: String,
    /// 最后写入时间（Unix 毫秒）。
    pub updated_at: Timestamp,
    /// 用户 / 助手文本条数（不含 system、tool 与空助手消息）。
    pub message_count: u32,
    /// 本进程里是否正在跑一轮；重启后从持久化加载的会话恒为 `false`。
    pub busy: bool,
}

/// 会话列表的游标：把上一页最后一行的 `updated_at` 与 `session_id` 原样带回
/// 下一页。只靠时间戳会在同毫秒写入时跳行/重行，所以必须带 ID 做稳定排序。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionCursor {
    /// 上一页最后一行的最后写入时间。
    pub updated_at: Timestamp,
    /// 上一页最后一行的会话 ID（同时间戳的次序判据）。
    pub session_id: SessionId,
}

/// 会话保留清理的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionPruneResult {
    /// 是否只是预演（`true` 时不会删除任何文件）。
    pub dry_run: bool,
    /// 命中保留规则、本应删除的会话数（包含因正在运行而跳过的）。
    pub candidates: u32,
    /// 实际删除并移除登记的会话 ID；`dry_run` 时为空。
    pub removed: Vec<SessionId>,
    /// 命中但正在跑回合、被跳过的会话数。
    pub skipped_busy: u32,
}

/// 会话回放里的一条消息角色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum AgentSessionMessageRole {
    /// 用户输入。
    User,
    /// 助手文本（工具调用本身在 `tools` 里，不混进文本）。
    Agent,
    /// 系统行（如“本轮已取消”），不进入模型上下文。
    System,
}

/// 会话回放里的一条消息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionMessage {
    /// 角色。
    pub role: AgentSessionMessageRole,
    /// 文本。
    pub text: String,
    /// 展示时间；新会话逐条记录写入时刻，旧文件回退到会话最后更新时间。
    pub at: Timestamp,
}

/// 一个会话的完整回放（`agent_session_load`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionView {
    /// 会话 ID。
    pub session_id: SessionId,
    /// 标题。
    pub title: String,
    /// 最后写入时间。
    pub updated_at: Timestamp,
    /// 用户/助手文本（按时间顺序）。
    pub messages: Vec<AgentSessionMessage>,
    /// 工具调用历史（按完成顺序）。
    pub tools: Vec<ToolCall>,
}

/// API key 当前实际从哪儿来（设置页只读事实，不猜）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyStorage {
    /// 没有可用的 key。
    Missing,
    /// 环境变量 `HBOT_LLM_API_KEY`（优先级最高；文件里的值被覆盖）。
    Env,
    /// Windows DPAPI 加密的 `agent.key`（只有当前 Windows 用户能解密）。
    Dpapi,
    /// 当前平台没有系统密钥保护，明文保存在 `agent.json`。
    File,
}

/// 宿主模型/沙箱设置的只读视图（`settings_get` 的 `data`）。
///
/// 这是 `<data_dir>/agent.json` 的**安全投影**：`apiKey` 只返回“是否存在”，
/// 永不回显；被环境变量覆盖的字段把变量名列出来，但不把环境变量的值读出来。
/// `baseUrl` / `model` 等文件字段即使没配也允许为空，设置页可以逐步补齐。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct HostSettingsView {
    /// `agent.json` 的绝对路径（只读展示）。
    pub agent_config_path: String,
    /// 文件里的 `baseUrl`；未配置为 `null`。
    pub base_url: Option<String>,
    /// 文件里的 `model`；未配置为 `null`。
    pub model: Option<String>,
    /// 有效上游协议（`openai` / `anthropic`；文件没写时是默认值）。
    pub provider: String,
    /// 单轮最大步数（文件没写时是宿主默认值）。
    pub max_steps: u32,
    /// 沙箱档（`read_only` / `workspace_write` / `danger`）。
    pub sandbox: String,
    /// 命令白名单（空数组 = 一个都不许）。
    pub allowed_programs: Vec<String>,
    /// `apiKey` 是否已配置（环境变量、DPAPI 文件或 `agent.json` 任一存在）；不返回密钥本身。
    pub api_key_present: bool,
    /// key 的实际来源；`file` 表示当前平台没有系统级保护，页面必须明确提示。
    pub api_key_storage: ApiKeyStorage,
    /// 当前进程里会覆盖 `agent.json` 的环境变量名；只列名字，不列值。
    pub env_overrides: Vec<String>,
    /// 文件里存在但当前无法解释的值（设置页据此提示，不替用户改文件）。
    pub warnings: Vec<String>,
}

/// `settings_set` 的可写字段。
///
/// 全部是 `Option`：`None` = 这次不改该字段。`apiKey` 是**只写**字段：可以写入
/// 新的密钥，空字符串表示删除文件里的密钥；读取永远只返回
/// [`HostSettingsView::api_key_present`] 与 [`HostSettingsView::api_key_storage`]，
/// 不回显值。Windows 上写入 DPAPI 的 `agent.key`；非 Windows 没有系统密钥保护，
/// 会明确退回 `agent.json` 明文。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct HostSettingsPatch {
    /// 新 `baseUrl`；必须是 http(s) 地址。
    pub base_url: Option<String>,
    /// 新 `model`；非空。
    pub model: Option<String>,
    /// 新上游协议（`openai` / `anthropic`）。
    pub provider: Option<String>,
    /// 新单轮最大步数；必须大于 0。
    pub max_steps: Option<u32>,
    /// 新沙箱档。
    pub sandbox: Option<String>,
    /// 新命令白名单；整份替换，不是增量合并。
    pub allowed_programs: Option<Vec<String>>,
    /// 只写不回显的 API key；`Some("")` = 清除文件里的密钥。
    pub api_key: Option<String>,
}

/// 巡检告警的人为处置状态。
///
/// `Open` 是当前确有 error/连续失败且没被确认或静默；`Acknowledged` / `Silenced`
/// 只改变“是否继续吵”，不会把 `failing` 计数抹成 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum InspectionAlertPhase {
    /// 没有当前告警。
    Clear,
    /// 有告警且未处置。
    Open,
    /// 已确认；若之后又出现新的 error，会回到 `Open`。
    Acknowledged,
    /// 静默到 `silencedUntil`；到期或出现新 error 后回到 `Open`。
    Silenced,
}

/// 告警处置动作（`inspection_alert_set` 的 `action`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum InspectionAlertAction {
    /// 确认当前告警；之后出现新 error 会重新变为 `Open`。
    Ack,
    /// 静默一段时间；必须带 `silenceMinutes`。
    Silence,
    /// 清除确认与静默，回到按日志/运行状态判定。
    Clear,
}

/// 巡检里的一个 Bot（`inspection_snapshot` 的 `bots` 元素）。
///
/// 所有指标都来自 `bot_runtime` 或最近 `run.log`；没有“心跳”字段，因为当前
/// `BotAdapter` 没有连接状态接口 —— UI 用「最近日志」表达活动，不伪造心跳。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InspectionBotView {
    /// Bot ID。
    pub bot_id: BotId,
    /// 展示名。
    pub name: String,
    /// 平台。
    pub platform: String,
    /// 当前状态。
    pub status: BotStatus,
    /// 已运行秒数；未运行为 `null`。
    pub uptime_sec: Option<u64>,
    /// 队列深度；未运行为 `null`。
    pub queue_depth: Option<u64>,
    /// 连续失败次数；未运行为 `null`。
    pub consecutive_failures: Option<u32>,
    /// 是否降级；未运行为 `null`。
    pub degraded: Option<bool>,
    /// 本次启动恢复的 outbound 行数；未运行为 `null`。
    pub restored_outbound: Option<u64>,
    /// 最近窗口内 error 行数。
    pub recent_errors: u64,
    /// 最近窗口内 warn 行数。
    pub recent_warnings: u64,
    /// 最近窗口内总行数（UI 用它算错误率，不拿 0 当“没有日志”）。
    pub recent_logs: u64,
    /// 最近一条日志的时间；没有日志为 `null`。
    pub last_log_at: Option<Timestamp>,
    /// 最近一条 error 日志的时间；没有 error 为 `null`。用于判断确认是否已过期。
    pub last_error_at: Option<Timestamp>,
    /// 告警处置状态。
    pub alert_phase: InspectionAlertPhase,
    /// 确认时间；未确认为 `null`。
    pub acknowledged_at: Option<Timestamp>,
    /// 静默截止时间；未静默为 `null`。
    pub silenced_until: Option<Timestamp>,
}

/// 巡检快照（`inspection_snapshot` 的 `data`）。
///
/// 这是**只读聚合 + 人为处置状态**：不派发恢复；确认/静默由 `inspection_alert_set`
/// 单独写入，快照只读回。`failing` 仍按“连续失败 > 0 或最近窗口内有 error 行”计数，
/// 不因为确认/静默而减少。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InspectionSnapshot {
    /// 生成时刻。
    pub generated_at: Timestamp,
    /// 每个 Bot 统计的日志窗口条数（当前固定 200）。
    pub window: u32,
    /// 按 Bot 顺序排列的巡检行。
    pub bots: Vec<InspectionBotView>,
    /// 运行中的 Bot 数。
    pub running: u64,
    /// 降级中的 Bot 数。
    pub degraded: u64,
    /// 有连续失败或最近 error 的 Bot 数。
    pub failing: u64,
}

/// 某个 bot 已登记的会话（`bot_conversations` 的 `data` 元素）。
///
/// `kind` 是**开放字符串**（`private` / `group` / `channel`），不是枚举：平台将来多一种
/// 会话形态时不应该逼着这条命令先改 DTO 才能返回。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    /// 会话 ID（本地唯一，`bot_inject` 用它）。
    pub conversation_id: ConversationId,
    /// 平台侧的会话标识（如 `local:default`、群 `group_openid`、QQ 号）。
    pub external_id: String,
    /// 会话形态：`private` / `group` / `channel`。
    pub kind: String,
}

/// 某个 bot 的设备会话快照（`device_status` / `device_grant` 的 `data`，也是
/// `device.status` 事件的载荷）。
///
/// **字段用开放字符串而不是 Rust 枚举**，与 [`ConversationSummary::kind`] 同一个理由：
/// 设备能力是产品面最容易继续长的一处（将来加 `audio` 之类），不该为它先改 DTO。
/// 合法值见 `hbot_core::DeviceCapability::as_str` 与 `DeviceSessionState::as_str`。
///
/// `state` 为 `none` 表示"从来没有过会话"，此时 `sessionId` / `grantedAt` / `deadline`
/// 都是 `null` —— 这一条是给 UI 画状态条用的，别拿它当"过期的会话"。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    /// Bot ID。
    pub bot_id: BotId,
    /// 会话 ID；无会话为 `null`。
    pub session_id: Option<String>,
    /// `none` / `requested` / `active` / `expired` / `revoked` / `denied`。
    pub state: String,
    /// 这个会话**生效的**子能力（清单∩设置∩会话，取交集）。
    pub sub: Vec<String>,
    /// 这个会话允许的应用（映像名，小写）。
    pub allowed_apps: Vec<String>,
    /// 会话开始时间（毫秒）；无会话为 `null`。
    pub granted_at: Option<Timestamp>,
    /// 到期时间（毫秒）；无会话为 `null`。
    pub deadline: Option<Timestamp>,
    /// 剩余毫秒；无会话或已结束时为 `null`（UI 不该自己拿 deadline 减本机时钟）。
    pub remaining_ms: Option<i64>,
}

/// 宿主级设备设置（`device_settings_get` / `device_settings_set` 的 `data`，
/// 也是 `device.settings` 事件的载荷）。
///
/// 这是**这台机器**的设置，不属于某个 bot；某个 bot 能做什么由会话
/// （[`DeviceStatus`]）与清单 `permissions.device` 再收窄。
///
/// `capabilities` 与 `allowedApps` 的空集语义**故意相反**，别"统一"：
/// - `capabilities` 空 = **全拒**（能力是开一类就整类可用，空集必须最严）；
/// - `allowedApps` 空 = **不设上限**（应用是在用户已点头那批里再收窄，
///   若空集也当全拒，用户就得在两处各抄一份名单，最后只会把名单写宽）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSettings {
    /// 总开关。关掉之后，Agent 与 bot 代码的所有设备调用都拒（`HBOT_DEVICE_NOT_ENABLED`）。
    pub enabled: bool,
    /// 允许的子能力（`screen` / `ocr` / `input` / `window` / `clipboard`）；空 = 全拒。
    pub capabilities: Vec<String>,
    /// 宿主级应用上限（映像名，小写）；空 = 不设上限。
    pub allowed_apps: Vec<String>,
    /// `device_grant` 不传 `minutes` 时的默认时长。
    pub default_minutes: u32,
    /// 一次会话最长多少分钟，硬上限 30。
    pub max_minutes: u32,
    /// 一次会话最多多少次动作（Agent 与 bot 代码共用一个计数）。
    pub max_actions_per_session: u32,
}

/// 一条搜索匹配（`file.search.matches`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    /// 项目内相对路径。
    pub path: String,
    /// 行号（1-based）。
    pub line: u32,
    /// 列号（1-based；单位由 `hbot-workspace` 统一后写进实现文档，UI 只做展示）。
    pub column: u32,
    /// 命中行文本（已截断，长度由搜索实现控制）。
    pub text: String,
}

/// 一条诊断（`diagnostics.items`，也是 `Diagnostics` 命令的 data 元素）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    /// 文件路径。
    pub path: String,
    /// 起始行（1-based）。
    pub line: u32,
    /// 起始列（1-based）。
    pub column: u32,
    /// 严重级别。
    pub severity: DiagnosticSeverity,
    /// 可展示的消息。
    pub message: String,
    /// 错误码（如 `TS2304`）；没有时为 `None`。
    #[serde(default)]
    pub code: Option<String>,
}

/// 诊断严重级别（与 LSP 对齐）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    /// 错误。
    Error,
    /// 警告。
    Warning,
    /// 信息。
    Info,
    /// 提示（弱化展示）。
    Hint,
}

/// 一个待审查文件的 Diff（`agent.diff.files`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct EditFile {
    /// 文件路径。
    pub path: String,
    /// Diff 块；用户可逐块接受。
    pub hunks: Vec<DiffHunk>,
}

/// 一个 Diff 块。
///
/// `index` 用于 [`super::Command::EditApply`] 的 `acceptHunks`；行号都是 1-based，
/// 与 `docs/02-architecture.md` §5.3 的"逐块接受/拒绝"对应。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    /// 块序号（在一次编辑内唯一，从 0 开始）。
    pub index: u32,
    /// 原文件起始行。
    pub old_start: u32,
    /// 原文件行数。
    pub old_lines: u32,
    /// 新文件起始行。
    pub new_start: u32,
    /// 新文件行数。
    pub new_lines: u32,
    /// 统一 diff 文本行（含 `+` / `-` / 空格前缀）。
    pub lines: Vec<String>,
}

/// 一个作用域及其局部变量（`debug.paused.scopes`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DebugScope {
    /// 作用域名（如 `locals`、函数名）。
    pub name: String,
    /// 变量名 → 值；无法序列化的值由宿主替换成字符串 `<unserializable>`。
    ///
    /// 值是任意 JSON，TS 侧只能给 `unknown`（`any` 会关掉全部检查，禁止使用）。
    #[ts(type = "Record<string, unknown>")]
    pub variables: BTreeMap<String, Value>,
}

/// 一帧逻辑调用栈（`debug.paused.callStack`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StackFrame {
    /// 函数名（匿名函数为 `<anonymous>`）。
    pub name: String,
    /// 所在文件路径。
    pub file: String,
    /// 行号（1-based）。
    pub line: u32,
    /// 列号（1-based）。
    pub column: u32,
}

/// 一个断点：行号 + 可选条件。
///
/// 这是 [`Command::DebugSetBreakpoints`](crate::dto::Command::DebugSetBreakpoints)
/// 的元素类型。断点是**整份替换**语义：一次命令给出该文件的全部断点，不在列表里的行
/// 会被清掉；空数组表示取消该文件的全部断点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DebugBreakpoint {
    /// 行号（1-based）。`0` 无意义，宿主会忽略。
    pub line: u32,
    /// 停下之前必须为真的条件；`null` 表示无条件断点。
    ///
    /// 是一段**同步 JS 表达式**，在 bot 的 isolate 里求值——那里才有 `ctx`、局部变量
    /// 与模块作用域，也只有那里求值才和用户在编辑器里看到的一致。两条硬规则：
    ///
    /// - 只支持同步表达式：`await` 是语法错误（会当成"不命中"并记一条 warn），
    ///   而不是"异步等待后判断"。
    /// - 求值抛错、编译失败、引用了不存在的名字，一律当作**不命中**，绝不打断 handler；
    ///   同一行只 warn 一次，免得一个坏条件刷满日志。
    ///
    /// 副作用允许（那是用户自己的代码在自己的 isolate 里跑），但求值次数受命中点数量
    /// 限制：只有真的执行到这一行才会求值。
    pub condition: Option<String>,
    /// 日志点消息模板；`null` 表示这是一个**断点**（会停下来）。
    ///
    /// 非 `null` 时这一行变成**日志点**：命中时**不暂停**，只发一条
    /// [`Event::DebugLog`](crate::dto::Event::DebugLog)，然后照常往下跑。模板里可以写
    /// `{表达式}`，由 isolate 在命中那一刻展开（例如 `"count={count}"`）——单个表达式
    /// 求值失败就把**那一段**换成 `<错误>`（同一条消息的其余部分照常输出），模板本身
    /// 编译失败（括号不配对等）则这个日志点静默（同一行只 warn 一次），两种情况都
    /// 绝不打断 handler。
    ///
    /// **`log` 与 `condition` 不能在同一条条目上组合**：带非空 `log` 的条目一律按
    /// "只打印、不停下"处理，它自己的 `condition` 会被丢弃（宿主不报错，因为 wire 上
    /// 表达"带条件的日志点"还有另一条路）。要在某一行**既打印又停下**，就给该行发
    /// **两条**条目：一条 `log: null`（可带 `condition`，命中并条件为真时停下），一条
    /// `log: "..."`（无条件打印）。两路各记各的表，互不清除。
    pub log: Option<String>,
}

/// `AppInfo` 命令的 data：应用与运行时信息。
///
/// 启动时 UI 的第一条命令；`dataDir` 用于"打开日志目录/数据目录"这类入口。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    /// 产品名（如 `hbot`）。
    pub name: String,
    /// 版本号（`CARGO_PKG_VERSION` + 构建号）。
    pub version: String,
    /// 目标平台（`windows` / `macos` / `linux`）。
    pub platform: String,
    /// 数据目录绝对路径（DB、日志、缓存）。
    pub data_dir: String,
}

/// `ProjectCreate` 命令的 data：刚建出来的那个项目的摘要。
///
/// **不要**复用它描述进程（版本 / 平台 / 数据目录是 [`AppInfo`] 的活）：这个类型
/// 说的是"哪个项目"，给 UI 的是打开入口文件所需的三件事。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    /// 项目根目录绝对路径（规范化后的，可直接用作后续文件命令的根）。
    pub path: String,
    /// 展示名（`hbot.json` 的 `name`）。
    pub name: String,
    /// 入口文件的项目内相对路径（默认 `src/main.ts`，`/` 分隔）；UI 打开它即可。
    pub entry: String,
}

/// `ProjectOpen` 命令的 data：核心规范化后的项目根路径。
///
/// **只有路径**：打开一个已有目录不要求它已经有 `hbot.json`（脚手架是
/// [`super::Command::ProjectCreate`] 的事），所以这里不回 `name` / `entry`。
/// 需要项目摘要的调用方应当用 `project_create` 的 [`ProjectSummary`]。
///
/// 字段是**绝对路径**，Windows 上可能是带 `\\?\` 前缀的 verbatim 路径；它只用来
/// 标识"哪个项目"（拼 journal / 项目表的键），不要拿它做字符串前缀比较。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOpenResult {
    /// 核心规范化后的绝对路径（Windows 上可能带 `\\?\` 前缀）。
    pub path: String,
}

/// `FileRead` / `FileWrite` / `FileCreate` 命令的 data：文件内容与内容哈希。
///
/// `hash` 是 [`super::Command::FileWrite`] 的 `baseHash` 来源：UI 读文件拿到
/// hash，写回时带上；不匹配则拒绝覆盖（`AGENTS.md` §0.10，禁止静默覆盖）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    /// 文件文本内容（UTF-8）。
    pub content: String,
    /// 内容哈希，算法与格式由 `hbot-workspace` 定义并写入文档（如 `sha256:...`）。
    pub hash: String,
}

/// `FileList` / `DirList` 命令的 data 元素：一层目录项。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    /// 文件 / 目录名（不含父路径）。
    pub name: String,
    /// 路径。`FileList` 给项目内相对路径（`/` 分隔，UI 直接用作树节点 key）；
    /// `DirList` 给**绝对路径**（它不挂在项目上，没有可相对的东西）。
    pub path: String,
    /// 是否目录。
    pub is_dir: bool,
}

/// `DirList` 命令的 data：一层目录 + 往上走的路。
///
/// `path` 为空串表示「起点列表」（家目录 / 当前工作目录），此时 `parent` 也是 `None`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    /// 本次列出的目录绝对路径；空串 = 起点列表。
    pub path: String,
    /// 父目录绝对路径；已是根时为 `None`。
    pub parent: Option<String>,
    /// 条目（目录在前，再按名字忽略大小写）。
    pub entries: Vec<DirEntry>,
}

/// `LogsTail` 命令的 data 元素；与 `run.log` 事件载荷相比多 `source`、少 `botId`
/// （事件只投影单个 bot 的实时日志）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct RunLog {
    /// 产生时间。
    pub at: Timestamp,
    /// 日志级别。
    pub level: LogLevel,
    /// 日志正文（已脱敏）。
    pub line: String,
    /// 日志来源：`bot` / `agent`（`logs_tail` 用它区分 Agent 行）。
    pub source: String,
}

/// 回放里"顺序不同"的一条回复：文本按多重集匹配上了，但相对位次变了。
///
/// 下标都是 0 起：`historicalIndex` 指历史出站里的位次，`replayedIndex` 指本次
/// 重跑结果里的位次。UI 用它把两边并排高亮。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ReplayReplyChange {
    /// 回复文本。
    pub text: String,
    /// 在历史出站里的下标。
    pub historical_index: u32,
    /// 在本次重跑结果里的下标。
    pub replayed_index: u32,
}

/// 一条历史入站事件的回放明细（`ReplayRun` 的 data 元素）。
///
/// `historical` 与 `replayed` 是**原始对照**，`same`/`extra`/`missing`/`reordered`
/// 是同一对数组的分类结果 —— UI 想简单就渲染后者，想自己算就渲染前者。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ReplayEntry {
    /// 入站行主键。
    pub inbound_id: String,
    /// 入站行的 `external_id`（也是历史出站的 `reply_to`）。
    pub external_id: String,
    /// 会话的外部 id。
    pub conversation_external_id: String,
    /// 入站时间（Unix 毫秒，取平台给的 `timestamp`，不是本地收到的时间）。
    pub received_at: i64,
    /// 结论：`match` / `diff` / `error`（开放字符串，未知值 UI 按 `diff` 处理）。
    pub status: String,
    /// 历史出站文本（按 `created_at, rowid` 升序）。
    pub historical: Vec<String>,
    /// 本次重跑产生的回复（按 `reply(...)` 调用顺序）。
    pub replayed: Vec<String>,
    /// 逐条对比：一致。
    pub same: Vec<String>,
    /// 逐条对比：多出（重跑有、历史没有）。
    pub extra: Vec<String>,
    /// 逐条对比：缺少（历史有、重跑没有）。
    pub missing: Vec<String>,
    /// 逐条对比：顺序不同。
    pub reordered: Vec<ReplayReplyChange>,
    /// 结论为 `error` 时的原因。
    pub error: Option<String>,
}

/// `ReplayRun` 的返回：一次回放的完整报告。
///
/// **回放不写库、不联网**：它另起一个全新 isolate 逐条 dispatch，回复只收集在内存里
/// （`dispatch_collecting`），所以对正在跑的 bot 与真实平台都没有副作用。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ReplayReport {
    /// 回放用的项目目录（原样回显）。
    pub project: String,
    /// 回放的 bot id。
    pub bot: String,
    /// 时间下界（Unix 毫秒）；`null` 表示不限。
    pub from: Option<i64>,
    /// 要求的上限；`null` 表示全量。
    pub limit: Option<u32>,
    /// 实际回放的事件条数。
    pub events: u32,
    /// 其中一致的条数。
    pub matched_events: u32,
    /// 其中有差异的条数。
    pub differing_events: u32,
    /// 其中重跑失败的条数。
    pub failed_events: u32,
    /// 逐条回复统计：一致。
    pub same: u32,
    /// 逐条回复统计：多出。
    pub extra: u32,
    /// 逐条回复统计：缺少。
    pub missing: u32,
    /// 逐条回复统计：顺序不同。
    pub reordered: u32,
    /// 逐条明细。
    pub entries: Vec<ReplayEntry>,
}

/// `ReplaySaveFixture` 的返回：刚才那份夹具落到了哪里。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedFixture {
    /// 实际写入的绝对路径（`path` 相对时按项目根解析后的结果）。
    pub path: String,
    /// 写进去的事件条数。
    pub events: u32,
}

/// 夹具里的一条事件跑出来的结果（`FixtureRun` 的 data 元素）。
///
/// 与 [`ReplayEntry`] 的区别：夹具**没有历史出站**可对照，所以这里只报"这条事件
/// 跑出了什么回复 / 有没有抛错"，不做 same/extra/missing 分类。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FixtureEntry {
    /// 在夹具数组里的下标（0 起）。
    pub index: u32,
    /// 原始事件里的 `external_id`（缺失时为空串）。
    pub external_id: String,
    /// 原始事件里的文本（缺失或纯图片时为 `null`）。
    pub text: Option<String>,
    /// 这条事件跑出来的回复（按 `reply(...)` 调用顺序）。
    pub replies: Vec<String>,
    /// 这条事件抛错时的原因；没抛错为 `null`。
    pub error: Option<String>,
}

/// `FixtureRun` 的返回：把一份夹具从头跑一遍的结果。
///
/// **不写库、不联网**：与回放一样另起一个全新 isolate 逐条 dispatch，回复只在内存里。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FixtureRunReport {
    /// 夹具文件的绝对路径（原样回显）。
    pub path: String,
    /// 实际跑的事件条数。
    pub events: u32,
    /// 回复总条数。
    pub replies: u32,
    /// 抛错的事件条数。
    pub errors: u32,
    /// 逐条明细。
    pub entries: Vec<FixtureEntry>,
}

/// `BotJobs` 命令的 data 元素：一条后台作业的只读快照（`bot_jobs` 一行）。
///
/// 字段全是**开放字符串**（`state` 不是枚举）：状态集合在 `hbot_core::bot_jobs` 里
/// 还会长，UI 遇到不认识的值要当「未知状态」原样显示，不能 throw。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    /// 作业行主键。
    pub id: JobId,
    /// 作业类型名（清单里 `capabilities.jobs` 的那一条的 `name`）。
    pub name: String,
    /// 状态原样字符串：`pending` / `running` / `done` / `failed` / `cancelled`。
    pub state: String,
    /// 已经跑过几次（含当前这一次）；重试策略按它判。
    pub attempts: u32,
    /// 入队当时冻结的单次预算（毫秒）。
    pub budget_ms: u64,
    /// 回复目标的平台会话 `externalId`；`null` = 只能记日志。
    pub conversation: Option<String>,
    /// 下一次可派发的时刻（Unix 毫秒）。
    pub next_at: i64,
    /// 最近一次失败正文；没失败过或已成功为 `null`。
    pub last_error: Option<String>,
    /// 入队时刻（Unix 毫秒）。
    pub created_at: i64,
}

/// `BotWaits` 命令的 data 元素：一条会话等待的只读快照（`bot_waits` 一行）。
///
/// 与 [`JobView`] 同一口径：`state` / `scope` 是开放字符串，不认识的按原样显示。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct WaitView {
    /// 等待行主键。
    pub id: WaitId,
    /// 等待键（`onResume` 的 `ctx.waitKey`）。
    pub key: String,
    /// 注册时发给用户的提示文本（面板原样显示，**不再**重发）。
    pub prompt: String,
    /// 谁可以回答：`sender` / `conversation`。
    pub scope: String,
    /// 状态原样字符串：`pending` / `fulfilled` / `expired` / `cancelled`。
    pub state: String,
    /// 会话的平台外部 ID（回复目标）。
    pub conversation: String,
    /// 到这个时刻还没人回答就算超时（Unix 毫秒）。
    pub deadline: i64,
    /// 还能重发几次提示（0 = 到点就 expired）。
    pub reminders_left: u8,
    /// 每一轮等多久（毫秒）；重发时用它推后 `deadline`。
    pub timeout_ms: i64,
    /// 注册时刻（Unix 毫秒）。
    pub created_at: i64,
}

/// `BotTickets` 命令的 data 元素：一条人工工单的只读快照。
///
/// 工单不是核心表，而是 chat / workflow 模板按约定写在 `bot_kv` 的
/// `ticket:<conversationId>` 键里；核心只按这个前缀读出并原样展示。字段用开放
/// 字符串，模板换实现时 UI 仍能显示不认识的状态，不把整块面板变红。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct TicketView {
    /// 工单 ID（模板生成，如 `TABC123` 或 `R...`）。
    pub id: String,
    /// 触发工单的本地会话 ID；模板早期数据可能没有。
    pub conversation_id: Option<String>,
    /// 触发工单的用户 ID；模板早期数据可能没有。
    pub sender_id: Option<String>,
    /// 用户最后一条消息（面板原样显示，不重放）。
    pub text: String,
    /// 转人工原因：`用户请求人工` / `命中高风险关键词` 等。
    pub reason: String,
    /// 状态原样字符串：`open` / `closed`；不认识的按原样显示。
    pub status: String,
    /// 建单时刻（Unix 毫秒）；坏数据可能没有。
    pub created_at: Option<i64>,
}

/// 命令的返回结果。
///
/// **这是唯一错误通道**：`dispatch(command) -> Response`，桌面与后台都不再包
/// `Result<Response, ApiError>`（否则错误有两个来源）。需要拆成传输层形状时用
/// [`Response::into_result`]。
///
/// 用 tagged 枚举而不是 `{ok: bool, data?, error?}`，避免出现"既无 data 也无
/// error"的非法状态。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    /// 成功；`data` 为命令结果（无结果时为 `null`，形状见 [`super`] 的表）。
    Ok {
        /// 命令返回数据。
        #[serde(default)]
        // 任意 JSON：TS 侧用 `unknown` 而非 `any`，调用方必须显式收窄。
        #[ts(type = "unknown | null")]
        data: Option<Value>,
    },

    /// 失败。
    Error {
        /// 错误详情。
        error: ApiError,
    },
}

impl Response {
    /// 成功且没有返回数据。
    pub fn ok() -> Self {
        Self::Ok { data: None }
    }

    /// 成功并携带 JSON 数据。
    pub fn with_data(data: Value) -> Self {
        Self::Ok { data: Some(data) }
    }

    /// 失败。
    pub fn error(error: ApiError) -> Self {
        Self::Error { error }
    }

    /// 拆成 `Result`：传输层（JSON-RPC 的 `result` / `error` 字段、Tauri 的
    /// `Result<T, E>`）需要这个形状。成功但无数据时为 `Ok(None)`。
    pub fn into_result(self) -> Result<Option<Value>, ApiError> {
        match self {
            Self::Ok { data } => Ok(data),
            Self::Error { error } => Err(error),
        }
    }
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

/// Bot 详情「对话」页签的一条消息（只由 UI 持有，不落库）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotChatMessage {
    /// `user` / `assistant`；`system` 由后端按 profile 生成，UI 不能注入。
    pub role: String,
    /// 正文；空串拒绝。
    pub content: String,
}

/// 一次 Bot 试聊的回复。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotChatReply {
    /// 回复正文。
    pub text: String,
    /// 实际请求的模型名。
    pub model: String,
    /// 输入 token（provider 没给时为 0）。
    pub prompt_tokens: u64,
    /// 输出 token（provider 没给时为 0）。
    pub completion_tokens: u64,
}

/// 项目进程模式（`bot_process_model` / `bot_process_mode_set` 的 `data`）。
///
/// 本仓库的执行模型是“一个项目根 = 一个 runtime 进程 + 一个 `.hbot/hbot.db`”。
/// `runtimeScope: "bot"` 只在 `processMode: "bot"` 且项目恰好一个 Bot 时成立：
/// 该进程就是这一个 Bot 的独占进程。它不是“多 Bot 项目里每个 Bot 一个 PID”。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotProcessView {
    /// `project` / `bot`。
    pub mode: String,
    /// `project` / `bot`：当前进程实际承载的范围。
    pub runtime_scope: String,
    /// 项目里登记的 Bot 数。
    pub bot_count: u32,
    /// runtime 进程 PID；没有任何 Bot 在运行时为 `null`（不伪造）。
    pub host_pid: Option<u32>,
    /// 给人看的边界说明（不替代 `mode` / `runtimeScope`）。
    pub note: String,
}

/// 错误对象：`{ code, message, data }`。
///
/// - `code` 来自 [`HbotError::code`]（`-32001..=-32006`），是 UI 判断错误类别的唯一依据；
/// - `message` 可直接展示，不得包含密钥（脱敏规则见 `docs/02-architecture.md` §11.3）；
/// - `data` 是结构化补充信息，字段因错误而异。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct ApiError {
    /// RPC 错误码（`-32001` 资源不存在 … `-32006` 内部错误）。
    pub code: i32,
    /// 可展示的错误信息。
    pub message: String,
    /// 结构化补充信息；没有时序列化为 `null`。
    #[serde(default)]
    // 形状因错误而异（如 `{ entity, id }` / `{ operation, timeoutMs }`），
    // UI 需要按 `code` 收窄，不能用 `any`。
    #[ts(type = "unknown | null")]
    pub data: Option<Value>,
}

impl From<HbotError> for ApiError {
    fn from(error: HbotError) -> Self {
        let data = match &error {
            HbotError::NotFound { entity, id } => Some(serde_json::json!({
                "entity": entity,
                "id": id,
            })),
            HbotError::Timeout {
                operation,
                timeout_ms,
            } => Some(serde_json::json!({
                "operation": operation,
                "timeoutMs": timeout_ms,
            })),
            HbotError::Invalid { .. }
            | HbotError::Conflict { .. }
            | HbotError::Denied { .. }
            | HbotError::Internal { .. } => None,
        };

        Self {
            code: error.code(),
            message: error.to_string(),
            data,
        }
    }
}
