//! 自定义 Bot 的 stdio JSON Lines 协议（`hbot.custom-bot/v1`）。
//!
//! 宿主 → 子进程：一行一个 JSON 对象。
//! 子进程 → 宿主：一行一个 JSON 对象；stdout **只放协议**，日志走 stderr。
//!
//! 入站事件必须带稳定的 `id`（平台事件 ID / 游戏内消息序号），宿主用它做
//! `(bot_id, external_id)` 去重；重复投递只执行一次。
//!
//! ```text
//! 宿主 → 子进程:
//!   {"type":"hello","protocol":"hbot.custom-bot/v1","botId":"...","name":"..."}
//!   {"type":"outbound","id":"...","conversationId":"...","kind":"group","text":"...",
//!    "replyTo":null,"attachment":null}
//!   {"type":"stop"}
//!
//! 子进程 → 宿主:
//!   {"type":"ready","name":"..."}
//!   {"type":"inbound","id":"...","conversationId":"...","kind":"private|group|channel|unknown",
//!    "title":null,"senderId":"...","text":"...","payload":{...},"receivedAt":null}
//!   {"type":"outbound_result","id":"...","ok":true}
//!   {"type":"log","level":"info","message":"..."}
//! ```

use hbot_bot::{ConversationRef, PlatformEvent};
use hbot_core::{ConversationKind, Timestamp};
use serde_json::{Map, Value, json};

/// 协议标识；子进程的 `hello` 与文档都按这一份对齐。
pub const PROTOCOL: &str = "hbot.custom-bot/v1";

/// 单行上限：协议是控制面，不放附件正文；超过 64 KiB 直接判坏行。
pub const MAX_LINE_BYTES: usize = 64 * 1024;

/// 子进程发来的一条合法协议消息。
#[derive(Clone, Debug)]
pub enum ChildEvent {
    /// 子进程已连上它自己的平台/游戏，可以接收出站。
    Ready {
        /// 子进程自报的名字；可空。
        name: Option<String>,
    },
    /// 一条入站事件。
    Inbound(PlatformEvent),
    /// 一条出站的结果。
    OutboundResult {
        /// 宿主分配的出站 id。
        id: String,
        /// `Ok(())` = 已发送；`Err` = 子进程给的失败原因。
        result: Result<(), String>,
    },
    /// 子进程日志；宿主只转 tracing，不进协议事件流。
    Log {
        /// 日志级别字符串（info / warn / error…）。
        level: String,
        /// 日志正文。
        message: String,
    },
    /// 未知类型：忽略并告警，不打断连接（前向兼容）。
    Unknown {
        /// 子进程发来的未知 `type`。
        kind: String,
    },
}

/// 宿主发给子进程的 `hello` 行。
pub fn hello_line(bot_id: &str, name: &str) -> String {
    json!({
        "type": "hello",
        "protocol": PROTOCOL,
        "botId": bot_id,
        "name": name,
    })
    .to_string()
}

/// 宿主发给子进程的 `outbound` 行。
pub fn outbound_line(envelope: &hbot_bot::OutboundEnvelope) -> String {
    let attachment = envelope.attachment.as_ref().map(|attachment| {
        json!({
            "kind": attachment.kind.as_str(),
            "path": attachment.path,
        })
    });
    json!({
        "type": "outbound",
        "id": envelope.id.to_string(),
        "conversationId": envelope.conversation.external_id,
        "kind": kind_str(envelope.conversation.kind),
        "text": envelope.text,
        "replyTo": envelope.reply_to,
        "attachment": attachment,
        "attempts": envelope.attempts,
    })
    .to_string()
}

/// 宿主发给子进程的 `stop` 行；写不进去时由 `kill_on_drop` 兜底。
pub fn stop_line() -> String {
    json!({ "type": "stop" }).to_string()
}

/// 解析一行子进程输出。
///
/// # Errors
///
/// 空行、超过 64 KiB、不是 JSON 对象、缺 `type`、必填字段缺失/类型错 —— 都返回一句
/// 可读的坏行原因；调用方决定告警后继续读下一行还是断开。
pub fn parse_child_line(line: &str) -> Result<ChildEvent, String> {
    if line.len() > MAX_LINE_BYTES {
        return Err(format!(
            "协议行超过 {MAX_LINE_BYTES} 字节（收到 {}）",
            line.len()
        ));
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("空行".to_owned());
    }
    let value: Value =
        serde_json::from_str(trimmed).map_err(|error| format!("不是 JSON：{error}"))?;
    let Value::Object(object) = value else {
        return Err("协议行必须是 JSON 对象".to_owned());
    };
    let kind = required_str(&object, "type")?;
    match kind {
        "ready" => Ok(ChildEvent::Ready {
            name: optional_str(&object, "name")?,
        }),
        "inbound" => Ok(ChildEvent::Inbound(inbound_from_object(&object)?)),
        "outbound_result" => {
            let id = required_str(&object, "id")?.to_owned();
            let ok = object
                .get("ok")
                .and_then(Value::as_bool)
                .ok_or_else(|| "outbound_result 缺布尔字段 `ok`".to_owned())?;
            let result = if ok {
                Ok(())
            } else {
                Err(optional_str(&object, "error")?
                    .unwrap_or_else(|| "子进程未给 error".to_owned()))
            };
            Ok(ChildEvent::OutboundResult { id, result })
        }
        "log" => Ok(ChildEvent::Log {
            level: optional_str(&object, "level")?.unwrap_or_else(|| "info".to_owned()),
            message: optional_str(&object, "message")?.unwrap_or_default(),
        }),
        other => Ok(ChildEvent::Unknown {
            kind: other.to_owned(),
        }),
    }
}

