//! 项目根 `bots.json`：M0 阶段 bot 连接配置的唯一来源。
//!
//! 为什么是文件而不是数据库列：`bots.config_json` 已经在库里，但没有任何写入路径
//! （`project_open` 只建项目，建 bot 的界面属于 IDE，还没接线）。M0 要的是"改一个文件
//! 就能真机跑起来"，而不是先做配置 UI；等 IDE 有了写入路径，这个文件退化成导入来源即可。
//!
//! schema（项目根 `bots.json`，UTF-8，camelCase）：
//!
//! ```json
//! {
//!   "bots": [
//!     {
//!       "id": "22222222-2222-4222-8222-222222222222",
//!       "url": "ws://127.0.0.1:3001",
//!       "token": "可选：OneBot 的 access_token",
//!       "selfId": 10001,
//!       "name": "可选：展示名，缺省用项目目录名",
//!       "platform": "可选：onebot11（缺省）或 qq_official 或 local",
//!       "limits": { "memoryMb": 32, "handlerTimeoutMs": 2000 }
//!     },
//!     {
//!       "id": "33333333-3333-4333-8333-333333333333",
//!       "platform": "qq_official",
//!       "appId": "102000000",
//!       "clientSecret": "QQ 开放平台机器人后台的 AppSecret",
//!       "name": "QQ 官方机器人示例"
//!     },
//!     {
//!       "id": "44444444-4444-4444-8444-444444444444",
//!       "platform": "local",
//!       "name": "本地试跑（不联网，回复只进日志）"
//!     }
//!   ]
//! }
//! ```
//!
//! 字段说明：
//!
//! * `id`（必填）— 必须是 `bots.id` 那个 UUID 的字符串形式；一个文件可以放多个 bot。
//! * `platform`（可选）— 平台标识，**精确匹配**：`onebot11`（缺省）、`qq_official` 或
//!   `local`。写错 / 写了个没实现的值一律 -32002 并列出允许值，**不静默降档成 OneBot**
//!   （与 `docs/02-architecture.md` "写错档位不许静默降档"同一条纪律）。
//! * `url`（`onebot11` 必填）— OneBot 11 正向 WebSocket 地址，`ws://` 与 `wss://` 都可以。
//!   `wss://` 走 rustls + `webpki-roots`，**证书校验始终开启**：证书不匹配报
//!   `AdapterError::Tls`（wire 上 -32006），不会降级成明文，也**没有**跳过校验的开关
//!   （私有 CA / 自签部署用 `OneBotConfig::with_extra_root_certificates` 追加根证书）。
//!   `platform = qq_official` / `local` 时**不用**这个字段，填了也不参与连接。
//! * `token`（可选，仅 `onebot11`）— 作为 `Authorization: Bearer <token>` 发出；日志里打码。
//! * `appId`（`qq_official` 必填）— QQ 开放平台机器人后台的 AppID。不是密钥，可以进日志，
//!   但仍不刷屏。`platform = local` 时不需要。
//! * `clientSecret`（`qq_official` 必填）— QQ 开放平台机器人后台的 AppSecret。**按密钥对待**：
//!   手写的 `Debug` 把它打成 `<redacted>`，错误消息与日志里都不出现原文。
//!   `platform = local` 时不需要。
//! * `selfId`（可选，仅 `onebot11`）— bot 自己的 QQ 号；只用于乐观校验收到的事件是不是发给自己的。
//! * `name`（可选）— 展示名；缺省取项目根目录名（`bots.name`）。
//! * `limits`（可选）— 交给沙箱的每 isolate 限额，缺省即
//!   [`hbot_code::Limits::default`]（32 MiB / 2 s）。**三个平台都生效**（`local` 也一样：
//!   试跑要能复现"真机上超时/内存不够"的样子）。
//!
//! ## `platform = "local"`：本地试跑
//!
//! 唯一的用途是**没有真实平台时也能跑一遍刚生成的代码**：
//!
//! * **不联网**：`url` / `token` / `appId` / `clientSecret` 一个都不需要，填了也不参与；
//! * 入站靠 `bot_inject`（`bot_start` 会幂等建好 `local:default` 那一行会话，`bot_inject`
//!   的 `conversationId` 用它）；
//! * 出站**不会真的发出去**：每条回复按 `[reply] <文本>` 写进 run log（日志表 +
//!   `Event::RunLog`），IDE 的日志面板因此能看见"bot 会回什么"。
//!
//! 它**不是**生产平台：没有传输、没有平台侧校验，消息不会出现在 QQ 上。真机联调仍然
//! 必须用 `onebot11`（NapCat / LLOneBot / Lagrange）或 `qq_official`。
//!
//! 所有读盘都是阻塞的：调用方负责把它放进 `spawn_blocking` / `AppState::blocking`。
//!
//! ## 模块布局
//!
//! * `reader.rs` — `read_bot_config`：启动路径的严格读取与平台必填校验；
//! * `declared.rs` — `declared_bots`：只读展示面，坏条目跳过；
//! * `schema.rs` — `bots.json` 的 serde 结构、未知字段表和脱敏 `Debug`；
//! * `warnings.rs` — `deserialize_with_warnings`：未知字段告警与编辑距离建议；
//! * `tests.rs` — 原内联测试。

