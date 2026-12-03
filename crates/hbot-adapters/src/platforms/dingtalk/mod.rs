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
//! `robot/groupMessages/send`、单聊 `robot/oToMessages/batchSend`。单聊的 `userIds`
//! 必须用入站 `senderStaffId`，不能拿 `conversationId` 冒充；进程内按会话缓存最近一次
//! 入站路由（sender + `sessionWebhook`），有 `reply_to` 且缓存未过期时走被动回复。
//! 图片/文件先 `media/upload` 换 `media_id`，再用 `sampleImageMsg` / `sampleFile` 发送。

use std::collections::HashMap;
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

use hbot_core::{AttachmentKind, ConversationKind};

use super::attachment::{MultipartForm, OutboundFile};
use super::common::{
    SharedHealth, lock, mark_connected, mark_disconnected, normalized, now_millis, parse_json,
    post_json, post_multipart, shared_health, strip_mention, touch,
};
use super::signing::percent_encode;
use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;

/// 平台标识。
pub const PLATFORM: &str = "dingtalk";

/// 默认 OpenAPI 根。
pub const DEFAULT_API_BASE: &str = "https://api.dingtalk.com";

/// 钉钉媒体上传使用旧版 OAPI 根。
pub const DEFAULT_MEDIA_BASE: &str = "https://oapi.dingtalk.com";

/// 回调 topic。
pub const MESSAGE_TOPIC: &str = "/v1.0/im/bot/messages/get";

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct TokenCache {
    token: String,
    expires_at: Instant,
}

/// 进程内缓存的最近一次入站路由；`sessionWebhook` 是带临时凭证的 URL，不落日志。
#[derive(Clone, Debug)]
struct DingTalkRoute {
    sender_id: String,
    session_webhook: Option<String>,
    session_expires_at_ms: Option<i64>,
}

