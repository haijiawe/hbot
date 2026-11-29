//! 钉钉的 [`BotAdapter`] 实现。

use std::sync::{Arc, Mutex};

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::chat_bridge;
use crate::app::runtime::config::BotConfig;
use async_trait::async_trait;
use hbot_adapters::platforms::dingtalk::{DingTalkClient, DingTalkConfig};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::HbotError;
use hbot_store::Bot;

/// 平台标识。
pub const PLATFORM: &str = "dingtalk";

/// 钉钉适配器。
pub struct DingTalkAdapter {
    config: DingTalkConfig,
    client: Mutex<Option<Arc<DingTalkClient>>>,
}

impl DingTalkAdapter {
    /// 从 `bots.json` 配置构造；只校验，不联网。
    pub fn from_bot_config(config: &BotConfig) -> Result<Self, HbotError> {
        let client_id = config
            .app_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                HbotError::invalid("platform = dingtalk 时必须给 `appId`（ClientID）")
            })?;
        let client_secret = config
            .client_secret
            .as_deref()
            .map(str::trim)
            .filter(|secret| !secret.is_empty())
            .ok_or_else(|| HbotError::invalid("platform = dingtalk 时必须给 `clientSecret`"))?;
        let mut dingtalk = DingTalkConfig::new(client_id, client_secret);
        if let Some(api_base) = config.api_base.as_deref() {
            dingtalk.api_base = api_base.to_owned();
        }
        Ok(Self {
            config: dingtalk,
            client: Mutex::new(None),
        })
    }
}

#[async_trait]
impl BotAdapter for DingTalkAdapter {
    fn id(&self) -> &'static str {
        PLATFORM
    }

    fn health(&self) -> AdapterHealth {
        let client = self.client.lock().expect("dingtalk client lock").clone();
        match client {
            Some(client) => chat_bridge::health(&client.health()),
            None => AdapterHealth::unknown(),
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        if self.client.lock().expect("dingtalk client lock").is_some() {
            return Err(HbotError::conflict("钉钉适配器已经订阅，不能重复订阅"));
        }
        let (client, events) = DingTalkClient::start(self.config.clone())
            .await
            .map_err(HbotError::from)?;
        *self.client.lock().expect("dingtalk client lock") = Some(Arc::new(client));
        Ok(chat_bridge::bridge(events))
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        let client = self
            .client
            .lock()
            .expect("dingtalk client lock")
            .clone()
            .ok_or_else(|| HbotError::internal("钉钉适配器尚未订阅，不能发送"))?;
        if envelope.attachment.is_some() && envelope.reply_to.is_some() {
            return Err(HbotError::invalid(
                "钉钉附件不支持 sessionWebhook 被动回复：请去掉 reply_to 后主动发送",
            ));
        }
        if let Some(attachment) = envelope.attachment {
            return client
                .send_attachment(
                    &envelope.conversation.external_id,
                    envelope.conversation.kind,
                    attachment.kind,
                    &attachment.path,
                    None,
                )
                .await
                .map_err(HbotError::from);
        }
        client
            .send_message(
                &envelope.conversation.external_id,
                envelope.conversation.kind,
                &envelope.text,
                None,
                envelope.reply_to.as_deref(),
            )
            .await
            .map_err(HbotError::from)
    }
}

/// 工厂。
#[derive(Debug, Default, Clone, Copy)]
pub struct DingTalkAdapterFactory;

impl AdapterFactory for DingTalkAdapterFactory {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        let _ = bot;
        Ok(Arc::new(DingTalkAdapter::from_bot_config(config)?))
    }
}
