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
//! - 出站：`sendMessage` 文本；`sendPhoto` / `sendDocument` 发图片和文件，
//!   支持 `caption` 与 `reply_to_message_id`。
//!
//! 附件缺文件、超 5 MiB、路径不是绝对路径都会返回明确的 `Unsupported`，不会把附件
//! 静默丢掉。失败按 1/2/4…30 秒退避；`getUpdates` 返回 `ok=false` 时保留 offset，
//! 下一次继续拉取（不丢已经确认的更新）。

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use hbot_core::{AttachmentKind, ConversationKind};

use crate::normalize::{
    EVENT_JOIN_REQUEST, EVENT_MEMBER_JOINED, EVENT_MEMBER_LEFT, InboundAttachment,
};

use super::attachment::{MultipartForm, OutboundFile};
use super::common::{
    SharedHealth, mark_connected, mark_disconnected, normalized, now_millis, parse_json, post_json,
    post_multipart, shared_health, touch,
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
                            for event in normalize_updates(&update) {
                                touch(&loop_health);
                                if tx.send(event).await.is_err() {
                                    return;
                                }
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

    /// 发图片、音频或文件；`caption` 可空，`reply_to` 是 Telegram 数字消息 ID 的字符串形态。
    pub async fn send_attachment(
        &self,
        chat_id: &str,
        kind: AttachmentKind,
        path: &str,
        caption: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        if caption.chars().count() > 1024 {
            return Err(AdapterError::protocol(
                "telegram 附件 caption 最多 1024 个字符，超过会被平台截断",
            ));
        }
        let file = OutboundFile::read(kind, path)?;
        let mut form = MultipartForm::new();
        form.text("chat_id", chat_id);
        if !caption.is_empty() {
            form.text("caption", caption);
        }
        if let Some(reply_to) = reply_to {
            let id = reply_to
                .parse::<i64>()
                .map_err(|_| AdapterError::protocol("telegram reply_to 必须是数字消息 ID"))?;
            form.text("reply_to_message_id", &id.to_string());
        }
        let (method, field) = match file.kind {
            AttachmentKind::Image => ("sendPhoto", "photo"),
            AttachmentKind::Audio => ("sendAudio", "audio"),
            AttachmentKind::File => ("sendDocument", "document"),
        };
        form.file(field, &file.filename, &file.bytes);
        let url = format!(
            "{}/bot{}/{method}",
            self.api_base,
            percent_encode(&self.bot_token)
        );
        post_multipart(
            &url,
            form,
            Vec::new(),
            self.timeout.max(Duration::from_secs(30)),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 群管：禁言 / 解除禁言一个成员。
    ///
    /// `restrictChatMember` 的 `permissions` 里每个字段都是独立开关；只传
    /// `can_send_messages` 时，未列的字段会按平台默认值处理，容易把“解除禁言”做成
    /// “恢复一部分发送能力”。这里显式把全部发送类开关写成同一个值。
    pub async fn restrict_chat_member(
        &self,
        chat_id: &str,
        user_id: i64,
        can_send: bool,
        until_date: Option<i64>,
    ) -> Result<(), AdapterError> {
        let mut body = json!({
            "chat_id": chat_id_value(chat_id),
            "user_id": user_id,
            "permissions": send_permissions(can_send),
        });
        if let Some(until_date) = until_date.filter(|value| *value > 0) {
            body["until_date"] = json!(until_date);
        }
        self.call_api("restrictChatMember", &body).await?;
        Ok(())
    }

    /// 群管：把成员移出群（Telegram 的 `banChatMember` 同时是“移除 + 禁止再加入”）。
    pub async fn ban_chat_member(&self, chat_id: &str, user_id: i64) -> Result<(), AdapterError> {
        let body = json!({
            "chat_id": chat_id_value(chat_id),
            "user_id": user_id,
            "revoke_messages": false,
        });
        self.call_api("banChatMember", &body).await?;
        Ok(())
    }

    /// 群管：解除封禁（`kick` 的第二步：先 ban 再 unban，成员才会被移出但能重新加入）。
    pub async fn unban_chat_member(&self, chat_id: &str, user_id: i64) -> Result<(), AdapterError> {
        let body = json!({
            "chat_id": chat_id_value(chat_id),
            "user_id": user_id,
            "only_if_banned": true,
        });
        self.call_api("unbanChatMember", &body).await?;
        Ok(())
    }

    /// 群管：撤回一条消息。
    pub async fn delete_message(&self, chat_id: &str, message_id: i64) -> Result<(), AdapterError> {
        let body = json!({
            "chat_id": chat_id_value(chat_id),
            "message_id": message_id,
        });
        self.call_api("deleteMessage", &body).await?;
        Ok(())
    }

    /// 群管：设置群默认发送权限（Telegram 没有 OneBot 式的“全员禁言开关”，这是
    /// 语义最接近的 `setChatPermissions`）。
    pub async fn set_chat_permissions(
        &self,
        chat_id: &str,
        can_send: bool,
    ) -> Result<(), AdapterError> {
        let body = json!({
            "chat_id": chat_id_value(chat_id),
            "permissions": send_permissions(can_send),
        });
        self.call_api("setChatPermissions", &body).await?;
        Ok(())
    }

    /// 群管：设置管理员的自定义头衔。
    ///
    /// Telegram 只允许给**管理员**设置自定义头衔，长度上限 16 字符；普通成员会由平台
    /// 返回错误。适配器不替调用方判断成员身份，也不截断文本 —— 截断会让调用方以为
    /// 设置成功的是完整头衔。
    pub async fn set_chat_administrator_custom_title(
        &self,
        chat_id: &str,
        user_id: i64,
        title: &str,
    ) -> Result<(), AdapterError> {
        if title.chars().count() > 16 {
            return Err(AdapterError::protocol(
                "telegram custom title supports at most 16 characters",
            ));
        }
        let body = json!({
            "chat_id": chat_id_value(chat_id),
            "user_id": user_id,
            "custom_title": title,
        });
        self.call_api("setChatAdministratorCustomTitle", &body)
            .await?;
        Ok(())
    }

    /// 群管：通过一条入群申请。
    ///
    /// Telegram 的 `approveChatJoinRequest` 只认 `chat_id` + `user_id`，没有理由字段；
    /// 调用前要求机器人是群管理员且群开启了“加入请求”。
    pub async fn approve_chat_join_request(
        &self,
        chat_id: &str,
        user_id: i64,
    ) -> Result<(), AdapterError> {
        let body = json!({
            "chat_id": chat_id_value(chat_id),
            "user_id": user_id,
        });
        self.call_api("approveChatJoinRequest", &body).await?;
        Ok(())
    }

    /// 群管：拒绝一条入群申请。Telegram 没有拒绝理由字段，理由由适配器层拒绝，
    /// 不在这里静默丢弃。
    pub async fn decline_chat_join_request(
        &self,
        chat_id: &str,
        user_id: i64,
    ) -> Result<(), AdapterError> {
        let body = json!({
            "chat_id": chat_id_value(chat_id),
            "user_id": user_id,
        });
        self.call_api("declineChatJoinRequest", &body).await?;
        Ok(())
    }

    /// 调一个 Bot API 方法，并检查 Telegram 的 `ok` 字段。
    async fn call_api(&self, method: &str, body: &Value) -> Result<Value, AdapterError> {
        let url = format!(
            "{}/bot{}/{method}",
            self.api_base,
            percent_encode(&self.bot_token)
        );
        let response = post_json(&url, body, Vec::new(), self.timeout, 1024 * 1024).await?;
        let value = parse_json(&response)?;
        if value.get("ok").and_then(Value::as_bool) != Some(true) {
            let description = value
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("Telegram 返回 ok=false");
            return Err(AdapterError::protocol(format!(
                "telegram {method} failed: {description}"
            )));
        }
        touch(&self.health);
        Ok(value.get("result").cloned().unwrap_or(Value::Null))
    }
}

/// `restrictChatMember` / `setChatPermissions` 的权限对象。
///
/// 只列发送类开关，管理类开关保持关闭：群管契约里的禁言只应当影响“能不能发言”，
/// 不应该顺手改掉置顶、邀请、管理话题等权限。
fn send_permissions(can_send: bool) -> Value {
    json!({
        "can_send_messages": can_send,
        "can_send_audios": can_send,
        "can_send_documents": can_send,
        "can_send_photos": can_send,
        "can_send_videos": can_send,
        "can_send_video_notes": can_send,
        "can_send_voice_notes": can_send,
        "can_send_polls": can_send,
        "can_send_other_messages": can_send,
        "can_add_web_page_previews": can_send,
        "can_change_info": false,
        "can_invite_users": false,
        "can_pin_messages": false,
        "can_manage_topics": false,
    })
}

async fn poll_once(
    api_base: &str,
    bot_token: &str,
    timeout: Duration,
    offset: Option<i64>,
) -> Result<Vec<Value>, AdapterError> {
    let mut url = format!(
        "{}/bot{}/getUpdates?timeout={POLL_TIMEOUT_SECS}&allowed_updates=%5B%22message%22%2C%22chat_join_request%22%5D",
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

/// `update` → 0..n 条归一化入站。
///
/// Telegram 把「入群 / 退群」塞在 `message` 服务消息里，一条更新可以一次加入多个
/// 成员；`chat_join_request` 则是顶层更新类型。普通消息仍走 [`normalize_update`]。
pub fn normalize_updates(update: &Value) -> Vec<NormalizedInbound> {
    if let Some(message) = update.get("message") {
        if let Some(members) = message.get("new_chat_members").and_then(Value::as_array) {
            return member_events(update, message, members, EVENT_MEMBER_JOINED);
        }
        if let Some(left) = message.get("left_chat_member") {
            return member_events(
                update,
                message,
                std::slice::from_ref(left),
                EVENT_MEMBER_LEFT,
            );
        }
    }
    if let Some(request) = update.get("chat_join_request")
        && let Some(event) = join_request_event(update, request)
    {
        return vec![event];
    }
    normalize_update(update).into_iter().collect()
}

fn member_events(
    update: &Value,
    message: &Value,
    members: &[Value],
    event_type: &str,
) -> Vec<NormalizedInbound> {
    let Some(chat) = message.get("chat") else {
        return Vec::new();
    };
    let Some(chat_id) = chat.get("id").and_then(Value::as_i64) else {
        return Vec::new();
    };
    let kind = chat_kind(chat);
    let message_id = message.get("message_id").and_then(Value::as_i64);
    let date = message.get("date").and_then(Value::as_i64);
    let operator = message
        .get("from")
        .and_then(|from| from.get("id"))
        .and_then(Value::as_i64)
        .map(|id| id.to_string());
    let mut events = Vec::new();
    for member in members {
        if member.get("is_bot").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(user_id) = member.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let user = user_id.to_string();
        let external_id = match (message_id, update.get("update_id").and_then(Value::as_i64)) {
            (Some(message_id), _) => {
                format!("tg-event-{chat_id}-{message_id}-{event_type}-{user}")
            }
            (None, Some(update_id)) => {
                format!("tg-event-{chat_id}-{update_id}-{event_type}-{user}")
            }
            (None, None) => format!("tg-event-{chat_id}-{event_type}-{user}"),
        };
        let mut event = normalized(
            external_id,
            chat_id.to_string(),
            kind,
            user.clone(),
            String::new(),
            None,
            update.clone(),
            date.map(|seconds| seconds.saturating_mul(1000)),
        );
        event.event_type = Some(event_type.to_owned());
        event.target_id = Some(user.clone());
        event.operator_id = operator.clone().filter(|operator| operator != &user);
        event.platform_message_id = message_id;
        events.push(event);
    }
    events
}

fn join_request_event(update: &Value, request: &Value) -> Option<NormalizedInbound> {
    let chat = request.get("chat")?;
    let chat_id = chat.get("id").and_then(Value::as_i64)?;
    let user_id = request
        .get("from")
        .and_then(|from| from.get("id"))
        .and_then(Value::as_i64)?;
    let date = request.get("date").and_then(Value::as_i64);
    let suffix = date
        .or_else(|| update.get("update_id").and_then(Value::as_i64))
        .map(|value| value.to_string())
        .unwrap_or_default();
    let mut event = normalized(
        format!("tg-event-{chat_id}-join_request-{user_id}-{suffix}"),
        chat_id.to_string(),
        chat_kind(chat),
        user_id.to_string(),
        String::new(),
        None,
        update.clone(),
        date.map(|seconds| seconds.saturating_mul(1000)),
    );
    event.event_type = Some(EVENT_JOIN_REQUEST.to_owned());
    event.target_id = Some(user_id.to_string());
    Some(event)
}

fn chat_kind(chat: &Value) -> ConversationKind {
    match chat
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("private")
    {
        "private" => ConversationKind::Private,
        "group" | "supergroup" => ConversationKind::Group,
        "channel" => ConversationKind::Channel,
        _ => ConversationKind::Unknown,
    }
}

/// `update` → 归一化入站；不是消息或没有可处理文本时返回 `None`。
pub fn normalize_update(update: &Value) -> Option<NormalizedInbound> {
    let message = update.get("message")?;
    let message_id = message.get("message_id").and_then(Value::as_i64)?;
    let chat = message.get("chat")?;
    let chat_id = chat.get("id").and_then(Value::as_i64)?;
    let kind = chat_kind(chat);
    let text = message
        .get("text")
        .or_else(|| message.get("caption"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let attachments = inbound_attachments(message);
    if text.is_empty() && attachments.is_empty() {
        return None;
    }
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
    let mut event = normalized(
        format!("tg-{chat_id}-{message_id}"),
        chat_id.to_string(),
        kind,
        sender,
        text,
        reply_to,
        update.clone(),
        date.map(|seconds| seconds.saturating_mul(1000)),
    );
    // `external_id` 是去重键（`tg-<chat>-<message>`），不是 Telegram 的数字消息 id。
    // 被动回复要用数字 id，否则 `reply_to_message_id` 会被平台拒绝；归一化层必须把
    // 真消息 id 单独带出去，不能指望调用方从 external_id 里拆。
    event.platform_message_id = Some(message_id);
    event.attachments = attachments;
    Some(event)
}

/// Telegram 入站媒体 → 结构化附件元数据。
///
/// 只保留平台明确给出的 `file_id` / 文件名 / 大小 / 宽高；不下载字节，也不猜 MIME。
/// 图片取分辨率最大的一档（Telegram 的 `photo` 是同一张图的多档缩略）。
fn inbound_attachments(message: &Value) -> Vec<InboundAttachment> {
    let mut attachments = Vec::new();
    if let Some(photos) = message.get("photo").and_then(Value::as_array)
        && let Some(photo) = photos.iter().max_by_key(|photo| {
            photo
                .get("file_size")
                .and_then(Value::as_u64)
                .unwrap_or_default()
        })
        && let Some(file_id) = photo.get("file_id").and_then(Value::as_str)
    {
        attachments.push(InboundAttachment {
            kind: AttachmentKind::Image,
            file_id: Some(file_id.to_owned()),
            file_name: None,
            url: None,
            file_size: photo.get("file_size").and_then(Value::as_u64),
            width: photo.get("width").and_then(Value::as_u64),
            height: photo.get("height").and_then(Value::as_u64),
        });
    }
    if let Some(document) = message.get("document")
        && let Some(file_id) = document.get("file_id").and_then(Value::as_str)
    {
        attachments.push(InboundAttachment {
            kind: AttachmentKind::File,
            file_id: Some(file_id.to_owned()),
            file_name: document
                .get("file_name")
                .and_then(Value::as_str)
                .map(str::to_owned),
            url: None,
            file_size: document.get("file_size").and_then(Value::as_u64),
            width: None,
            height: None,
        });
    }
    attachments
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

    use super::{chat_id_value, normalize_update, normalize_updates};
    use hbot_core::{AttachmentKind, ConversationKind};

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

    #[test]
    fn media_attachments_are_structured_and_largest_photo_wins() {
        let update = json!({
            "update_id": 43,
            "message": {
                "message_id": 9,
                "chat": {"id": 100, "type": "private"},
                "from": {"id": 100},
                "caption": "看图",
                "photo": [
                    {"file_id": "small", "file_size": 100, "width": 90, "height": 90},
                    {"file_id": "large", "file_size": 900, "width": 1280, "height": 1280}
                ]
            }
        });
        let event = normalize_update(&update).unwrap();
        assert_eq!(event.text, "看图");
        assert_eq!(event.attachments.len(), 1);
        let image = &event.attachments[0];
        assert_eq!(image.kind, AttachmentKind::Image);
        assert_eq!(image.file_id.as_deref(), Some("large"));
        assert_eq!(image.width, Some(1280));
        assert_eq!(image.file_size, Some(900));
        let payload = event.payload_json();
        assert_eq!(payload["attachments"][0]["kind"], "image");
        assert_eq!(payload["attachments"][0]["fileId"], "large");
    }

    #[test]
    fn new_members_and_left_members_become_one_event_per_user() {
        let joined = json!({
            "update_id": 50,
            "message": {
                "message_id": 20,
                "date": 1700000000,
                "chat": {"id": -100, "type": "supergroup"},
                "from": {"id": 1, "first_name": "Inviter"},
                "new_chat_members": [
                    {"id": 2, "first_name": "Alice"},
                    {"id": 3, "first_name": "Bob"}
                ]
            }
        });
        let events = normalize_updates(&joined);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_type.as_deref(), Some("member_joined"));
        assert_eq!(events[0].sender_id, "2");
        assert_eq!(events[0].target_id.as_deref(), Some("2"));
        assert_eq!(events[0].operator_id.as_deref(), Some("1"));
        assert_eq!(events[1].sender_id, "3");
        assert_ne!(events[0].external_id, events[1].external_id);

        let left = json!({
            "update_id": 51,
            "message": {
                "message_id": 21,
                "date": 1700000001,
                "chat": {"id": -100, "type": "supergroup"},
                "from": {"id": 9},
                "left_chat_member": {"id": 2}
            }
        });
        let events = normalize_updates(&left);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type.as_deref(), Some("member_left"));
        assert_eq!(events[0].sender_id, "2");
        assert_eq!(events[0].operator_id.as_deref(), Some("9"));
        assert!(events[0].reply_to.is_none());
    }

    #[test]
    fn chat_join_request_becomes_join_request() {
        let update = json!({
            "update_id": 60,
            "chat_join_request": {
                "chat": {"id": -100, "type": "supergroup"},
                "from": {"id": 7, "first_name": "Carol"},
                "user_chat_id": 7,
                "date": 1700000002
            }
        });
        let events = normalize_updates(&update);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type.as_deref(), Some("join_request"));
        assert_eq!(events[0].conversation_external_id, "-100");
        assert_eq!(events[0].sender_id, "7");
        assert!(events[0].reply_to.is_none());
        assert_eq!(
            normalize_updates(
                &json!({"update_id": 1, "message": {"message_id": 1, "chat": {"id": 1}}})
            )
            .len(),
            0
        );
    }
}
