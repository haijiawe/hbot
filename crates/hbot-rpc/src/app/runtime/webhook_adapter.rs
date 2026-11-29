//! 通用 Webhook 的 [`BotAdapter`] 实现。

use std::sync::{Arc, Mutex};

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::chat_bridge;
use crate::app::runtime::config::BotConfig;
use async_trait::async_trait;
use hbot_adapters::platforms::webhook::{WebhookAttachment, WebhookClient, WebhookConfig};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::HbotError;
use hbot_store::Bot;

/// 平台标识。
pub const PLATFORM: &str = "webhook";

/// 通用 Webhook 适配器。
pub struct WebhookAdapter {
    config: WebhookConfig,
    client: Mutex<Option<Arc<WebhookClient>>>,
}

impl WebhookAdapter {
    /// 从 `bots.json` 配置构造；只校验，不监听。
    pub fn from_bot_config(config: &BotConfig) -> Result<Self, HbotError> {
        let port = config.port.ok_or_else(|| {
            HbotError::invalid("platform = webhook 时必须给 `port`（本机回调监听端口）")
        })?;
        let secret = config
            .access_token
            .as_deref()
            .map(str::trim)
            .filter(|secret| !secret.is_empty())
            .ok_or_else(|| {
                HbotError::invalid("platform = webhook 时必须给 `token`（入站/出站签名密钥）")
            })?;
        let callback_url = config.ws_url.as_deref().unwrap_or_default();
        Ok(Self {
            config: WebhookConfig::new(port, secret, callback_url),
            client: Mutex::new(None),
        })
    }
}

#[async_trait]
impl BotAdapter for WebhookAdapter {
    fn id(&self) -> &'static str {
        PLATFORM
    }

    fn health(&self) -> AdapterHealth {
        let client = self.client.lock().expect("webhook client lock").clone();
        match client {
            Some(client) => chat_bridge::health(&client.health()),
            None => AdapterHealth::unknown(),
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        if self.client.lock().expect("webhook client lock").is_some() {
            return Err(HbotError::conflict("webhook 适配器已经订阅，不能重复订阅"));
        }
        let (client, events) = WebhookClient::start(self.config.clone())
            .await
            .map_err(HbotError::from)?;
        *self.client.lock().expect("webhook client lock") = Some(Arc::new(client));
        Ok(chat_bridge::bridge(events))
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        let client = self
            .client
            .lock()
            .expect("webhook client lock")
            .clone()
            .ok_or_else(|| HbotError::internal("webhook 适配器尚未订阅，不能发送"))?;
        if let Some(attachment) = envelope.attachment {
            return client
                .send_attachment(WebhookAttachment {
                    id: &envelope.id.to_string(),
                    conversation_external_id: &envelope.conversation.external_id,
                    kind: envelope.conversation.kind,
                    attachment: attachment.kind,
                    path: &attachment.path,
                    text: &envelope.text,
                    reply_to: envelope.reply_to.as_deref(),
                })
                .await
                .map_err(HbotError::from);
        }
        client
            .send_message(
                &envelope.id.to_string(),
                &envelope.conversation.external_id,
                envelope.conversation.kind,
                &envelope.text,
                envelope.reply_to.as_deref(),
            )
            .await
            .map_err(HbotError::from)
    }
}

/// 工厂。
#[derive(Debug, Default, Clone, Copy)]
pub struct WebhookAdapterFactory;

impl AdapterFactory for WebhookAdapterFactory {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        let _ = bot;
        Ok(Arc::new(WebhookAdapter::from_bot_config(config)?))
    }
}
