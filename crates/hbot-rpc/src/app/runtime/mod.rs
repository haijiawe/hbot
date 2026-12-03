//! 运行时装配：把适配器、执行器、supervisor 拼成一个能跑的 bot。
//!
//! 这是 `bot_start` 的唯一实现路径（`docs/02-architecture.md` §4）：
//!
//! ```text
//! OneBotClient ──► BotAdapter（入站归一化 / 出站发送）
//!                      │
//!                      ▼
//!                 Supervisor ──► SessionQueues ──► SandboxHandler（QuickJS）
//!                      │
//!                      ▼
//!                   Outbox ──► BotAdapter::send
//! ```
//!
//! 为什么装配放在 `hbot-rpc` 而不是 `hbot-bot`：`hbot-bot` 不认识平台协议，也不认识
//! QuickJS（两个 crate 各自被测试独立驱动）。把"谁和谁接上"放在应用层，是新平台、
//! 新执行器接入时唯一要改的地方。
//!
//! ## 组成
//!
//! * [`config`]：项目根的 `bots.json`（M0 的 bot 配置来源，schema 见该文件）；
//! * [`onebot`]：`BotAdapter` 的 OneBot 11 实现（单一读任务 + 有界 mpsc）；
//! * [`qq`]：`BotAdapter` 的 QQ 官方机器人实现（同一套读任务骨架，被动回复必须带 `d.id`）；
//! * [`local`]：`BotAdapter` 的**本地试跑**实现（不联网：不产生事件，回复只写 run log）；
//! * [`fingerprint_cache`]：项目内容指纹的两层缓存（元数据 TTL + 内容地板），
//!   保证热路径不读文件内容；
//! * [`sandbox_handler`]：`HandlerExecutor` 的 QuickJS 实现（每 bot ≤2 个 isolate）；
//! * [`jobs`]：后台作业（`C4.jobs`）的入队端口与清单读取（落到 `bot_jobs` 表）；
//! * [`outbox_source`]：进程重启后按 bot 续发未发 outbound 的 store 实现；
//! * [`AdapterFactory`]：[`PlatformRouter`] 是生产用的按平台路由，测试可注入假适配器。

pub mod bots_doc;
pub mod chat_bridge;
pub mod config;
pub mod custom;
pub mod dingtalk;
pub mod discord;
pub mod feishu;
pub mod files;
pub mod fingerprint_cache;
pub mod group;
pub mod jobs;
pub mod local;
pub mod net;
pub mod onebot;
pub mod outbox_source;
pub mod qq;
pub mod sandbox_handler;
pub mod send;
pub mod sql;
pub mod telegram;
pub mod waits;
pub mod webhook;
pub mod webhook_adapter;
pub mod wecom;

use std::sync::Arc;

use hbot_bot::BotAdapter;
use hbot_core::{Clock, ConversationKind, HbotError};
use hbot_store::{Bot, Store};

use crate::app::EventBus;
use crate::app::runtime::config::BotConfig;

/// 装配期错误：把各 crate 的错误归一成一句能看懂的说明。
///
/// 这里不新增错误码，只在需要时用 [`HbotError::invalid`] / `internal` 包一层：
/// wire 上的错误码只有 `docs/02-architecture.md` §9.4 那一张表。
pub fn setup_failed(what: &str, detail: impl std::fmt::Display) -> HbotError {
    HbotError::invalid(format!("{what}: {detail}"))
}

/// 允许的平台取值（**唯一一份**）。顺序即错误消息里的列举顺序。
///
/// 新增平台时在这里加一项、在 [`PlatformRouter`] 的 `match` 里加一条分支；两处少一处都会
/// 在 `bots.json` 校验与路由上露馅（前者报"不认识"，后者 `match` 编译不过）。
///
/// [`local`] 也在列表里：它不是"半成品平台"，而是产品闭环的一档 —— 没有真实平台时
/// 也能 `bot_start` 成功、`bot_inject` 一条消息、把回复写进 run log（试跑，不联网）。
pub const PLATFORMS: [&str; 10] = [
    onebot::PLATFORM,
    qq::PLATFORM,
    local::PLATFORM,
    webhook_adapter::PLATFORM,
    telegram::PLATFORM,
    feishu::PLATFORM,
    wecom::PLATFORM,
    dingtalk::PLATFORM,
    discord::PLATFORM,
    custom::PLATFORM,
];

