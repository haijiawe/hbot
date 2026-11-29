//! Bot 级模型路由：Bot 端点 + Bot key 优先，缺一项回落项目级 `agent.json`。
//!
//! 这是一条**纯解析**规则，`ctx.ai`（[`crate::app::ai::HostAiSource`]）、UI 试聊
//! （[`crate::app::bot_chat`]）与「测试连接」共用它，保证三处看到的 provider / 端点 /
//! 模型是同一个决定。
//!
//! 关键约束：
//! - Bot 级端点必须与 Bot 自己的 key 同时存在才生效；只有端点没有 key 时**不**把宿主
//!   的 key 发到那个端点，直接回落宿主配置。
//! - key 只从 [`crate::app::services::bot_secret`] 读；路由结构里的 key 不实现 `Debug`，
//!   任何日志/错误只报 `source` 与端点。
//! - Bot 没有配置模型名但端点/key 都有时，沿用宿主模型名；宿主也没有则报错，不猜模型。

use std::path::Path;

use hbot_agent::provider::LlmProvider;
use hbot_core::{BotId, HbotError};

use crate::app::agent::config::ProviderConfig;
use crate::app::runtime::bots_doc;
use crate::app::services::bot_secret;
use crate::dto::BotProfileConfig;

/// 路由来源，写进日志和 `bot_model_test` 的 `source` 字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteSource {
    /// Bot 自己的端点 + key。
    Bot,
    /// 宿主 `agent.json` / `HBOT_LLM_*`。
    Project,
}

impl RouteSource {
    /// wire 值：`bot` / `project`。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bot => "bot",
            Self::Project => "project",
        }
    }
}

/// 一次已解析的路由。
pub struct Route {
    /// 可直接交给 `default_provider_factory` 的配置（含 key，不实现 `Debug`）。
    pub config: ProviderConfig,
    /// 这次用的是 Bot 级还是项目级。
    pub source: RouteSource,
}