use std::path::{Path, PathBuf};

use hbot_code::Limits;
use hbot_core::BotId;

use crate::app::runtime::{onebot, qq};

mod declared;
mod reader;
mod schema;
mod warnings;

pub use declared::declared_bots;
pub use reader::read_bot_config;
pub(crate) use warnings::deserialize_with_warnings;

/// 配置文件名（位于项目根）。
pub const BOTS_FILE: &str = "bots.json";

/// 一个 bot 的连接参数 + 沙箱限额。
///
/// 字段按平台分流：`onebot11` 用 [`BotConfig::ws_url`] / [`BotConfig::access_token`]，
/// `qq_official` 用 [`BotConfig::app_id`] / [`BotConfig::client_secret`]。
/// **两个平台的字段都留在同一个结构里**而不是搞两层 enum：`AdapterFactory::create`
/// 收的是 `&BotConfig`，平台路由在工厂那一层决定用哪几个字段；这比让 callers 先
/// 解 enum 再传更少的改动面，也不会在 `bots.json` 里造出两套 id/limits。
///
/// **`Debug` 是手写的**，不派生：`access_token` / `client_secret` 一旦被
/// `tracing::warn!(?config)` 打印出来就会进日志文件。同一仓库的 `OneBotConfig` /
/// `QqConfig` 早就是这个口径（`crates/hbot-adapters/src/platforms/onebot/client.rs`
/// 的 `config_debug_redacts_token`、`qq/config.rs` 的 `QqConfig::fmt`）。
#[derive(Clone, PartialEq, Eq)]
pub struct BotConfig {
    /// OneBot 11 正向 WebSocket 地址（`platform = onebot11` 时必填；QQ 官方用不到）。
    pub ws_url: Option<String>,
    /// 可选的 OneBot access token，按 `Authorization: Bearer` 发送。
    pub access_token: Option<String>,
    /// QQ 官方机器人的 AppID（`platform = qq_official` 时必填）。
    pub app_id: Option<String>,
    /// QQ 官方机器人的 AppSecret（`platform = qq_official` 时必填）；日志里打码。
    pub client_secret: Option<String>,
    /// bot 自己的平台上 id（QQ 号）。
    pub self_id: Option<i64>,
    /// 回调监听端口（webhook / 飞书 / 企业微信）。
    pub port: Option<u16>,
    /// 企业微信 AgentID。
    pub agent_id: Option<String>,
    /// 飞书 / 企业微信回调加密 Key；日志里打码。
    pub encrypt_key: Option<String>,
    /// 自建 API 根（Telegram / 飞书 / 钉钉 / Discord）。
    pub api_base: Option<String>,
    /// 自定义 Bot 清单 id（`platform = custom` 时必填，指向 `.hbot/custom-bots/<id>/bot.json`）。
    pub custom_bot: Option<String>,
    /// 展示名（`bots.name`）。缺省时调用方用项目目录名兜底。
    pub name: Option<String>,
    /// 平台标识（`bots.platform`）。`None` = 文件里没写，等价于 `onebot11`。
    pub platform: Option<String>,
    /// 交给沙箱的每 isolate 限额。
    pub limits: Limits,
}

