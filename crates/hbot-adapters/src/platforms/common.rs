//! 新平台适配器共用的小工具：时间、归一化消息、JSON HTTP 调用。
//!
//! 这里刻意不抽象成 trait：六个平台的协议差异很大，只有这些**无状态**步骤值得共用。
//! 每个平台模块仍然自己写握手、鉴权、重连与发送路径。

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use hbot_core::ConversationKind;
use hbot_core::domain::Timestamp;

use crate::error::AdapterError;
use crate::http::{FetchOptions, FullResponse, http_request_full_with};
use crate::normalize::NormalizedInbound;

/// 适配器自报的连接状态；hbot-rpc 的包装层再映射成 `AdapterHealth`。
#[derive(Clone, Debug, Default)]
pub struct ConnState {
    /// 已连接。
    pub connected: bool,
    /// 一行脱敏说明。
    pub detail: String,
    /// 脱敏端点。
    pub endpoint: Option<String>,
    /// 最近一次入站或成功出站。
    pub last_activity: Option<Instant>,
}

/// 共享连接状态。
pub type SharedHealth = Arc<Mutex<ConnState>>;

/// 新建一份共享状态。
pub fn shared_health() -> SharedHealth {
    Arc::new(Mutex::new(ConnState::default()))
}

/// 加锁；锁中毒时继续用内部值（不因一次 panic 让整个适配器失联）。
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 标记已连接。
pub fn mark_connected(health: &SharedHealth, endpoint: Option<String>, detail: impl Into<String>) {
    let mut state = lock(health);
    state.connected = true;
    state.detail = detail.into();
    state.endpoint = endpoint;
    state.last_activity = Some(Instant::now());
}

/// 标记断开/错误。
pub fn mark_disconnected(health: &SharedHealth, detail: impl Into<String>) {
    let mut state = lock(health);
    state.connected = false;
    state.detail = detail.into();
}

/// 记一次活动。
pub fn touch(health: &SharedHealth) {
    lock(health).last_activity = Some(Instant::now());
}

/// 当前系统毫秒时间。
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// 构造平台无关入站消息；`raw` 原样保留，`payload` 由 supervisor 生成。
#[allow(clippy::too_many_arguments)]
pub fn normalized(
    external_id: impl Into<String>,
    conversation_external_id: impl Into<String>,
    kind: ConversationKind,
    sender_id: impl Into<String>,
    text: impl Into<String>,
    reply_to: Option<String>,
    raw: Value,
    received_at: Option<i64>,
) -> NormalizedInbound {
    NormalizedInbound {
        bot_platform_id: None,
        external_id: external_id.into(),
        conversation_external_id: conversation_external_id.into(),
        kind,
        sender_id: sender_id.into(),
        text: text.into(),
        event_type: None,
        target_id: None,
        operator_id: None,
        request_id: None,
        request_sub_type: None,
        reply_to,
        attachments: Vec::new(),
        platform_message_id: None,
        raw,
        received_at: Timestamp::from_unix_millis(received_at.unwrap_or_else(now_millis)),
    }
}

/// 发一个 JSON POST，返回完整响应；非 2xx 变成带状态码的协议错误。
///
/// `allow_private` 固定为 `true`：这些端点都来自用户自己的 `bots.json`，可能落在
/// 本机/内网（自建网关、内网回调）。URL 本身不进错误消息，避免 token 泄露。
pub async fn post_json(
    url: &str,
    body: &Value,
    headers: Vec<(String, String)>,
    timeout: Duration,
    max_bytes: usize,
) -> Result<FullResponse, AdapterError> {
    let body = serde_json::to_vec(body)
        .map_err(|error| AdapterError::protocol(format!("序列化 JSON 失败：{error}")))?;
    let options = FetchOptions {
        allow_private: true,
        headers,
        ..FetchOptions::default()
    };
    let response = http_request_full_with(
        url,
        "POST",
        Some(&body),
        Some("application/json; charset=utf-8"),
        timeout,
        max_bytes,
        &options,
    )
    .await?;
    if !(200..300).contains(&response.status) {
        return Err(AdapterError::protocol(format!(
            "平台返回 HTTP {}：{}",
            response.status,
            truncate(&String::from_utf8_lossy(&response.body), 200)
        )));
    }
    Ok(response)
}

/// multipart 正文上限：5 MiB 附件 + 表单边界与字段的余量。
pub const MAX_MULTIPART_BYTES: usize = 8 * 1024 * 1024;

/// 发一个 multipart POST；非 2xx 变成带状态码的协议错误。
pub async fn post_multipart(
    url: &str,
    form: super::attachment::MultipartForm,
    headers: Vec<(String, String)>,
    timeout: Duration,
) -> Result<FullResponse, AdapterError> {
    let (content_type, body) = form.finish();
    if body.len() > MAX_MULTIPART_BYTES {
        return Err(AdapterError::limit(format!(
            "multipart 正文 {} 字节超过 {MAX_MULTIPART_BYTES} 字节上限",
            body.len()
        )));
    }
    let options = FetchOptions {
        allow_private: true,
        headers,
        ..FetchOptions::default()
    };
    let response = http_request_full_with(
        url,
        "POST",
        Some(&body),
        Some(&content_type),
        timeout,
        MAX_MULTIPART_BYTES,
        &options,
    )
    .await?;
    if !(200..300).contains(&response.status) {
        return Err(AdapterError::protocol(format!(
            "平台返回 HTTP {}：{}",
            response.status,
            truncate(&String::from_utf8_lossy(&response.body), 200)
        )));
    }
    Ok(response)
}

/// 发一个 GET，返回完整响应。
pub async fn get(
    url: &str,
    headers: Vec<(String, String)>,
    timeout: Duration,
    max_bytes: usize,
) -> Result<FullResponse, AdapterError> {
    let options = FetchOptions {
        allow_private: true,
        headers,
        ..FetchOptions::default()
    };
    let response =
        http_request_full_with(url, "GET", None, None, timeout, max_bytes, &options).await?;
    Ok(response)
}

/// 把响应正文解析成 JSON；解析失败原样报错（不吞成空对象）。
pub fn parse_json(response: &FullResponse) -> Result<Value, AdapterError> {
    serde_json::from_slice(&response.body)
        .map_err(|error| AdapterError::protocol(format!("平台响应不是合法 JSON：{error}")))
}

/// 截断日志/错误里的第三方文本，避免把整页 HTML 塞进错误链。
pub fn truncate(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// 文本里的 `@机器人` 前缀去掉，保留其余内容。
pub fn strip_mention(text: &str, mention: Option<&str>) -> String {
    let Some(mention) = mention else {
        return text.trim().to_owned();
    };
    let trimmed = text.trim();
    trimmed
        .strip_prefix(mention)
        .map(str::trim_start)
        .unwrap_or(trimmed)
        .to_owned()
}