/// 允许的平台值 → 给人看的一句话（错误消息用，例如 "`onebot11`、`qq_official`、`local`"）。
pub fn platform_list() -> String {
    PLATFORMS
        .iter()
        .map(|platform| format!("`{platform}`"))
        .collect::<Vec<_>>()
        .join("、")
}

/// 造适配器时可能要用的运行时端口。
///
/// 为什么需要这一层：`AdapterFactory::create` 的签名只有 `&Bot` 与 `&BotConfig`，而
/// `local` 平台要把回复写进 run log —— 那需要 store（`logs_tail` 读的表）、事件总线
/// （日志面板实时读的 `Event::RunLog`）与时钟。这些都在 `AppState` 手上，而
/// `AppState` 不归本模块管。
///
/// 做法是给 [`AdapterFactory`] 加一个**带默认实现**的 [`AdapterFactory::create_with`]：
/// 不关心端口的平台（onebot / qq / 测试里的假工厂）一行都不用改，只有 `local` 走新口。
pub struct AdapterPorts {
    /// 日志表：`local` 的 `[reply]` 行落在这里。
    pub store: Arc<Store>,
    /// 事件总线：`Event::RunLog` 推给它，IDE 面板实时显示。
    pub events: Arc<EventBus>,
    /// 日志行的时间戳来源。
    pub clock: Arc<dyn Clock>,
    /// 项目根：`custom` 平台从这里读 `.hbot/custom-bots/<id>/bot.json`。
    pub project_root: std::path::PathBuf,
    /// `custom` 平台的外部 Node 程序；来自 `agent.json` 的 `pluginNode`，未配置则自定义 Bot 拒绝启动。
    pub custom_bot_node: Option<String>,
}

/// 按平台造一个 `BotAdapter`。
///
/// `bot_start` 走到这里时，配置、数据库行、执行器都已经就位；**这是唯一**按平台分支的
/// 地方（`docs/03-directory.md` §2：`hbot-rpc` 负责编排，`hbot-adapters` 负责协议）。
///
/// 存在的另一个理由是测试：真机测试不能连真的 OneBot 服务端，[`crate::app::AppState`]
/// 允许换掉工厂注入假适配器，而队列、去重、outbox、沙箱这些真链路一条都不替换。
pub trait AdapterFactory: Send + Sync + 'static {
    /// 造一个还没开始消费事件的适配器。
    ///
    /// 失败必须是**真原因**（如 `wss://` 的证书校验失败报 `AdapterError::Tls`），不得退回到
    /// 一个"什么也不做"的实现。
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError>;

    /// 带运行时端口地造适配器（默认实现忽略端口，直接转 [`Self::create`]）。
    ///
    /// 只有需要"落地到进程内设施"的平台才覆写它（当前只有 `local`：回复要写 run log）。
    /// 默认实现保证既有工厂（onebot / qq / 测试里的假工厂）**一行都不用改**。
    fn create_with(
        &self,
        bot: &Bot,
        config: &BotConfig,
        ports: &AdapterPorts,
    ) -> Result<Arc<dyn BotAdapter>, HbotError> {
        let _ = ports;
        self.create(bot, config)
    }
}

