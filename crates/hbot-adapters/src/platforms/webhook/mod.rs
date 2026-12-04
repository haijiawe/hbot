//! 通用 Webhook 适配器。
//!
//! # 协议
//!
//! 入站：本机 HTTP 监听 `POST <path>`，必须带两个头：
//!
//! - `X-HBot-Timestamp`：毫秒时间戳；与本机时间相差超过 5 分钟拒绝（重放窗口）；
//! - `X-HBot-Signature`：`hex(HMAC-SHA256(secret, timestamp + "." + 原始正文))`。
//!
//! 出站：把回复 `POST` 到配置的 `callbackUrl`，同样带 `X-HBot-Timestamp` 与
//! `X-HBot-Signature`。附件作为 `attachment` 对象随正文发送：
//! `{"kind":"image|file","name":"a.png","base64":"..."}`；单条正文上限 8 MiB，
//! 附件仍受 5 MiB 源文件上限约束。
//!
//! 正文是平台无关 JSON：
//!
//! ```json
//! {
//!   "id": "evt-1",
//!   "conversation": { "id": "room-1", "kind": "group", "title": "售后群" },
//!   "sender": { "id": "user-1" },
//!   "text": "在吗",
//!   "replyTo": null
//! }
//! ```
//!
//! `id` 缺省时用正文 SHA-256 当前幂等键：同一份正文重投递仍只处理一次。

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use hbot_core::{AttachmentKind, ConversationKind};

use super::attachment::OutboundFile;
use super::common::{
    SharedHealth, mark_connected, mark_disconnected, normalized, now_millis, post_json,
    shared_health, touch, truncate,
};
use super::signing::{constant_time_hex_eq, hmac_sha256_hex, sha256_hex};
use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;
use crate::server::{HttpResponse, read_request_with_timeout, write_response};

/// 平台标识。
pub const PLATFORM: &str = "webhook";

/// 入站正文上限。
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
/// 出站正文上限：5 MiB 附件 base64 后约 6.7 MiB，留余量。
pub const MAX_OUTBOUND_BODY_BYTES: usize = 8 * 1024 * 1024;
/// 重放窗口。
pub const REPLAY_WINDOW: Duration = Duration::from_secs(300);

/// Webhook 配置。
#[derive(Clone, Debug)]
pub struct WebhookConfig {
    /// 监听端口；0 只在测试里用（由系统分配）。
    pub port: u16,
    /// 监听路径，例如 `/webhook`。
    pub path: String,
    /// 签名密钥；空串拒绝。
    pub secret: String,
    /// 出站回调地址；空串表示只收不发（`send` 会明确报错）。
    pub callback_url: String,
    /// 出站超时。
    pub timeout: Duration,
}

impl WebhookConfig {
    /// 最小配置。
    pub fn new(port: u16, secret: impl Into<String>, callback_url: impl Into<String>) -> Self {
        Self {
            port,
            path: "/webhook".to_owned(),
            secret: secret.into(),
            callback_url: callback_url.into(),
            timeout: Duration::from_secs(10),
        }
    }
}

/// 已启动的 Webhook 客户端。
pub struct WebhookClient {
    health: SharedHealth,
    secret: String,
    callback_url: String,
    timeout: Duration,
    local_addr: SocketAddr,
    task: JoinHandle<()>,
}

impl Drop for WebhookClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// 一条 Webhook 附件消息。
///
/// 字段就是协议本身需要的字段；收进结构而不是继续加函数参数，避免调用点出现
/// 一长串位置参数（`id` 与 `conversation_external_id` 挨着，传反了也能编译）。
pub struct WebhookAttachment<'a> {
    /// 出站消息 ID。
    pub id: &'a str,
    /// 会话外部 ID。
    pub conversation_external_id: &'a str,
    /// 会话类型。
    pub kind: ConversationKind,
    /// 附件类型。
    pub attachment: AttachmentKind,
    /// 宿主已核验的绝对路径。
    pub path: &'a str,
    /// 随附件发送的文本（可空）。
    pub text: &'a str,
    /// 被动回复引用的入站消息 ID。
    pub reply_to: Option<&'a str>,
}

