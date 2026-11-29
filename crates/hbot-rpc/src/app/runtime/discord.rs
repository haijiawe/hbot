//! Discord 的 [`BotAdapter`] 实现。

use std::sync::{Arc, Mutex};

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::chat_bridge;
use crate::app::runtime::config::BotConfig;
use async_trait::async_trait;
use hbot_adapters::platforms::discord::{DiscordClient, DiscordConfig};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::HbotError;
use hbot_store::Bot;

/// 平台标识。
pub const PLATFORM: &str = "discord";

/// Discord 适配器。
pub struct DiscordAdapter {
    config: DiscordConfig,
    client: Mutex<Option<Arc<DiscordClient>>>,
}

impl DiscordAdapter {
    /// 从 `bots.json` 配置构造；只校验，不联网。
    pub fn from_bot_config(config: &BotConfig) -> Result<Self, HbotError> {
        let token = config
            .access_token
            .as_deref()
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| {
                HbotError::invalid("platform = discord 时必须给 `token`（Bot token）")
            })?;
        let application_id = config
            .app_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                HbotError::invalid("platform = discord 时必须给 `appId`（Application ID）")
            })?;
        let mut discord = DiscordConfig::new(token, application_id);
        if let Some(api_base) = config.api_base.as_deref() {
            discord.api_base = api_base.to_owned();
        }
        Ok(Self {
            config: discord,
            client: Mutex::new(None),
        })
    }
}

#[async_trait]
impl BotAdapter for DiscordAdapter {
    fn id(&self) -> &'static str {
        PLATFORM
    }

    fn health(&self) -> AdapterHealth {
        let client = self.client.lock().expect("discord client lock").clone();
        match client {
            Some(client) => chat_bridge::health(&client.health()),
            None => AdapterHealth::unknown(),
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        if self.client.lock().expect("discord client lock").is_some() {
            return Err(HbotError::conflict("discord 适配器已经订阅，不能重复订阅"));
        }
        let (client, events) = DiscordClient::start(self.config.clone())
            .await
            .map_err(HbotError::from)?;
        *self.client.lock().expect("discord client lock") = Some(Arc::new(client));
        Ok(chat_bridge::bridge(events))
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        let client = self
            .client
            .lock()
            .expect("discord client lock")
            .clone()
            .ok_or_else(|| HbotError::internal("discord 适配器尚未订阅，不能发送"))?;
        if let Some(attachment) = envelope.attachment {
            return client
                .send_attachment(
                    &envelope.conversation.external_id,
                    attachment.kind,
                    &attachment.path,
                    &envelope.text,
                    envelope.reply_to.as_deref(),
                )
                .await
                .map_err(HbotError::from);
        }
        client
            .send_message(
                &envelope.conversation.external_id,
                &envelope.text,
                envelope.reply_to.as_deref(),
            )
            .await
            .map_err(HbotError::from)
    }
}

/// 工厂。
#[derive(Debug, Default, Clone, Copy)]
pub struct DiscordAdapterFactory;

impl AdapterFactory for DiscordAdapterFactory {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        let _ = bot;
        Ok(Arc::new(DiscordAdapter::from_bot_config(config)?))
    }
}