impl BotConfig {
    /// 只有 OneBot 地址、其余字段取缺省值。
    pub fn new(ws_url: impl Into<String>) -> Self {
        Self {
            ws_url: Some(ws_url.into()),
            access_token: None,
            app_id: None,
            client_secret: None,
            self_id: None,
            port: None,
            agent_id: None,
            encrypt_key: None,
            api_base: None,
            custom_bot: None,
            name: None,
            platform: None,
            limits: Limits::default(),
        }
    }

    /// 只有 QQ 官方凭据、其余字段取缺省值（`platform` 自动填 [`qq::PLATFORM`]）。
    ///
    /// 注意 `ws_url` 是 `None`：QQ 官方机器人没有用户可配的 WebSocket 地址
    /// （网关地址由适配器用 access token 换），所以这里**不造一个空串**去占位
    /// —— 空串会让人误以为"连了一个空地址"。
    pub fn qq(app_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            ws_url: None,
            access_token: None,
            app_id: Some(app_id.into()),
            client_secret: Some(client_secret.into()),
            self_id: None,
            port: None,
            agent_id: None,
            encrypt_key: None,
            api_base: None,
            custom_bot: None,
            name: None,
            platform: Some(qq::PLATFORM.to_owned()),
            limits: Limits::default(),
        }
    }

    /// 生效的平台标识：文件里写了就用写的，没写就是 `onebot11`。
    ///
    /// 这是"缺省平台"的**唯一**判定点：`read_bot_config` 用它做字段校验，
    /// `PlatformRouter` 用它跟 `bots.platform` 列对账。
    pub fn effective_platform(&self) -> &str {
        self.platform.as_deref().unwrap_or(onebot::PLATFORM)
    }
}

/// `bots.json` 里一条声明的展示面（没有 token / appSecret 这些字段——它们不进这个结构，
/// 就没有"顺手打个日志"的泄漏机会）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredBot {
    /// bot id。
    pub id: BotId,
    /// 展示名；缺省由调用方补（项目目录名）。
    pub name: Option<String>,
    /// 平台标识；缺省由调用方补（`onebot11`）。
    pub platform: Option<String>,
}

/// [`BOTS_FILE`] 在项目里的完整路径（不保证存在）。
pub fn bots_file(root: &Path) -> PathBuf {
    root.join(BOTS_FILE)
}

impl std::fmt::Debug for BotConfig {
    /// `access_token` 与 `client_secret` 恒为 `<redacted>`；其余字段照常打印。
    ///
    /// 这不是洁癖：`BotConfig` 会被塞进错误上下文与启动日志，派生 `Debug`
    /// 会在任何一次 `tracing::warn!(?config)` 里把密钥写进日志文件。
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BotConfig")
            .field("ws_url", &self.ws_url)
            .field(
                "access_token",
                &self.access_token.as_ref().map(|_| "<redacted>"),
            )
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
            .finish()
    }
}

/// 错误文案里只给**文件名**：`path.display()` 会带项目根的绝对路径（Windows 上还是
/// `\\?\` 前缀），而这条 message 会进状态栏、RPC 响应与日志 —— 泄漏用户目录结构
/// （AGENTS.md 坑 47），而且那条带前缀的路径用户根本没法照着找。
pub(super) fn file_label(path: &Path) -> String {
    path.file_name().map_or_else(
        || "bots.json".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests;