impl WebhookClient {
    /// 绑定端口并启动接收循环；返回客户端与入站事件流。
    pub async fn start(
        config: WebhookConfig,
    ) -> Result<(Self, mpsc::Receiver<NormalizedInbound>), AdapterError> {
        if config.secret.trim().is_empty() {
            return Err(AdapterError::protocol("webhook secret 不能为空"));
        }
        let path = normalize_path(&config.path)?;
        let listener = TcpListener::bind(("0.0.0.0", config.port))
            .await
            .map_err(|error| AdapterError::transport(format!("webhook 监听失败：{error}")))?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| AdapterError::transport(format!("读取监听地址失败：{error}")))?;
        let (tx, rx) = mpsc::channel(1024);
        let health = shared_health();
        mark_connected(
            &health,
            Some(format!("http://{local_addr}{path}")),
            "Webhook 正在监听",
        );
        let loop_health = Arc::clone(&health);
        let secret = config.secret.clone();
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = match listener.accept().await {
                    Ok(pair) => pair,
                    Err(error) => {
                        mark_disconnected(&loop_health, format!("accept 失败：{error}"));
                        break;
                    }
                };
                let tx = tx.clone();
                let health = Arc::clone(&loop_health);
                let secret = secret.clone();
                let path = path.clone();
                tokio::spawn(async move {
                    let mut stream = stream;
                    let response = handle_request(&mut stream, &path, &secret, &tx, &health).await;
                    if let Err(error) = write_response(&mut stream, &response).await {
                        tracing::debug!(%error, "webhook 写响应失败");
                    }
                });
            }
        });
        Ok((
            Self {
                health,
                secret: config.secret,
                callback_url: config.callback_url,
                timeout: config.timeout,
                local_addr,
                task,
            },
            rx,
        ))
    }

    /// 实际监听地址（测试用；端口 0 时由系统分配）。
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// 连接状态。
    pub fn health(&self) -> SharedHealth {
        Arc::clone(&self.health)
    }

    /// 发一条文本；`reply_to` 原样进回调 JSON。
    pub async fn send_message(
        &self,
        id: &str,
        conversation_external_id: &str,
        kind: ConversationKind,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        let body = json!({
            "id": id,
            "conversation": {
                "id": conversation_external_id,
                "kind": conversation_kind(kind),
            },
            "text": text,
            "replyTo": reply_to,
        });
        self.post_body(&body).await
    }

    /// 发图片或文件；附件以 base64 放进 `attachment` 对象。
    pub async fn send_attachment(
        &self,
        message: WebhookAttachment<'_>,
    ) -> Result<(), AdapterError> {
        let WebhookAttachment {
            id,
            conversation_external_id,
            kind,
            attachment,
            path,
            text,
            reply_to,
        } = message;
        let file = OutboundFile::read(attachment, path)?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&file.bytes);
        let body = json!({
            "id": id,
            "conversation": {
                "id": conversation_external_id,
                "kind": conversation_kind(kind),
            },
            "text": text,
            "replyTo": reply_to,
            "attachment": {
                "kind": match file.kind {
                    AttachmentKind::Image => "image",
                    AttachmentKind::Audio => "audio",
                    AttachmentKind::File => "file",
                },
                "name": file.filename,
                "base64": encoded,
            },
        });
        self.post_body(&body).await
    }

    async fn post_body(&self, body: &Value) -> Result<(), AdapterError> {
        if self.callback_url.trim().is_empty() {
            return Err(AdapterError::unsupported(
                "webhook callbackUrl 未配置，不能发出站消息",
            ));
        }
        let timestamp = now_millis().to_string();
        let raw = serde_json::to_string(body)
            .map_err(|error| AdapterError::protocol(format!("序列化 webhook 出站失败：{error}")))?;
        let signature = hmac_sha256_hex(
            self.secret.as_bytes(),
            format!("{timestamp}.{raw}").as_bytes(),
        );
        let headers = vec![
            ("X-HBot-Timestamp".to_owned(), timestamp),
            ("X-HBot-Signature".to_owned(), signature),
        ];
        post_json(
            &self.callback_url,
            body,
            headers,
            self.timeout,
            MAX_OUTBOUND_BODY_BYTES,
        )
        .await?;
        touch(&self.health);
        Ok(())
    }
}

