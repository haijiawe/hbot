//! 钉钉 Stream 模式适配器。
//!
//! # 协议
//!
//! 1. `POST https://api.dingtalk.com/v1.0/gateway/connections/open`，带
//!    `clientId` / `clientSecret` 与一个 `CALLBACK` 订阅
//!    （topic `/v1.0/im/bot/messages/get`），换回 `endpoint` + `ticket`；
//! 2. 连 `endpoint?ticket=...` 的 WebSocket；服务端推 `CALLBACK` 帧，
//!    `data` 是机器人消息 JSON；
//! 3. 每帧回 ACK：`{"code":200,"headers":{"messageId":"..."},"message":"OK"}`；
//! 4. 断线按 1/2/4…30 秒退避，重连前重新 open 一次拿新 ticket。
//!
//! 出站用钉钉机器人 OpenAPI：先取 `accessToken`，群聊
//! `robot/groupMessages/send`、单聊 `robot/oToMessages/batchSend`。
//! 只发文本；图片/文件尚未实现。

use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream};

use hbot_core::ConversationKind;

use super::common::{
    SharedHealth, lock, mark_connected, mark_disconnected, normalized, now_millis, parse_json,
    post_json, shared_health, strip_mention, touch,
};
use super::signing::percent_encode;
use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;

/// 平台标识。
pub const PLATFORM: &str = "dingtalk";

/// 默认 OpenAPI 根。
pub const DEFAULT_API_BASE: &str = "https://api.dingtalk.com";

/// 回调 topic。
pub const MESSAGE_TOPIC: &str = "/v1.0/im/bot/messages/get";

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct TokenCache {
    token: String,
    expires_at: Instant,
}

/// 钉钉配置。
#[derive(Clone, Debug)]
pub struct DingTalkConfig {
    /// 应用 ClientID（AppKey）。
    pub client_id: String,
    /// 应用 ClientSecret（AppSecret）。
    pub client_secret: String,
    /// API 根。
    pub api_base: String,
    /// HTTP 超时。
    pub timeout: Duration,
}

impl DingTalkConfig {
    /// 最小配置。
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            api_base: DEFAULT_API_BASE.to_owned(),
            timeout: Duration::from_secs(10),
        }
    }
}

/// 已启动的钉钉客户端。
pub struct DingTalkClient {
    health: SharedHealth,
    client_id: String,
    client_secret: String,
    api_base: String,
    timeout: Duration,
    token: Arc<Mutex<Option<TokenCache>>>,
    task: JoinHandle<()>,
}

