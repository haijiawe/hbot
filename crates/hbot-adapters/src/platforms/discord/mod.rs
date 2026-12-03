//! Discord Gateway / REST 适配器。
//!
//! # 入站
//!
//! `GET /api/v10/gateway/bot`（`Authorization: Bot <token>`）换网关地址，连
//! WebSocket；等 `op:10 Hello` 后发 `op:2 Identify`，按 `heartbeat_interval`
//! 发 `op:1` 心跳，`op:0 MESSAGE_CREATE` 归一化入队。
//!
//! 意图：`GUILDS | GUILD_MESSAGES | DIRECT_MESSAGES | MESSAGE_CONTENT`
//! （`MESSAGE_CONTENT` 是特权意图，需要在开发者后台开启，否则正文会是空串）。
//!
//! # 出站
//!
//! `POST /channels/{channel_id}/messages`；文本用 JSON，图片/文件用 multipart
//! （`payload_json` + `files[0]`）。`reply_to` 非空时带
//! `message_reference.message_id`。

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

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
    SharedHealth, get, mark_connected, mark_disconnected, normalized, now_millis, parse_json,
    post_json, post_multipart, shared_health, touch, truncate,
};
use super::signing::percent_encode;
use crate::error::AdapterError;
use crate::http::{FetchOptions, FullResponse, http_request_full_with};
use crate::normalize::NormalizedInbound;

/// 平台标识。
pub const PLATFORM: &str = "discord";

/// 默认 API 根。
pub const DEFAULT_API_BASE: &str = "https://discord.com/api/v10";

/// 需要的 Gateway Intents：GUILDS(1) + GUILD_MESSAGES(512) + DIRECT_MESSAGES(4096)
/// + MESSAGE_CONTENT(32768)。
pub const INTENTS: u64 = 1 | 512 | 4096 | 32768;

/// Discord 单次 timeout 的上限（28 天）。
///
/// 宿主契约允许 30 天，但 Discord 的 `communication_disabled_until` 只允许
/// 最多 28 天；适配器按平台上限拒绝，而不是把 29 天悄悄截成 28 天。
pub const MAX_DISCORD_MUTE_SECONDS: u32 = 28 * 24 * 60 * 60;

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Discord 配置。
#[derive(Clone, Debug)]
pub struct DiscordConfig {
    /// Bot token。
    pub bot_token: String,
    /// Application ID（仅诊断/日志）。
    pub application_id: String,
    /// API 根。
    pub api_base: String,
    /// Gateway 地址；`None` = 启动时向 `/gateway/bot` 取。
    pub gateway_url: Option<String>,
    /// HTTP/WS 连接超时。
    pub timeout: Duration,
}

impl DiscordConfig {
    /// 最小配置。
    pub fn new(bot_token: impl Into<String>, application_id: impl Into<String>) -> Self {
        Self {
            bot_token: bot_token.into(),
            application_id: application_id.into(),
            api_base: DEFAULT_API_BASE.to_owned(),
            gateway_url: None,
            timeout: Duration::from_secs(10),
        }
    }
}

/// 已启动的 Discord 客户端。
pub struct DiscordClient {
    health: SharedHealth,
    bot_token: String,
    api_base: String,
    timeout: Duration,
    task: JoinHandle<()>,
}

