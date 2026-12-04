use hbot_core::*;
use serde::{Deserialize, Serialize};

/// 一个功能包在某个会话里的状态（`bot_features` 命令的 `data` 元素）。
///
/// `enabled` 已经是**生效值**：本会话覆盖 > Bot 默认 > 清单默认。`defaultEnabled`
/// 单独保留清单兜底值；`botEnabled` / `botUpdatedAt` 描述当前 Bot 的默认层，
/// UI 才能区分“跟随 Bot 默认”和“跟随清单默认”。`config` 是原样 JSON 对象，宿主不解释。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FeatureView {
    /// 功能包 id（`src/features/<id>/feature.json` 的 `id`）。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 说明。
    pub description: String,
    /// 清单里的兜底开关（新 Bot 没有默认行时使用）。
    pub default_enabled: bool,
    /// 清单声明的命令名。
    pub commands: Vec<String>,
    /// 清单声明的宿主能力。
    pub capabilities: Vec<String>,
    /// 当前 Bot 的生效默认开关（Bot 默认 > 清单默认）。
    pub bot_enabled: bool,
    /// 当前 Bot 默认最后一次改动的时刻；`null` = 跟随清单默认。
    pub bot_updated_at: Option<Timestamp>,
    /// 本会话的实际开关（本会话覆盖 > Bot 默认 > 清单默认）。
    pub enabled: bool,
    /// 本会话的配置对象。
    #[ts(type = "Record<string, unknown>")]
    pub config: serde_json::Value,
    /// 本会话最后一次改动的时刻（Unix 毫秒）；从未改过为 `null`。
    pub updated_at: Option<Timestamp>,
}

/// 一个功能包在当前 Bot 默认层里的状态（`bot_feature_defaults` 命令的 `data` 元素）。
///
/// 这层跨会话共享：`enabled` / `config` 是当前 Bot 的生效默认值，
/// `updatedAt === null` 表示没有 Bot 默认行、仍跟随清单 `defaultEnabled`。
/// 它不改项目清单，也不影响其他 Bot。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FeatureDefaultView {
    /// 功能包 id（`src/features/<id>/feature.json` 的 `id`）。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 说明。
    pub description: String,
    /// 清单里的兜底开关。
    pub default_enabled: bool,
    /// 清单声明的命令名。
    pub commands: Vec<String>,
    /// 清单声明的宿主能力。
    pub capabilities: Vec<String>,
    /// 当前 Bot 的生效默认开关。
    pub enabled: bool,
    /// 当前 Bot 的默认配置对象。
    #[ts(type = "Record<string, unknown>")]
    pub config: serde_json::Value,
    /// 当前 Bot 默认最后一次改动的时刻；`null` = 跟随清单默认。
    pub updated_at: Option<Timestamp>,
}

/// 一个项目功能包的只读目录项（`project_features` 命令的 `data` 元素）。
///
/// 这层**不依赖会话**：只描述项目 `src/features/<id>/` 里声明了什么、默认开没开、
/// 接了哪些命令、用到哪些宿主能力，以及源文件在哪里。某个会话到底开没开，
/// 仍由 [`FeatureView`] 表达；不要把这里的 `defaultEnabled` 当成“当前生效值”。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFeatureView {
    /// 功能包 id（必须等于目录名）。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 说明。
    pub description: String,
    /// 清单里的新会话默认开关。
    pub default_enabled: bool,
    /// 清单声明的命令名。
    pub commands: Vec<String>,
    /// 清单声明用到的宿主能力；不是授权，授权仍看 `hbot.json`。
    pub capabilities: Vec<String>,
    /// 清单文件路径（项目内相对路径）。
    pub manifest_path: String,
    /// 玩法入口路径（项目内相对路径）。
    pub source_path: String,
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
/// `connected` 来自适配器自报的 `hbot_bot::AdapterHealth`：`true` 已连上、`false`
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
    /// 这个 Bot 自己的模型端点；`None` = 跟随宿主 `agent.json` 的 `baseUrl`。
    ///
    /// 必须与 [`BotProfileView::api_key_present`] 同时存在才走 Bot 级路由：只有端点
    /// 没有 Bot 自己的 key 时仍回落宿主配置，不把宿主的 key 发到别的端点。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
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
    /// 工具名清单（展示 + 策略）。角色扮演试聊只识别固定白名单里的
    /// `roleplay_*` 工具；空清单 = 不启用角色扮演工具。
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
    /// 平台账号（展示/分组用；不替代 `self_id`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// 本地监听/接入端口（1..=65535）；只保存，不改变适配器当前连接方式。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// 分组/群号清单（展示与筛选用）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<String>>,
    /// 企业微信 AgentID（非密钥；字符串形态避免前端大整数丢精度）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// 飞书 / 企业微信回调加密 Key（只写）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypt_key: Option<String>,
    /// 自建 API 根（Telegram / 飞书 / 钉钉 / Discord 可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_base: Option<String>,
    /// 自定义 Bot 清单 id（`platform = custom` 时必填）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_bot: Option<String>,
}