/// 生产用的适配器工厂：按 `bots.platform` 精确匹配，选 OneBot、QQ 官方或本地试跑。
///
/// 为什么要有这一层：在这之前 `AppState::open` 硬绑 [`onebot::OneBotAdapterFactory`]，
/// 于是 QQ 官方适配器（`crates/hbot-adapters/src/platforms/qq`）写好了却**没有任何调用方**
/// —— `bot_start` 对一个 `platform = "qq_official"` 的 bot 会拿 OneBot 工厂去连一个
/// 不存在的 `ws://` 地址。路由把"平台 → 工厂"这一跳补上，并且：
///
/// * **字符串精确匹配**（不做前缀/大小写/别名匹配）：`bots.json` 与 `bots.platform` 列
///   里存的都必须是 [`onebot::PLATFORM`]、[`qq::PLATFORM`] 或 [`local::PLATFORM`]，
///   其它值 -32002 并列出允许值；
/// * `bots.json` 里显式写了 `platform` 但与库里的 `bots.platform` 不一致时**报错**，
///   不按任何一边静默降档：两处不一致说明用户在改配置但没改库，猜一边就是猜错一半
///   （`docs/02-architecture.md` §4.2「写错档位不许静默降档」）；
/// * 具体的 [`onebot::OneBotAdapterFactory`] / [`qq::QqAdapterFactory`] 都保留为可注入的
///   具体类型：测试注入假工厂的既有能力（[`crate::app::AppState::with_adapter_factory`]）
///   不受影响，也仍然可以单独测某一个平台的工厂；
/// * [`local`] 走 [`AdapterFactory::create_with`]（它需要运行时端口写 run log）；
///   `create` 对 `local` 直接报错，避免造出一个"不写日志"的半成品适配器。
#[derive(Debug, Default, Clone, Copy)]
pub struct PlatformRouter;

impl AdapterFactory for PlatformRouter {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        match resolve_platform(bot, config)? {
            onebot::PLATFORM => onebot::OneBotAdapterFactory.create(bot, config),
            qq::PLATFORM => qq::QqAdapterFactory.create(bot, config),
            webhook_adapter::PLATFORM => webhook_adapter::WebhookAdapterFactory.create(bot, config),
            telegram::PLATFORM => telegram::TelegramAdapterFactory.create(bot, config),
            feishu::PLATFORM => feishu::FeishuAdapterFactory.create(bot, config),
            wecom::PLATFORM => wecom::WecomAdapterFactory.create(bot, config),
            dingtalk::PLATFORM => dingtalk::DingTalkAdapterFactory.create(bot, config),
            discord::PLATFORM => discord::DiscordAdapterFactory.create(bot, config),
            // `local` 的回复要写进 run log，需要 store / events / clock 三个端口。
            // 这几个端口只有 `AppState` 有，所以**只能**经 `create_with` 装配：
            // 在这里静默造一个"不写日志"的适配器，会让 IDE 面板永远看不到回复，
            // 而那正是这个平台存在的理由。宁可报错，也不给半个功能。
            local::PLATFORM => Err(setup_failed(
                &format!("platform = `{}` 的适配器", local::PLATFORM),
                "它要把回复写进 run log，必须由 bot_start 经 AdapterFactory::create_with \
                 带上 store / events / clock 三个端口装配",
            )),
            custom::PLATFORM => Err(setup_failed(
                &format!("platform = `{}` 的适配器", custom::PLATFORM),
                "它要读项目根的 `.hbot/custom-bots/<id>/bot.json` 并起外部进程，必须由 \
                 bot_start 经 AdapterFactory::create_with 带上 projectRoot / pluginNode 装配",
            )),
            other => Err(unknown_platform(bot, other)),
        }
    }

    fn create_with(
        &self,
        bot: &Bot,
        config: &BotConfig,
        ports: &AdapterPorts,
    ) -> Result<Arc<dyn BotAdapter>, HbotError> {
        match resolve_platform(bot, config)? {
            local::PLATFORM => {
                tracing::info!(
                    bot = %bot.id,
                    platform = local::PLATFORM,
                    "local 适配器已装配（不联网：不产生事件，回复只写 run log）"
                );
                Ok(Arc::new(local::LocalAdapter::new(
                    bot.id,
                    Arc::clone(&ports.store),
                    Arc::clone(&ports.events),
                    Arc::clone(&ports.clock),
                )))
            }
            qq::PLATFORM => {
                qq::QqAdapterFactory.create_with_project(bot, config, &ports.project_root)
            }
            custom::PLATFORM => {
                let custom_id = config.custom_bot.as_deref().ok_or_else(|| {
                    HbotError::invalid(format!(
                        "bot {} 的 platform = `custom`，但 bots.json 里没有 `customBot`；\
                         它指向 `.hbot/custom-bots/<id>/bot.json`",
                        bot.id
                    ))
                })?;
                let adapter = custom::load_adapter(
                    &ports.project_root,
                    bot.id,
                    custom_id,
                    ports.custom_bot_node.as_deref(),
                )?;
                tracing::info!(
                    bot = %bot.id,
                    custom_bot = %custom_id,
                    "自定义 Bot 适配器已装配（外部 Node，stdio JSONL）"
                );
                Ok(adapter)
            }
            // 其它平台不需要端口，走与 `create` 完全相同的路径（不复制一份 match）。
            _ => self.create(bot, config),
        }
    }
}