impl Drop for DiscordClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl DiscordClient {
    /// 启动 Gateway 接收循环。
    pub async fn start(
        config: DiscordConfig,
    ) -> Result<(Self, mpsc::Receiver<NormalizedInbound>), AdapterError> {
        if config.bot_token.trim().is_empty() {
            return Err(AdapterError::protocol("discord botToken 不能为空"));
        }
        let api_base = config.api_base.trim().trim_end_matches('/').to_owned();
        if !api_base.starts_with("http://") && !api_base.starts_with("https://") {
            return Err(AdapterError::protocol(
                "discord apiBase 必须是 http(s) 地址",
            ));
        }
        let (tx, rx) = mpsc::channel(1024);
        let health = shared_health();
        mark_connected(&health, Some(api_base.clone()), "Discord Gateway 启动");
        let loop_health = Arc::clone(&health);
        let loop_base = api_base.clone();
        let loop_token = config.bot_token.clone();
        let timestamp_token = config.bot_token.clone();
        let fixed_gateway = config.gateway_url.clone();
        let timeout = config.timeout;
        let task = tokio::spawn(async move {
            let mut backoff = Duration::from_secs(1);
            loop {
                let gateway = match fixed_gateway.clone() {
                    Some(gateway) => gateway,
                    None => match fetch_gateway(&loop_base, &loop_token, timeout).await {
                        Ok(gateway) => gateway,
                        Err(error) => {
                            mark_disconnected(&loop_health, error.to_string());
                            tracing::warn!(%error, "Discord 取网关失败");
                            tokio::time::sleep(backoff).await;
                            backoff = (backoff * 2).min(Duration::from_secs(30));
                            continue;
                        }
                    },
                };
                match connect_ws(&gateway, timeout).await {
                    Ok(stream) => {
                        mark_connected(
                            &loop_health,
                            Some(gateway.clone()),
                            "Discord Gateway 已连接",
                        );
                        backoff = Duration::from_secs(1);
                        if let Err(error) =
                            read_gateway(stream, &timestamp_token, &tx, &loop_health).await
                        {
                            mark_disconnected(&loop_health, error.to_string());
                            tracing::warn!(%error, "Discord Gateway 断开，退避后重连");
                        }
                    }
                    Err(error) => {
                        mark_disconnected(&loop_health, error.to_string());
                        tracing::warn!(%error, "Discord 连接失败");
                    }
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(30));
            }
        });
        Ok((
            Self {
                health,
                bot_token: config.bot_token,
                api_base,
                timeout: config.timeout,
                task,
            },
            rx,
        ))
    }

    /// 连接状态。
    pub fn health(&self) -> SharedHealth {
        Arc::clone(&self.health)
    }

