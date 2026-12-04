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
//! 支持明文与加密回调：配置 `Encrypt Key` 后按飞书规则用
//! `AES-256-CBC(SHA256(encryptKey), iv || ciphertext)` 解密 `encrypt` 字段；
//! 签名密钥同时切换为 `Encrypt Key`（`sha256(timestamp + nonce + encryptKey + body)`）。
//! 坏密文、缺签名、token 不匹配都返回 4xx，不会把密文当 JSON 猜。
//! 私聊会话 ID 用 `open_id`，群聊用 `chat_id`。
//!
//! # 出站
//!
//! `tenant_access_token/internal` 取 token（缓存到过期前 60 秒），再调
//! `/open-apis/im/v1/messages`；`reply_to` 非空走 `/messages/{id}/reply` 被动回复。
//! 图片先上传 `im/v1/images` 拿 `image_key`，文件先上传 `im/v1/files` 拿
//! `file_key`，再按 `msg_type=image/file` 发送。

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use hbot_core::{AttachmentKind, ConversationKind, GroupMember, GroupMemberPage, GroupMemberRole};

use super::attachment::{MultipartForm, OutboundFile};
use super::common::{
    SharedHealth, lock, mark_connected, mark_disconnected, normalized, now_millis, parse_json,
    post_json, post_multipart, shared_health, touch, truncate,
};
use super::signing::{
    aes256_cbc_decrypt_with_iv, constant_time_eq, constant_time_hex_eq, percent_encode, sha256_hex,
    sha256_key,
};
use crate::error::AdapterError;
use crate::http::{FetchOptions, http_request_full_with};
use crate::normalize::{
    EVENT_MEMBER_JOINED, EVENT_MEMBER_LEFT, EVENT_MESSAGE_RECALLED, NormalizedInbound,
};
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
    /// 事件订阅 Verification Token（解密后校验 token 用）。
    pub verification_token: String,
    /// 事件订阅 Encrypt Key；非空时启用加密回调，签名也改用这个 key。
    pub encrypt_key: Option<String>,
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
            encrypt_key: None,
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
        let encrypt_key_raw = config
            .encrypt_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned);
        let encrypt_key = encrypt_key_raw.as_deref().map(sha256_key);
        let signature_key = encrypt_key_raw
            .clone()
            .unwrap_or_else(|| config.verification_token.clone());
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
                let signature_key = signature_key.clone();
                let path = path.clone();
                tokio::spawn(async move {
                    let mut stream = stream;
                    let response = handle_request(
                        &mut stream,
                        &path,
                        &token,
                        &signature_key,
                        encrypt_key.as_ref(),
                        &tx,
                        &health,
                    )
                    .await;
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
        let content = json!({ "text": text }).to_string();
        self.send_content(conversation_external_id, kind, "text", &content, reply_to)
            .await?;
        touch(&self.health);
        Ok(())
    }

    /// 发图片、音频或文件：先上传换 key，再按 `msg_type=image/file` 发送。
    /// 飞书的 `audio` 消息只接受 `opus` 且需要先转码，宿主没有转码器时按文件发，
    /// 不把 mp3/wav 伪装成 `opus`。
    pub async fn send_attachment(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        attachment: AttachmentKind,
        path: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        let file = OutboundFile::read(attachment, path)?;
        let token = self.tenant_token().await?;
        let (msg_type, content) = match file.kind {
            AttachmentKind::Image => {
                let key = self.upload_image(&token, &file).await?;
                ("image", json!({ "image_key": key }).to_string())
            }
            AttachmentKind::Audio | AttachmentKind::File => {
                let key = self.upload_file(&token, &file).await?;
                ("file", json!({ "file_key": key }).to_string())
            }
        };
        self.send_content(conversation_external_id, kind, msg_type, &content, reply_to)
            .await?;
        touch(&self.health);
        Ok(())
    }

    /// 将成员移出群聊。飞书的 `chat_id` 是群 ID，`user_id` 是 open_id。
    pub async fn kick_member(&self, chat_id: &str, user_id: &str) -> Result<(), AdapterError> {
        self.request_json(
            "DELETE",
            &format!(
                "/open-apis/im/v1/chats/{}/members?member_id_type=open_id",
                encode_path(chat_id)
            ),
            Some(&json!({ "id_list": [user_id] })),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 撤回消息。机器人只能撤回自己发的消息；撤回他人消息需要群主/管理员身份。
    pub async fn recall_message(&self, message_id: &str) -> Result<(), AdapterError> {
        self.request_json(
            "DELETE",
            &format!("/open-apis/im/v1/messages/{}", encode_path(message_id)),
            None,
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 设置/取消群管理员。飞书只有群主能操作，且单次最多 50 个用户。
    pub async fn set_admin(
        &self,
        chat_id: &str,
        user_id: &str,
        enabled: bool,
    ) -> Result<(), AdapterError> {
        let action = if enabled {
            "add_managers"
        } else {
            "delete_managers"
        };
        self.request_json(
            "POST",
            &format!(
                "/open-apis/im/v1/chats/{}/managers/{action}?member_id_type=open_id",
                encode_path(chat_id)
            ),
            Some(&json!({ "manager_ids": [user_id] })),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 全员禁言开关：`only_owner` 只允许群主/管理员发言，`all_members` 恢复所有人发言。
    pub async fn set_whole_ban(&self, chat_id: &str, enabled: bool) -> Result<(), AdapterError> {
        let setting = if enabled { "only_owner" } else { "all_members" };
        self.request_json(
            "PUT",
            &format!(
                "/open-apis/im/v1/chats/{}/moderation?user_id_type=open_id",
                encode_path(chat_id)
            ),
            Some(&json!({ "moderation_setting": setting })),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 拉取一页群成员。飞书用 `page_token` 分页，`page_size` 上限 100；
    /// 平台不返回成员角色，统一映射成 `unknown`，不猜成普通成员。
    pub async fn list_members(
        &self,
        chat_id: &str,
        page_token: Option<&str>,
        page_size: u32,
    ) -> Result<GroupMemberPage, AdapterError> {
        if chat_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "feishu group member list requires a chat_id",
            ));
        }
        if !(1..=100).contains(&page_size) {
            return Err(AdapterError::protocol(
                "feishu group member list page_size must be in 1..=100",
            ));
        }
        let mut path = format!(
            "/open-apis/im/v1/chats/{}/members?member_id_type=open_id&page_size={page_size}",
            encode_path(chat_id)
        );
        if let Some(page_token) = page_token.map(str::trim).filter(|token| !token.is_empty()) {
            path.push_str("&page_token=");
            path.push_str(&percent_encode(page_token));
        }
        let value = self.request_json("GET", &path, None).await?;
        let items = value
            .pointer("/data/items")
            .and_then(Value::as_array)
            .ok_or_else(|| AdapterError::protocol("飞书群成员响应缺少 data.items 数组"))?;
        let mut members = Vec::with_capacity(items.len());
        for item in items {
            let user = item
                .get("member_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| AdapterError::protocol("飞书群成员响应缺少 member_id"))?;
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or(user);
            members.push(GroupMember {
                user: user.to_owned(),
                username: name.to_owned(),
                role: GroupMemberRole::Unknown,
                bot: None,
                union_id: None,
                title: None,
            });
        }
        let next_cursor = if value
            .pointer("/data/has_more")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            value
                .pointer("/data/page_token")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|token| !token.is_empty())
                .unwrap_or_default()
                .to_owned()
        } else {
            String::new()
        };
        touch(&self.health);
        Ok(GroupMemberPage {
            members,
            next_cursor,
        })
    }

    async fn request_json(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, AdapterError> {
        let token = self.tenant_token().await?;
        let url = format!("{}{}", self.api_base, path);
        let body = body
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|error| AdapterError::protocol(format!("序列化飞书请求失败：{error}")))?;
        let options = FetchOptions {
            allow_private: true,
            headers: vec![("Authorization".to_owned(), format!("Bearer {token}"))],
            ..FetchOptions::default()
        };
        let response = http_request_full_with(
            &url,
            method,
            body.as_deref(),
            body.as_ref().map(|_| "application/json; charset=utf-8"),
            self.timeout,
            MAX_BODY_BYTES,
            &options,
        )
        .await?;
        if !(200..300).contains(&response.status) {
            return Err(AdapterError::protocol(format!(
                "飞书 HTTP {}：{}",
                response.status,
                truncate(&String::from_utf8_lossy(&response.body), 200)
            )));
        }
        let value = parse_json(&response)?;
        check_feishu_code(&value)?;
        Ok(value)
    }

    async fn upload_image(&self, token: &str, file: &OutboundFile) -> Result<String, AdapterError> {
        let mut form = MultipartForm::new();
        form.text("image_type", "message");
        form.file("image", &file.filename, &file.bytes);
        let url = format!("{}/open-apis/im/v1/images", self.api_base);
        let response = post_multipart(
            &url,
            form,
            vec![("Authorization".to_owned(), format!("Bearer {token}"))],
            self.timeout.max(Duration::from_secs(30)),
        )
        .await?;
        let value = parse_json(&response)?;
        check_feishu_code(&value)?;
        value
            .pointer("/data/image_key")
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| AdapterError::protocol("飞书图片上传没有返回 image_key"))
    }

    async fn upload_file(&self, token: &str, file: &OutboundFile) -> Result<String, AdapterError> {
        let mut form = MultipartForm::new();
        form.text("file_type", "stream");
        form.text("file_name", &file.filename);
        form.file("file", &file.filename, &file.bytes);
        let url = format!("{}/open-apis/im/v1/files", self.api_base);
        let response = post_multipart(
            &url,
            form,
            vec![("Authorization".to_owned(), format!("Bearer {token}"))],
            self.timeout.max(Duration::from_secs(30)),
        )
        .await?;
        let value = parse_json(&response)?;
        check_feishu_code(&value)?;
        value
            .pointer("/data/file_key")
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| AdapterError::protocol("飞书文件上传没有返回 file_key"))
    }

    async fn send_content(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        msg_type: &str,
        content: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        let token = self.tenant_token().await?;
        let response = if let Some(message_id) = reply_to {
            let url = format!(
                "{}/open-apis/im/v1/messages/{}/reply",
                self.api_base,
                encode_path(message_id)
            );
            let body = json!({"msg_type": msg_type, "content": content});
            post_json(
                &url,
                &body,
                vec![("Authorization".to_owned(), format!("Bearer {token}"))],
                self.timeout,
                MAX_BODY_BYTES,
            )
            .await?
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
                "msg_type": msg_type,
                "content": content,
            });
            post_json(
                &url,
                &body,
                vec![("Authorization".to_owned(), format!("Bearer {token}"))],
                self.timeout,
                MAX_BODY_BYTES,
            )
            .await?
        };
        check_feishu_code(&parse_json(&response)?)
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
}

async fn handle_request(
    stream: &mut tokio::net::TcpStream,
    path: &str,
    verification_token: &str,
    signature_key: &str,
    encrypt_key: Option<&[u8; 32]>,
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
    let expected = sha256_hex(format!("{timestamp}{nonce}{signature_key}{body}").as_bytes());
    if !constant_time_hex_eq(&expected, &signature.to_ascii_lowercase()) {
        return HttpResponse::text(401, "飞书签名不匹配");
    }
    let mut value: Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(error) => return HttpResponse::text(400, format!("正文不是合法 JSON：{error}")),
    };
    if let Some(encrypted) = value.get("encrypt").and_then(Value::as_str) {
        let Some(key) = encrypt_key else {
            return HttpResponse::text(400, "收到飞书加密回调，但当前 bot 没有配置 encryptKey");
        };
        value = match decrypt_event(key, encrypted) {
            Ok(value) => value,
            Err(error) => return HttpResponse::text(400, format!("飞书加密回调解密失败：{error}")),
        };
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
    if let Some(token) = value
        .pointer("/header/token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        && !constant_time_eq(token.as_bytes(), verification_token.as_bytes())
    {
        return HttpResponse::text(401, "飞书事件 token 不匹配");
    }
    let events = normalize_events(&value);
    if events.is_empty() {
        // 飞书会按非 2xx 重投事件。机器人没有订阅/不处理的事件（例如
        // `im.chat.member.bot.added_v1`）也要确认收到，否则平台会反复重试。
        touch(health);
        return HttpResponse::json(200, &json!({ "code": 0, "ignored": true }));
    }
    touch(health);
    for event in events {
        if tx.send(event).await.is_err() {
            return HttpResponse::text(503, "supervisor 已关闭");
        }
    }
    HttpResponse::json(200, &json!({ "code": 0 }))
}

/// 飞书开放平台经常用 HTTP 200 + `code != 0` 表示业务失败；不检查会把失败当成功。
fn check_feishu_code(value: &Value) -> Result<(), AdapterError> {
    match value.get("code").and_then(Value::as_i64) {
        Some(0) | None => Ok(()),
        Some(code) => {
            let message = value
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or("未知错误");
            Err(AdapterError::protocol(format!(
                "飞书返回业务错误 code {code}：{}",
                super::common::truncate(message, 200)
            )))
        }
    }
}

/// 飞书加密回调：`base64(iv || AES-256-CBC(plaintext))`，key 是 SHA256(encryptKey)。
fn decrypt_event(key: &[u8; 32], encrypted: &str) -> Result<Value, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encrypted)
        .map_err(|error| format!("encrypt 不是合法 base64：{error}"))?;
    if bytes.len() < 32 || !bytes.len().is_multiple_of(16) {
        return Err("encrypt 解码后必须包含 16 字节 IV 和至少一个完整分组".to_owned());
    }
    let (iv, ciphertext) = bytes.split_at(16);
    let iv: [u8; 16] = iv
        .try_into()
        .map_err(|_| "飞书 IV 必须是 16 字节".to_owned())?;
    let plaintext = aes256_cbc_decrypt_with_iv(key, &iv, ciphertext)?;
    serde_json::from_slice(&plaintext).map_err(|error| format!("解密结果不是合法 JSON：{error}"))
}

