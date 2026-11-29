//! Telegram 的 [`BotAdapter`] 实现：配置只校验，连接在 `subscribe` 建立。

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use hbot_adapters::platforms::telegram::{TelegramClient, TelegramConfig};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::HbotError;
use hbot_store::Bot;
use tokio::sync::mpsc;

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::chat_bridge;
use crate::app::runtime::config::BotConfig;

/// 平台标识。
pub const PLATFORM: &str = "telegram";

/// Telegram 适配器。
pub struct TelegramAdapter {
    config: TelegramConfig,
    client: Mutex<Option<Arc<TelegramClient>>>,
    subscriber: Mutex<Option<mpsc::Receiver<hbot_adapters::NormalizedInbound>>>,
}

impl TelegramAdapter {
    /// 从 `bots.json` 配置构造；只校验，不联网。
    pub fn from_bot_config(config: &BotConfig) -> Result<Self, HbotError> {
        let token = config
            .access_token
            .as_deref()
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| {
                HbotError::invalid("platform = telegram 时必须给 `token`（BotFather 的 bot token）")
            })?;
        let mut telegram = TelegramConfig::new(token);
        if let Some(api_base) = config.api_base.as_deref() {
            telegram.api_base = api_base.to_owned();
        }
        Ok(Self {
            config: telegram,
            client: Mutex::new(None),
            subscriber: Mutex::new(None),
        })
    }
}

#[async_trait]
impl BotAdapter for TelegramAdapter {
    fn id(&self) -> &'static str {
        PLATFORM
    }

    fn health(&self) -> AdapterHealth {
        let client = self.client.lock().expect("telegram client lock").clone();
        match client {
            Some(client) => chat_bridge::health(&client.health()),
            None => AdapterHealth::unknown(),
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        if self.client.lock().expect("telegram client lock").is_some() {
            return Err(HbotError::conflict("telegram 适配器已经订阅，不能重复订阅"));
        }
        let (client, events) = TelegramClient::start(self.config.clone())
            .await
            .map_err(HbotError::from)?;
        *self.subscriber.lock().expect("telegram subscriber lock") = Some(events);
        *self.client.lock().expect("telegram client lock") = Some(Arc::new(client));
        let events = self
            .subscriber
            .lock()
            .expect("telegram subscriber lock")
            .take()
            .ok_or_else(|| HbotError::internal("telegram 订阅已被取走"))?;
        Ok(chat_bridge::bridge(events))
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        let client = self
            .client
            .lock()
            .expect("telegram client lock")
            .clone()
            .ok_or_else(|| HbotError::internal("telegram 适配器尚未订阅，不能发送"))?;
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

impl TelegramAdapter {
    /// 从工厂配置构造。
    pub fn create(bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        let _ = bot;
        Ok(Arc::new(Self::from_bot_config(config)?))
    }
}

/// 工厂。
#[derive(Debug, Default, Clone, Copy)]
pub struct TelegramAdapterFactory;

impl AdapterFactory for TelegramAdapterFactory {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        TelegramAdapter::create(bot, config)
    }
}