    /// 发文本；`reply_to` 是 Discord 消息 ID。
    pub async fn send_message(
        &self,
        channel_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        let url = format!(
            "{}/channels/{}/messages",
            self.api_base,
            percent_encode(channel_id)
        );
        let mut body = json!({ "content": text });
        if let Some(reply_to) = reply_to {
            body["message_reference"] = json!({
                "message_id": reply_to,
                "fail_if_not_exists": false,
            });
        }
        post_json(
            &url,
            &body,
            vec![(
                "Authorization".to_owned(),
                format!("Bot {}", self.bot_token),
            )],
            self.timeout,
            1024 * 1024,
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 发图片或文件；`text` 作为消息正文，可空。
    pub async fn send_attachment(
        &self,
        channel_id: &str,
        kind: AttachmentKind,
        path: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<(), AdapterError> {
        let file = OutboundFile::read(kind, path)?;
        let mut payload = json!({
            "content": text,
            "attachments": [{"id": "0", "filename": file.filename.clone()}],
        });
        if let Some(reply_to) = reply_to {
            payload["message_reference"] = json!({
                "message_id": reply_to,
                "fail_if_not_exists": false,
            });
        }
        let payload_json = serde_json::to_string(&payload)
            .map_err(|error| AdapterError::protocol(format!("序列化 Discord 消息失败：{error}")))?;
        let mut form = MultipartForm::new();
        form.text("payload_json", &payload_json);
        form.file("files[0]", &file.filename, &file.bytes);
        let url = format!(
            "{}/channels/{}/messages",
            self.api_base,
            percent_encode(channel_id)
        );
        post_multipart(
            &url,
            form,
            vec![(
                "Authorization".to_owned(),
                format!("Bot {}", self.bot_token),
            )],
            self.timeout.max(Duration::from_secs(30)),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 给成员上 timeout（Discord 的“禁言”）。
    ///
    /// Discord 的成员 timeout 要同时有 guild ID 和 user ID；入站会话只带
    /// channel ID，所以这里先 `GET /channels/{channel}` 取 `guild_id`。
    /// `duration_seconds` 由宿主校验过着上限，适配器再按 Discord 的 28 天限制拒一次。
    pub async fn timeout_member(
        &self,
        channel_id: &str,
        user_id: &str,
        duration_seconds: u32,
    ) -> Result<(), AdapterError> {
        if duration_seconds == 0 {
            return Err(AdapterError::protocol(
                "Discord timeout 的 duration_seconds 必须大于 0",
            ));
        }
        if duration_seconds > MAX_DISCORD_MUTE_SECONDS {
            return Err(AdapterError::protocol(format!(
                "Discord 单次 timeout 最多 {} 秒",
                MAX_DISCORD_MUTE_SECONDS
            )));
        }
        let guild_id = self.guild_id_for_channel(channel_id).await?;
        let until = rfc3339_after(duration_seconds);
        self.request(
            "PATCH",
            &format!(
                "/guilds/{}/members/{}",
                percent_encode(&guild_id),
                percent_encode(user_id)
            ),
            Some(&json!({ "communication_disabled_until": until })),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 解除成员 timeout。
    pub async fn clear_timeout(&self, channel_id: &str, user_id: &str) -> Result<(), AdapterError> {
        let guild_id = self.guild_id_for_channel(channel_id).await?;
        self.request(
            "PATCH",
            &format!(
                "/guilds/{}/members/{}",
                percent_encode(&guild_id),
                percent_encode(user_id)
            ),
            Some(&json!({ "communication_disabled_until": null })),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 踢出成员（不是封禁；Discord 的 kick 仍允许重新加入）。
    pub async fn kick_member(&self, channel_id: &str, user_id: &str) -> Result<(), AdapterError> {
        let guild_id = self.guild_id_for_channel(channel_id).await?;
        self.request(
            "DELETE",
            &format!(
                "/guilds/{}/members/{}",
                percent_encode(&guild_id),
                percent_encode(user_id)
            ),
            None,
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 删除指定消息（Discord 的“撤回”）。
    pub async fn delete_message(
        &self,
        channel_id: &str,
        message_id: &str,
    ) -> Result<(), AdapterError> {
        self.request(
            "DELETE",
            &format!(
                "/channels/{}/messages/{}",
                percent_encode(channel_id),
                percent_encode(message_id)
            ),
            None,
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    async fn guild_id_for_channel(&self, channel_id: &str) -> Result<String, AdapterError> {
        let response = self
            .request(
                "GET",
                &format!("/channels/{}", percent_encode(channel_id)),
                None,
            )
            .await?;
        let value = parse_json(&response)?;
        value
            .get("guild_id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .filter(|guild_id| !guild_id.is_empty())
            .ok_or_else(|| {
                AdapterError::protocol("Discord 频道响应没有 guild_id，不能执行群管动作")
            })
    }

    /// Discord REST 的窄封装：只做鉴权、状态码和错误体截断，不猜平台语义。
    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<FullResponse, AdapterError> {
        let url = format!("{}{}", self.api_base, path);
        let body = body
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|error| AdapterError::protocol(format!("序列化 Discord 请求失败：{error}")))?;
        let options = FetchOptions {
            allow_private: true,
            headers: vec![(
                "Authorization".to_owned(),
                format!("Bot {}", self.bot_token),
            )],
            ..FetchOptions::default()
        };
        let response = http_request_full_with(
            &url,
            method,
            body.as_deref(),
            body.as_ref().map(|_| "application/json; charset=utf-8"),
            self.timeout,
            1024 * 1024,
            &options,
        )
        .await?;
        if !(200..300).contains(&response.status) {
            return Err(AdapterError::protocol(format!(
                "Discord HTTP {}：{}",
                response.status,
                truncate(&String::from_utf8_lossy(&response.body), 200)
            )));
        }
        Ok(response)
    }
}

/// 把“当前时间 + seconds”格式化成 Discord 接受的 RFC3339 UTC 时间。
///
/// 不引日期库：这里只需要从 Unix 秒生成一个固定格式，民用历换算用
/// Howard Hinnant 的 `civil_from_days` 算法，避免为一个字段拉一整套时区依赖。
fn rfc3339_after(seconds: u32) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let target = now.saturating_add(u64::from(seconds));
    let days = target / 86_400;
    let day_seconds = target % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000000+00:00",
        day_seconds / 3_600,
        (day_seconds % 3_600) / 60,
        day_seconds % 60
    )
}

/// Unix epoch 天数 → 公历（UTC），只处理非负天数。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

async fn fetch_gateway(
    api_base: &str,
    bot_token: &str,
    timeout: Duration,
) -> Result<String, AdapterError> {
    let url = format!("{api_base}/gateway/bot");
    let response = get(
        &url,
        vec![("Authorization".to_owned(), format!("Bot {bot_token}"))],
        timeout,
        1024 * 1024,
    )
    .await?;
    let value = parse_json(&response)?;
    value
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("ws://") || url.starts_with("wss://"))
        .map(str::to_owned)
        .ok_or_else(|| AdapterError::protocol("Discord 没有返回合法 gateway url"))
}

async fn connect_ws(url: &str, timeout: Duration) -> Result<WsStream, AdapterError> {
    let request = url
        .into_client_request()
        .map_err(|error| AdapterError::protocol(format!("Discord WS 请求非法：{error}")))?;
    let connector = if url.starts_with("wss://") {
        Some(Connector::Rustls(crate::tls::client_config(&[])?))
    } else {
        None
    };
    let connecting =
        tokio_tungstenite::connect_async_tls_with_config(request, None, false, connector);
    let (stream, _) = tokio::time::timeout(timeout, connecting)
        .await
        .map_err(|_| AdapterError::timeout("discord ws connect", timeout))?
        .map_err(|error| AdapterError::transport(format!("Discord WS 连接失败：{error}")))?;
    Ok(stream)
}

async fn read_gateway(
    mut stream: WsStream,
    bot_token: &str,
    tx: &mpsc::Sender<NormalizedInbound>,
    health: &SharedHealth,
) -> Result<(), AdapterError> {
    let sequence = Arc::new(AtomicI64::new(0));
    let mut heartbeat: Option<tokio::time::Interval> = None;
    let mut identified = false;
    loop {
        let frame = if let Some(interval) = heartbeat.as_mut() {
            tokio::select! {
                _ = interval.tick() => {
                    let seq = sequence.load(Ordering::Relaxed);
                    let payload = json!({"op": 1, "d": if seq == 0 { Value::Null } else { json!(seq) }});
                    stream
                        .send(WsMessage::Text(payload.to_string()))
                        .await
                        .map_err(|error| AdapterError::transport(format!("Discord 心跳写失败：{error}")))?;
                    continue;
                }
                frame = stream.next() => frame,
            }
        } else {
            stream.next().await
        };
        let Some(frame) = frame else {
            return Err(AdapterError::transport("Discord Gateway 读循环结束"));
        };
        let frame = frame
            .map_err(|error| AdapterError::transport(format!("Discord WS 读失败：{error}")))?;
        match frame {
            WsMessage::Text(text) => {
                let value: Value = serde_json::from_str(&text).map_err(|error| {
                    AdapterError::protocol(format!("Discord 帧不是 JSON：{error}"))
                })?;
                if let Some(seq) = value.get("s").and_then(Value::as_i64) {
                    sequence.store(seq, Ordering::Relaxed);
                }
                match value.get("op").and_then(Value::as_u64) {
                    Some(10) => {
                        let interval_ms = value
                            .pointer("/d/heartbeat_interval")
                            .and_then(Value::as_u64)
                            .unwrap_or(41_250);
                        let mut interval =
                            tokio::time::interval(Duration::from_millis(interval_ms.max(1_000)));
                        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                        interval.tick().await;
                        heartbeat = Some(interval);
                        if !identified {
                            let identify = json!({
                                "op": 2,
                                "d": {
                                    "token": bot_token,
                                    "intents": INTENTS,
                                    "properties": {
                                        "os": "windows",
                                        "browser": "hbot",
                                        "device": "hbot",
                                    }
                                }
                            });
                            stream
                                .send(WsMessage::Text(identify.to_string()))
                                .await
                                .map_err(|error| {
                                    AdapterError::transport(format!(
                                        "Discord Identify 写失败：{error}"
                                    ))
                                })?;
                            identified = true;
                        }
                    }
                    Some(11) => {}
                    Some(0) => {
                        if let Some(event) = normalize_dispatch(&value) {
                            touch(health);
                            if tx.send(event).await.is_err() {
                                return Ok(());
                            }
                        }
                    }
                    _ => {}
                }
            }
            WsMessage::Close(_) => {
                return Err(AdapterError::transport("Discord Gateway 被对端关闭"));
            }
            WsMessage::Ping(payload) => {
                stream
                    .send(WsMessage::Pong(payload))
                    .await
                    .map_err(|error| {
                        AdapterError::transport(format!("Discord Pong 失败：{error}"))
                    })?;
            }
            _ => {}
        }
    }
}

/// Gateway `op:0` 帧 → 归一化入站；非 `MESSAGE_CREATE` 或无正文返回 `None`。
pub fn normalize_dispatch(frame: &Value) -> Option<NormalizedInbound> {
    if frame.get("t").and_then(Value::as_str) != Some("MESSAGE_CREATE") {
        return None;
    }
    let data = frame.get("d")?;
    let message_id = data.get("id").and_then(Value::as_str)?;
    let channel_id = data.get("channel_id").and_then(Value::as_str)?;
    let content = data
        .get("content")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|content| !content.is_empty())?;
    let sender = data
        .pointer("/author/id")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let guild_id = data.get("guild_id").and_then(Value::as_str);
    let kind = if guild_id.is_some() {
        ConversationKind::Group
    } else {
        ConversationKind::Private
    };
    let reply_to = data
        .pointer("/message_reference/message_id")
        .and_then(Value::as_str)
        .or_else(|| {
            data.pointer("/referenced_message/id")
                .and_then(Value::as_str)
        })
        .map(str::to_owned);
    Some(normalized(
        message_id,
        channel_id,
        kind,
        sender,
        content,
        reply_to,
        frame.clone(),
        None,
    ))
}

/// 当前时间毫秒（测试辅助）。
pub fn now() -> i64 {
    now_millis()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{INTENTS, normalize_dispatch};
    use hbot_core::ConversationKind;

    fn frame(data: Value) -> Value {
        json!({"op": 0, "t": "MESSAGE_CREATE", "s": 3, "d": data})
    }

    #[test]
    fn normalizes_guild_and_dm_messages() {
        let guild = frame(json!({
            "id": "m-1",
            "channel_id": "c-1",
            "guild_id": "g-1",
            "author": {"id": "u-1"},
            "content": " 你好 ",
            "message_reference": {"message_id": "m-0"}
        }));
        let event = normalize_dispatch(&guild).unwrap();
        assert_eq!(event.external_id, "m-1");
        assert_eq!(event.conversation_external_id, "c-1");
        assert_eq!(event.kind, ConversationKind::Group);
        assert_eq!(event.sender_id, "u-1");
        assert_eq!(event.text, "你好");
        assert_eq!(event.reply_to.as_deref(), Some("m-0"));

        let dm = frame(json!({
            "id": "m-2",
            "channel_id": "c-2",
            "author": {"id": "u-2"},
            "content": "hi"
        }));
        assert_eq!(
            normalize_dispatch(&dm).unwrap().kind,
            ConversationKind::Private
        );
        assert!(normalize_dispatch(&json!({"op":0,"t":"MESSAGE_UPDATE","d":{}})).is_none());
        assert_eq!(INTENTS & 32768, 32768);
    }
}
