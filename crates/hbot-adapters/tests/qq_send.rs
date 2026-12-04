//! 被动回复的端到端测试：真的打到进程内假平台的 HTTP 端点。
//!
//! 覆盖 `msg_id` / `msg_seq` 的语义、凭据脱敏、401 只续期一次的边界。

#[path = "qq_support.rs"]
mod support;

use std::time::Duration;

use base64::Engine as _;
use serde_json::json;

use hbot_adapters::qq::{QqClient, QqConfig, QqSender};
use hbot_core::domain::{ConversationKind, Timestamp};
use hbot_core::group_member::GroupMemberRole;
use hbot_core::join_approval::{
    CreateJoinApprovalStrategy, JoinApprovalGroupAction, JoinApprovalGroupOp,
    JoinApprovalStrategyCommand, JoinApprovalStrategyOutcome, UpdateJoinApprovalStrategy,
    UpdateJoinApprovalWhitelist,
};

use support::{FakePlatform, Options};

/// 群聊入站消息（会话 ID 是 `group_openid`，不是群号）。
fn group_inbound(openid: &str, message_id: &str) -> hbot_adapters::qq::NormalizedInbound {
    hbot_adapters::qq::NormalizedInbound {
        bot_platform_id: None,
        external_id: message_id.to_owned(),
        conversation_external_id: openid.to_owned(),
        kind: ConversationKind::Group,
        sender_id: "336390D2FCA8472A739B0B1B2B6A3A90".to_owned(),
        text: "你好".to_owned(),
        event_type: None,
        target_id: None,
        operator_id: None,
        request_id: None,
        request_sub_type: None,
        reply_to: Some(message_id.to_owned()),
        attachments: Vec::new(),
        platform_message_id: None,
        raw: json!({}),
        received_at: Timestamp::from_unix_millis(1_794_787_599_000),
    }
}

/// 单聊入站消息（会话 ID 是 `user_openid`）。
fn private_inbound(openid: &str, message_id: &str) -> hbot_adapters::qq::NormalizedInbound {
    let mut inbound = group_inbound(openid, message_id);
    inbound.kind = ConversationKind::Private;
    inbound
}

async fn sender_for(platform: &FakePlatform) -> (QqClient, QqSender) {
    let config: QqConfig = platform.config();
    let client = QqClient::start(config).expect("client starts");
    let sender = client.sender();
    (client, sender)
}

#[tokio::test]
async fn group_passive_reply_carries_msg_id_and_increments_msg_seq() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let first = sender
        .send_group_passive(support::GROUP_OPENID, support::GROUP_MESSAGE_ID, "第一条")
        .await
        .expect("first reply must succeed");
    assert_eq!(first.msg_seq, Some(1));
    assert_eq!(first.reply_to.as_deref(), Some(support::GROUP_MESSAGE_ID));
    assert_eq!(
        first.message_id.as_deref(),
        Some("MSG-OK"),
        "the response `id` becomes the outbound message id"
    );

    let second = sender
        .send_group_passive(support::GROUP_OPENID, support::GROUP_MESSAGE_ID, "第二条")
        .await
        .expect("second reply must succeed");
    assert_eq!(
        second.msg_seq,
        Some(2),
        "the same msg_id must get an increasing msg_seq"
    );

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 2);
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(
        request.path,
        format!("/v2/groups/{}/messages", support::GROUP_OPENID)
    );
    assert_eq!(
        request.header("authorization"),
        Some(format!("QQBot {}", support::TOKEN_ONE).as_str()),
        "the auth header must be `QQBot <token>`"
    );
    assert_eq!(
        request.header("content-type"),
        Some("application/json"),
        "the body must be declared as json"
    );
    let body = request.json();
    assert_eq!(body["msg_id"], support::GROUP_MESSAGE_ID);
    assert_eq!(body["msg_type"], 0);
    assert_eq!(body["msg_seq"], 1);
    assert_eq!(body["content"], "第一条");
    assert_eq!(requests[1].json()["msg_seq"], 2);

    // 凭据不出现在 Debug 输出里。
    let rendered = format!("{sender:?}");
    assert!(!rendered.contains(support::TEST_SECRET));
    assert!(!rendered.contains(support::TOKEN_ONE));

    client.stop().await;
}

