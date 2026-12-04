//! Telegram 的 [`BotAdapter`] 实现：配置只校验，连接在 `subscribe` 建立。

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use hbot_adapters::platforms::telegram::{TelegramClient, TelegramConfig};
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_core::HbotError;
use hbot_core::bot_action::{GroupActionError, GroupActionKind, GroupActionRequest};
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

    async fn group_action(&self, request: &GroupActionRequest) -> Result<(), GroupActionError> {
        let client = self
            .client
            .lock()
            .expect("telegram client lock")
            .clone()
            .ok_or_else(|| GroupActionError::Unavailable {
                reason: "telegram 适配器尚未订阅，群管出口没有绑定".to_owned(),
            })?;
        match request.action {
            GroupActionKind::Mute => {
                let user = parse_telegram_user(request)?;
                let seconds =
                    request
                        .duration_seconds
                        .ok_or_else(|| GroupActionError::Invalid {
                            message: "mute 需要 duration_seconds".to_owned(),
                        })?;
                let until = unix_now().saturating_add(i64::from(seconds));
                client
                    .restrict_chat_member(&request.conversation, user, false, Some(until))
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::Unmute => {
                let user = parse_telegram_user(request)?;
                client
                    .restrict_chat_member(&request.conversation, user, true, None)
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::Kick => {
                let user = parse_telegram_user(request)?;
                // Telegram 没有“踢出但保留可再加入”的单步接口：先 ban 移出，再 unban
                // 解除封禁。第二步失败时返回错误，不把“仍然被封禁”说成踢人成功。
                client
                    .ban_chat_member(&request.conversation, user)
                    .await
                    .map_err(telegram_failed)?;
                client
                    .unban_chat_member(&request.conversation, user)
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::Recall => {
                let message_id = request
                    .message_id
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "recall 需要 message_id（Telegram 数字消息 ID）".to_owned(),
                    })?
                    .parse::<i64>()
                    .map_err(|_| GroupActionError::Invalid {
                        message: "recall 的 message_id 必须是 Telegram 数字消息 ID".to_owned(),
                    })?;
                client
                    .delete_message(&request.conversation, message_id)
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::SetTitle => {
                let user = parse_telegram_user(request)?;
                let title = request
                    .text
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "set_title 需要 text".to_owned(),
                    })?;
                if title.chars().count() > 16 {
                    return Err(GroupActionError::Invalid {
                        message: "Telegram 自定义头衔最多 16 个字符".to_owned(),
                    });
                }
                client
                    .set_chat_administrator_custom_title(&request.conversation, user, title)
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::SetWholeBan => {
                let enabled = request.enabled.ok_or_else(|| GroupActionError::Invalid {
                    message: "set_whole_ban 需要 enabled".to_owned(),
                })?;
                // enabled=true 表示“全员禁言”，即默认权限不允许发言。
                client
                    .set_chat_permissions(&request.conversation, !enabled)
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::SetCard => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "Telegram 没有群名片（成员备注）能力".to_owned(),
            }),
            GroupActionKind::SetAdmin => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "Telegram 授予管理员需要逐项权限，适配器不替项目决定权限集合".to_owned(),
            }),
            GroupActionKind::ApproveJoin => {
                ensure_no_join_request_id(request)?;
                let user = parse_telegram_user(request)?;
                client
                    .approve_chat_join_request(&request.conversation, user)
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::RejectJoin => {
                ensure_no_join_request_id(request)?;
                let user = parse_telegram_user(request)?;
                if request.add_to_member_blacklist == Some(true) {
                    return Err(GroupActionError::Invalid {
                        message: "Telegram 的 declineChatJoinRequest 没有入群黑名单参数；reject_join 请去掉 addToMemberBlacklist".to_owned(),
                    });
                }
                if request.text.as_deref().is_some_and(|text| !text.is_empty()) {
                    return Err(GroupActionError::Invalid {
                        message:
                            "Telegram 的 declineChatJoinRequest 没有拒绝理由字段；reject_join 请去掉 text"
                                .to_owned(),
                    });
                }
                client
                    .decline_chat_join_request(&request.conversation, user)
                    .await
                    .map_err(telegram_failed)
            }
            GroupActionKind::AddBlacklist | GroupActionKind::RemoveBlacklist => {
                Err(GroupActionError::Unsupported {
                    action: request.action,
                    reason: "Telegram Bot API 没有群黑名单动作；不要用封禁冒充".to_owned(),
                })
            }
        }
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

/// Telegram 的入群审批只认 `chat_id` + `user_id`：收到 `requestId` 必须本地报错，
/// 不能静默忽略（否则调用方会以为“精确审批”生效了，实际审的是该用户的任意申请）。
fn ensure_no_join_request_id(request: &GroupActionRequest) -> Result<(), GroupActionError> {
    if request
        .request_id
        .as_deref()
        .is_some_and(|request_id| !request_id.trim().is_empty())
    {
        return Err(GroupActionError::Invalid {
            message: format!(
                "Telegram 的 {} 没有申请 ID 字段（只按 chat + user 审批）；请去掉 requestId",
                request.action
            ),
        });
    }
    Ok(())
}

/// 群管请求里的 `user` → Telegram 数字用户 ID。
fn parse_telegram_user(request: &GroupActionRequest) -> Result<i64, GroupActionError> {
    request
        .user
        .as_deref()
        .ok_or_else(|| GroupActionError::Invalid {
            message: format!("{} 需要 user（Telegram 数字用户 ID）", request.action),
        })?
        .parse::<i64>()
        .map_err(|_| GroupActionError::Invalid {
            message: format!("{} 的 user 必须是 Telegram 数字用户 ID", request.action),
        })
}

/// 适配器错误 → 群管契约错误。
fn telegram_failed(error: hbot_adapters::AdapterError) -> GroupActionError {
    GroupActionError::Failed {
        message: error.to_string(),
    }
}

/// 当前 Unix 秒（系统时钟早于 epoch 时按 0 处理）。
fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_rejects_join_request_id_instead_of_ignoring_it() {
        let with_id = GroupActionRequest::new("100", GroupActionKind::ApproveJoin)
            .with_user("42")
            .with_request_id("JOIN-1");
        assert!(matches!(
            ensure_no_join_request_id(&with_id),
            Err(GroupActionError::Invalid { .. })
        ));
        let without_id =
            GroupActionRequest::new("100", GroupActionKind::ApproveJoin).with_user("42");
        assert!(ensure_no_join_request_id(&without_id).is_ok());
    }
}