/// 飞书事件 → 0..n 条归一化入站。
///
/// - `im.message.receive_v1`：普通消息；
/// - `im.chat.member.user.added_v1` / `deleted_v1`：一条事件带 `users[]`，按人拆成
///   多条，保证 `ctx.actorId` 是具体成员而不是整个数组；
/// - `im.message.recalled_v1`：消息撤回。
pub fn normalize_events(value: &Value) -> Vec<NormalizedInbound> {
    match feishu_event_type(value) {
        Some("im.message.receive_v1") => normalize(value).into_iter().collect(),
        Some("im.chat.member.user.added_v1") => member_events(value, EVENT_MEMBER_JOINED),
        Some("im.chat.member.user.deleted_v1") => member_events(value, EVENT_MEMBER_LEFT),
        Some("im.message.recalled_v1") => recall_event(value).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// 飞书 v2 事件类型在 `header.event_type`；兼容测试夹具里曾放在 `event.type`。
fn feishu_event_type(value: &Value) -> Option<&str> {
    value
        .pointer("/header/event_type")
        .and_then(Value::as_str)
        .or_else(|| value.pointer("/event/type").and_then(Value::as_str))
        .filter(|event_type| !event_type.is_empty())
}

fn member_events(value: &Value, event_type: &str) -> Vec<NormalizedInbound> {
    let Some(event) = value.get("event") else {
        return Vec::new();
    };
    let Some(chat_id) = event.get("chat_id").and_then(Value::as_str) else {
        return Vec::new();
    };
    let Some(users) = event.get("users").and_then(Value::as_array) else {
        return Vec::new();
    };
    let event_id = event_id(value);
    let operator = event
        .pointer("/operator_id/open_id")
        .and_then(Value::as_str)
        .or_else(|| {
            event
                .pointer("/operator_id/user_id")
                .and_then(Value::as_str)
        })
        .map(str::to_owned);
    let received_at = header_millis(value);
    let mut events = Vec::new();
    for user in users {
        let Some(user_id) = user_open_id(user) else {
            continue;
        };
        let mut normalized = normalized(
            format!("fs-event-{event_id}-{event_type}-{user_id}"),
            chat_id,
            ConversationKind::Group,
            user_id,
            String::new(),
            None,
            value.clone(),
            received_at,
        );
        normalized.event_type = Some(event_type.to_owned());
        normalized.target_id = Some(user_id.to_owned());
        normalized.operator_id = operator.clone().filter(|operator| operator != user_id);
        events.push(normalized);
    }
    events
}

fn recall_event(value: &Value) -> Option<NormalizedInbound> {
    let event = value.get("event")?;
    let message_id = event.get("message_id").and_then(Value::as_str)?;
    let chat_id = event.get("chat_id").and_then(Value::as_str)?;
    let recall_time = event
        .get("recall_time")
        .and_then(Value::as_str)
        .and_then(|time| time.parse::<i64>().ok())
        .or_else(|| header_millis(value));
    let mut normalized = normalized(
        format!("fs-event-{}-recalled-{message_id}", event_id(value)),
        chat_id,
        ConversationKind::Group,
        "unknown",
        String::new(),
        None,
        value.clone(),
        recall_time,
    );
    normalized.event_type = Some(EVENT_MESSAGE_RECALLED.to_owned());
    normalized.target_id = Some(message_id.to_owned());
    Some(normalized)
}

fn user_open_id(user: &Value) -> Option<&str> {
    user.pointer("/user_id/open_id")
        .and_then(Value::as_str)
        .or_else(|| user.get("open_id").and_then(Value::as_str))
        .or_else(|| user.pointer("/user_id/user_id").and_then(Value::as_str))
        .filter(|id| !id.is_empty())
}

fn event_id(value: &Value) -> String {
    value
        .pointer("/header/event_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let canonical = serde_json::to_string(value).unwrap_or_default();
            format!("hash-{}", &sha256_hex(canonical.as_bytes())[..16])
        })
}

fn header_millis(value: &Value) -> Option<i64> {
    value
        .pointer("/header/create_time")
        .and_then(Value::as_str)
        .and_then(|time| time.parse::<i64>().ok())
}

/// 飞书事件 → 归一化入站；非消息事件返回 `None`。
pub fn normalize(value: &Value) -> Option<NormalizedInbound> {
    let event = value.get("event")?;
    if feishu_event_type(value) != Some("im.message.receive_v1") {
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
    // 幂等键用 `message_id`，不是 `event_id`：两者在重投递时都不变，但
    // `message_id` 同时是飞书被动回复要挂在 `/messages/{message_id}/reply` 上的
    // 平台消息 ID。用 `event_id` 会让 `external_id` 与可回复目标分叉，运行时
    // 只能把 event_id 当消息 ID 发出去，平台会以“消息不存在”拒绝。
    let external_id = message_id;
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

    use super::{normalize, normalize_events, test_signature};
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
        assert_eq!(
            event.external_id, "om-1",
            "飞书的幂等键必须同时是可被动回复的消息 ID，不能是 event_id"
        );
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

    #[test]
    fn header_event_type_drives_real_v2_payloads() {
        let value = json!({
            "schema": "2.0",
            "header": {
                "event_id": "evt-real",
                "event_type": "im.message.receive_v1",
                "create_time": "1700000000000"
            },
            "event": {
                "sender": {"sender_id": {"open_id": "ou-real"}},
                "message": {
                    "message_id": "om-real",
                    "chat_id": "oc-real",
                    "chat_type": "group",
                    "content": "{\"text\":\"hi\"}"
                }
            }
        });
        let event = normalize(&value).expect("v2 header event_type must be understood");
        assert_eq!(event.external_id, "om-real");
        assert_eq!(event.sender_id, "ou-real");
    }

    #[test]
    fn member_events_are_split_per_user_and_carry_operator() {
        let value = json!({
            "schema": "2.0",
            "header": {
                "event_id": "evt-join",
                "event_type": "im.chat.member.user.added_v1",
                "create_time": "1700000000000"
            },
            "event": {
                "chat_id": "oc-1",
                "operator_id": {"open_id": "ou-op"},
                "users": [
                    {"name": "A", "user_id": {"open_id": "ou-a"}},
                    {"name": "B", "user_id": {"open_id": "ou-b"}}
                ]
            }
        });
        let events = normalize_events(&value);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_type.as_deref(), Some("member_joined"));
        assert_eq!(events[0].conversation_external_id, "oc-1");
        assert_eq!(events[0].sender_id, "ou-a");
        assert_eq!(events[0].target_id.as_deref(), Some("ou-a"));
        assert_eq!(events[0].operator_id.as_deref(), Some("ou-op"));
        assert_eq!(events[1].sender_id, "ou-b");
        assert_ne!(events[0].external_id, events[1].external_id);
        assert!(events[0].reply_to.is_none());

        let left = json!({
            "schema": "2.0",
            "header": {"event_id": "evt-left", "event_type": "im.chat.member.user.deleted_v1"},
            "event": {
                "chat_id": "oc-1",
                "operator_id": {"open_id": "ou-op"},
                "users": [{"user_id": {"open_id": "ou-a"}}]
            }
        });
        let events = normalize_events(&left);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type.as_deref(), Some("member_left"));
    }

    #[test]
    fn recalled_message_becomes_an_event_with_target_id() {
        let value = json!({
            "schema": "2.0",
            "header": {
                "event_id": "evt-recall",
                "event_type": "im.message.recalled_v1",
                "create_time": "1700000000000"
            },
            "event": {
                "message_id": "om-9",
                "chat_id": "oc-1",
                "recall_time": "1700000001000",
                "recall_type": "message_owner"
            }
        });
        let events = normalize_events(&value);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type.as_deref(), Some("message_recalled"));
        assert_eq!(events[0].target_id.as_deref(), Some("om-9"));
        assert_eq!(events[0].received_at.unix_millis(), 1_700_000_001_000);
        assert!(events[0].reply_to.is_none());
    }
}