#[tokio::test]
async fn passive_reply_with_keyboard_sends_inline_content() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let keyboard = hbot_core::MessageKeyboard {
        rows: vec![vec![
            hbot_core::KeyboardButton {
                label: "帮助".to_owned(),
                command: "/帮助".to_owned(),
                enter: true,
                reply: false,
            },
            hbot_core::KeyboardButton {
                label: "画图".to_owned(),
                command: "/画图 ".to_owned(),
                enter: false,
                reply: false,
            },
        ]],
    };
    sender
        .send_group_passive_with_keyboard(
            support::GROUP_OPENID,
            support::GROUP_MESSAGE_ID,
            "带按钮",
            Some(&keyboard),
        )
        .await
        .expect("keyboard reply must succeed");

    let requests = platform.send_requests().await;
    let body = requests[0].json();
    assert_eq!(body["msg_type"], 2, "QQ 只在 markdown 消息上渲染消息按钮");
    assert_eq!(
        body["markdown"]["content"], "带按钮",
        "markdown 正文承载原文本"
    );
    assert!(
        body.get("content").is_none(),
        "传 markdown 后 content 必须为空/缺省"
    );
    let buttons = &body["keyboard"]["content"]["rows"][0]["buttons"];
    assert_eq!(buttons[0]["render_data"]["label"], "帮助");
    assert_eq!(buttons[0]["action"]["type"], 2);
    assert_eq!(buttons[0]["action"]["data"], "/帮助");
    assert_eq!(buttons[0]["action"]["enter"], true);
    assert_eq!(buttons[0]["action"]["permission"]["type"], 2);
    assert!(
        buttons[1]["action"].get("enter").is_none(),
        "enter=false 时不要输出该字段"
    );
    assert!(
        body["keyboard"].get("id").is_none(),
        "内联键盘不能退化成模板 id"
    );

    client.stop().await;
}

#[tokio::test]
async fn c2c_passive_reply_uses_the_users_endpoint() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let receipt = sender
        .send_c2c_passive(support::USER_OPENID, "ROBOT1.0_c2c", "私聊回复")
        .await
        .expect("c2c reply must succeed");
    assert_eq!(receipt.msg_seq, Some(1));

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].path,
        format!("/v2/users/{}/messages", support::USER_OPENID)
    );
    assert_eq!(requests[0].json()["content"], "私聊回复");

    client.stop().await;
}

#[tokio::test]
async fn reply_routes_by_conversation_kind_including_channels() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    sender
        .reply(&group_inbound(support::GROUP_OPENID, "MSG-G"), "群回复")
        .await
        .expect("group reply must succeed");
    sender
        .reply(&private_inbound(support::USER_OPENID, "MSG-P"), "私聊回复")
        .await
        .expect("c2c reply must succeed");

    let mut channel = group_inbound("CHANNEL-1", "MSG-C");
    channel.kind = ConversationKind::Channel;
    let receipt = sender
        .reply(&channel, "频道回复")
        .await
        .expect("channel reply must use /channels/{channel_id}/messages");
    assert_eq!(receipt.msg_seq, None, "频道接口没有 msg_seq");
    assert_eq!(receipt.reply_to.as_deref(), Some("MSG-C"));

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 3);
    assert_eq!(
        requests[0].path,
        format!("/v2/groups/{}/messages", support::GROUP_OPENID)
    );
    assert_eq!(
        requests[1].path,
        format!("/v2/users/{}/messages", support::USER_OPENID)
    );
    assert_eq!(requests[2].path, "/channels/CHANNEL-1/messages");
    assert_eq!(requests[2].json()["content"], "频道回复");
    assert_eq!(requests[2].json()["msg_id"], "MSG-C");
    assert!(
        requests[2].json().get("msg_seq").is_none(),
        "频道消息不能带 msg_seq"
    );

    client.stop().await;
}

#[tokio::test]
async fn channel_active_message_omits_msg_id() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let receipt = sender
        .send_channel_active("CHANNEL-1", "频道主动消息")
        .await
        .expect("channel active message must reach the channel endpoint");
    assert_eq!(receipt.msg_seq, None);
    assert_eq!(receipt.reply_to, None);

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/channels/CHANNEL-1/messages");
    let body = requests[0].json();
    assert_eq!(body["content"], "频道主动消息");
    assert!(body.get("msg_id").is_none());
    assert!(body.get("msg_seq").is_none());

    client.stop().await;
}

#[tokio::test]
async fn channel_image_uploads_a_multipart_file_image() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;
    let path = std::env::temp_dir().join(format!(
        "hbot-qq-channel-{}-{}.png",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"channel-image-bytes").expect("write channel image");
    let attachment = hbot_core::AttachmentRef::new(
        hbot_core::AttachmentKind::Image,
        path.to_str().expect("path"),
    );

    let receipt = sender
        .send_channel_attachment("CHANNEL-1", Some("MSG-C"), "频道图", &attachment)
        .await
        .expect("channel image must use multipart");
    assert_eq!(receipt.msg_seq, None);
    assert_eq!(receipt.reply_to.as_deref(), Some("MSG-C"));

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.path, "/channels/CHANNEL-1/messages");
    let content_type = request.header("content-type").expect("content-type");
    assert!(
        content_type.starts_with("multipart/form-data; boundary=hbot-"),
        "{content_type}"
    );
    let body = String::from_utf8_lossy(&request.body);
    assert!(body.contains("name=\"content\""));
    assert!(body.contains("频道图"));
    assert!(body.contains("name=\"msg_id\""));
    assert!(body.contains("MSG-C"));
    assert!(body.contains("name=\"file_image\"; filename="));
    assert!(body.contains("Content-Type: image/png"));
    assert!(body.contains("channel-image-bytes"));

    let _ = std::fs::remove_file(path);
    client.stop().await;
}