async fn handle_request(
    stream: &mut tokio::net::TcpStream,
    path: &str,
    secret: &str,
    tx: &mpsc::Sender<NormalizedInbound>,
    health: &SharedHealth,
) -> HttpResponse {
    let request =
        match read_request_with_timeout(stream, MAX_BODY_BYTES, Duration::from_secs(10)).await {
            Ok(request) => request,
            Err(error) => return HttpResponse::text(400, format!("读取请求失败：{error}")),
        };
    if request.method == "GET" && request.path.starts_with("/healthz") {
        return HttpResponse::json(200, &json!({ "ok": true }));
    }
    if request.method != "POST" {
        return HttpResponse::text(405, "只接受 POST");
    }
    if request.path.split('?').next().unwrap_or(&request.path) != path {
        return HttpResponse::text(404, "路径不匹配");
    }
    let timestamp = request.header("x-hbot-timestamp").unwrap_or_default();
    let signature = request.header("x-hbot-signature").unwrap_or_default();
    if timestamp.is_empty() || signature.is_empty() {
        return HttpResponse::text(401, "缺少签名头");
    }
    let Ok(timestamp_ms) = timestamp.parse::<i64>() else {
        return HttpResponse::text(401, "时间戳非法");
    };
    if (now_millis() - timestamp_ms).abs() > REPLAY_WINDOW.as_millis() as i64 {
        return HttpResponse::text(401, "时间戳超出重放窗口");
    }
    let Ok(body) = request.text() else {
        return HttpResponse::text(400, "正文不是 UTF-8");
    };
    let expected = hmac_sha256_hex(secret.as_bytes(), format!("{timestamp}.{body}").as_bytes());
    if !constant_time_hex_eq(&expected, &signature.to_ascii_lowercase()) {
        return HttpResponse::text(401, "签名不匹配");
    }
    let value: Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(error) => return HttpResponse::text(400, format!("正文不是合法 JSON：{error}")),
    };
    match normalize(&value) {
        Ok(event) => {
            touch(health);
            if tx.send(event).await.is_err() {
                return HttpResponse::text(503, "supervisor 已关闭");
            }
            HttpResponse::json(202, &json!({ "ok": true }))
        }
        Err(error) => HttpResponse::text(400, truncate(&error.to_string(), 200)),
    }
}

/// 正文 → 归一化入站。
///
/// 普通消息必须带 `text`；群事件可以只带 `eventType`（例如自定义桥接把 Telegram /
/// Discord 的成员事件转成统一 JSON），事件没有可执行文本时 `text` 为空串。
pub fn normalize(value: &Value) -> Result<NormalizedInbound, AdapterError> {
    let event_type = value
        .get("eventType")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|event_type| !event_type.is_empty() && *event_type != "message")
        .map(str::to_owned);
    let text = value
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or_default()
        .to_owned();
    if event_type.is_none() && text.is_empty() {
        return Err(AdapterError::protocol("webhook 正文缺 text"));
    }
    let conversation_id = value
        .pointer("/conversation/id")
        .and_then(Value::as_str)
        .or_else(|| value.get("conversationId").and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AdapterError::protocol("webhook 正文缺 conversation.id"))?;
    let kind = value
        .pointer("/conversation/kind")
        .and_then(Value::as_str)
        .or_else(|| value.get("kind").and_then(Value::as_str))
        .map(parse_kind)
        .unwrap_or(ConversationKind::Unknown);
    let sender = value
        .pointer("/sender/id")
        .and_then(Value::as_str)
        .or_else(|| value.get("senderId").and_then(Value::as_str))
        .map(str::trim)
        .filter(|sender| !sender.is_empty())
        .ok_or_else(|| AdapterError::protocol("webhook 正文缺 sender.id"))?;
    let external_id = value
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let canonical = serde_json::to_string(value).unwrap_or_default();
            format!("wh-{}", sha256_hex(canonical.as_bytes()))
        });
    let reply_to = value
        .get("replyTo")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let at = value.get("at").and_then(Value::as_i64);
    let mut event = normalized(
        external_id,
        conversation_id,
        kind,
        sender,
        text,
        reply_to,
        value.clone(),
        at,
    );
    event.event_type = event_type;
    event.target_id = value
        .get("targetId")
        .and_then(Value::as_str)
        .map(str::to_owned);
    event.operator_id = value
        .get("operatorId")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(event)
}

