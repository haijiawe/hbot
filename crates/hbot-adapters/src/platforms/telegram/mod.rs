//! Telegram Bot API 适配器（long-poll）。
//!
//! # 为什么用 long-poll
//!
//! Telegram 官方支持 webhook 与 `getUpdates` 两种入站。hbot 默认不要求公网回调地址，
//! 所以选 long-poll：本进程主动拉取，部署在 NAT/本机也能收消息。
//!
//! # 协议边界
//!
//! - 入站：`getUpdates`（`timeout=25`、`offset` 单调推进），只处理 `message`
//!   里的文本/图片说明/文件说明；`edited_message` 不重复处理。
//! - 出站：`sendMessage`，支持 `reply_to_message_id`。
//! - 图片/文件发送尚未实现：适配器会返回明确的 `Unsupported`，不会把附件静默丢掉。
//!
//! 失败按 1/2/4…30 秒退避；`getUpdates` 返回 `ok=false` 时保留 offset，下一次继续
//! 拉取（不丢已经确认的更新）。

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use hbot_core::ConversationKind;

use super::common::{
    SharedHealth, mark_connected, mark_disconnected, normalized, now_millis, parse_json, post_json,
    shared_health, touch,
};
use super::signing::percent_encode;
use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;

/// 平台标识。
pub const PLATFORM: &str = "telegram";

/// 默认 API 根。
pub const DEFAULT_API_BASE: &str = "https://api.telegram.org";

/// long-poll 单次等待秒数（Telegram 上限 50；25 给退避留余量）。
pub const POLL_TIMEOUT_SECS: u64 = 25;

/// Telegram 配置。
#[derive(Clone, Debug)]
pub struct TelegramConfig {
    /// BotFather 给的 token。
    pub bot_token: String,
    /// API 根（默认官方；自建 Bot API 可改）。
    pub api_base: String,
    /// HTTP 超时（long-poll 要比 25 秒长）。
    pub timeout: Duration,
}

impl TelegramConfig {
    /// 最小配置。
    pub fn new(bot_token: impl Into<String>) -> Self {
        Self {
            bot_token: bot_token.into(),
            api_base: DEFAULT_API_BASE.to_owned(),
            timeout: Duration::from_secs(POLL_TIMEOUT_SECS + 10),
        }
    }
}

/// 已启动的 Telegram 客户端。
pub struct TelegramClient {
    health: SharedHealth,
    api_base: String,
    bot_token: String,
    timeout: Duration,
    task: JoinHandle<()>,
}

impl Drop for TelegramClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl TelegramClient {
    /// 启动 long-poll 任务，返回客户端与事件流。
    pub async fn start(
        config: TelegramConfig,
    ) -> Result<(Self, mpsc::Receiver<NormalizedInbound>), AdapterError> {
        let token = config.bot_token.trim();
        if token.is_empty() {
            return Err(AdapterError::protocol("telegram botToken 不能为空"));
        }
        let api_base = config.api_base.trim().trim_end_matches('/').to_owned();
        if !api_base.starts_with("http://") && !api_base.starts_with("https://") {
            return Err(AdapterError::protocol(
                "telegram apiBase 必须是 http(s) 地址",
            ));
        }
        let (tx, rx) = mpsc::channel(1024);
        let health = shared_health();
        mark_connected(&health, Some(api_base.clone()), "Telegram long-poll 启动");
        let loop_health = Arc::clone(&health);
        let loop_base = api_base.clone();
        let loop_token = token.to_owned();
        let timeout = config.timeout;
        let task = tokio::spawn(async move {
            let mut offset: Option<i64> = None;
            let mut backoff = Duration::from_secs(1);
            loop {
                match poll_once(&loop_base, &loop_token, timeout, offset).await {
                    Ok(updates) => {
                        backoff = Duration::from_secs(1);
                        mark_connected(
                            &loop_health,
                            Some(loop_base.clone()),
                            "Telegram long-poll 已连接",
                        );
                        for update in updates {
                            if let Some(update_id) = update.get("update_id").and_then(Value::as_i64)
                            {
                                offset =
                                    Some(offset.map_or(update_id + 1, |current| {
                                        current.max(update_id + 1)
                                    }));
                            }
                            let Some(event) = normalize_update(&update) else {
                                continue;
                            };
                            touch(&loop_health);
                            if tx.send(event).await.is_err() {
                                return;
                            }
                        }
                    }
                    Err(error) => {
                        mark_disconnected(&loop_health, error.to_string());
                        tracing::warn!(%error, "Telegram 拉取失败，退避后重试");
                        tokio::time::sleep(backoff).await;
                        backoff = (backoff * 2).min(Duration::from_secs(30));
                    }
                }
            }
        });
        Ok((
            Self {
                health,
                api_base,
                bot_token: token.to_owned(),
                timeout,
                task,
            },
            rx,
        ))
    }

    /// 连接状态。
    pub fn health(&self) -> SharedHealth {
        Arc::clone(&self.health)
    }