#[tokio::test]
async fn channel_audio_is_rejected_before_any_request() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;
    let path = std::env::temp_dir().join(format!(
        "hbot-qq-channel-{}-{}.mp3",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"not-an-image").expect("write channel audio");
    let attachment = hbot_core::AttachmentRef::new(
        hbot_core::AttachmentKind::Audio,
        path.to_str().expect("path"),
    );

    let error = sender
        .send_channel_attachment("CHANNEL-1", Some("MSG-C"), "", &attachment)
        .await
        .expect_err("channel audio must be rejected");
    assert!(matches!(
        error,
        hbot_adapters::AdapterError::Unsupported { .. }
    ));
    assert!(platform.send_requests().await.is_empty());

    let _ = std::fs::remove_file(path);
    client.stop().await;
}

#[tokio::test]
async fn active_messages_omit_msg_id_and_msg_seq() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let receipt = sender
        .send_group_active(support::GROUP_OPENID, "主动消息")
        .await
        .expect("active group push must reach the API");
    assert_eq!(receipt.msg_seq, None);
    assert_eq!(receipt.reply_to, None);
    sender
        .send_c2c_active(support::USER_OPENID, "主动私聊")
        .await
        .expect("active c2c push must reach the API");

    // 没有 msg_id 的入站事件（群成员事件）走主动消息，而不是被拒绝。
    let mut member_event = group_inbound(support::GROUP_OPENID, "MSG-N");
    member_event.reply_to = None;
    sender
        .reply(&member_event, "欢迎新成员")
        .await
        .expect("a member event without msg_id must use the active path");

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 3);
    for request in &requests {
        let body = request.json();
        assert!(
            body.get("msg_id").is_none(),
            "active message must not carry msg_id: {body}"
        );
        assert!(
            body.get("msg_seq").is_none(),
            "active message must not carry msg_seq: {body}"
        );
        assert_eq!(body["msg_type"], 0);
    }
    assert_eq!(
        requests[0].path,
        format!("/v2/groups/{}/messages", support::GROUP_OPENID)
    );
    assert_eq!(
        requests[1].path,
        format!("/v2/users/{}/messages", support::USER_OPENID)
    );
    assert_eq!(requests[2].json()["content"], "欢迎新成员");

    client.stop().await;
}

#[tokio::test]
async fn active_messages_can_carry_inline_keyboards() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let keyboard = hbot_core::MessageKeyboard {
        rows: vec![vec![hbot_core::KeyboardButton {
            label: "帮助".to_owned(),
            command: "/帮助".to_owned(),
            enter: true,
            reply: false,
        }]],
    };
    sender
        .send_group_active_with_keyboard(support::GROUP_OPENID, "带按钮的主动消息", Some(&keyboard))
        .await
        .expect("active group message with keyboard must reach the API");

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 1);
    let body = requests[0].json();
    assert_eq!(body["msg_type"], 2, "有键盘时必须发 markdown：{body}");
    assert_eq!(body["markdown"]["content"], "带按钮的主动消息");
    assert_eq!(
        body["keyboard"]["content"]["rows"][0]["buttons"][0]["render_data"]["label"],
        "帮助"
    );
    assert!(body.get("msg_id").is_none(), "主动消息不能带 msg_id");
    assert!(body.get("msg_seq").is_none(), "主动消息不能带 msg_seq");

    client.stop().await;
}

#[tokio::test]
async fn msg_seq_tracking_is_bounded_per_message_id() {
    let platform = FakePlatform::start(Options::default()).await;
    // 容量 2：A、B 之后 C 进来会把 A 挤掉，A 的计数回到 1。
    let config = platform.config().with_msg_seq_capacity(2);
    let client = QqClient::start(config).expect("client starts");
    let sender = client.sender();

    for (msg_id, content) in [
        ("MSG-A", "a1"),
        ("MSG-A", "a2"),
        ("MSG-B", "b1"),
        ("MSG-C", "c1"),
        ("MSG-A", "a3"),
    ] {
        sender
            .send_group_passive(support::GROUP_OPENID, msg_id, content)
            .await
            .expect("reply must succeed");
    }

    let seqs: Vec<i64> = platform
        .send_requests()
        .await
        .iter()
        .map(|request| request.json()["msg_seq"].as_i64().expect("msg_seq"))
        .collect();
    assert_eq!(
        seqs,
        vec![1, 2, 1, 1, 1],
        "msg_seq is per msg_id and the table is bounded"
    );

    client.stop().await;
}

