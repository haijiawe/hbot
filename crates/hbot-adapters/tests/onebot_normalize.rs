//! 归一化集成测试：用真实 OneBot 11 JSON 形状（含各家方言）验证
//! 会话类型、发送者、文本渲染与幂等键。

use std::path::PathBuf;

use serde_json::Value;

use hbot_adapters::platforms::onebot::{
    MessageType, OneBotEvent, fallback_external_id, fallback_fingerprint, normalize,
    normalize_event,
};
use hbot_core::domain::{ConversationKind, Timestamp};
use hbot_core::ids::{BotId, ConversationId, MessageId};

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("fixture {} unreadable: {err}", path.display()));
    serde_json::from_str(&text).expect("fixture must be valid json")
}

fn parse(value: Value) -> OneBotEvent {
    serde_json::from_value(value).expect("fixture must parse as OneBotEvent")
}

fn normalized(
    name: &str,
) -> (
    OneBotEvent,
    hbot_adapters::platforms::onebot::NormalizedInbound,
) {
    let raw = fixture(name);
    let event = parse(raw.clone());
    let normalized = normalize(&event, raw, Timestamp::from_unix_millis(1_700_000_000_000))
        .expect("message event must normalize");
    (event, normalized)
}

#[test]
fn group_message_normalizes_conversation_and_text() {
    let (_event, message) = normalized("onebot_group_message.json");
    assert_eq!(message.kind, ConversationKind::Group);
    assert_eq!(message.conversation_external_id, "30001");
    assert_eq!(message.sender_id, "20001");
    // `at` 段渲染成 `@qq`（有损：拿不到昵称，也不保留 at 结构）。
    assert_eq!(message.text, "大家好，我是 @20002 的朋友");
    assert_eq!(message.external_id, "1234");
    assert_eq!(message.platform_message_id, Some(1234));
    assert_eq!(message.bot_platform_id, Some(10000));
    assert_eq!(message.reply_to, None);
}

#[test]
fn private_message_uses_sender_as_conversation() {
    let (_event, message) = normalized("onebot_private_message.json");
    assert_eq!(message.kind, ConversationKind::Private);
    assert_eq!(message.conversation_external_id, "20002");
    assert_eq!(message.sender_id, "20002");
    assert_eq!(message.text, "私聊一句");
    assert_eq!(message.external_id, "5678");
}

#[test]
fn at_image_face_and_reply_segments_render_lossily() {
    let (event, message) = normalized("onebot_at_segment.json");
    // 段数组 → 纯文本：at → `@qq`，image → `[图片]`，face → `[表情]`，reply 不渲染进正文。
    assert_eq!(message.text, "@10000 在吗[图片][表情]");
    // reply 段单独抽出来，供被动回复回填 `reply_to`。
    assert_eq!(message.reply_to.as_deref(), Some("9000"));
    assert_eq!(event.reply_to().as_deref(), Some("9000"));
    assert_eq!(message.kind, ConversationKind::Group);
}

#[test]
fn missing_message_id_uses_stable_fallback_key() {
    let raw = fixture("onebot_missing_message_id.json");
    let event = parse(raw.clone());
    let first = normalize(&event, raw.clone(), Timestamp::from_unix_millis(1))
        .expect("normalizes without message_id");
    let second = normalize(&event, raw.clone(), Timestamp::from_unix_millis(2))
        .expect("normalizes without message_id");

    assert_eq!(first.platform_message_id, None);
    // 同一事件重放（不同接收时间）→ 幂等键必须一致，否则去重失效。
    assert_eq!(first.external_id, second.external_id);
    // 键的形状没变：`{user_id}-{time}-{fnv1a64:016x}`。
    // 但哈希输入是**整条事件的规范化 JSON**（`fallback_fingerprint`），
    // 不再是 `raw_message` —— 后者会让"同人同秒同文本"的两条消息撞成一个键。
    let fingerprint =
        fallback_fingerprint(&raw, Some("这条没有 message_id"), "这条没有 message_id");
    assert_eq!(
        first.external_id,
        fallback_external_id(20004, 1731653100, &fingerprint)
    );
    assert_eq!(first.external_id.matches('-').count(), 2);

    // 关键回归：同样没有 `message_id`、同一人、同一秒、文本一模一样，
    // 但这是**另一条真实消息**（事件里 `real_id` 不同，NapCat/go-cqhttp 会给）。
    // 旧实现只哈希 raw_message，这里会得到同一个键、后一条被 UNIQUE 静默丢掉。
    let mut distinct = raw.clone();
    distinct["real_id"] = serde_json::json!(9001);
    let second_arrival = normalize(
        &parse(distinct.clone()),
        distinct,
        Timestamp::from_unix_millis(3),
    )
    .expect("normalizes the second arrival");
    assert_eq!(
        second_arrival.platform_message_id, None,
        "回归前提：这条同样没有平台 message_id"
    );
    assert_ne!(
        first.external_id, second_arrival.external_id,
        "same user + same second + same text must NOT collapse when the events differ"
    );

    // 不同用户 / 不同秒 / 不同文本 → 不同键（不相等冲突）。
    let other_user = fallback_external_id(20005, 1731653100, &fingerprint);
    let other_time = fallback_external_id(20004, 1731653101, &fingerprint);
    let other_text = fallback_external_id(20004, 1731653100, "另一条消息");
    for other in [other_user, other_time, other_text] {
        assert_ne!(first.external_id, other);
    }
}