impl DingTalkRoute {
    fn webhook_available(&self) -> bool {
        if self
            .session_webhook
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .is_none()
        {
            return false;
        }
        self.session_expires_at_ms
            .map(|expires| expires > now_millis() + 1000)
            .unwrap_or(true)
    }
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
    /// 媒体上传根（旧版 OAPI）。
    pub media_base: String,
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
            media_base: DEFAULT_MEDIA_BASE.to_owned(),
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
    media_base: String,
    timeout: Duration,
    token: Arc<Mutex<Option<TokenCache>>>,
    routes: Arc<Mutex<HashMap<String, DingTalkRoute>>>,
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
        let routes = Arc::new(Mutex::new(HashMap::new()));
        let loop_health = Arc::clone(&health);
        let loop_base = api_base.clone();
        let loop_id = config.client_id.clone();
        let loop_secret = config.client_secret.clone();
        let loop_routes = Arc::clone(&routes);
        let timeout = config.timeout;
        let task = tokio::spawn(async move {
            let mut backoff = Duration::from_secs(1);
            loop {
                match open_connection(&loop_base, &loop_id, &loop_secret, timeout).await {
                    Ok((stream, endpoint)) => {
                        mark_connected(&loop_health, Some(endpoint), "钉钉 Stream 已连接");
                        backoff = Duration::from_secs(1);
                        if let Err(error) =
                            read_stream(stream, &tx, &loop_health, &loop_routes).await
                        {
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
                media_base: config.media_base.trim().trim_end_matches('/').to_owned(),
                timeout: config.timeout,
                token: Arc::new(Mutex::new(None)),
                routes,
                task,
            },
            rx,
        ))
    }

    /// 连接状态。
    pub fn health(&self) -> SharedHealth {
        Arc::clone(&self.health)
    }

    /// 主动发文本；`reply_to` 存在时优先走入站缓存的 `sessionWebhook` 被动回复。
    pub async fn send_message(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        text: &str,
        sender_id: Option<&str>,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        if reply_to.is_some() {
            return self
                .send_via_session_webhook(conversation_external_id, text)
                .await;
        }
        self.send_robot(
            conversation_external_id,
            kind,
            "sampleText",
            json!({ "content": text }).to_string(),
            sender_id,
        )
        .await
    }

    /// 发图片、音频或文件：先 `media/upload` 换 `media_id`，再用对应模板发送。
    /// 钉钉没有通用语音消息模板，音频按 `sampleFile` 文件消息发出；`media/upload`
    /// 对文件扩展名有白名单，音频只放行常见格式，不猜容器。
    pub async fn send_attachment(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        attachment: AttachmentKind,
        path: &str,
        sender_id: Option<&str>,
    ) -> Result<(), AdapterError> {
        let file = OutboundFile::read(attachment, path)?;
        let extension = file_extension(&file.filename)?;
        let upload_type = match file.kind {
            AttachmentKind::Image => {
                if !matches!(extension.as_str(), "jpg" | "jpeg" | "gif" | "png" | "bmp") {
                    return Err(AdapterError::unsupported(format!(
                        "钉钉图片只支持 jpg/gif/png/bmp，收到 .{extension}"
                    )));
                }
                "image"
            }
            AttachmentKind::Audio | AttachmentKind::File => {
                if !matches!(
                    extension.as_str(),
                    "doc"
                        | "docx"
                        | "xls"
                        | "xlsx"
                        | "ppt"
                        | "pptx"
                        | "zip"
                        | "pdf"
                        | "rar"
                        | "mp3"
                        | "wav"
                        | "ogg"
                        | "m4a"
                        | "aac"
                        | "amr"
                ) {
                    return Err(AdapterError::unsupported(format!(
                        "钉钉文件只支持 doc/docx/xls/xlsx/ppt/pptx/zip/pdf/rar/mp3/wav/ogg/m4a/aac/amr，收到 .{extension}"
                    )));
                }
                "file"
            }
        };
        let token = self.access_token().await?;
        let media_id = self.upload_media(&token, upload_type, &file).await?;
        let (msg_key, msg_param) = match file.kind {
            AttachmentKind::Image => (
                "sampleImageMsg",
                json!({ "photoURL": media_id }).to_string(),
            ),
            AttachmentKind::Audio | AttachmentKind::File => (
                "sampleFile",
                json!({
                    "mediaId": media_id,
                    "fileName": file.filename.clone(),
                    "fileType": extension,
                })
                .to_string(),
            ),
        };
        self.send_robot(
            conversation_external_id,
            kind,
            msg_key,
            msg_param,
            sender_id,
        )
        .await
    }

    async fn send_via_session_webhook(
        &self,
        conversation_external_id: &str,
        text: &str,
    ) -> Result<(), AdapterError> {
        let route = self.route(conversation_external_id)?;
        if !route.webhook_available() {
            return Err(AdapterError::unsupported(
                "钉钉被动回复缺少可用的 sessionWebhook：请等该会话重新发来消息，或去掉 reply_to 改主动发送",
            ));
        }
        let webhook = route
            .session_webhook
            .as_deref()
            .expect("webhook_available 已检查");
        let body = json!({
            "msgtype": "text",
            "text": {"content": text},
        });
        post_json(webhook, &body, Vec::new(), self.timeout, 1024 * 1024).await?;
        touch(&self.health);
        Ok(())
    }

    async fn send_robot(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        msg_key: &str,
        msg_param: String,
        sender_id: Option<&str>,
    ) -> Result<(), AdapterError> {
        let token = self.access_token().await?;
        let (url, body) = match kind {
            ConversationKind::Group | ConversationKind::Channel => (
                format!("{}/v1.0/robot/groupMessages/send", self.api_base),
                json!({
                    "robotCode": self.client_id,
                    "openConversationId": conversation_external_id,
                    "msgKey": msg_key,
                    "msgParam": msg_param,
                }),
            ),
            _ => {
                let user = sender_id
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .or_else(|| {
                        self.routes
                            .lock()
                            .ok()
                            .and_then(|routes| routes.get(conversation_external_id).cloned())
                            .map(|route| route.sender_id)
                    })
                    .ok_or_else(|| {
                        AdapterError::unsupported(
                            "钉钉单聊缺少 senderStaffId：本进程还没收到该会话的入站消息，不能拿 conversationId 冒充 userId",
                        )
                    })?;
                (
                    format!("{}/v1.0/robot/oToMessages/batchSend", self.api_base),
                    json!({
                        "robotCode": self.client_id,
                        "userIds": [user],
                        "msgKey": msg_key,
                        "msgParam": msg_param,
                    }),
                )
            }
        };
        let response = post_json(
            &url,
            &body,
            vec![("x-acs-dingtalk-access-token".to_owned(), token)],
            self.timeout,
            1024 * 1024,
        )
        .await?;
        let value = parse_json(&response)?;
        if value.get("errcode").and_then(Value::as_i64).unwrap_or(0) != 0 {
            return Err(AdapterError::protocol(format!(
                "钉钉发送失败：{}",
                value
                    .get("errmsg")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
            )));
        }
        touch(&self.health);
        Ok(())
    }

    fn route(&self, conversation_external_id: &str) -> Result<DingTalkRoute, AdapterError> {
        lock(&self.routes)
            .get(conversation_external_id)
            .cloned()
            .ok_or_else(|| {
                AdapterError::unsupported(
                    "钉钉会话路由不存在：本进程还没收到该会话的入站消息，无法定位 senderStaffId / sessionWebhook",
                )
            })
    }

    async fn upload_media(
        &self,
        token: &str,
        upload_type: &str,
        file: &OutboundFile,
    ) -> Result<String, AdapterError> {
        let url = format!(
            "{}/media/upload?access_token={}",
            self.media_base,
            percent_encode(token)
        );
        let mut form = MultipartForm::new();
        form.text("type", upload_type);
        form.file("media", &file.filename, &file.bytes);
        let response = post_multipart(
            &url,
            form,
            Vec::new(),
            self.timeout.max(Duration::from_secs(30)),
        )
        .await?;
        let value = parse_json(&response)?;
        if value.get("errcode").and_then(Value::as_i64).unwrap_or(0) != 0 {
            return Err(AdapterError::protocol(format!(
                "钉钉媒体上传失败：{}",
                value
                    .get("errmsg")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
            )));
        }
        value
            .get("media_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| AdapterError::protocol("钉钉媒体上传没有返回 media_id"))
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
}

/// 附件扩展名（小写）；钉钉媒体上传按扩展名判类型，必须显式。
fn file_extension(filename: &str) -> Result<String, AdapterError> {
    let extension = std::path::Path::new(filename)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|extension| !extension.is_empty())
        .ok_or_else(|| AdapterError::unsupported("钉钉附件缺少扩展名，无法判断媒体类型"))?;
    Ok(extension)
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
    routes: &Arc<Mutex<HashMap<String, DingTalkRoute>>>,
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
                if let Some((conversation_id, route)) = route_from_frame(&value) {
                    lock(routes).insert(conversation_id, route);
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

/// 取出 CALLBACK 帧里的 `data`（可能是对象，也可能是 JSON 字符串）。
fn frame_data(frame: &Value) -> Option<Value> {
    match frame.get("data")? {
        Value::String(raw) => serde_json::from_str::<Value>(raw).ok(),
        Value::Object(_) => frame.get("data").cloned(),
        _ => None,
    }
}

/// 从入站帧记下会话 → senderStaffId / sessionWebhook；没有 sender 的帧不记。
fn route_from_frame(frame: &Value) -> Option<(String, DingTalkRoute)> {
    let data = frame_data(frame)?;
    let conversation_id = data
        .get("conversationId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())?
        .to_owned();
    let sender_id = data
        .get("senderStaffId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())?
        .to_owned();
    let session_webhook = data
        .get("sessionWebhook")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_owned);
    let session_expires_at_ms = data
        .get("sessionWebhookExpiredTime")
        .and_then(Value::as_i64);
    Some((
        conversation_id,
        DingTalkRoute {
            sender_id,
            session_webhook,
            session_expires_at_ms,
        },
    ))
}

/// Stream 帧 → 归一化入站；非机器人消息返回 `None`。
pub fn normalize_frame(frame: &Value) -> Option<NormalizedInbound> {
    let data = frame_data(frame)?;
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