impl Drop for DingTalkClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl DingTalkClient {
    /// 启动 Stream 接收循环。
    pub async fn start(
        config: DingTalkConfig,
    ) -> Result<(Self, mpsc::Receiver<NormalizedInbound>), AdapterError> {
        if config.client_id.trim().is_empty() || config.client_secret.trim().is_empty() {
            return Err(AdapterError::protocol(
                "钉钉 clientId / clientSecret 不能为空",
            ));
        }
        let api_base = config.api_base.trim().trim_end_matches('/').to_owned();
        if !api_base.starts_with("http://") && !api_base.starts_with("https://") {
            return Err(AdapterError::protocol("钉钉 apiBase 必须是 http(s) 地址"));
        }
        let (tx, rx) = mpsc::channel(1024);
        let health = shared_health();
        mark_connected(&health, Some(api_base.clone()), "钉钉 Stream 启动");
        let loop_health = Arc::clone(&health);
        let loop_base = api_base.clone();
        let loop_id = config.client_id.clone();
        let loop_secret = config.client_secret.clone();
        let timeout = config.timeout;
        let task = tokio::spawn(async move {
            let mut backoff = Duration::from_secs(1);
            loop {
                match open_connection(&loop_base, &loop_id, &loop_secret, timeout).await {
                    Ok((stream, endpoint)) => {
                        mark_connected(&loop_health, Some(endpoint), "钉钉 Stream 已连接");
                        backoff = Duration::from_secs(1);
                        if let Err(error) = read_stream(stream, &tx, &loop_health).await {
                            mark_disconnected(&loop_health, error.to_string());
                            tracing::warn!(%error, "钉钉 Stream 断开，退避后重连");
                        }
                    }
                    Err(error) => {
                        mark_disconnected(&loop_health, error.to_string());
                        tracing::warn!(%error, "钉钉 Stream 连接失败");
                    }
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(30));
            }
        });
        Ok((
            Self {
                health,
                client_id: config.client_id,
                client_secret: config.client_secret,
                api_base,
                timeout: config.timeout,
                token: Arc::new(Mutex::new(None)),
                task,
            },
            rx,
        ))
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
        sender_id: Option<&str>,
    ) -> Result<(), AdapterError> {
        let token = self.access_token().await?;
        let msg_param = json!({ "content": text }).to_string();
        let (url, body) = match kind {
            ConversationKind::Group | ConversationKind::Channel => (
                format!("{}/v1.0/robot/groupMessages/send", self.api_base),
                json!({
                    "robotCode": self.client_id,
                    "openConversationId": conversation_external_id,
                    "msgKey": "sampleText",
                    "msgParam": msg_param,
                }),
            ),
            _ => {
                let user = sender_id.unwrap_or(conversation_external_id);
                (
                    format!("{}/v1.0/robot/oToMessages/batchSend", self.api_base),
                    json!({
                        "robotCode": self.client_id,
                        "userIds": [user],
                        "msgKey": "sampleText",
                        "msgParam": msg_param,
                    }),
                )
            }
        };
        post_json(
            &url,
            &body,
            vec![("x-acs-dingtalk-access-token".to_owned(), token)],
            self.timeout,
            1024 * 1024,
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    async fn access_token(&self) -> Result<String, AdapterError> {
        if let Some(cache) = lock(&self.token).as_ref()
            && cache.expires_at > Instant::now() + Duration::from_secs(60)
        {
            return Ok(cache.token.clone());
        }
        let url = format!("{}/v1.0/oauth2/accessToken", self.api_base);
        let body = json!({
            "appKey": self.client_id,
            "appSecret": self.client_secret,
        });
        let response = post_json(&url, &body, Vec::new(), self.timeout, 1024 * 1024).await?;
        let value = parse_json(&response)?;
        let token = value
            .get("accessToken")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| AdapterError::protocol("钉钉没有返回 accessToken"))?
            .to_owned();
        let expire = value
            .get("expireIn")
            .and_then(Value::as_u64)
            .unwrap_or(7200);
        *lock(&self.token) = Some(TokenCache {
            token: token.clone(),
            expires_at: Instant::now() + Duration::from_secs(expire),
        });
        Ok(token)
    }

    /// 图片/文件发送尚未实现。
    pub fn send_attachment_unsupported(&self) -> AdapterError {
        AdapterError::unsupported(
            "钉钉适配器当前只发文本；图片/文件上传尚未实现（不会静默丢掉附件）",
        )
    }
}

async fn open_connection(
    api_base: &str,
    client_id: &str,
    client_secret: &str,
    timeout: Duration,
) -> Result<(WsStream, String), AdapterError> {
    let url = format!(
        "{}/v1.0/gateway/connections/open",
        api_base.trim_end_matches('/')
    );
    let body = json!({
        "clientId": client_id,
        "clientSecret": client_secret,
        "subscriptions": [{"type": "CALLBACK", "topic": MESSAGE_TOPIC}],
        "ua": "hbot/0.1",
    });
    let response = post_json(&url, &body, Vec::new(), timeout, 1024 * 1024).await?;
    let value = parse_json(&response)?;
    let endpoint = value
        .get("endpoint")
        .and_then(Value::as_str)
        .filter(|endpoint| endpoint.starts_with("ws://") || endpoint.starts_with("wss://"))
        .ok_or_else(|| AdapterError::protocol("钉钉没有返回合法 endpoint"))?
        .to_owned();
    let ticket = value
        .get("ticket")
        .and_then(Value::as_str)
        .filter(|ticket| !ticket.is_empty())
        .ok_or_else(|| AdapterError::protocol("钉钉没有返回 ticket"))?;
    let separator = if endpoint.contains('?') { '&' } else { '?' };
    let full = format!("{endpoint}{separator}ticket={}", percent_encode(ticket));
    let stream = connect_ws(&full, timeout).await?;
    Ok((stream, endpoint))
}

async fn connect_ws(url: &str, timeout: Duration) -> Result<WsStream, AdapterError> {
    // `IntoClientRequest` 对 `ws://host?ticket=...` 会生成 `?ticket=...` 作为
    // request-target（没有前导 `/`），RFC 6455 的服务端会当成非法 HTTP 请求。
    // 先把“无路径但有 query”的地址补成 `/?ticket=...`，别改主机名与 scheme。
    let normalized = url
        .split_once("://")
        .map(|(scheme, rest)| {
            let boundary = rest.find(['/', '?']).unwrap_or(rest.len());
            let authority = &rest[..boundary];
            let tail = &rest[boundary..];
            let target = if tail.is_empty() {
                "/".to_owned()
            } else if tail.starts_with('/') {
                tail.to_owned()
            } else {
                format!("/{tail}")
            };
            format!("{scheme}://{authority}{target}")
        })
        .unwrap_or_else(|| url.to_owned());
    let request = normalized
        .into_client_request()
        .map_err(|error| AdapterError::protocol(format!("钉钉 WS 请求非法：{error}")))?;
    let connector = if url.starts_with("wss://") {
        Some(Connector::Rustls(crate::tls::client_config(&[])?))
    } else {
        None
    };
    let connecting =
        tokio_tungstenite::connect_async_tls_with_config(request, None, false, connector);
    let (stream, _) = tokio::time::timeout(timeout, connecting)
        .await
        .map_err(|_| AdapterError::timeout("dingtalk ws connect", timeout))?
        .map_err(|error| AdapterError::transport(format!("钉钉 WS 连接失败：{error}")))?;
    Ok(stream)
}

async fn read_stream(
    mut stream: WsStream,
    tx: &mpsc::Sender<NormalizedInbound>,
    health: &SharedHealth,
) -> Result<(), AdapterError> {
    while let Some(frame) = stream.next().await {
        let frame =
            frame.map_err(|error| AdapterError::transport(format!("钉钉 WS 读失败：{error}")))?;
        match frame {
            WsMessage::Text(text) => {
                let value: Value = serde_json::from_str(&text)
                    .map_err(|error| AdapterError::protocol(format!("钉钉帧不是 JSON：{error}")))?;
                if let Some(message_id) =
                    value.pointer("/headers/messageId").and_then(Value::as_str)
                {
                    let ack = json!({
                        "code": 200,
                        "headers": {"messageId": message_id},
                        "message": "OK",
                    });
                    stream
                        .send(WsMessage::Text(ack.to_string()))
                        .await
                        .map_err(|error| {
                            AdapterError::transport(format!("钉钉 ACK 写失败：{error}"))
                        })?;
                }
                if let Some(event) = normalize_frame(&value) {
                    touch(health);
                    if tx.send(event).await.is_err() {
                        return Ok(());
                    }
                }
            }
            WsMessage::Close(_) => {
                return Err(AdapterError::transport("钉钉 Stream 被对端关闭"));
            }
            WsMessage::Ping(payload) => {
                stream
                    .send(WsMessage::Pong(payload))
                    .await
                    .map_err(|error| AdapterError::transport(format!("钉钉 Pong 失败：{error}")))?;
            }
            _ => {}
        }
    }
    Err(AdapterError::transport("钉钉 Stream 读循环结束"))
}

/// Stream 帧 → 归一化入站；非机器人消息返回 `None`。
pub fn normalize_frame(frame: &Value) -> Option<NormalizedInbound> {
    let data = frame.get("data")?;
    let data = match data {
        Value::String(raw) => serde_json::from_str::<Value>(raw).ok()?,
        Value::Object(_) => data.clone(),
        _ => return None,
    };
    let msg_type = data
        .get("msgtype")
        .or_else(|| data.get("msgType"))
        .and_then(Value::as_str)
        .unwrap_or("text");
    if msg_type != "text" {
        return None;
    }
    let content = data
        .pointer("/text/content")
        .and_then(Value::as_str)
        .or_else(|| data.get("content").and_then(Value::as_str))
        .map(str::trim)
        .filter(|content| !content.is_empty())?;
    let conversation_id = data
        .get("conversationId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())?;
    let conversation_type = data
        .get("conversationType")
        .and_then(Value::as_str)
        .unwrap_or("1");
    let kind = match conversation_type {
        "2" => ConversationKind::Group,
        "1" => ConversationKind::Private,
        _ => ConversationKind::Unknown,
    };
    let sender = data
        .get("senderStaffId")
        .and_then(Value::as_str)
        .or_else(|| data.get("senderId").and_then(Value::as_str))
        .unwrap_or("unknown");
    let external_id = data
        .get("msgId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("ding-{}-{}", conversation_id, now_millis()));
    let title = data.get("conversationTitle").and_then(Value::as_str);
    let mut event = normalized(
        external_id,
        conversation_id,
        kind,
        sender,
        strip_mention(content, data.get("robotName").and_then(Value::as_str)),
        None,
        frame.clone(),
        None,
    );
    if let Some(title) = title {
        // 标题不进 `raw` 之外的领域字段；事件消费方仍从 raw 取。
        event.raw["conversationTitle"] = json!(title);
    }
    Some(event)
}

/// 给测试用：构造一个最小 CALLBACK 帧。
#[cfg(test)]
fn test_frame(data: Value) -> Value {
    json!({
        "type": "CALLBACK",
        "headers": {"topic": MESSAGE_TOPIC, "messageId": "mid-1"},
        "data": data.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{normalize_frame, test_frame};
    use hbot_core::ConversationKind;

    #[test]
    fn normalizes_group_and_private_frames() {
        let frame = test_frame(json!({
            "msgId": "m-1",
            "msgtype": "text",
            "text": {"content": " 你好 "},
            "conversationId": "cid-1",
            "conversationType": "2",
            "conversationTitle": "售后群",
            "senderStaffId": "staff-1"
        }));
        let event = normalize_frame(&frame).unwrap();
        assert_eq!(event.external_id, "m-1");
        assert_eq!(event.conversation_external_id, "cid-1");
        assert_eq!(event.kind, ConversationKind::Group);
        assert_eq!(event.sender_id, "staff-1");
        assert_eq!(event.text, "你好");
        assert_eq!(event.raw["conversationTitle"], "售后群");

        let private = test_frame(json!({
            "msgId": "m-2",
            "msgtype": "text",
            "text": {"content": "hi"},
            "conversationId": "cid-2",
            "conversationType": "1",
            "senderStaffId": "staff-2"
        }));
        assert_eq!(
            normalize_frame(&private).unwrap().kind,
            ConversationKind::Private
        );
        assert!(normalize_frame(&test_frame(json!({"msgtype": "image"}))).is_none());
    }
}