/// 连接参数的只读投影：只出现在 UI 需要编辑的账号/端口/分组，绝不带 token / secret。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotConnectionView {
    /// 平台账号。
    pub account: Option<String>,
    /// 端口。
    pub port: Option<u16>,
    /// 分组/群号清单。
    pub groups: Vec<String>,
    /// QQ 官方 AppID / 飞书 AppID / 企业微信 CorpID / 钉钉 ClientID / Discord ApplicationID（不是密钥）。
    pub app_id: Option<String>,
    /// 平台侧自身 id（QQ 号）。
    pub self_id: Option<i64>,
    /// 非密钥端点：OneBot WS 地址或 Webhook 回调地址；已脱敏。
    #[serde(default)]
    pub url: Option<String>,
    /// 企业微信 AgentID。
    #[serde(default)]
    pub agent_id: Option<String>,
    /// 自建 API 根。
    #[serde(default)]
    pub api_base: Option<String>,
    /// 自定义 Bot 清单 id；只读投影，不含脚本路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_bot: Option<String>,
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
    /// 这个 Bot 是否有落在系统密钥库里的 API key；任何读模型都不回显 key 正文。
    ///
    /// 为 `true` 时 `profile.model.baseUrl` 也必须有值，才会走 Bot 级模型端点。
    #[serde(default)]
    pub api_key_present: bool,
    /// key 的存储形态：`dpapi` / `file` / `missing` / `corrupt`。
    ///
    /// `file` 表示当前平台没有系统级加密，key 以明文落在数据目录；UI 必须如实提示。
    #[serde(default)]
    pub api_key_storage: String,
    /// 连接参数的脱敏投影（账号 / 端口 / 分组 / AppID / selfId）；不含 token / secret。
    #[serde(default)]
    pub connection: Option<BotConnectionView>,
    /// 打开项目时是否自动启动这个 Bot（`bots.json` 顶层 `autostart` 清单）。
    #[serde(default)]
    pub autostart: bool,
}

/// 一次清单能力/授权保存的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotManifestSaveResult {
    /// 保存后清单声明的能力摘要（与 `bot_profile.capabilities` 同口径）。
    pub capabilities: Vec<String>,
    /// 保存后 `hbot.json` 的内容哈希。
    pub manifest_hash: String,
    /// 保存时 Bot 正在运行：运行中的实例仍用旧清单，重载后生效。
    pub restart_required: bool,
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
    /// 回复来源：`model` = 正常模型补全；`first_mes` = 角色卡开场白（未调模型）；
    /// `none` = 空历史探针且没有开场白。
    #[serde(default = "default_chat_source")]
    pub source: String,
    /// 本轮实际发出的提示词快照；开场白/空探针为 `None`，其他路径记录完整消息栈。
    #[serde(default)]
    pub context: Option<BotChatContextView>,
}

/// 正式会话的平台来源。
///
/// 只有由平台消息日记创建/维护的会话才有；本地试聊为 `None`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSessionOrigin {
    /// 平台标识（`local` / `qq_official` / `onebot11`…）。
    pub platform: String,
    /// 平台会话类型：`private` / `group` / `channel` / `unknown`。
    pub kind: String,
    /// 平台侧会话 ID（群号、用户 ID、频道 ID…）。
    pub conversation_id: String,
}

/// 一份正式 Bot 会话的列表摘要（不携带 turns）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSessionSummary {
    /// 会话 ID（只在本 Bot 目录内唯一）。
    pub id: BotSessionId,
    /// 所属 Bot。
    pub bot_id: BotId,
    /// 标题；创建时默认“新会话”，首条用户消息后可自动命名。
    pub title: String,
    /// 创建时间（毫秒时间戳）。
    pub created_at: Timestamp,
    /// 最后更新时间（毫秒时间戳）；列表按它降序。
    pub updated_at: Timestamp,
    /// 轮次数（user + assistant）。
    pub turn_count: u32,
    /// 最后一条轮次的角色；空会话为 `None`。
    #[serde(default)]
    pub last_role: Option<String>,
    /// 最后一条轮次正文的前 80 个字符；空会话为空串。
    #[serde(default)]
    pub last_preview: String,
    /// 平台来源；本地试聊为 `None`。
    #[serde(default)]
    pub origin: Option<BotSessionOrigin>,
}

/// 正式会话中的一条轮次。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSessionTurn {
    /// `user` / `assistant`。
    pub role: String,
    /// 正文；用户原文或助手回复。
    pub content: String,
    /// 写入时间（毫秒时间戳）。
    pub at: Timestamp,
    /// 助手轮次实际使用的模型；用户轮次为 `None`。
    #[serde(default)]
    pub model: Option<String>,
    /// 助手轮次输入 token；用户轮次为 0。
    pub prompt_tokens: u64,
    /// 助手轮次输出 token；用户轮次为 0。
    pub completion_tokens: u64,
    /// 助手轮次来源：`model` / `first_mes`；用户轮次为 `None`。
    #[serde(default)]
    pub source: Option<String>,
    /// 平台侧发送者 ID；只有平台入站 user 轮有值，本地试聊和助手轮为 `None`。
    #[serde(default)]
    pub sender_id: Option<String>,
}