#[tokio::test]
async fn an_expired_token_is_refreshed_once_and_the_send_is_retried() {
    let mut options = Options::default();
    options = options
        .with_tokens(&[support::TOKEN_ONE, support::TOKEN_TWO])
        .fail_401_at(1);
    let platform = FakePlatform::start(options).await;
    let (client, sender) = sender_for(&platform).await;

    sender
        .send_group_passive(support::GROUP_OPENID, support::GROUP_MESSAGE_ID, "重试")
        .await
        .expect("the send must succeed after one refresh");

    let requests = platform.send_requests().await;
    assert_eq!(
        requests.len(),
        2,
        "exactly one retry: the adapter must not loop on 401"
    );
    assert_eq!(
        requests[0].header("authorization"),
        Some(format!("QQBot {}", support::TOKEN_ONE).as_str())
    );
    assert_eq!(
        requests[1].header("authorization"),
        Some(format!("QQBot {}", support::TOKEN_TWO).as_str()),
        "the retry must use the refreshed token"
    );
    assert_eq!(
        platform.token_calls(),
        2,
        "one initial token fetch plus exactly one refresh"
    );

    client.stop().await;
}

#[tokio::test]
async fn a_token_rejected_after_refreshing_reports_a_credential_error_without_leaking_it() {
    let platform = FakePlatform::start(Options::default().always_401()).await;
    let (client, sender) = sender_for(&platform).await;

    let error = sender
        .send_group_passive(support::GROUP_OPENID, support::GROUP_MESSAGE_ID, "永远 401")
        .await
        .expect_err("a permanently rejected token must surface an error");

    assert_eq!(
        platform.api_calls(),
        2,
        "one attempt plus one retry, then give up"
    );
    assert_eq!(platform.token_calls(), 2, "one fetch plus one refresh");

    let rendered = error.to_string();
    assert!(
        rendered.contains("rejected the access token even after refreshing it"),
        "unexpected error: {rendered}"
    );
    assert!(
        !rendered.contains(support::TEST_SECRET),
        "the error must not leak the client secret: {rendered}"
    );
    assert!(
        !rendered.contains(support::TOKEN_ONE),
        "the error must not leak the access token: {rendered}"
    );
    let debug = format!("{error:?}");
    assert!(!debug.contains(support::TEST_SECRET));

    client.stop().await;
}

#[tokio::test]
async fn config_debug_output_redacts_the_secret() {
    let config = QqConfig::new(support::TEST_APP_ID, support::TEST_SECRET);
    let rendered = format!("{config:?}");
    assert!(
        !rendered.contains(support::TEST_SECRET),
        "Debug must not print the client secret: {rendered}"
    );
    assert!(
        rendered.contains("<redacted>"),
        "Debug must mark the secret as redacted: {rendered}"
    );
    let _ = Duration::from_secs(1);
}

#[tokio::test]
async fn group_media_uploads_then_sends_msg_type_seven() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;
    let path = std::env::temp_dir().join(format!(
        "hbot-qq-media-{}-{}.png",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"qq-image-bytes").expect("write media file");
    let attachment = hbot_core::AttachmentRef::new(
        hbot_core::AttachmentKind::Image,
        path.to_str().expect("path"),
    );

    let receipt = sender
        .send_group_attachment(
            support::GROUP_OPENID,
            Some(support::GROUP_MESSAGE_ID),
            "图片说明",
            &attachment,
        )
        .await
        .expect("group media send must succeed");
    assert_eq!(receipt.msg_seq, Some(1));
    assert_eq!(receipt.reply_to.as_deref(), Some(support::GROUP_MESSAGE_ID));

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 2, "upload + send");
    assert_eq!(
        requests[0].path,
        format!("/v2/groups/{}/files", support::GROUP_OPENID)
    );
    let upload = requests[0].json();
    assert_eq!(upload["file_type"], 1);
    assert_eq!(
        upload["file_name"],
        path.file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(upload["srv_send_msg"], false);
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(upload["file_data"].as_str().expect("file_data"))
        .expect("base64 decode");
    assert_eq!(decoded, b"qq-image-bytes");

    assert_eq!(
        requests[1].path,
        format!("/v2/groups/{}/messages", support::GROUP_OPENID)
    );
    let send = requests[1].json();
    assert_eq!(send["msg_type"], 7);
    assert_eq!(send["media"]["file_info"], "FILE-INFO");
    assert_eq!(send["content"], "图片说明");
    assert_eq!(send["msg_id"], support::GROUP_MESSAGE_ID);
    assert_eq!(send["msg_seq"], 1);

    let _ = std::fs::remove_file(path);
    client.stop().await;
}