/// 解析这个 Bot 当前应走的模型路由。
///
/// `profile` 缺失等价于“没有任何每 Bot 覆盖”。返回 `Err` 表示配置存在但不可用（例如
/// 端点非法、Bot 端点/key 都有却没有模型名且宿主也没配）；返回 `Ok(None)` 表示
/// **完全没有可用配置**，上层应报 `HBOT_AI_UNAVAILABLE` / 提示去设置里配。
pub fn resolve(
    data_dir: &Path,
    root: &Path,
    bot_id: Option<BotId>,
    profile: Option<&BotProfileConfig>,
) -> Result<Option<Route>, HbotError> {
    let host = ProviderConfig::resolve(data_dir).ok();
    let model_config = profile.map(|profile| &profile.model);
    let bot_base_url = model_config
        .and_then(|model| model.base_url.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let bot_key = match bot_id {
        Some(bot_id) => bot_secret::read(data_dir, root, bot_id)?,
        None => None,
    };

    if let (Some(base_url), Some(api_key)) = (bot_base_url, bot_key.as_deref()) {
        let model = model_config
            .and_then(|model| model.model.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .or_else(|| host.as_ref().map(|host| host.model().to_owned()))
            .ok_or_else(|| {
                HbotError::invalid(
                    "这个 Bot 配置了独立端点和 API key，但没有模型名；请在 Bot 模型设置或项目 agent.json 里填模型名",
                )
            })?;
        let provider = pick_provider(model_config.and_then(|model| model.provider.as_deref()))
            .or_else(|| host.as_ref().map(ProviderConfig::provider))
            .unwrap_or_default();
        let max_steps = host
            .as_ref()
            .map_or(hbot_agent::DEFAULT_MAX_STEPS, ProviderConfig::max_steps);
        return Ok(Some(Route {
            config: ProviderConfig::from_parts(base_url, api_key, &model, max_steps, provider)?,
            source: RouteSource::Bot,
        }));
    }

    let Some(mut config) = host else {
        return Ok(None);
    };
    if let Some(model) = model_config
        .and_then(|model| model.model.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let base_url = config.base_url().to_owned();
        let api_key = config.api_key().to_owned();
        let max_steps = config.max_steps();
        let provider = pick_provider(model_config.and_then(|model| model.provider.as_deref()))
            .unwrap_or_else(|| config.provider());
        config = ProviderConfig::from_parts(&base_url, &api_key, model, max_steps, provider)?;
    } else if let Some(provider) =
        pick_provider(model_config.and_then(|model| model.provider.as_deref()))
    {
        let base_url = config.base_url().to_owned();
        let api_key = config.api_key().to_owned();
        let model = config.model().to_owned();
        let max_steps = config.max_steps();
        config = ProviderConfig::from_parts(&base_url, &api_key, &model, max_steps, provider)?;
    }
    Ok(Some(Route {
        config,
        source: RouteSource::Project,
    }))
}

/// 读一个 Bot 的 profile；找不到/文件坏都当作“没有覆盖”，路由仍可回落宿主。
pub fn profile_of(root: &Path, bot_id: BotId) -> Option<BotProfileConfig> {
    bots_doc::read_doc(root)
        .ok()
        .and_then(|doc| bots_doc::profile_of(&doc, bot_id).ok())
        .flatten()
}

fn pick_provider(raw: Option<&str>) -> Option<LlmProvider> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|raw| LlmProvider::from_name(raw).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::TempDir;

    use crate::app::services::bot_secret;

    fn write_agent(data: &Path, base_url: &str, key: &str, model: &str) {
        std::fs::create_dir_all(data).unwrap();
        std::fs::write(
            data.join("agent.json"),
            format!(r#"{{"baseUrl":"{base_url}","apiKey":"{key}","model":"{model}"}}"#),
        )
        .unwrap();
    }

    fn profile(base_url: Option<&str>, model: Option<&str>) -> BotProfileConfig {
        BotProfileConfig {
            model: crate::dto::BotModelConfig {
                base_url: base_url.map(str::to_owned),
                model: model.map(str::to_owned),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn bot_endpoint_without_key_falls_back_to_project() {
        let dir = TempDir::new("route-fallback");
        let data = dir.path().join("data");
        let root = dir.path().join("project");
        write_agent(&data, "https://host/v1", "host-key", "host-model");
        let bot = BotId::from_uuid(uuid::Uuid::new_v4());
        let route = resolve(
            &data,
            &root,
            Some(bot),
            Some(&profile(Some("https://bot/v1"), None)),
        )
        .expect("route")
        .expect("host");
        assert_eq!(route.source, RouteSource::Project);
        assert_eq!(route.config.base_url(), "https://host/v1");
    }

    #[test]
    fn bot_endpoint_plus_key_uses_bot_route_and_own_model() {
        let dir = TempDir::new("route-bot");
        let data = dir.path().join("data");
        let root = dir.path().join("project");
        write_agent(&data, "https://host/v1", "host-key", "host-model");
        let bot = BotId::from_uuid(uuid::Uuid::new_v4());
        bot_secret::set(&data, &root, bot, "bot-key").expect("key");
        let route = resolve(
            &data,
            &root,
            Some(bot),
            Some(&profile(Some("https://bot/v1/"), Some("bot-model"))),
        )
        .expect("route")
        .expect("bot");
        assert_eq!(route.source, RouteSource::Bot);
        assert_eq!(route.config.base_url(), "https://bot/v1");
        assert_eq!(route.config.model(), "bot-model");
        assert_eq!(
            route.config.api_key(),
            bot_secret::read(&data, &root, bot)
                .expect("read")
                .as_deref()
                .unwrap()
        );
    }

    #[test]
    fn bot_route_without_any_model_name_is_an_error_not_a_guess() {
        let dir = TempDir::new("route-no-model");
        let data = dir.path().join("data");
        let root = dir.path().join("project");
        let bot = BotId::from_uuid(uuid::Uuid::new_v4());
        bot_secret::set(&data, &root, bot, "bot-key").expect("key");
        let error = match resolve(
            &data,
            &root,
            Some(bot),
            Some(&profile(Some("https://bot/v1"), None)),
        ) {
            Err(error) => error,
            Ok(_) => panic!("没有模型名必须报错，不能猜"),
        };
        assert!(error.to_string().contains("模型名"));
    }

    #[test]
    fn route_debug_never_prints_the_key() {
        let dir = TempDir::new("route-redact");
        let data = dir.path().join("data");
        let root = dir.path().join("project");
        write_agent(&data, "https://host/v1", "host-key", "host-model");
        let bot = BotId::from_uuid(uuid::Uuid::new_v4());
        bot_secret::set(&data, &root, bot, "bot-super-secret").expect("key");
        let route = resolve(
            &data,
            &root,
            Some(bot),
            Some(&profile(Some("https://bot/v1"), Some("bot-model"))),
        )
        .expect("route")
        .expect("bot");
        let debug = format!("{:?}", route.config);
        assert!(!debug.contains("bot-super-secret"));
        assert!(debug.contains("https://bot/v1"));
    }

    #[test]
    fn no_host_and_no_bot_returns_none() {
        let dir = TempDir::new("route-none");
        let data = dir.path().join("data");
        let root = dir.path().join("project");
        let bot = BotId::from_uuid(uuid::Uuid::new_v4());
        assert!(
            resolve(&data, &root, Some(bot), None)
                .expect("route")
                .is_none()
        );
    }
}