/// `bot.platform`（库里的列，权威）与 `bots.json` 的 `platform` 对账，返回生效的平台值。
///
/// 平台以库为准（`bots.platform` 是 `bot_start` 拿到的行的一部分），但 `bots.json` 显式
/// 写了别的值时不能装作没看见：那说明配置与库已经分叉，按哪边都可能是错的，必须让用户
/// 自己决定改哪边。
///
/// # Errors
///
/// 两边不一致、或平台值不认识 —— 都是 -32002，消息里列出允许值。
pub fn resolve_platform<'a>(bot: &'a Bot, config: &'a BotConfig) -> Result<&'a str, HbotError> {
    let stored = bot.platform.trim();
    if let Some(declared) = config
        .platform
        .as_deref()
        .map(str::trim)
        .filter(|declared| !declared.is_empty())
        && declared != stored
    {
        return Err(HbotError::invalid(format!(
            "bot {} 的平台不一致：bots.platform 列是 `{stored}`，bots.json 里写的是 \
             `{declared}`；两边必须一致（允许的平台：{}）",
            bot.id,
            platform_list()
        )));
    }
    if !PLATFORMS.contains(&stored) {
        return Err(unknown_platform(bot, stored));
    }
    Ok(stored)
}

/// 平台值不认识时的错误：**列出允许值**，不悄悄当成 OneBot。
fn unknown_platform(bot: &Bot, platform: &str) -> HbotError {
    HbotError::invalid(format!(
        "bot {} 的平台 `{platform}` 不认识：允许的取值是 {}（`{}` 等价于不写 platform）",
        bot.id,
        platform_list(),
        onebot::PLATFORM
    ))
}

/// 会话类型 → `hbot_store` 里 `conversations.kind` 列的字符串。
///
/// 与 `hbot_adapters::platforms::onebot::conversation_kind_str` 的取值一致
/// （`private` / `group` / `channel` / `unknown`）：存储层只有一列文本，两个方向必须是
/// 同一张映射表，否则 `bot_inject` 造出来的会话类型会和适配器归一化出来的不一样。
pub fn conversation_kind_str(kind: ConversationKind) -> &'static str {
    match kind {
        ConversationKind::Private => "private",
        ConversationKind::Group => "group",
        ConversationKind::Channel => "channel",
        ConversationKind::Unknown => "unknown",
    }
}

/// `conversations.kind` 字符串 → 会话类型；无法识别时归为
/// [`ConversationKind::Unknown`]（不猜、不报错：老数据可能来自更早的版本）。
pub fn conversation_kind_from_str(kind: &str) -> ConversationKind {
    match kind {
        "private" => ConversationKind::Private,
        "group" => ConversationKind::Group,
        "channel" => ConversationKind::Channel,
        _ => ConversationKind::Unknown,
    }
}

