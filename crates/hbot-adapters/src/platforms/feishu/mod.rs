//! 飞书（Lark）事件订阅适配器。
//!
//! # 入站
//!
//! 本机 HTTP 回调（`POST <path>`）：
//!
//! - `type = url_verification`：校验 `token` 后原样回 `challenge`；
//! - `schema = 2.0` 的 `im.message.receive_v1`：校验
//!   `X-Lark-Request-Timestamp` / `X-Lark-Request-Nonce` 与
//!   `X-Lark-Signature = sha256(timestamp + nonce + verificationToken + body)`，
//!   5 分钟重放窗口。
//!
//! 只处理明文回调；飞书后台开启「加密回调」时本适配器会明确拒绝，不会把密文当
//! JSON 猜。私聊会话 ID 用 `open_id`，群聊用 `chat_id`。
//!
//! # 出站
//!
//! `tenant_access_token/internal` 取 token（缓存到过期前 60 秒），再调
//! `/open-apis/im/v1/messages`；`reply_to` 非空走 `/messages/{id}/reply` 被动回复。
//! 只发文本；图片/文件上传尚未实现，调用方会收到明确的 `Unsupported`。

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use hbot_core::ConversationKind;

use super::common::{
    SharedHealth, lock, mark_connected, mark_disconnected, normalized, now_millis, parse_json,
    post_json, shared_health, touch,
};
use super::signing::{constant_time_eq, constant_time_hex_eq, sha256_hex};
use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;
use crate::server::{HttpResponse, read_request_with_timeout, write_response};

/// 平台标识。
pub const PLATFORM: &str = "feishu";

/// 默认开放平台根。
pub const DEFAULT_API_BASE: &str = "https://open.feishu.cn";

/// 入站正文上限。
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
/// 重放窗口。
pub const REPLAY_WINDOW: Duration = Duration::from_secs(300);

/// 飞书配置。
#[derive(Clone, Debug)]
pub struct FeishuConfig {
    /// 应用 AppID。
    pub app_id: String,
    /// 应用 AppSecret。
    pub app_secret: String,
    /// 事件订阅 Verification Token（回调签名用）。
    pub verification_token: String,
    /// 回调监听端口。
    pub port: u16,
    /// 回调路径。
    pub path: String,
    /// 开放平台根。
    pub api_base: String,
    /// HTTP 超时。
    pub timeout: Duration,
}

impl FeishuConfig {
    /// 最小配置。
    pub fn new(
        app_id: impl Into<String>,
        app_secret: impl Into<String>,
        verification_token: impl Into<String>,
        port: u16,
    ) -> Self {
        Self {
            app_id: app_id.into(),
            app_secret: app_secret.into(),
            verification_token: verification_token.into(),
            port,
            path: "/feishu/events".to_owned(),
            api_base: DEFAULT_API_BASE.to_owned(),
            timeout: Duration::from_secs(10),
        }
    }
}

struct TokenCache {
    token: String,
    expires_at: Instant,
}

/// 已启动的飞书客户端。
pub struct FeishuClient {
    health: SharedHealth,
    app_id: String,
    app_secret: String,
    api_base: String,
    timeout: Duration,
    token: Arc<Mutex<Option<TokenCache>>>,
    local_addr: SocketAddr,
    task: JoinHandle<()>,
}