fn inbound_from_object(object: &Map<String, Value>) -> Result<PlatformEvent, String> {
    let id = required_str(object, "id")?.trim();
    if id.is_empty() || id.chars().count() > 256 {
        return Err("inbound.id 必须非空且不超过 256 字符".to_owned());
    }
    let conversation_id = required_str(object, "conversationId")?.trim();
    if conversation_id.is_empty() || conversation_id.chars().count() > 512 {
        return Err("inbound.conversationId 必须非空且不超过 512 字符".to_owned());
    }
    let kind = match optional_str(object, "kind")?.as_deref() {
        Some("private") => ConversationKind::Private,
        Some("group") => ConversationKind::Group,
        Some("channel") => ConversationKind::Channel,
        None | Some("unknown") | Some("") => ConversationKind::Unknown,
        Some(other) => return Err(format!("inbound.kind `{other}` 不认识")),
    };
    let mut conversation = ConversationRef::new(conversation_id, kind);
    if let Some(title) = optional_str(object, "title")? {
        let title = title.trim();
        if !title.is_empty() {
            if title.chars().count() > 120 {
                return Err("inbound.title 超过 120 字符".to_owned());
            }
            conversation = conversation.with_title(title);
        }
    }
    let sender_id = optional_str(object, "senderId")?.unwrap_or_default();
    if sender_id.chars().count() > 256 {
        return Err("inbound.senderId 超过 256 字符".to_owned());
    }
    let text = optional_str(object, "text")?.unwrap_or_default();
    if text.chars().count() > 16_000 {
        return Err("inbound.text 超过 16000 字符".to_owned());
    }
    let mut payload = match object.get("payload") {
        None => Map::new(),
        Some(Value::Object(payload)) => payload.clone(),
        Some(_) => return Err("inbound.payload 必须是 JSON 对象".to_owned()),
    };
    // handler 统一读 `payload.text` / `payload.senderId`；子进程自己的字段保留。
    payload.insert("text".to_owned(), Value::String(text));
    payload.insert("senderId".to_owned(), Value::String(sender_id.clone()));
    payload.insert("custom".to_owned(), Value::Object(object.clone()));

    let mut event = PlatformEvent::new(id, conversation, sender_id, Value::Object(payload));
    if let Some(received_at) = object.get("receivedAt").and_then(Value::as_i64) {
        event = event.with_received_at(Timestamp::from_unix_millis(received_at));
    }
    Ok(event)
}

fn required_str<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("缺字符串字段 `{key}`"))
}

fn optional_str(object: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(format!("字段 `{key}` 必须是字符串或 null")),
    }
}

fn kind_str(kind: ConversationKind) -> &'static str {
    match kind {
        ConversationKind::Private => "private",
        ConversationKind::Group => "group",
        ConversationKind::Channel => "channel",
        ConversationKind::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbound_line_becomes_a_platform_event_with_stable_id() {
        let line = r#"{
          "type": "inbound",
          "id": "mc-42",
          "conversationId": "guild-1",
          "kind": "group",
          "title": "生存服",
          "senderId": "Steve",
          "text": "挖到钻石了",
          "payload": {"x": 1}
        }"#;
        let ChildEvent::Inbound(event) = parse_child_line(line).unwrap() else {
            panic!("必须是 inbound");
        };
        assert_eq!(event.external_id, "mc-42");
        assert_eq!(event.conversation.external_id, "guild-1");
        assert_eq!(event.conversation.kind, ConversationKind::Group);
        assert_eq!(event.conversation.title.as_deref(), Some("生存服"));
        assert_eq!(event.sender_id, "Steve");
        assert_eq!(event.payload["text"], "挖到钻石了");
        assert_eq!(event.payload["x"], 1);
        assert_eq!(event.payload["custom"]["payload"]["x"], 1);
        assert_eq!(event.payload["custom"]["id"], "mc-42");
    }

    #[test]
    fn outbound_result_distinguishes_ack_and_failure() {
        let ok = parse_child_line(r#"{"type":"outbound_result","id":"o1","ok":true}"#).unwrap();
        match ok {
            ChildEvent::OutboundResult { id, result } => {
                assert_eq!(id, "o1");
                assert!(result.is_ok());
            }
            other => panic!("必须是 outbound_result：{other:?}"),
        }
        let failed =
            parse_child_line(r#"{"type":"outbound_result","id":"o2","ok":false,"error":"断线"}"#)
                .unwrap();
        match failed {
            ChildEvent::OutboundResult { id, result } => {
                assert_eq!(id, "o2");
                assert_eq!(result.unwrap_err(), "断线");
            }
            other => panic!("必须是 outbound_result：{other:?}"),
        }
    }

    #[test]
    fn malformed_lines_are_rejected_without_panicking() {
        assert!(parse_child_line("").is_err());
        assert!(parse_child_line("[]").is_err());
        assert!(parse_child_line(r#"{"type":"inbound"}"#).is_err());
        assert!(parse_child_line(r#"{"type":"ready","name":1}"#).is_err());
        assert!(parse_child_line(&"x".repeat(MAX_LINE_BYTES + 1)).is_err());
    }

    #[test]
    fn unknown_types_are_kept_as_warnings_not_hard_errors() {
        match parse_child_line(r#"{"type":"heartbeat"}"#).unwrap() {
            ChildEvent::Unknown { kind } => assert_eq!(kind, "heartbeat"),
            other => panic!("必须是 unknown：{other:?}"),
        }
    }

    #[test]
    fn hello_and_stop_are_single_lines() {
        let hello = hello_line("bot-1", "MC");
        assert!(!hello.contains('\n'));
        assert!(hello.contains("hbot.custom-bot/v1"));
        assert_eq!(
            serde_json::from_str::<Value>(&stop_line()).unwrap()["type"],
            "stop"
        );
    }
}
