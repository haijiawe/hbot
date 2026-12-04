//! 飞书的 [`BotAdapter`] 实现。

use std::sync::{Arc, Mutex};

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::chat_bridge;
use crate::app::runtime::config::BotConfig;
use async_trait::async_trait;
use hbot_adapters::platforms::feishu::{FeishuClient, FeishuConfig};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::{
    GroupActionError, GroupActionKind, GroupActionRequest, GroupMemberPage, GroupQueryError,
    HbotError,
};
use hbot_store::Bot;

/// 平台标识。
pub const PLATFORM: &str = "feishu";

/// 飞书适配器。
pub struct FeishuAdapter {
    config: FeishuConfig,
    client: Mutex<Option<Arc<FeishuClient>>>,
}

impl FeishuAdapter {
    /// 从 `bots.json` 配置构造；只校验，不监听。
    pub fn from_bot_config(config: &BotConfig) -> Result<Self, HbotError> {
        let app_id = config
            .app_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| HbotError::invalid("platform = feishu 时必须给 `appId`"))?;
        let app_secret = config
            .client_secret
            .as_deref()
            .map(str::trim)
            .filter(|secret| !secret.is_empty())
            .ok_or_else(|| HbotError::invalid("platform = feishu 时必须给 `clientSecret`"))?;
        let verification_token = config
            .access_token
            .as_deref()
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| {
                HbotError::invalid(
                    "platform = feishu 时必须给 `token`（事件订阅 Verification Token）",
                )
            })?;
        let port = config.port.ok_or_else(|| {
            HbotError::invalid("platform = feishu 时必须给 `port`（本机回调监听端口）")
        })?;
        let mut feishu = FeishuConfig::new(app_id, app_secret, verification_token, port);
        feishu.encrypt_key = config
            .encrypt_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned);
        if let Some(api_base) = config.api_base.as_deref() {
            feishu.api_base = api_base.to_owned();
        }
        Ok(Self {
            config: feishu,
            client: Mutex::new(None),
        })
    }
}

#[async_trait]
impl BotAdapter for FeishuAdapter {
    fn id(&self) -> &'static str {
        PLATFORM
    }

    fn health(&self) -> AdapterHealth {
        let client = self.client.lock().expect("feishu client lock").clone();
        match client {
            Some(client) => chat_bridge::health(&client.health()),
            None => AdapterHealth::unknown(),
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        if self.client.lock().expect("feishu client lock").is_some() {
            return Err(HbotError::conflict("飞书适配器已经订阅，不能重复订阅"));
        }
        let (client, events) = FeishuClient::start(self.config.clone())
            .await
            .map_err(HbotError::from)?;
        *self.client.lock().expect("feishu client lock") = Some(Arc::new(client));
        Ok(chat_bridge::bridge(events))
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        let client = self
            .client
            .lock()
            .expect("feishu client lock")
            .clone()
            .ok_or_else(|| HbotError::internal("飞书适配器尚未订阅，不能发送"))?;
        if let Some(attachment) = envelope.attachment {
            return client
                .send_attachment(
                    &envelope.conversation.external_id,
                    envelope.conversation.kind,
                    attachment.kind,
                    &attachment.path,
                    envelope.reply_to.as_deref(),
                )
                .await
                .map_err(HbotError::from);
        }
        client
            .send_message(
                &envelope.conversation.external_id,
                envelope.conversation.kind,
                &envelope.text,
                envelope.reply_to.as_deref(),
            )
            .await
            .map_err(HbotError::from)
    }

    async fn group_action(&self, request: &GroupActionRequest) -> Result<(), GroupActionError> {
        let client = self
            .client
            .lock()
            .expect("feishu client lock")
            .clone()
            .ok_or_else(|| GroupActionError::Unavailable {
                reason: "飞书适配器尚未订阅，群管出口没有绑定".to_owned(),
            })?;
        match request.action {
            GroupActionKind::Kick => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "kick 需要 user（飞书 open_id）".to_owned(),
                    })?;
                client
                    .kick_member(&request.conversation, user)
                    .await
                    .map_err(feishu_failed)
            }
            GroupActionKind::Recall => {
                let message_id =
                    request
                        .message_id
                        .as_deref()
                        .ok_or_else(|| GroupActionError::Invalid {
                            message: "recall 需要 message_id（飞书消息 ID）".to_owned(),
                        })?;
                client
                    .recall_message(message_id)
                    .await
                    .map_err(feishu_failed)
            }
            GroupActionKind::SetAdmin => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "set_admin 需要 user（飞书 open_id）".to_owned(),
                    })?;
                let enabled = request.enabled.ok_or_else(|| GroupActionError::Invalid {
                    message: "set_admin 需要 enabled".to_owned(),
                })?;
                client
                    .set_admin(&request.conversation, user, enabled)
                    .await
                    .map_err(feishu_failed)
            }
            GroupActionKind::SetWholeBan => {
                let enabled = request.enabled.ok_or_else(|| GroupActionError::Invalid {
                    message: "set_whole_ban 需要 enabled".to_owned(),
                })?;
                client
                    .set_whole_ban(&request.conversation, enabled)
                    .await
                    .map_err(feishu_failed)
            }
            GroupActionKind::Mute
            | GroupActionKind::Unmute
            | GroupActionKind::SetCard
            | GroupActionKind::SetTitle => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "飞书没有成员级禁言/名片/头衔的机器人等价接口；全员禁言走 set_whole_ban"
                    .to_owned(),
            }),
            GroupActionKind::ApproveJoin | GroupActionKind::RejectJoin => {
                Err(GroupActionError::Unsupported {
                    action: request.action,
                    reason: "飞书入群申请审批尚未接；当前只归一化成员加入事件".to_owned(),
                })
            }
            GroupActionKind::AddBlacklist | GroupActionKind::RemoveBlacklist => {
                Err(GroupActionError::Unsupported {
                    action: request.action,
                    reason: "飞书群组 API 没有成员黑名单动作".to_owned(),
                })
            }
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
            .expect("feishu client lock")
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "飞书适配器尚未订阅，群成员查询没有绑定".to_owned(),
            })?;
        client
            .list_members(conversation, cursor, limit)
            .await
            .map_err(|error| GroupQueryError::Failed {
                message: error.to_string(),
            })
    }
}

/// 把适配器错误收成群管错误；不把 token 或完整响应带进用户可见消息。
fn feishu_failed(error: hbot_adapters::AdapterError) -> GroupActionError {
    GroupActionError::Failed {
        message: error.to_string(),
    }
}

/// 工厂。
#[derive(Debug, Default, Clone, Copy)]
pub struct FeishuAdapterFactory;

impl AdapterFactory for FeishuAdapterFactory {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        let _ = bot;
        Ok(Arc::new(FeishuAdapter::from_bot_config(config)?))
    }
}
