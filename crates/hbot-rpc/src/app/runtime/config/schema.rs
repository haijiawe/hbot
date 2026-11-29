use serde::Deserialize;

use crate::dto::BotProfileConfig;

/// `bots.json` 最外层已知字段（camelCase，与 [`BotsFile`] 的 serde 名一致）。
///
/// 这几张表只用来给"你是不是想写 XXX"提建议，**不参与解析**：真正的 schema 仍然是
/// [`BotsFile`] / [`BotEntry`] / [`LimitsEntry`] 的 derive。表里多一条或少一条只会让
/// 建议变差，不会让解析结果变。
const BOTS_ROOT_FIELDS: &[&str] = &["bots"];

/// `bots[]` 每个条目已知的字段。
const BOT_ENTRY_FIELDS: &[&str] = &[
    "id",
    "url",
    "token",
    "appId",
    "clientSecret",
    "selfId",
    "port",
    "agentId",
    "encryptKey",
    "apiBase",
    "customBot",
    "name",
    "platform",
    "limits",
];

/// `bots[].limits` 里已知的字段。
const BOT_LIMITS_FIELDS: &[&str] = &["memoryMb", "handlerTimeoutMs"];

/// 按被忽略键所在的**层级**挑建议用的字段表。
///
/// 路径是 [`render_path`] 渲染出来的形态（`bots[0].limits.memoryMB`），所以这里靠
/// 前缀/中缀判断层级；判断错了只会让建议指向另一层，不影响"未知字段"这条告警本身。
pub(super) fn bots_known_fields(rendered_path: &str) -> &'static [&'static str] {
    if !rendered_path.starts_with("bots[") {
        return BOTS_ROOT_FIELDS;
    }
    if rendered_path.contains(".limits.") {
        return BOT_LIMITS_FIELDS;
    }
    BOT_ENTRY_FIELDS
}

#[derive(Debug, Deserialize)]
pub(super) struct BotsFile {
    #[serde(default)]
    pub(super) bots: Vec<BotEntry>,
}

/// **刻意不派生 `Debug`**：`token` / `client_secret` 字段在里面，派生就等于给了任何一句
/// `tracing::warn!(?entry)` 一个泄漏点。手写 `Debug` 把密钥打成 `<redacted>`，
/// 这样 `BotsFile` 的 `#[derive(Debug)]` 仍然成立（错误上下文要用它）。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BotEntry {
    pub(super) id: String,
    /// 仅 `onebot11` 需要；`qq_official` 用不到，所以不是必填字段。
    #[serde(default)]
    pub(super) url: Option<String>,
    #[serde(default)]
    pub(super) token: Option<String>,
    #[serde(default)]
    pub(super) app_id: Option<String>,
    #[serde(default)]
    pub(super) client_secret: Option<String>,
    #[serde(default)]
    pub(super) self_id: Option<i64>,
    #[serde(default)]
    pub(super) port: Option<u16>,
    #[serde(default)]
    pub(super) agent_id: Option<String>,
    #[serde(default)]
    pub(super) encrypt_key: Option<String>,
    #[serde(default)]
    pub(super) api_base: Option<String>,
    /// 自定义 Bot 清单 id；`platform = custom` 时必填。
    #[serde(default)]
    pub(super) custom_bot: Option<String>,
    #[serde(default)]
    pub(super) name: Option<String>,
    #[serde(default)]
    pub(super) platform: Option<String>,
    #[serde(default)]
    pub(super) limits: Option<LimitsEntry>,
    /// 每 Bot 配置档；旧文件没有这一块时为 `None`。
    #[serde(default)]
    pub(super) profile: Option<BotProfileConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LimitsEntry {
    #[serde(default)]
    pub(super) memory_mb: Option<u32>,
    #[serde(default)]
    pub(super) handler_timeout_ms: Option<u64>,
    /// 后台作业单次预算的宿主上限（毫秒）。缺省 = 核心契约上限（10 分钟），
    /// 也就是「这台宿主不额外收紧」；写 0 同样表示不限。
    #[serde(default)]
    pub(super) job_budget_ms: Option<u64>,
}

impl std::fmt::Debug for BotEntry {
    /// `token` 与 `client_secret` 恒为 `<redacted>`。没有这一层，`BotsFile` 的 `Debug`
    /// （错误上下文里会用）就是一条把用户密钥写进日志的路。
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BotEntry")
            .field("id", &self.id)
            .field("url", &self.url)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("app_id", &self.app_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .field("self_id", &self.self_id)
            .field("port", &self.port)
            .field("agent_id", &self.agent_id)
            .field(
                "encrypt_key",
                &self.encrypt_key.as_ref().map(|_| "<redacted>"),
            )
            .field("api_base", &self.api_base)
            .field("custom_bot", &self.custom_bot)
            .field("name", &self.name)
            .field("platform", &self.platform)
            .field("limits", &self.limits)
            .field("profile", &self.profile.as_ref().map(|_| "<set>"))
            .finish()
    }
}