    /// 发文本；`reply_to` 是 Telegram 数字消息 ID 的字符串形态。
    pub async fn send_message(
        &self,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        let mut body = json!({
            "chat_id": chat_id_value(chat_id),
            "text": text,
        });
        if let Some(reply_to) = reply_to {
            let id = reply_to
                .parse::<i64>()
                .map_err(|_| AdapterError::protocol("telegram reply_to 必须是数字消息 ID"))?;
            body["reply_to_message_id"] = json!(id);
        }
        let url = format!(
            "{}/bot{}/sendMessage",
            self.api_base,
            percent_encode(&self.bot_token)
        );
        post_json(&url, &body, Vec::new(), self.timeout, 1024 * 1024).await?;
        touch(&self.health);
        Ok(())
    }

    /// 图片/文件发送尚未实现；显式报错，不静默降级成纯文本。
    pub fn send_attachment_unsupported(&self) -> AdapterError {
        AdapterError::unsupported(
            "telegram 适配器当前只发文本；图片/文件发送尚未实现（不会静默丢掉附件）",
        )
    }
}

async fn poll_once(
    api_base: &str,
    bot_token: &str,
    timeout: Duration,
    offset: Option<i64>,
) -> Result<Vec<Value>, AdapterError> {
    let mut url = format!(
        "{}/bot{}/getUpdates?timeout={POLL_TIMEOUT_SECS}&allowed_updates=%5B%22message%22%5D",
        api_base.trim_end_matches('/'),
        percent_encode(bot_token)
    );
    if let Some(offset) = offset {
        url.push_str(&format!("&offset={offset}"));
    }
    let response = super::common::get(&url, Vec::new(), timeout, 1024 * 1024).await?;
    let value = parse_json(&response)?;
    if value.get("ok").and_then(Value::as_bool) != Some(true) {
        let description = value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("Telegram 返回 ok=false");
        return Err(AdapterError::protocol(description.to_owned()));
    }
    Ok(value
        .get("result")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// `update` → 归一化入站；不是消息或没有可处理文本时返回 `None`。
pub fn normalize_update(update: &Value) -> Option<NormalizedInbound> {
    let message = update.get("message")?;
    let message_id = message.get("message_id").and_then(Value::as_i64)?;
    let chat_id = message.get("chat")?.get("id").and_then(Value::as_i64)?;
    let chat_type = message
        .get("chat")
        .and_then(|chat| chat.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("private");
    let kind = match chat_type {
        "private" => ConversationKind::Private,
        "group" | "supergroup" => ConversationKind::Group,
        "channel" => ConversationKind::Channel,
        _ => ConversationKind::Unknown,
    };
    let text = message
        .get("text")
        .or_else(|| message.get("caption"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())?;
    let sender = message
        .get("from")
        .and_then(|from| from.get("id"))
        .and_then(Value::as_i64)
        .map(|id| id.to_string())
        .unwrap_or_else(|| chat_id.to_string());
    let reply_to = message
        .get("reply_to_message")
        .and_then(|reply| reply.get("message_id"))
        .and_then(Value::as_i64)
        .map(|id| id.to_string());
    let date = message.get("date").and_then(Value::as_i64);
    Some(normalized(
        format!("tg-{chat_id}-{message_id}"),
        chat_id.to_string(),
        kind,
        sender,
        text,
        reply_to,
        update.clone(),
        date.map(|seconds| seconds.saturating_mul(1000)),
    ))
}

fn chat_id_value(chat_id: &str) -> Value {
    match chat_id.parse::<i64>() {
        Ok(id) => json!(id),
        Err(_) => json!(chat_id),
    }
}

/// 当前时间毫秒（供测试断言 `received_at` 在合理区间）。
pub fn now() -> i64 {
    now_millis()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{chat_id_value, normalize_update};
    use hbot_core::ConversationKind;

    #[test]
    fn normalizes_private_and_group_updates() {
        let update = json!({
            "update_id": 41,
            "message": {
                "message_id": 7,
                "date": 1700000000,
                "chat": {"id": 100, "type": "private", "username": "alice"},
                "from": {"id": 100, "first_name": "Alice"},
                "text": " /start "
            }
        });
        let event = normalize_update(&update).unwrap();
        assert_eq!(event.external_id, "tg-100-7");
        assert_eq!(event.conversation_external_id, "100");
        assert_eq!(event.kind, ConversationKind::Private);
        assert_eq!(event.sender_id, "100");
        assert_eq!(event.text, "/start");
        assert_eq!(event.received_at.unix_millis(), 1_700_000_000_000);
    }

    #[test]
    fn channels_and_reply_are_preserved_and_non_text_is_skipped() {
        let update = json!({
            "update_id": 42,
            "message": {
                "message_id": 8,
                "chat": {"id": -100, "type": "channel"},
                "from": {"id": 5},
                "caption": "photo",
                "reply_to_message": {"message_id": 3}
            }
        });
        let event = normalize_update(&update).unwrap();
        assert_eq!(event.kind, ConversationKind::Channel);
        assert_eq!(event.reply_to.as_deref(), Some("3"));
        assert!(
            normalize_update(&json!({
                "update_id": 1,
                "message": {"message_id": 1, "chat": {"id": 1}}
            }))
            .is_none()
        );
        assert_eq!(chat_id_value("-100"), json!(-100));
        assert_eq!(chat_id_value("42"), json!(42));
    }
}