fn conversation_kind(kind: ConversationKind) -> &'static str {
    match kind {
        ConversationKind::Private => "private",
        ConversationKind::Group => "group",
        ConversationKind::Channel => "channel",
        ConversationKind::Unknown => "unknown",
    }
}

fn parse_kind(kind: &str) -> ConversationKind {
    match kind {
        "private" => ConversationKind::Private,
        "group" => ConversationKind::Group,
        "channel" => ConversationKind::Channel,
        _ => ConversationKind::Unknown,
    }
}

fn normalize_path(path: &str) -> Result<String, AdapterError> {
    let path = path.trim();
    if !path.starts_with('/') || path.contains('?') || path.contains('#') {
        return Err(AdapterError::protocol(
            "webhook path 必须以 / 开头且不含 query/fragment",
        ));
    }
    Ok(path.to_owned())
}

/// 给测试用：按同一签名规则造一个请求头。
pub fn test_signature(secret: &str, timestamp: &str, body: &str) -> String {
    hmac_sha256_hex(secret.as_bytes(), format!("{timestamp}.{body}").as_bytes())
}
#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{normalize, test_signature};
    use hbot_core::ConversationKind;

    #[test]
    fn normalizes_flat_and_nested_payloads() {
        let event = normalize(&json!({
            "id": "evt-1",
            "conversation": {"id": "room-1", "kind": "group"},
            "sender": {"id": "user-1"},
            "text": " 在吗 ",
            "replyTo": "m-2"
        }))
        .unwrap();
        assert_eq!(event.external_id, "evt-1");
        assert_eq!(event.conversation_external_id, "room-1");
        assert_eq!(event.kind, ConversationKind::Group);
        assert_eq!(event.sender_id, "user-1");
        assert_eq!(event.text, "在吗");
        assert_eq!(event.reply_to.as_deref(), Some("m-2"));
    }

    #[test]
    fn missing_id_hashes_body_and_missing_text_is_rejected() {
        let value = json!({
            "conversationId": "c-1",
            "senderId": "u-1",
            "kind": "private",
            "text": "hi"
        });
        let first = normalize(&value).unwrap();
        let second = normalize(&value).unwrap();
        assert_eq!(first.external_id, second.external_id);
        assert!(first.external_id.starts_with("wh-"));
        assert!(normalize(&json!({"conversationId":"c","senderId":"u"})).is_err());
    }

    #[test]
    fn event_type_payloads_do_not_need_text() {
        let event = normalize(&json!({
            "id": "evt-join",
            "conversation": {"id": "room-1", "kind": "group"},
            "sender": {"id": "user-1"},
            "eventType": "member_joined",
            "targetId": "user-1",
            "operatorId": "admin-1"
        }))
        .expect("群事件可以没有 text");
        assert_eq!(event.event_type.as_deref(), Some("member_joined"));
        assert_eq!(event.target_id.as_deref(), Some("user-1"));
        assert_eq!(event.operator_id.as_deref(), Some("admin-1"));
        assert!(event.text.is_empty());
        assert!(event.reply_to.is_none());
    }

    #[test]
    fn signature_is_hex_and_message_bound() {
        let signature = test_signature("secret", "1700000000000", r#"{"text":"hi"}"#);
        assert_eq!(signature.len(), 64);
        assert!(signature.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(
            signature,
            test_signature("secret", "1700000000001", r#"{"text":"hi"}"#)
        );
    }
}