#[test]
fn string_user_id_and_self_id_are_tolerated() {
    let raw = fixture("onebot_user_id_string.json");
    let event = parse(raw.clone());
    assert_eq!(event.user_id, 20005);
    assert_eq!(event.self_id, Some(10000));
    assert_eq!(event.group_id, Some(30003));

    let message = normalize(&event, raw, Timestamp::from_unix_millis(1)).expect("normalizes");
    assert_eq!(message.sender_id, "20005");
    assert_eq!(message.kind, ConversationKind::Private);
    assert_eq!(message.external_id, "3456");
}

#[test]
fn plain_string_message_body_is_accepted() {
    let (_event, message) = normalized("onebot_message_string.json");
    assert_eq!(message.text, "纯字符串消息体");
    assert_eq!(message.kind, ConversationKind::Group);
}

#[test]
fn non_message_events_are_rejected_by_normalize() {
    let raw = serde_json::json!({
        "post_type": "notice",
        "notice_type": "group_upload",
        "time": 1731653400,
        "self_id": 10000,
        "user_id": 20007,
        "group_id": 30005
    });
    let event = parse(raw.clone());
    let error = normalize(&event, raw, Timestamp::from_unix_millis(1))
        .expect_err("notice must not normalize as inbound message");
    assert!(error.to_string().contains("not a message event"), "{error}");
}

#[test]
fn group_message_without_group_id_is_rejected() {
    let raw = serde_json::json!({
        "post_type": "message",
        "message_type": "group",
        "time": 1731653500,
        "user_id": 20008,
        "message_id": 111,
        "message": "没有群号"
    });
    let event = parse(raw.clone());
    assert_eq!(event.message_type, Some(MessageType::Group));
    let error = normalize(&event, raw, Timestamp::from_unix_millis(1))
        .expect_err("group message without group_id must be rejected");
    assert!(error.to_string().contains("group_id"), "{error}");
}

#[test]
fn payload_json_and_inbound_carry_architecture_fields() {
    let (_event, message) = normalized("onebot_group_message.json");
    let payload = message.payload_json();
    assert_eq!(payload["text"], "大家好，我是 @20002 的朋友");
    assert_eq!(payload["senderId"], "20001");
    assert_eq!(payload["conversationExternalId"], "30001");
    assert_eq!(payload["kind"], "group");
    assert_eq!(payload["messageId"], 1234);
    assert!(payload["raw"].is_object());

    let message_id: MessageId = "00000000-0000-0000-0000-000000000001"
        .parse()
        .expect("uuid parses as MessageId");
    let bot_id: BotId = "00000000-0000-0000-0000-000000000002"
        .parse()
        .expect("uuid parses as BotId");
    let conversation_id: ConversationId = "00000000-0000-0000-0000-000000000003"
        .parse()
        .expect("uuid parses as ConversationId");
    let inbound = message.to_inbound(message_id, bot_id, conversation_id);
    assert_eq!(inbound.external_id, "1234");
    assert_eq!(inbound.sender_id, "20001");
    assert_eq!(
        inbound.received_at,
        Timestamp::from_unix_millis(1_700_000_000_000)
    );
    assert!(inbound.processed_at.is_none());
    assert_eq!(inbound.payload["kind"], "group");
}