#[tokio::test]
async fn c2c_media_can_be_sent_as_an_active_file_message() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;
    let path = std::env::temp_dir().join(format!(
        "hbot-qq-media-{}-{}.bin",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"qq-file-bytes").expect("write media file");
    let attachment = hbot_core::AttachmentRef::new(
        hbot_core::AttachmentKind::File,
        path.to_str().expect("path"),
    );

    sender
        .send_c2c_attachment(support::USER_OPENID, None, "", &attachment)
        .await
        .expect("active c2c file message must succeed");

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].path,
        format!("/v2/users/{}/files", support::USER_OPENID)
    );
    assert_eq!(requests[0].json()["file_type"], 4);
    assert_eq!(
        requests[1].path,
        format!("/v2/users/{}/messages", support::USER_OPENID)
    );
    let send = requests[1].json();
    assert_eq!(send["msg_type"], 7);
    assert_eq!(send["media"]["file_info"], "FILE-INFO");
    assert!(send.get("content").is_none(), "空正文不要生成 content");
    assert!(send.get("msg_id").is_none());
    assert!(send.get("msg_seq").is_none());

    let _ = std::fs::remove_file(path);
    client.stop().await;
}

#[tokio::test]
async fn group_admin_actions_use_documented_qq_wire_shapes() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    sender
        .mute_group_member(support::GROUP_OPENID, support::USER_OPENID, 600)
        .await
        .expect("mute must succeed");
    sender
        .unmute_group_member(support::GROUP_OPENID, support::USER_OPENID)
        .await
        .expect("unmute must succeed");
    sender
        .remove_group_member(support::GROUP_OPENID, support::USER_OPENID)
        .await
        .expect("kick must succeed");
    sender
        .recall_group_message(support::GROUP_OPENID, support::GROUP_MESSAGE_ID)
        .await
        .expect("recall must succeed");
    sender
        .approve_join_request(support::GROUP_OPENID, "APPLICANT-1", Some("JOIN-REQUEST-1"))
        .await
        .expect("approve join must succeed");
    sender
        .reject_join_request(
            support::GROUP_OPENID,
            "APPLICANT-2",
            Some("JOIN-REQUEST-2"),
            Some("广告账号"),
            true,
        )
        .await
        .expect("reject join must succeed");
    sender
        .reject_join_request(support::GROUP_OPENID, "APPLICANT-3", None, None, false)
        .await
        .expect("reject join without a reason must succeed");
    sender
        .add_group_blacklist(support::GROUP_OPENID, "APPLICANT-4")
        .await
        .expect("add group blacklist must succeed");
    sender
        .remove_group_blacklist(support::GROUP_OPENID, "APPLICANT-5")
        .await
        .expect("remove group blacklist must succeed");

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 9);

    assert_eq!(requests[0].method, "POST");
    assert_eq!(
        requests[0].path,
        format!("/v2/groups/{}/restrict_chat_setting", support::GROUP_OPENID)
    );
    let mute = requests[0].json();
    assert_eq!(mute["members"][0]["op"], "add");
    assert_eq!(mute["members"][0]["member_openid"], support::USER_OPENID);
    let expire_at = mute["members"][0]["mute_expire_at"]
        .as_str()
        .expect("mute_expire_at must be a string");
    assert!(expire_at.ends_with('Z'), "{expire_at}");
    assert_eq!(expire_at.len(), 20, "{expire_at}");

    assert_eq!(requests[1].method, "POST");
    let unmute = requests[1].json();
    assert_eq!(unmute["members"][0]["op"], "del");
    assert_eq!(unmute["members"][0]["mute_expire_at"], "");

    assert_eq!(requests[2].method, "POST");
    assert_eq!(
        requests[2].path,
        format!("/v2/groups/{}/batch_remove_members", support::GROUP_OPENID)
    );
    assert_eq!(
        requests[2].json()["member_openids"],
        json!([support::USER_OPENID])
    );

    assert_eq!(requests[3].method, "DELETE");
    assert_eq!(
        requests[3].path,
        format!(
            "/v2/groups/{}/messages/{}",
            support::GROUP_OPENID,
            support::GROUP_MESSAGE_ID
        )
    );

    assert_eq!(requests[4].method, "POST");
    assert_eq!(
        requests[4].path,
        format!(
            "/v2/groups/{}/approval_join_request/APPLICANT-1",
            support::GROUP_OPENID
        )
    );
    assert_eq!(
        requests[4].json(),
        json!({ "op": "approve", "join_request_id": "JOIN-REQUEST-1" })
    );

    assert_eq!(requests[5].method, "POST");
    assert_eq!(
        requests[5].path,
        format!(
            "/v2/groups/{}/approval_join_request/APPLICANT-2",
            support::GROUP_OPENID
        )
    );
    assert_eq!(
        requests[5].json(),
        json!({
            "op": "decline",
            "join_request_id": "JOIN-REQUEST-2",
            "reject_reason": "广告账号",
            "add_to_member_blacklist": true
        })
    );

    assert_eq!(requests[6].method, "POST");
    assert_eq!(
        requests[6].path,
        format!(
            "/v2/groups/{}/approval_join_request/APPLICANT-3",
            support::GROUP_OPENID
        )
    );
    assert_eq!(requests[6].json(), json!({ "op": "decline" }));

    assert_eq!(requests[7].method, "POST");
    assert_eq!(
        requests[7].path,
        format!("/v2/groups/{}/member_blacklist", support::GROUP_OPENID)
    );
    assert_eq!(
        requests[7].json(),
        json!({ "op": "add", "member_openids": ["APPLICANT-4"] })
    );

    assert_eq!(requests[8].method, "POST");
    assert_eq!(
        requests[8].path,
        format!("/v2/groups/{}/member_blacklist", support::GROUP_OPENID)
    );
    assert_eq!(
        requests[8].json(),
        json!({ "op": "del", "member_openids": ["APPLICANT-5"] })
    );

    client.stop().await;
}