impl Drop for FeishuClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FeishuClient {
    /// 绑定回调端口并启动接收循环。
    pub async fn start(
        config: FeishuConfig,
    ) -> Result<(Self, mpsc::Receiver<NormalizedInbound>), AdapterError> {
        if config.app_id.trim().is_empty() || config.app_secret.trim().is_empty() {
            return Err(AdapterError::protocol("飞书 appId / appSecret 不能为空"));
        }
        if config.verification_token.trim().is_empty() {
            return Err(AdapterError::protocol(
                "飞书 verificationToken 不能为空（回调签名需要它）",
            ));
        }
        let path = normalize_path(&config.path)?;
        let api_base = config.api_base.trim().trim_end_matches('/').to_owned();
        if !api_base.starts_with("http://") && !api_base.starts_with("https://") {
            return Err(AdapterError::protocol("飞书 apiBase 必须是 http(s) 地址"));
        }
        let listener = TcpListener::bind(("0.0.0.0", config.port))
            .await
            .map_err(|error| AdapterError::transport(format!("飞书回调监听失败：{error}")))?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| AdapterError::transport(format!("读取监听地址失败：{error}")))?;
        let (tx, rx) = mpsc::channel(1024);
        let health = shared_health();
        mark_connected(
            &health,
            Some(format!("http://{local_addr}{path}")),
            "飞书回调正在监听",
        );
        let loop_health = Arc::clone(&health);
        let verification_token = config.verification_token.clone();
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
                let token = verification_token.clone();
                let path = path.clone();
                tokio::spawn(async move {
                    let mut stream = stream;
                    let response = handle_request(&mut stream, &path, &token, &tx, &health).await;
                    if let Err(error) = write_response(&mut stream, &response).await {
                        tracing::debug!(%error, "飞书写响应失败");
                    }
                });
            }
        });
        Ok((
            Self {
                health,
                app_id: config.app_id,
                app_secret: config.app_secret,
                api_base,
                timeout: config.timeout,
                token: Arc::new(Mutex::new(None)),
                local_addr,
                task,
            },
            rx,
        ))
    }

    /// 实际监听地址。
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// 连接状态。
    pub fn health(&self) -> SharedHealth {
        Arc::clone(&self.health)
    }

    /// 主动发文本。
    pub async fn send_message(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        let token = self.tenant_token().await?;
        let content = json!({ "text": text }).to_string();
        if let Some(message_id) = reply_to {
            let url = format!(
                "{}/open-apis/im/v1/messages/{}/reply",
                self.api_base,
                encode_path(message_id)
            );
            let body = json!({"msg_type": "text", "content": content});
            post_json(
                &url,
                &body,
                vec![("Authorization".to_owned(), format!("Bearer {token}"))],
                self.timeout,
                MAX_BODY_BYTES,
            )
            .await?;
        } else {
            let receive_type = match kind {
                ConversationKind::Private => "open_id",
                _ => "chat_id",
            };
            let url = format!(
                "{}/open-apis/im/v1/messages?receive_id_type={receive_type}",
                self.api_base
            );
            let body = json!({
                "receive_id": conversation_external_id,
                "msg_type": "text",
                "content": content,
            });
            post_json(
                &url,
                &body,
                vec![("Authorization".to_owned(), format!("Bearer {token}"))],
                self.timeout,
                MAX_BODY_BYTES,
            )
            .await?;
        }
        touch(&self.health);
        Ok(())
    }

    async fn tenant_token(&self) -> Result<String, AdapterError> {
        if let Some(cache) = lock(&self.token).as_ref()
            && cache.expires_at > Instant::now() + Duration::from_secs(60)
        {
            return Ok(cache.token.clone());
        }
        let url = format!(
            "{}/open-apis/auth/v3/tenant_access_token/internal",
            self.api_base
        );
        let body = json!({ "app_id": self.app_id, "app_secret": self.app_secret });
        let response = post_json(&url, &body, Vec::new(), self.timeout, MAX_BODY_BYTES).await?;
        let value = parse_json(&response)?;
        let token = value
            .get("tenant_access_token")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| AdapterError::protocol("飞书没有返回 tenant_access_token"))?
            .to_owned();
        let expire = value.get("expire").and_then(Value::as_u64).unwrap_or(7200);
        *lock(&self.token) = Some(TokenCache {
            token: token.clone(),
            expires_at: Instant::now() + Duration::from_secs(expire),
        });
        Ok(token)
    }

    /// 图片/文件发送尚未实现。
    pub fn send_attachment_unsupported(&self) -> AdapterError {
        AdapterError::unsupported(
            "飞书适配器当前只发文本；图片/文件上传尚未实现（不会静默丢掉附件）",
        )
    }
}

async fn handle_request(
    stream: &mut tokio::net::TcpStream,
    path: &str,
    verification_token: &str,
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
    let timestamp = request
        .header("x-lark-request-timestamp")
        .unwrap_or_default();
    let nonce = request.header("x-lark-request-nonce").unwrap_or_default();
    let signature = request.header("x-lark-signature").unwrap_or_default();
    if timestamp.is_empty() || nonce.is_empty() || signature.is_empty() {
        return HttpResponse::text(401, "缺少飞书签名头");
    }
    let Ok(timestamp_ms) = timestamp.parse::<i64>() else {
        return HttpResponse::text(401, "飞书时间戳非法");
    };
    if (now_millis() - timestamp_ms).abs() > REPLAY_WINDOW.as_millis() as i64 {
        return HttpResponse::text(401, "飞书时间戳超出重放窗口");
    }
    let Ok(body) = request.text() else {
        return HttpResponse::text(400, "正文不是 UTF-8");
    };
    let expected = sha256_hex(format!("{timestamp}{nonce}{verification_token}{body}").as_bytes());
    if !constant_time_hex_eq(&expected, &signature.to_ascii_lowercase()) {
        return HttpResponse::text(401, "飞书签名不匹配");
    }
    let value: Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(error) => return HttpResponse::text(400, format!("正文不是合法 JSON：{error}")),
    };
    if value.get("encrypt").and_then(Value::as_str).is_some() {
        return HttpResponse::text(
            400,
            "飞书加密回调尚未实现；请在事件订阅里关闭 Encrypt Key，改用明文回调",
        );
    }
    if value.get("type").and_then(Value::as_str) == Some("url_verification") {
        let token = value
            .get("token")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !constant_time_eq(token.as_bytes(), verification_token.as_bytes()) {
            return HttpResponse::text(401, "飞书 challenge token 不匹配");
        }
        let challenge = value.get("challenge").cloned().unwrap_or(Value::Null);
        return HttpResponse::json(200, &json!({ "challenge": challenge }));
    }
    match normalize(&value) {
        Some(event) => {
            touch(health);
            if tx.send(event).await.is_err() {
                return HttpResponse::text(503, "supervisor 已关闭");
            }
            HttpResponse::json(200, &json!({ "code": 0 }))
        }
        None => HttpResponse::text(400, "不是可处理的消息事件"),
    }
}

