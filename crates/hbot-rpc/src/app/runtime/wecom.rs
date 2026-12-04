//! 企业微信的 [`BotAdapter`] 实现。

use std::sync::{Arc, Mutex};

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::chat_bridge;
use crate::app::runtime::config::BotConfig;
use async_trait::async_trait;
use hbot_adapters::platforms::wecom::{WecomClient, WecomConfig};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::GroupMemberPage;
use hbot_core::HbotError;
use hbot_core::bot_action::{
    GroupActionError, GroupActionKind, GroupActionRequest, GroupQueryError,
};
use hbot_store::Bot;

/// 平台标识。
pub const PLATFORM: &str = "wecom";

/// 企业微信适配器。
pub struct WecomAdapter {
    config: WecomConfig,
    client: Mutex<Option<Arc<WecomClient>>>,
}

impl WecomAdapter {
    /// 从 `bots.json` 配置构造；只校验，不监听。
    pub fn from_bot_config(config: &BotConfig) -> Result<Self, HbotError> {
        let corp_id = config
            .app_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| HbotError::invalid("platform = wecom 时必须给 `appId`（CorpID）"))?;
        let agent_id = config
            .agent_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                HbotError::invalid("platform = wecom 时必须给 `agentId`（应用 AgentID）")
            })?
            .parse::<i64>()
            .map_err(|_| HbotError::invalid("platform = wecom 的 `agentId` 必须是整数"))?;
        let secret = config
            .client_secret
            .as_deref()
            .map(str::trim)
            .filter(|secret| !secret.is_empty())
            .ok_or_else(|| HbotError::invalid("platform = wecom 时必须给 `clientSecret`"))?;
        let token = config
            .access_token
            .as_deref()
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| HbotError::invalid("platform = wecom 时必须给 `token`（回调 Token）"))?;
        let encrypt_key = config
            .encrypt_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .ok_or_else(|| {
                HbotError::invalid(
                    "platform = wecom 时必须给 `encryptKey`（43 字符 EncodingAESKey）",
                )
            })?;
        let port = config.port.ok_or_else(|| {
            HbotError::invalid("platform = wecom 时必须给 `port`（本机回调监听端口）")
        })?;
        let mut wecom = WecomConfig::new(corp_id, agent_id, secret, token, encrypt_key, port);
        if let Some(api_base) = config.api_base.as_deref() {
            wecom.api_base = api_base.to_owned();
        }
        Ok(Self {
            config: wecom,
            client: Mutex::new(None),
        })
    }
}

#[async_trait]
impl BotAdapter for WecomAdapter {
    fn id(&self) -> &'static str {
        PLATFORM
    }

    fn health(&self) -> AdapterHealth {
        let client = self.client.lock().expect("wecom client lock").clone();
        match client {
            Some(client) => chat_bridge::health(&client.health()),
            None => AdapterHealth::unknown(),
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        if self.client.lock().expect("wecom client lock").is_some() {
            return Err(HbotError::conflict("企业微信适配器已经订阅，不能重复订阅"));
        }
        let (client, events) = WecomClient::start(self.config.clone())
            .await
            .map_err(HbotError::from)?;
        *self.client.lock().expect("wecom client lock") = Some(Arc::new(client));
        Ok(chat_bridge::bridge(events))
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        if envelope.reply_to.is_some() {
            return Err(HbotError::invalid(
                "企业微信应用消息没有原生引用字段，适配器不会伪造引用：请去掉 reply_to 后重发",
            ));
        }
        let client = self
            .client
            .lock()
            .expect("wecom client lock")
            .clone()
            .ok_or_else(|| HbotError::internal("企业微信适配器尚未订阅，不能发送"))?;
        if let Some(attachment) = envelope.attachment {
            return client
                .send_attachment(
                    &envelope.conversation.external_id,
                    envelope.conversation.kind,
                    attachment.kind,
                    &attachment.path,
                )
                .await
                .map_err(HbotError::from);
        }
        client
            .send_message(
                &envelope.conversation.external_id,
                envelope.conversation.kind,
                &envelope.text,
            )
            .await
            .map_err(HbotError::from)
    }

    async fn group_action(&self, request: &GroupActionRequest) -> Result<(), GroupActionError> {
        let client = self
            .client
            .lock()
            .expect("wecom client lock")
            .clone()
            .ok_or_else(|| GroupActionError::Unavailable {
                reason: "企业微信适配器尚未订阅，群管出口没有绑定".to_owned(),
            })?;
        match request.action {
            GroupActionKind::Kick => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "kick 需要 user（企业微信 userid）".to_owned(),
                    })?;
                client
                    .remove_chat_member(&request.conversation, user)
                    .await
                    .map_err(|error| GroupActionError::Failed {
                        message: error.to_string(),
                    })
            }
            other => Err(GroupActionError::Unsupported {
                action: other,
                reason: "企业微信适配器目前只映射了应用群踢人（appchat/update）".to_owned(),
            }),
        }
    }

    async fn list_members(
        &self,
        conversation: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupMemberPage, GroupQueryError> {
        let client = self
            .client
            .lock()
            .expect("wecom client lock")
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "企业微信适配器尚未订阅，群成员查询没有绑定".to_owned(),
            })?;
        let all = client
            .list_chat_members(conversation)
            .await
            .map_err(|error| GroupQueryError::Failed {
                message: error.to_string(),
            })?;
        let offset = match cursor.map(str::trim).filter(|cursor| !cursor.is_empty()) {
            None => 0,
            Some(raw) => raw.parse::<usize>().map_err(|_| GroupQueryError::Invalid {
                message: format!("企业微信群成员游标必须是十进制 offset，收到 {raw:?}"),
            })?,
        };
        let total = all.len();
        let members: Vec<_> = all.into_iter().skip(offset).take(limit as usize).collect();
        let next_cursor = if offset.saturating_add(members.len()) < total {
            offset.saturating_add(members.len()).to_string()
        } else {
            String::new()
        };
        Ok(GroupMemberPage {
            members,
            next_cursor,
        })
    }
}

/// 工厂。
#[derive(Debug, Default, Clone, Copy)]
pub struct WecomAdapterFactory;

impl AdapterFactory for WecomAdapterFactory {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        let _ = bot;
        Ok(Arc::new(WecomAdapter::from_bot_config(config)?))
    }
}
