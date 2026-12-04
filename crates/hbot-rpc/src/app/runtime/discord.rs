//! Discord 的 [`BotAdapter`] 实现。

use std::sync::{Arc, Mutex};

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::chat_bridge;
use crate::app::runtime::config::BotConfig;
use async_trait::async_trait;
use hbot_adapters::platforms::discord::{DiscordClient, DiscordConfig, MAX_DISCORD_MUTE_SECONDS};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::{
    GroupActionError, GroupActionKind, GroupActionRequest, GroupMemberPage, GroupQueryError,
    HbotError,
};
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

    async fn group_action(&self, request: &GroupActionRequest) -> Result<(), GroupActionError> {
        let client = self
            .client
            .lock()
            .expect("discord client lock")
            .clone()
            .ok_or_else(|| GroupActionError::Unavailable {
                reason: "discord 适配器尚未订阅，群管出口没有绑定".to_owned(),
            })?;
        match request.action {
            GroupActionKind::Mute => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "mute 需要 user（Discord 成员 ID）".to_owned(),
                    })?;
                let seconds =
                    request
                        .duration_seconds
                        .ok_or_else(|| GroupActionError::Invalid {
                            message: "mute 需要 duration_seconds".to_owned(),
                        })?;
                if seconds == 0 || seconds > MAX_DISCORD_MUTE_SECONDS {
                    return Err(GroupActionError::Invalid {
                        message: format!(
                            "Discord 的 mute 时长必须在 1..={MAX_DISCORD_MUTE_SECONDS} 秒"
                        ),
                    });
                }
                client
                    .timeout_member(&request.conversation, user, seconds)
                    .await
                    .map_err(discord_failed)
            }
            GroupActionKind::Unmute => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "unmute 需要 user（Discord 成员 ID）".to_owned(),
                    })?;
                client
                    .clear_timeout(&request.conversation, user)
                    .await
                    .map_err(discord_failed)
            }
            GroupActionKind::Kick => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "kick 需要 user（Discord 成员 ID）".to_owned(),
                    })?;
                client
                    .kick_member(&request.conversation, user)
                    .await
                    .map_err(discord_failed)
            }
            GroupActionKind::Recall => {
                let message_id =
                    request
                        .message_id
                        .as_deref()
                        .ok_or_else(|| GroupActionError::Invalid {
                            message: "recall 需要 message_id（Discord 消息 ID）".to_owned(),
                        })?;
                client
                    .delete_message(&request.conversation, message_id)
                    .await
                    .map_err(discord_failed)
            }
            GroupActionKind::SetCard => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "set_card 需要 user（Discord 成员 ID）".to_owned(),
                    })?;
                let nick = request
                    .text
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "set_card 需要 text（空串表示清除昵称）".to_owned(),
                    })?;
                client
                    .modify_member_nick(&request.conversation, user, nick)
                    .await
                    .map_err(discord_failed)
            }
            GroupActionKind::SetAdmin
            | GroupActionKind::SetWholeBan
            | GroupActionKind::SetTitle
            | GroupActionKind::AddBlacklist
            | GroupActionKind::RemoveBlacklist => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "Discord 适配器没有映射该群管动作（管理员/全员禁言/头衔/黑名单）"
                    .to_owned(),
            }),
            GroupActionKind::ApproveJoin | GroupActionKind::RejectJoin => {
                Err(GroupActionError::Unsupported {
                    action: request.action,
                    reason: "Discord 没有入群申请审批动作；成员加入事件只是通知".to_owned(),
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
            .expect("discord client lock")
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "discord 适配器尚未订阅，群成员查询没有绑定".to_owned(),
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
fn discord_failed(error: hbot_adapters::AdapterError) -> GroupActionError {
    GroupActionError::Failed {
        message: error.to_string(),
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