#[tokio::test]
async fn join_request_list_pages_and_maps_verify_info() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let page = sender
        .list_join_requests(support::GROUP_OPENID, None, 20)
        .await
        .expect("join request list must succeed");
    assert_eq!(page.requests.len(), 2);
    assert_eq!(page.next_cursor, "CURSOR-2");
    let first = &page.requests[0];
    assert_eq!(first.request_id, "JOIN-REQUEST-1");
    assert_eq!(first.user, "APPLICANT-1");
    assert_eq!(first.username, "申请人一");
    assert_eq!(first.apply_source, "self_apply");
    assert!(!first.bot);
    assert_eq!(first.verify_method.as_deref(), Some("admin_review_qa"));
    assert_eq!(first.review_qa.len(), 1);
    assert_eq!(first.review_qa[0].question, "为什么入群？");
    let second = &page.requests[1];
    assert_eq!(second.invited_by.as_deref(), Some("INVITER-1"));
    assert!(second.bot);
    assert_eq!(second.risk_tips.as_deref(), Some("疑似营销账号"));
    assert_eq!(second.verify_message.as_deref(), Some("我是朋友介绍"));

    sender
        .list_join_requests(support::GROUP_OPENID, Some("CURSOR-2"), 50)
        .await
        .expect("cursored page must succeed");
    let requests = platform.send_requests().await;
    let paths: Vec<&str> = requests
        .iter()
        .filter(|request| request.method == "GET")
        .map(|request| request.path.as_str())
        .collect();
    assert_eq!(paths.len(), 2);
    assert_eq!(
        paths[0],
        format!(
            "/v2/groups/{}/join_request_list?limit=20",
            support::GROUP_OPENID
        )
    );
    assert_eq!(
        paths[1],
        format!(
            "/v2/groups/{}/join_request_list?limit=50&cursor=CURSOR-2",
            support::GROUP_OPENID
        )
    );
    client.stop().await;
}

#[tokio::test]
async fn group_member_list_pages_and_maps_roles() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let page = sender
        .list_group_members(support::GROUP_OPENID, None, 30)
        .await
        .expect("group member list must succeed");
    assert_eq!(page.members.len(), 2);
    assert_eq!(
        page.next_cursor, "m:0:CURSOR-2",
        "游标必须带适配器偏移和平台游标"
    );
    assert_eq!(page.members[0].user, "MEMBER-1");
    assert_eq!(page.members[0].username, "群主一");
    assert_eq!(page.members[0].role, GroupMemberRole::Owner);
    assert_eq!(page.members[0].union_id.as_deref(), Some("UNION-1"));
    assert_eq!(page.members[0].bot, Some(false));
    assert_eq!(page.members[1].user, "MEMBER-2");
    assert_eq!(page.members[1].role, GroupMemberRole::Member);
    assert_eq!(page.members[1].bot, Some(true));

    sender
        .list_group_members(support::GROUP_OPENID, Some("m:0:CURSOR-2"), 10)
        .await
        .expect("cursored member page must succeed");
    let requests = platform.send_requests().await;
    let paths: Vec<&str> = requests
        .iter()
        .filter(|request| request.method == "GET")
        .map(|request| request.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            format!("/v2/groups/{}/members", support::GROUP_OPENID),
            format!(
                "/v2/groups/{}/members?cursor=CURSOR-2",
                support::GROUP_OPENID
            ),
        ]
    );
    client.stop().await;
}