#[cfg(test)]
mod factory_tests {
    use super::*;

    fn bot(platform: &str) -> Bot {
        Bot {
            id: hbot_core::BotId::from_uuid(uuid::Uuid::from_u128(1)),
            project_id: hbot_store::ProjectId::from_uuid(uuid::Uuid::from_u128(2)),
            name: "测试".to_owned(),
            platform: platform.to_owned(),
            config_json: "{}".to_owned(),
            enabled: true,
            created_at: 0,
        }
    }

    fn config(platform: &str) -> BotConfig {
        let mut config = BotConfig::new(if platform == onebot::PLATFORM {
            "ws://127.0.0.1:3001"
        } else {
            ""
        });
        config.platform = Some(platform.to_owned());
        match platform {
            webhook_adapter::PLATFORM => {
                config.access_token = Some("secret".to_owned());
                config.port = Some(18080);
            }
            telegram::PLATFORM => config.access_token = Some("123:abc".to_owned()),
            feishu::PLATFORM => {
                config.app_id = Some("cli_x".to_owned());
                config.client_secret = Some("secret".to_owned());
                config.access_token = Some("verification".to_owned());
                config.port = Some(18081);
            }
            wecom::PLATFORM => {
                config.app_id = Some("corp".to_owned());
                config.client_secret = Some("secret".to_owned());
                config.access_token = Some("token".to_owned());
                config.agent_id = Some("1000002".to_owned());
                config.encrypt_key = Some("a".repeat(43));
                config.port = Some(18082);
            }
            dingtalk::PLATFORM => {
                config.app_id = Some("client".to_owned());
                config.client_secret = Some("secret".to_owned());
            }
            discord::PLATFORM => {
                config.app_id = Some("app".to_owned());
                config.access_token = Some("token".to_owned());
            }
            qq::PLATFORM => {
                config.app_id = Some("app".to_owned());
                config.client_secret = Some("secret".to_owned());
            }
            _ => {}
        }
        config
    }

    #[test]
    fn every_non_local_platform_routes_to_its_own_adapter() {
        for platform in PLATFORMS
            .iter()
            .copied()
            .filter(|platform| *platform != local::PLATFORM && *platform != custom::PLATFORM)
        {
            let adapter = PlatformRouter
                .create(&bot(platform), &config(platform))
                .unwrap_or_else(|error| panic!("{platform} 路由失败：{error}"));
            assert_eq!(adapter.id(), platform, "{platform} 路由到了错误适配器");
        }
    }

    #[test]
    fn local_platform_is_not_created_without_runtime_ports() {
        let error = match PlatformRouter.create(&bot(local::PLATFORM), &config(local::PLATFORM)) {
            Ok(_) => panic!("local 必须经 create_with"),
            Err(error) => error,
        };
        assert_eq!(error.code(), -32002);
    }

    #[test]
    fn custom_platform_is_not_created_without_project_ports() {
        let error = match PlatformRouter.create(&bot(custom::PLATFORM), &config(custom::PLATFORM)) {
            Ok(_) => panic!("custom 必须经 create_with"),
            Err(error) => error,
        };
        assert_eq!(error.code(), -32002);
    }

    #[test]
    fn missing_credentials_are_rejected_by_the_adapter_factory() {
        for platform in [
            webhook_adapter::PLATFORM,
            telegram::PLATFORM,
            feishu::PLATFORM,
            wecom::PLATFORM,
            dingtalk::PLATFORM,
            discord::PLATFORM,
        ] {
            let mut empty = BotConfig::new("");
            empty.platform = Some(platform.to_owned());
            let error = match PlatformRouter.create(&bot(platform), &empty) {
                Ok(_) => panic!("{platform} 缺字段必须被适配器工厂拒绝"),
                Err(error) => error,
            };
            assert_eq!(error.code(), -32002, "{platform} 缺字段必须 invalid");
        }
    }
}
