use hbot_core::*;
use serde::{Deserialize, Serialize};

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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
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
    /// 每百万输入 token 的单价（用户配置；不是供应商实时报价）。
    #[serde(default)]
    pub prompt_price_per_million: Option<f64>,
    /// 每百万输出 token 的单价（用户配置；不是供应商实时报价）。
    #[serde(default)]
    pub completion_price_per_million: Option<f64>,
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
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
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
    /// 每百万输入 token 的单价；`Some(0)` 表示配置为 0，不是清除。
    pub prompt_price_per_million: Option<f64>,
    /// 每百万输出 token 的单价；`Some(0)` 表示配置为 0，不是清除。
    pub completion_price_per_million: Option<f64>,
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

/// 巡检自动恢复的配置（全部可关；关闭时不产生任何恢复记录）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InspectionAutoRecoveryView {
    /// 总开关；默认关闭。
    pub enabled: bool,
    /// 同一事件最多尝试几次；达到后停止并保持 `exhausted`。
    pub max_attempts: u32,
    /// 两次尝试之间的最小间隔（秒），也是“成功后重新计次”的观察窗口。
    pub cooldown_sec: u64,
    /// 队列里还有活动回合时先不拉起，避免抢同一个 Bot 的会话。
    pub require_no_active_turn: bool,
}

impl Default for InspectionAutoRecoveryView {
    fn default() -> Self {
        Self {
            enabled: false,
            max_attempts: 3,
            cooldown_sec: 60,
            require_no_active_turn: true,
        }
    }
}

/// 巡检设置（`.hbot/inspection.json` 的安全投影）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InspectionSettingsView {
    /// 最近日志窗口内 error 达到这个数就命中（默认 1）。
    pub error_threshold: u32,
    /// 最近日志窗口内 warn 达到这个数就命中（默认 5）。
    pub warning_threshold: u32,
    /// 最近一次活动超过这个时长算“长时间无活动”；`null` = 不判。
    pub max_last_activity_age_sec: Option<u64>,
    /// 是否投递站内通知；关闭时恢复历史仍记录 `notified = false`。
    pub notify: bool,
    /// 自动恢复配置。
    pub auto_recovery: InspectionAutoRecoveryView,
    /// 明确排除在自动恢复之外的 Bot。
    pub per_bot_disabled: Vec<BotId>,
    /// 当前文件的 blake3（64 个十六进制字符）；文件不存在为空串。
    pub hash: String,
}

impl Default for InspectionSettingsView {
    fn default() -> Self {
        Self {
            error_threshold: 1,
            warning_threshold: 5,
            max_last_activity_age_sec: None,
            notify: true,
            auto_recovery: InspectionAutoRecoveryView::default(),
            per_bot_disabled: Vec::new(),
            hash: String::new(),
        }
    }
}

/// `inspection_settings_set` 的可写字段；`None` = 这次不改。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InspectionSettingsPatch {
    /// 新的 error 阈值；`None` = 不改。
    pub error_threshold: Option<u32>,
    /// 新的 warn 阈值；`None` = 不改。
    pub warning_threshold: Option<u32>,
    /// 最长无活动秒数；`0` 或 `null` 都表示关闭该判定。
    pub max_last_activity_age_sec: Option<u64>,
    /// 是否发站内通知；`None` = 不改。
    pub notify: Option<bool>,
    /// 整份替换自动恢复配置；`None` = 不改。
    pub auto_recovery: Option<InspectionAutoRecoveryView>,
    /// 整份替换，不是增量合并。
    pub per_bot_disabled: Option<Vec<BotId>>,
}

/// 一次自动恢复尝试的只读回放（来源是 `inspection_recoveries` 真实行）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InspectionRecoveryView {
    /// Bot ID。
    pub bot_id: BotId,
    /// 展示名；Bot 已被删除时退回 id。
    pub name: String,
    /// 尝试时间。
    pub attempted_at: Timestamp,
    /// 本次事件里的第几次尝试。
    pub attempt: u32,
    /// `started` / `failed`。
    pub outcome: String,
    /// 失败原因；成功为 `null`。
    pub error: Option<String>,
    /// 是否投递了站内通知。
    pub notified: bool,
}

/// 一次站内通知投递的只读回放（来源是 `inspection_notifications` 真实行）。
///
/// `state = delivered` 只表示**事件总线接受了这条通知**（当时至少有一个订阅者），
/// 不等于用户已经看到；`failed` 表示发送时没有订阅者，通知没有离开核心。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InspectionNotificationView {
    /// Bot ID。
    pub bot_id: BotId,
    /// 展示名；Bot 已被删除时退回 id。
    pub name: String,
    /// 关联的恢复尝试 id。
    pub recovery_id: String,
    /// 投递时间。
    pub attempted_at: Timestamp,
    /// 本次事件里的第几次尝试。
    pub attempt: u32,
    /// 恢复结果 `started` / `failed`。
    pub outcome: String,
    /// 投递渠道；当前固定 `in_app`。
    pub channel: String,
    /// `delivered` / `failed`。
    pub state: String,
    /// 投递失败原因；成功为 `null`。
    pub error: Option<String>,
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
    /// 最近窗口内 error 是否达到 `errorThreshold`。
    pub error_threshold_hit: bool,
    /// 最近窗口内 warn 是否达到 `warningThreshold`。
    pub warning_threshold_hit: bool,
    /// 距最近一条日志的秒数；没有日志为 `null`。
    pub last_activity_age_sec: Option<u64>,
    /// 是否超过 `maxLastActivityAgeSec`（阈值未配置时恒为 `false`）。
    pub stale: bool,
    /// 当前事件已尝试自动恢复的次数（来自恢复记录与本进程状态）。
    pub recovery_attempts: u32,
    /// 是否已经用满 `maxAttempts`；用满后本次事件不再自动恢复。
    pub recovery_exhausted: bool,
    /// 最近一次自动恢复时间；从未有过为 `null`。
    pub last_recovery_at: Option<Timestamp>,
    /// 冷却结束、允许下一次自动恢复的时间；未开启或不满足条件为 `null`。
    pub next_recovery_at: Option<Timestamp>,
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
    /// 当前生效的巡检设置（含阈值、通知开关与自动恢复配置）。
    pub settings: InspectionSettingsView,
    /// 最近的自动恢复记录；新的在前，最多 50 条。
    pub recoveries: Vec<InspectionRecoveryView>,
    /// 最近的站内通知投递记录；新的在前，最多 50 条。只含开启通知后的真实发送。
    pub notifications: Vec<InspectionNotificationView>,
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

/// 一个会话的一条真实收发记录（`bot_history` 的 `data` 元素）。
///
/// `direction` 是开放字符串：`inbound` = 平台收到、`outbound` = 已写入出站账本。
/// `outbound` 行带 `state`（`pending` / `sent` / `failed`）：`pending` 只代表**已入队**，
/// `sent` 才是平台接受了这次发送；聚合计数仍由 `bot_runtime` 的
/// `outboxSent` / `outboxFailed` 给出。入站行的 `state` 恒为空串。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotHistoryMessage {
    /// `inbound` / `outbound`。
    pub direction: String,
    /// 入站/出站行主键。
    pub message_id: String,
    /// 正文；入站取 `payload.text`，出站取出站文本。
    pub text: String,
    /// 平台侧发送者；出站为空串。
    pub sender_id: String,
    /// 入站收到时间 / 出站创建时间（毫秒）。
    pub at: Timestamp,
    /// 出站状态：`pending` / `sent` / `failed`；入站为空串。
    pub state: String,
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