/// 飞书事件 → 归一化入站；非消息事件返回 `None`。
pub fn normalize(value: &Value) -> Option<NormalizedInbound> {
    let event = value.get("event")?;
    if event.get("type").and_then(Value::as_str) != Some("im.message.receive_v1") {
        return None;
    }
    let message = event.get("message")?;
    let message_id = message.get("message_id").and_then(Value::as_str)?;
    let chat_id = message.get("chat_id").and_then(Value::as_str)?;
    let chat_type = message
        .get("chat_type")
        .and_then(Value::as_str)
        .unwrap_or("group");
    let kind = match chat_type {
        "p2p" => ConversationKind::Private,
        "group" => ConversationKind::Group,
        _ => ConversationKind::Unknown,
    };
    let sender = event
        .pointer("/sender/sender_id/open_id")
        .and_then(Value::as_str)
        .or_else(|| {
            event
                .pointer("/sender/sender_id/user_id")
                .and_then(Value::as_str)
        })
        .unwrap_or("unknown");
    let content = message
        .get("content")
        .and_then(Value::as_str)
        .and_then(|content| serde_json::from_str::<Value>(content).ok());
    let text = content
        .as_ref()
        .and_then(|content| content.get("text"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())?;
    let create_time = message
        .get("create_time")
        .and_then(Value::as_str)
        .and_then(|time| time.parse::<i64>().ok());
    let external_id = value
        .pointer("/header/event_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .unwrap_or(message_id);
    Some(normalized(
        external_id,
        chat_id,
        kind,
        sender,
        text,
        Some(message_id.to_owned()),
        value.clone(),
        create_time,
    ))
}

fn normalize_path(path: &str) -> Result<String, AdapterError> {
    let path = path.trim();
    if !path.starts_with('/') || path.contains('?') || path.contains('#') {
        return Err(AdapterError::protocol(
            "飞书回调 path 必须以 / 开头且不含 query/fragment",
        ));
    }
    Ok(path.to_owned())
}

fn encode_path(value: &str) -> String {
    super::signing::percent_encode(value)
}

/// 给测试用：按飞书规则造签名。
pub fn test_signature(
    verification_token: &str,
    timestamp: &str,
    nonce: &str,
    body: &str,
) -> String {
    sha256_hex(format!("{timestamp}{nonce}{verification_token}{body}").as_bytes())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{normalize, test_signature};
    use hbot_core::ConversationKind;

    #[test]
    fn normalizes_text_message_and_marks_passive_reply() {
        let value = json!({
            "schema": "2.0",
            "header": {"event_id": "evt-1", "event_type": "im.message.receive_v1"},
            "event": {
                "type": "im.message.receive_v1",
                "sender": {"sender_id": {"open_id": "ou-1"}},
                "message": {
                    "message_id": "om-1",
                    "chat_id": "oc-1",
                    "chat_type": "group",
                    "message_type": "text",
                    "create_time": "1700000000000",
                    "content": "{\"text\":\"@_user_1 你好\"}"
                }
            }
        });
        let event = normalize(&value).unwrap();
        assert_eq!(event.external_id, "evt-1");
        assert_eq!(event.conversation_external_id, "oc-1");
        assert_eq!(event.kind, ConversationKind::Group);
        assert_eq!(event.sender_id, "ou-1");
        assert_eq!(event.text, "@_user_1 你好");
        assert_eq!(event.reply_to.as_deref(), Some("om-1"));
    }

    #[test]
    fn p2p_and_non_message_are_handled() {
        let value = json!({
            "header": {"event_id": "evt-2"},
            "event": {
                "type": "im.message.receive_v1",
                "sender": {"sender_id": {"open_id": "ou-2"}},
                "message": {
                    "message_id": "om-2",
                    "chat_id": "oc-2",
                    "chat_type": "p2p",
                    "content": "{\"text\":\"hi\"}"
                }
            }
        });
        assert_eq!(normalize(&value).unwrap().kind, ConversationKind::Private);
        assert!(normalize(&json!({"event": {"type": "im.chat.member.bot.added_v1"}})).is_none());
        assert_eq!(test_signature("t", "1", "n", "{}").len(), 64);
    }
}