#[tokio::test]
async fn group_member_list_slices_a_platform_page_to_the_requested_limit() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let first = sender
        .list_group_members(support::GROUP_OPENID, None, 1)
        .await
        .expect("first slice");
    assert_eq!(first.members.len(), 1);
    assert_eq!(first.members[0].user, "MEMBER-1");
    assert_eq!(
        first.next_cursor, "m:1:",
        "同一平台页里还有成员时，游标要记住页内偏移"
    );

    let second = sender
        .list_group_members(support::GROUP_OPENID, Some("m:1:"), 1)
        .await
        .expect("second slice");
    assert_eq!(second.members.len(), 1);
    assert_eq!(second.members[0].user, "MEMBER-2");
    assert_eq!(
        second.next_cursor, "m:0:CURSOR-2",
        "当前平台页用完才接平台游标"
    );

    let requests = platform.send_requests().await;
    let paths: Vec<&str> = requests
        .iter()
        .filter(|request| request.method == "GET")
        .map(|request| request.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            format!("/v2/groups/{}/members", support::GROUP_OPENID),
            format!("/v2/groups/{}/members", support::GROUP_OPENID),
        ],
        "页内切片会重取同一平台页，但不该带上下一个平台游标"
    );
    client.stop().await;
}

#[tokio::test]
async fn group_blacklist_list_pages_and_parses_users() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let page = sender
        .list_group_blacklist(support::GROUP_OPENID, None, 100)
        .await
        .expect("group blacklist query must succeed");
    assert_eq!(page.users.len(), 2);
    assert_eq!(page.next_cursor, "CURSOR-2");
    let first = &page.users[0];
    assert_eq!(first.user, "BLOCKED-1");
    assert_eq!(first.username, "被拉黑成员一");
    assert_eq!(first.union_id.as_deref(), Some("UNION-1"));
    assert_eq!(first.banned_at, "2026-12-04T11:00:00+08:00");
    assert!(!first.bot);
    assert_eq!(page.users[1].user, "BLOCKED-2");
    assert!(page.users[1].union_id.is_none());
    assert!(page.users[1].bot);

    sender
        .list_group_blacklist(support::GROUP_OPENID, Some("CURSOR-2"), 20)
        .await
        .expect("cursored blacklist page must succeed");
    let requests = platform.send_requests().await;
    let paths: Vec<&str> = requests
        .iter()
        .filter(|request| request.method == "GET")
        .map(|request| request.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            format!(
                "/v2/groups/{}/member_blacklist?limit=100",
                support::GROUP_OPENID
            ),
            format!(
                "/v2/groups/{}/member_blacklist?limit=20&cursor=CURSOR-2",
                support::GROUP_OPENID
            ),
        ]
    );
    client.stop().await;
}

#[tokio::test]
async fn group_blacklist_reports_partial_failure_instead_of_success() {
    let platform = FakePlatform::start(Options::default().blacklist_fail()).await;
    let (client, sender) = sender_for(&platform).await;

    let error = sender
        .add_group_blacklist(support::GROUP_OPENID, "FAILED-OPENID")
        .await
        .expect_err("fail_openids 非空必须报错");
    match error {
        hbot_adapters::error::AdapterError::Protocol { message } => {
            assert!(
                message.contains("blacklist add failed for 1 member(s)"),
                "错误信息应说明动作与失败人数：{message}"
            );
        }
        other => panic!("期望 protocol 错误，实际 {other:?}"),
    }

    client.stop().await;
}

#[tokio::test]
async fn join_approval_strategy_list_parses_page_and_query() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let outcome = sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::List {
            cursor: Some("CURSOR-2".into()),
            limit: 50,
        })
        .await
        .expect("list strategy should succeed");
    let JoinApprovalStrategyOutcome::Page(page) = outcome else {
        panic!("expected a page, got {outcome:?}");
    };
    assert_eq!(page.next_cursor, "STRATEGY-CURSOR-2");
    assert_eq!(page.strategies.len(), 1);
    let strategy = &page.strategies[0];
    assert_eq!(strategy.strategy_id, "STRATEGY-1");
    assert_eq!(strategy.group_openids, vec!["GROUP-OPENID"]);
    assert_eq!(strategy.group_ids, vec!["10001", "10002"]);
    assert_eq!(strategy.whitelist_user_count, 3);
    assert!(strategy.is_enable);
    assert_eq!(strategy.remark, "自动通过");

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(
        requests[0].path,
        "/v2/groups/join_approval_strategy?limit=50&cursor=CURSOR-2"
    );
    client.stop().await;
}