#[test]
fn group_increase_normalizes_as_member_joined_event() {
    let raw = serde_json::json!({
        "post_type": "notice",
        "notice_type": "group_increase",
        "sub_type": "approve",
        "time": 1731653600,
        "self_id": 10000,
        "user_id": 20009,
        "group_id": 30001,
        "operator_id": 20001
    });
    let event = parse(raw.clone());
    let normalized = normalize_event(&event, raw, Timestamp::from_unix_millis(1))
        .expect("group increase must normalize");
    assert_eq!(
        normalized.event_type.as_deref(),
        Some(hbot_adapters::normalize::EVENT_MEMBER_JOINED)
    );
    assert_eq!(normalized.kind, ConversationKind::Group);
    assert_eq!(normalized.conversation_external_id, "30001");
    assert_eq!(normalized.sender_id, "20009");
    assert_eq!(normalized.target_id, None);
    assert_eq!(normalized.operator_id.as_deref(), Some("20001"));
    assert!(normalized.external_id.starts_with("onebot-event-"));
    let payload = normalized.payload_json();
    assert_eq!(payload["eventType"], "member_joined");
    assert_eq!(payload["actorId"], "20009");
    assert_eq!(payload["operatorId"], "20001");
}

#[test]
fn group_request_keeps_comment_and_is_stable_across_redelivery() {
    let raw = serde_json::json!({
        "post_type": "request",
        "request_type": "group",
        "sub_type": "add",
        "time": 1731653610,
        "self_id": 10000,
        "user_id": 20010,
        "group_id": 30001,
        "comment": "答案：芝麻开门",
        "flag": "abc"
    });
    let event = parse(raw.clone());
    let first = normalize_event(&event, raw.clone(), Timestamp::from_unix_millis(1))
        .expect("group request must normalize");
    let second = normalize_event(&event, raw, Timestamp::from_unix_millis(2))
        .expect("same event must normalize again");
    assert_eq!(
        first.event_type.as_deref(),
        Some(hbot_adapters::normalize::EVENT_JOIN_REQUEST)
    );
    assert_eq!(first.text, "答案：芝麻开门");
    assert_eq!(first.request_id.as_deref(), Some("abc"));
    assert_eq!(first.request_sub_type.as_deref(), Some("add"));
    assert_eq!(first.payload_json()["requestId"], "abc");
    assert_eq!(first.payload_json()["requestSubType"], "add");
    assert_eq!(first.external_id, second.external_id);
}

#[test]
fn poke_and_recall_expose_target_ids() {
    let poke_raw = serde_json::json!({
        "post_type": "notice",
        "notice_type": "notify",
        "sub_type": "poke",
        "time": 1731653620,
        "self_id": 10000,
        "user_id": 20011,
        "group_id": 30001,
        "target_id": 10000
    });
    let poke = normalize_event(
        &parse(poke_raw.clone()),
        poke_raw,
        Timestamp::from_unix_millis(1),
    )
    .expect("poke must normalize");
    assert_eq!(
        poke.event_type.as_deref(),
        Some(hbot_adapters::normalize::EVENT_POKED)
    );
    assert_eq!(poke.target_id.as_deref(), Some("10000"));

    let recall_raw = serde_json::json!({
        "post_type": "notice",
        "notice_type": "group_recall",
        "time": 1731653630,
        "self_id": 10000,
        "user_id": 20012,
        "group_id": 30001,
        "message_id": 12345,
        "operator_id": 20001
    });
    let recall = normalize_event(
        &parse(recall_raw.clone()),
        recall_raw,
        Timestamp::from_unix_millis(1),
    )
    .expect("recall must normalize");
    assert_eq!(
        recall.event_type.as_deref(),
        Some(hbot_adapters::normalize::EVENT_MESSAGE_RECALLED)
    );
    assert_eq!(recall.target_id.as_deref(), Some("12345"));
}

#[test]
fn unsupported_group_notice_is_rejected_without_losing_the_connection() {
    let raw = serde_json::json!({
        "post_type": "notice",
        "notice_type": "group_upload",
        "time": 1731653640,
        "self_id": 10000,
        "user_id": 20013,
        "group_id": 30001
    });
    let error = normalize_event(&parse(raw.clone()), raw, Timestamp::from_unix_millis(1))
        .expect_err("group upload is not a v1 group event");
    assert!(error.to_string().contains("unsupported group notice"));
}