/// 一份正式会话的完整视图。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSessionView {
    /// 会话 ID。
    pub id: BotSessionId,
    /// 所属 Bot。
    pub bot_id: BotId,
    /// 标题。
    pub title: String,
    /// 创建时间（毫秒时间戳）。
    pub created_at: Timestamp,
    /// 最后更新时间（毫秒时间戳）。
    pub updated_at: Timestamp,
    /// 轮次数（user + assistant）。
    pub turn_count: u32,
    /// 最后一条轮次的角色；空会话为 `None`。
    #[serde(default)]
    pub last_role: Option<String>,
    /// 最后一条轮次正文的前 80 个字符；空会话为空串。
    #[serde(default)]
    pub last_preview: String,
    /// 平台来源；本地试聊为 `None`。
    #[serde(default)]
    pub origin: Option<BotSessionOrigin>,
    /// 完整轮次（从旧到新）。
    pub turns: Vec<BotSessionTurn>,
}

/// 发送 / 重新生成后的完整会话与本轮回复。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSessionReply {
    /// 落盘后的完整会话。
    pub session: BotSessionView,
    /// 本轮回复（含 context，供 UI 立即展示提示词快照）。
    pub reply: BotChatReply,
}

/// 删除一份会话的结果；文件本来就不存在时 `deleted: false`，不是错误。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSessionDeleteResult {
    /// 是否真的删掉了一份文件。
    pub deleted: bool,
}

/// 本轮 `bot.chat` 实际发出的提示词栈与编译统计。
///
/// 这是“这一轮回复用了什么”的证据：`messages` 是 provider 收到的完整消息序列，
/// 包含 system、示例、裁剪后的历史、本轮输入和深度注入；各 `*tokens` 是编译器的估算。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotChatContextView {
    /// `roleplay` / `profile`。
    pub kind: String,
    /// 角色卡路径；`profile` 时为 `None`。
    #[serde(default)]
    pub card_path: Option<String>,
    /// 角色扮演来源：`sidecar` / `persona`；`profile` 时为 `None`。
    #[serde(default)]
    pub origin: Option<String>,
    /// system token。
    pub system_tokens: u32,
    /// 示例对话 token。
    pub example_tokens: u32,
    /// 历史 token。
    pub history_tokens: u32,
    /// 深度注入 token。
    pub depth_tokens: u32,
    /// 实际注入的世界书条数。
    pub world_entries: u32,
    /// 实际注入的世界书条目标签（comment，空则首个主键）。
    #[serde(default)]
    pub world_hits: Vec<String>,
    /// 本轮召回的长期记忆条数。
    pub memory_entries: u32,
    /// 本轮召回的长期记忆正文。
    #[serde(default)]
    pub memory_hits: Vec<String>,
    /// 实际注入的深度消息条数。
    pub depth_entries: u32,
    /// 卡片本身是否超出预算。
    pub overflow: bool,
    /// 本轮编译后的变量快照（局部 + 全局）。
    #[serde(default)]
    pub variables: Vec<BotChatContextVariableView>,
    /// provider 实际收到的消息（role + content）。
    pub messages: Vec<BotChatContextMessageView>,
}

/// 提示词快照中的一个变量。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotChatContextVariableView {
    /// `chat` / `global`。
    pub scope: String,
    /// 变量名。
    pub key: String,
    /// JSON 文本；数组/对象保留结构。
    pub value: String,
}

/// 提示词栈中的一条消息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotChatContextMessageView {
    /// `system` / `user` / `assistant` / `tool`。
    pub role: String,
    /// 正文。
    pub content: String,
}

fn default_chat_source() -> String {
    "model".to_owned()
}

/// 每 Bot API key 的只写入口与状态读模型。
///
/// 正文永远不进入这个结构；`present` 只表示“系统密钥库里有一份可解开的 key”。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotSecretStatusView {
    /// 是否存在可用的 key。
    pub present: bool,
    /// `dpapi` / `file` / `missing` / `corrupt`。
    pub storage: String,
}

/// 一次 Bot 模型探针的结果。
///
/// 只证明“这个 Bot 当前路由能完成一次最小补全”，不代表平台消息链路健康。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotModelTestView {
    /// 实际请求的模型名。
    pub model: String,
    /// `bot`（Bot 自己的端点 + key）/ `project`（宿主 `agent.json`）。
    pub source: String,
    /// 从发请求到拿到回复的耗时（毫秒）。
    pub latency_ms: u64,
    /// 模型回复正文（会截断到 200 字符，只用于确认连通）。
    pub reply: String,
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