#[tokio::test]
async fn join_approval_strategy_create_update_delete_execute_and_whitelist() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let created = sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::Create(
            CreateJoinApprovalStrategy {
                group_openids: Vec::new(),
                group_ids: vec!["10001".into()],
                is_enable: true,
                expire_at: Some("2027-12-04T00:00:00+08:00".into()),
                remark: Some("自动通过".into()),
            },
        ))
        .await
        .expect("create strategy should succeed");
    let JoinApprovalStrategyOutcome::Created(created) = created else {
        panic!("expected created, got {created:?}");
    };
    assert_eq!(created.strategy_id, "STRATEGY-2");
    assert!(created.is_enable);

    let updated = sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::Update(
            UpdateJoinApprovalStrategy {
                strategy_id: "STRATEGY-1".into(),
                is_enable: Some(false),
                expire_at: None,
                group_action: Some(JoinApprovalGroupAction {
                    op: Some(JoinApprovalGroupOp::Add),
                    group_openids: vec!["GROUP-OPENID".into()],
                    group_ids: Vec::new(),
                }),
                remark: None,
            },
        ))
        .await
        .expect("update strategy should succeed");
    let JoinApprovalStrategyOutcome::Updated(updated) = updated else {
        panic!("expected updated, got {updated:?}");
    };
    assert!(!updated.is_enable);

    sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::Delete {
            strategy_id: "STRATEGY-1".into(),
        })
        .await
        .expect("delete strategy should succeed");
    sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::Execute {
            strategy_id: "STRATEGY-1".into(),
        })
        .await
        .expect("execute strategy should succeed");
    let whitelist = sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::UpdateWhitelist(
            UpdateJoinApprovalWhitelist {
                strategy_id: "STRATEGY-1".into(),
                op: JoinApprovalGroupOp::Add,
                whitelist_users: vec!["12345".into(), "67890".into()],
            },
        ))
        .await
        .expect("update whitelist should succeed");
    let JoinApprovalStrategyOutcome::Whitelist(whitelist) = whitelist else {
        panic!("expected whitelist, got {whitelist:?}");
    };
    assert_eq!(whitelist.whitelist_user_count, 12);

    let requests = platform.send_requests().await;
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/v2/groups/join_approval_strategy");
    assert_eq!(
        requests[0].json(),
        json!({
            "group_ids": [10001],
            "is_enable": "on",
            "expire_at": "2027-12-04T00:00:00+08:00",
            "remark": "自动通过"
        })
    );
    assert_eq!(requests[1].method, "PATCH");
    assert_eq!(
        requests[1].path,
        "/v2/groups/join_approval_strategy/STRATEGY-1"
    );
    assert_eq!(
        requests[1].json(),
        json!({
            "is_enable": "off",
            "group_action": { "op": "add", "group_openids": ["GROUP-OPENID"] }
        })
    );
    assert_eq!(requests[2].method, "DELETE");
    assert_eq!(requests[3].method, "POST");
    assert_eq!(
        requests[3].path,
        "/v2/groups/join_approval_strategy/STRATEGY-1/execute"
    );
    assert!(requests[3].body.is_empty(), "execute must send no body");
    assert_eq!(requests[4].method, "POST");
    assert_eq!(
        requests[4].path,
        "/v2/groups/join_approval_strategy/STRATEGY-1/whitelist_users"
    );
    assert_eq!(
        requests[4].json(),
        json!({ "op": "add", "whitelist_users": ["12345", "67890"] })
    );
    client.stop().await;
}

#[tokio::test]
async fn join_approval_strategy_rejects_invalid_shapes_before_http() {
    let platform = FakePlatform::start(Options::default()).await;
    let (client, sender) = sender_for(&platform).await;

    let error = sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::Create(
            CreateJoinApprovalStrategy {
                group_openids: vec!["GROUP-OPENID".into()],
                group_ids: vec!["10001".into()],
                is_enable: true,
                expire_at: None,
                remark: None,
            },
        ))
        .await
        .expect_err("two selectors must be rejected");
    assert!(error.to_string().contains("mutually exclusive"), "{error}");

    let error = sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::Update(
            UpdateJoinApprovalStrategy {
                strategy_id: "STRATEGY-1".into(),
                ..Default::default()
            },
        ))
        .await
        .expect_err("empty update must be rejected");
    assert!(error.to_string().contains("no fields"), "{error}");

    let error = sender
        .join_approval_strategy(&JoinApprovalStrategyCommand::UpdateWhitelist(
            UpdateJoinApprovalWhitelist {
                strategy_id: "STRATEGY-1".into(),
                op: JoinApprovalGroupOp::Add,
                whitelist_users: Vec::new(),
            },
        ))
        .await
        .expect_err("empty whitelist must be rejected");
    assert!(error.to_string().contains("at least one user"), "{error}");

    assert!(
        platform.send_requests().await.is_empty(),
        "invalid shapes must not reach the network"
    );
    client.stop().await;
}
