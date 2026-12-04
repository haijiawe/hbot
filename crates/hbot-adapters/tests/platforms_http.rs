//! 新平台适配器的真实 loopback 集成测试。
//!
//! 这里不 mock socket：webhook 真的起 HTTP 监听、真的校验 HMAC、真的把出站消息
//! POST 给一个假回调服务；飞书真的回 challenge。协议错误必须由适配器自己拒绝。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use hbot_adapters::platforms::dingtalk::{DingTalkClient, DingTalkConfig};
use hbot_adapters::platforms::discord::{DiscordClient, DiscordConfig, MAX_DISCORD_MUTE_SECONDS};
use hbot_adapters::platforms::feishu::{FeishuClient, FeishuConfig};
use hbot_adapters::platforms::signing::{
    aes256_cbc_encrypt, decode_aes_key, hmac_sha256_hex, sha256_hex, sha256_key, wecom_signature,
};
use hbot_adapters::platforms::telegram::{TelegramClient, TelegramConfig};
use hbot_adapters::platforms::webhook::{WebhookAttachment, WebhookClient, WebhookConfig};
use hbot_adapters::platforms::wecom::{WecomClient, WecomConfig};
use hbot_core::{AttachmentKind, ConversationKind};

/// 假回调服务收到的一次请求。
#[derive(Clone, Debug)]
struct Captured {
    headers: String,
    body: String,
}

/// 起一个只收一次 POST 的假回调服务。
fn callback_server() -> (SocketAddr, Arc<Mutex<Option<Captured>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind callback");
    let addr = listener.local_addr().expect("callback addr");
    let captured = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&captured);
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut raw = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let Ok(read) = stream.read(&mut buffer) else {
                return;
            };
            if read == 0 {
                break;
            }
            raw.extend_from_slice(&buffer[..read]);
            if let Some(end) = raw.windows(4).position(|window| window == b"\r\n\r\n") {
                let header_end = end + 4;
                let headers = String::from_utf8_lossy(&raw[..header_end]).to_string();
                let length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|value| value.trim().parse::<usize>().ok())
                    })
                    .flatten()
                    .unwrap_or(0);
                while raw.len() < header_end + length {
                    let Ok(read) = stream.read(&mut buffer) else {
                        return;
                    };
                    if read == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buffer[..read]);
                }
                *slot.lock().expect("captured lock") = Some(Captured {
                    headers,
                    body: String::from_utf8_lossy(&raw[header_end..]).to_string(),
                });
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",
                );
                return;
            }
        }
    });
    (addr, captured)
}

/// 给 webhook 监听器发一个签名正确的 POST。
fn post_signed(addr: SocketAddr, secret: &str, body: &str) {
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let signature = hmac_sha256_hex(secret.as_bytes(), format!("{timestamp}.{body}").as_bytes());
    let request = format!(
        "POST /webhook HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         X-HBot-Timestamp: {timestamp}\r\nX-HBot-Signature: {signature}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = std::net::TcpStream::connect(addr).expect("connect webhook");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    stream.write_all(request.as_bytes()).expect("write request");
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    assert!(
        response.contains("202") || response.contains("200"),
        "webhook 应接受签名请求：{response}"
    );
}

fn wait_for_capture(captured: &Arc<Mutex<Option<Captured>>>, timeout: Duration) -> Captured {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(value) = captured.lock().expect("captured lock").clone() {
            return value;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("假回调服务在超时前没有收到请求");
}

/// 通用假 API 服务：按请求路径回 JSON，并把每个请求记进 capture。
fn api_server(
    handler: impl Fn(&str, &str) -> String + Send + 'static,
) -> (SocketAddr, Arc<Mutex<Vec<Captured>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind api");
    let addr = listener.local_addr().expect("api addr");
    let captured = Arc::new(Mutex::new(Vec::new()));
    let slot = Arc::clone(&captured);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let mut raw = Vec::new();
            let mut buffer = [0u8; 4096];
            let mut header_end = None;
            let mut length = 0usize;
            while header_end.is_none() || raw.len() < header_end.unwrap() + length {
                let Ok(read) = stream.read(&mut buffer) else {
                    break;
                };
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&buffer[..read]);
                if header_end.is_none()
                    && let Some(end) = raw.windows(4).position(|window| window == b"\r\n\r\n")
                {
                    let head = end + 4;
                    header_end = Some(head);
                    let headers = String::from_utf8_lossy(&raw[..head]).to_ascii_lowercase();
                    length = headers
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")
                                .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                }
            }
            let header_end = header_end.unwrap_or(raw.len());
            let headers = String::from_utf8_lossy(&raw[..header_end]).to_string();
            let path = headers
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            let body = String::from_utf8_lossy(&raw[header_end..]).to_string();
            slot.lock().expect("api capture").push(Captured {
                headers,
                body: body.clone(),
            });
            let payload = handler(&path, &body);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (addr, captured)
}

/// 发一个带自定义头的 POST，返回原始响应（阻塞版，调用方必须放到 `spawn_blocking`）。
fn post_raw(
    addr: SocketAddr,
    path_and_query: &str,
    headers: &[(String, String)],
    body: &str,
) -> String {
    let mut request = format!(
        "POST {path_and_query} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n"
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    let mut stream = std::net::TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    stream.write_all(request.as_bytes()).expect("write");
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
}

/// Telegram Bot API 的最小假服务：`getUpdates` 只回一条更新，`sendMessage` 记录正文。
fn telegram_server() -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind telegram");
    let addr = listener.local_addr().expect("telegram addr");
    let sent = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&sent);
    let polls = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let mut raw = Vec::new();
            let mut buffer = [0u8; 4096];
            let mut header_end = None;
            let mut length = 0usize;
            while header_end.is_none() || raw.len() < header_end.unwrap() + length {
                let Ok(read) = stream.read(&mut buffer) else {
                    break;
                };
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&buffer[..read]);
                if header_end.is_none()
                    && let Some(end) = raw.windows(4).position(|window| window == b"\r\n\r\n")
                {
                    let head = end + 4;
                    header_end = Some(head);
                    let headers = String::from_utf8_lossy(&raw[..head]).to_ascii_lowercase();
                    length = headers
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")
                                .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                }
            }
            let header_end = header_end.unwrap_or(raw.len());
            let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
            let first = head.lines().next().unwrap_or_default();
            let path = first.split_whitespace().nth(1).unwrap_or_default();
            let body = String::from_utf8_lossy(&raw[header_end..]).to_string();
            if path.contains("/getUpdates") {
                let poll = polls.fetch_add(1, Ordering::SeqCst);
                let payload = if poll == 0 {
                    r#"{"ok":true,"result":[{"update_id":1,"message":{"message_id":42,"date":1700000000,"chat":{"id":-1001,"type":"group"},"from":{"id":7},"text":"在吗"}}]}"#
                } else {
                    r#"{"ok":true,"result":[]}"#
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(response.as_bytes());
            } else if path.contains("/sendMessage")
                || path.contains("/sendPhoto")
                || path.contains("/sendDocument")
                || path.contains("/restrictChatMember")
                || path.contains("/banChatMember")
                || path.contains("/unbanChatMember")
                || path.contains("/deleteMessage")
                || path.contains("/setChatPermissions")
                || path.contains("/setChatAdministratorCustomTitle")
                || path.contains("/approveChatJoinRequest")
                || path.contains("/declineChatJoinRequest")
            {
                capture.lock().expect("telegram capture").push(body.clone());
                let payload = r#"{"ok":true,"result":{"message_id":99}}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(response.as_bytes());
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });
    (addr, sent)
}

#[tokio::test]
async fn webhook_accepts_signed_inbound_and_signs_outbound() {
    const SECRET: &str = "integration-secret";
    let (callback_addr, captured) = callback_server();
    let config = WebhookConfig::new(0, SECRET, format!("http://{callback_addr}/callback"));
    let (client, mut events) = WebhookClient::start(config).await.expect("start webhook");
    let listen = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        client.local_addr().port(),
    );

    let inbound = r#"{"id":"evt-1","conversation":{"id":"room-1","kind":"group","title":"售后群"},"sender":{"id":"user-1"},"text":"在吗","replyTo":null}"#;
    tokio::task::spawn_blocking(move || post_signed(listen, SECRET, inbound))
        .await
        .expect("POST 任务");

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到入站前超时")
        .expect("入站通道未关闭");
    assert_eq!(event.external_id, "evt-1");
    assert_eq!(event.text, "在吗");
    assert_eq!(event.kind, ConversationKind::Group);
    assert_eq!(event.conversation_external_id, "room-1");
    assert_eq!(event.sender_id, "user-1");

    client
        .send_message(
            "out-1",
            "room-1",
            ConversationKind::Group,
            "收到",
            Some("evt-1"),
        )
        .await
        .expect("出站应成功");

    let request = wait_for_capture(&captured, Duration::from_secs(5));
    let body = serde_json::from_str::<serde_json::Value>(&request.body).expect("出站 JSON");
    assert_eq!(body["id"], "out-1");
    assert_eq!(body["text"], "收到");
    assert_eq!(body["conversation"]["id"], "room-1");
    assert_eq!(body["replyTo"], "evt-1");

    let timestamp = request
        .headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("x-hbot-timestamp:")
                .map(|value| value.trim().to_owned())
        })
        .expect("出站必须带时间戳");
    let signature = request
        .headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("x-hbot-signature:")
                .map(|value| value.trim().to_owned())
        })
        .expect("出站必须带签名");
    let expected = hmac_sha256_hex(
        SECRET.as_bytes(),
        format!("{timestamp}.{}", request.body).as_bytes(),
    );
    assert_eq!(signature, expected, "出站签名必须是同一公式");
}

#[tokio::test]
async fn webhook_rejects_a_bad_signature_without_emitting_an_event() {
    const SECRET: &str = "right-secret";
    let config = WebhookConfig::new(0, SECRET, "");
    let (client, mut events) = WebhookClient::start(config).await.expect("start webhook");
    let addr = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        client.local_addr().port(),
    );

    let body = r#"{"conversationId":"room-1","text":"伪造"}"#;
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let request = format!(
        "POST /webhook HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         X-HBot-Timestamp: {timestamp}\r\nX-HBot-Signature: deadbeef\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let addr_for_thread = addr;
    let response = tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(addr_for_thread).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        stream.write_all(request.as_bytes()).expect("write");
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        response
    })
    .await
    .expect("blocking task");
    assert!(response.contains("401"), "坏签名必须 401：{response}");
    assert!(
        tokio::time::timeout(Duration::from_millis(300), events.recv())
            .await
            .is_err(),
        "坏签名不能产生事件"
    );
}

#[tokio::test]
async fn telegram_long_polls_an_update_and_posts_a_reply() {
    let (api_addr, sent) = telegram_server();
    let mut config = TelegramConfig::new("123:abc");
    config.api_base = format!("http://{api_addr}");
    let (client, mut events) = TelegramClient::start(config).await.expect("start telegram");

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到 Telegram 更新前超时")
        .expect("Telegram 通道未关闭");
    assert_eq!(event.external_id, "tg--1001-42");
    assert_eq!(event.text, "在吗");
    assert_eq!(event.conversation_external_id, "-1001");
    assert_eq!(event.kind, ConversationKind::Group);
    assert_eq!(
        event.sender_id, "7",
        "Telegram 发送者必须取 from.id，不是 chat.id"
    );

    client
        .send_message("-1001", "收到", Some("42"))
        .await
        .expect("Telegram 出站应成功");
    let bodies = sent.lock().expect("telegram capture").clone();
    let body = serde_json::from_str::<serde_json::Value>(bodies.last().expect("sendMessage 请求"))
        .expect("sendMessage JSON");
    assert_eq!(body["chat_id"], -1001);
    assert_eq!(body["text"], "收到");
    assert_eq!(body["reply_to_message_id"], 42);
}

#[tokio::test]
async fn telegram_long_poll_subscribes_to_join_requests() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path.contains("/getUpdates") {
            r#"{"ok":true,"result":[]}"#.to_owned()
        } else {
            r#"{"ok":true,"result":{}}"#.to_owned()
        }
    });
    let mut config = TelegramConfig::new("123:abc");
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = TelegramClient::start(config).await.expect("start telegram");
    tokio::time::sleep(Duration::from_millis(150)).await;
    drop(client);

    let requests = captured.lock().expect("capture").clone();
    let poll = requests
        .iter()
        .find(|request| request.headers.contains("/getUpdates"))
        .expect("must long-poll getUpdates");
    assert!(
        poll.headers
            .contains("allowed_updates=%5B%22message%22%2C%22chat_join_request%22%5D"),
        "Telegram 必须显式订阅 chat_join_request：{}",
        poll.headers
    );
}

#[tokio::test]
async fn telegram_group_actions_post_documented_bodies() {
    let (api_addr, sent) = telegram_server();
    let mut config = TelegramConfig::new("123:abc");
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = TelegramClient::start(config).await.expect("start telegram");

    client
        .restrict_chat_member("-1001", 7, false, Some(1_800_000_000))
        .await
        .expect("mute");
    client
        .restrict_chat_member("-1001", 7, true, None)
        .await
        .expect("unmute");
    client
        .ban_chat_member("-1001", 7)
        .await
        .expect("kick第一步");
    client
        .unban_chat_member("-1001", 7)
        .await
        .expect("kick第二步");
    client.delete_message("-1001", 42).await.expect("recall");
    client
        .set_chat_permissions("-1001", false)
        .await
        .expect("whole ban");
    client
        .set_chat_administrator_custom_title("-1001", 7, "值班")
        .await
        .expect("title");
    client
        .approve_chat_join_request("-1001", 7)
        .await
        .expect("approve join");
    client
        .decline_chat_join_request("-1001", 7)
        .await
        .expect("decline join");

    let bodies = sent.lock().expect("telegram capture").clone();
    assert_eq!(bodies.len(), 9);
    let bodies: Vec<serde_json::Value> = bodies
        .iter()
        .map(|body| serde_json::from_str(body).expect("group action JSON"))
        .collect();

    assert_eq!(bodies[0]["chat_id"], -1001);
    assert_eq!(bodies[0]["user_id"], 7);
    assert_eq!(bodies[0]["permissions"]["can_send_messages"], false);
    assert_eq!(bodies[0]["until_date"], 1_800_000_000u64);

    assert_eq!(bodies[1]["permissions"]["can_send_messages"], true);
    assert!(
        bodies[1].get("until_date").is_none(),
        "unmute must not carry until_date"
    );

    assert_eq!(bodies[2]["user_id"], 7);
    assert_eq!(bodies[2]["revoke_messages"], false);

    assert_eq!(bodies[3]["user_id"], 7);
    assert_eq!(bodies[3]["only_if_banned"], true);

    assert_eq!(bodies[4]["message_id"], 42);

    assert_eq!(bodies[5]["permissions"]["can_send_messages"], false);

    assert_eq!(bodies[6]["custom_title"], "值班");

    assert_eq!(bodies[7]["chat_id"], -1001);
    assert_eq!(bodies[7]["user_id"], 7);

    assert_eq!(bodies[8]["chat_id"], -1001);
    assert_eq!(bodies[8]["user_id"], 7);

    let error = client
        .set_chat_administrator_custom_title("-1001", 7, "12345678901234567")
        .await
        .expect_err("17 字符头衔必须被本地拒绝");
    assert!(matches!(
        error,
        hbot_adapters::AdapterError::Protocol { .. }
    ));
}

#[tokio::test]
async fn webhook_sends_attachment_as_base64_without_dropping_signature() {
    let (callback_addr, captured) = callback_server();
    let config = WebhookConfig::new(0, "secret", format!("http://{callback_addr}/callback"));
    let (client, _events) = WebhookClient::start(config).await.expect("start webhook");
    let path = std::env::temp_dir().join(format!(
        "hbot-webhook-{}-{}.txt",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"webhook-file-bytes").expect("write file");

    client
        .send_attachment(WebhookAttachment {
            id: "out-file",
            conversation_external_id: "room-1",
            kind: ConversationKind::Group,
            attachment: AttachmentKind::File,
            path: path.to_str().expect("path"),
            text: "文件说明",
            reply_to: Some("evt-1"),
        })
        .await
        .expect("webhook 附件发送应成功");
    let request = wait_for_capture(&captured, Duration::from_secs(5));
    let body = serde_json::from_str::<serde_json::Value>(&request.body).expect("webhook JSON");
    assert_eq!(body["attachment"]["kind"], "file");
    assert_eq!(
        body["attachment"]["name"],
        path.file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(body["text"], "文件说明");
    assert_eq!(body["replyTo"], "evt-1");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(body["attachment"]["base64"].as_str().expect("base64"))
        .expect("base64 decode");
    assert_eq!(decoded, b"webhook-file-bytes");
    let timestamp = request
        .headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("x-hbot-timestamp:")
                .map(|value| value.trim().to_owned())
        })
        .expect("附件也要带时间戳");
    let signature = request
        .headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("x-hbot-signature:")
                .map(|value| value.trim().to_owned())
        })
        .expect("附件也要带签名");
    let expected = hmac_sha256_hex(
        b"secret",
        format!("{timestamp}.{}", request.body).as_bytes(),
    );
    assert_eq!(signature, expected);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn telegram_uploads_an_image_as_multipart_without_losing_the_caption() {
    let (api_addr, sent) = telegram_server();
    let mut config = TelegramConfig::new("123:abc");
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = TelegramClient::start(config).await.expect("start telegram");

    let path = std::env::temp_dir().join(format!(
        "hbot-tg-{}-{}.png",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"\x89PNG\r\n\x1a\nhbot-image").expect("write temp image");

    client
        .send_attachment(
            "-1001",
            AttachmentKind::Image,
            path.to_str().expect("临时路径是 UTF-8"),
            "图片说明",
            Some("42"),
        )
        .await
        .expect("Telegram 图片上传应成功");
    let bodies = sent.lock().expect("telegram capture").clone();
    let body = bodies
        .iter()
        .find(|body| body.contains("name=\"photo\""))
        .expect("必须发 sendPhoto");
    assert!(body.contains("name=\"caption\""));
    assert!(body.contains("图片说明"));
    assert!(body.contains("name=\"reply_to_message_id\""));
    assert!(body.contains("42"));
    assert!(body.contains("hbot-image"), "文件字节必须进 multipart");
    let _ = std::fs::remove_file(path);

    let missing = std::env::temp_dir().join("hbot-tg-does-not-exist.png");
    let error = client
        .send_attachment(
            "-1001",
            AttachmentKind::Image,
            missing.to_str().expect("路径"),
            "",
            None,
        )
        .await
        .expect_err("缺文件必须报错而不是发空正文");
    assert!(
        error.to_string().contains("不可读"),
        "缺文件错误要说清原因：{error}"
    );
}

#[tokio::test]
async fn feishu_answers_url_verification_and_rejects_bad_signature() {
    const VERIFICATION_TOKEN: &str = "verification-token";
    let config = FeishuConfig::new("cli_test", "secret", VERIFICATION_TOKEN, 0);
    let (client, _events) = FeishuClient::start(config).await.expect("start feishu");
    let addr = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        client.local_addr().port(),
    );

    let body =
        r#"{"type":"url_verification","token":"verification-token","challenge":"challenge-123"}"#;
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let nonce = "nonce-1";
    let signature = sha256_hex(format!("{timestamp}{nonce}{VERIFICATION_TOKEN}{body}").as_bytes());
    let path = "/feishu/events".to_owned();
    let headers = vec![
        ("X-Lark-Request-Timestamp".to_owned(), timestamp),
        ("X-Lark-Request-Nonce".to_owned(), nonce.to_owned()),
        ("X-Lark-Signature".to_owned(), signature),
    ];
    let response = tokio::task::spawn_blocking(move || post_raw(addr, &path, &headers, body))
        .await
        .expect("blocking task");
    assert!(response.contains("200"), "challenge 必须 200：{response}");
    assert!(
        response.contains("challenge-123"),
        "必须原样回 challenge：{response}"
    );

    let body = r#"{"type":"url_verification","token":"verification-token","challenge":"bad"}"#;
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let headers = vec![
        ("X-Lark-Request-Timestamp".to_owned(), timestamp),
        ("X-Lark-Request-Nonce".to_owned(), "n".to_owned()),
        ("X-Lark-Signature".to_owned(), "deadbeef".to_owned()),
    ];
    let path = "/feishu/events".to_owned();
    let response = tokio::task::spawn_blocking(move || post_raw(addr, &path, &headers, body))
        .await
        .expect("blocking task");
    assert!(response.contains("401"), "坏签名必须 401：{response}");
}

fn feishu_encrypted_body(encrypt_key: &str, plaintext: &str) -> String {
    let key = sha256_key(encrypt_key);
    let cipher = aes256_cbc_encrypt(&key, plaintext.as_bytes()).expect("encrypt feishu payload");
    let mut bytes = key[..16].to_vec();
    bytes.extend_from_slice(&cipher);
    format!(
        r#"{{"encrypt":"{}"}}"#,
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

#[tokio::test]
async fn feishu_callbacks_deliver_group_events_to_the_event_stream() {
    const VERIFICATION_TOKEN: &str = "verification-token";
    let config = FeishuConfig::new("cli_test", "secret", VERIFICATION_TOKEN, 0);
    let (client, mut events) = FeishuClient::start(config).await.expect("start feishu");
    let addr = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        client.local_addr().port(),
    );

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "evt-join-http",
            "event_type": "im.chat.member.user.added_v1",
            "create_time": "1700000000000",
            "token": VERIFICATION_TOKEN,
        },
        "event": {
            "chat_id": "oc-http-1",
            "operator_id": {"open_id": "ou-op"},
            "users": [
                {"user_id": {"open_id": "ou-a"}},
                {"user_id": {"open_id": "ou-b"}}
            ]
        }
    })
    .to_string();
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let nonce = "nonce-group";
    let signature = sha256_hex(format!("{timestamp}{nonce}{VERIFICATION_TOKEN}{body}").as_bytes());
    let headers = vec![
        ("X-Lark-Request-Timestamp".to_owned(), timestamp),
        ("X-Lark-Request-Nonce".to_owned(), nonce.to_owned()),
        ("X-Lark-Signature".to_owned(), signature),
    ];
    let path = "/feishu/events".to_owned();
    let response = tokio::task::spawn_blocking(move || post_raw(addr, &path, &headers, &body))
        .await
        .expect("blocking task");
    assert!(response.contains("200"), "群事件必须 200：{response}");

    for expected in ["ou-a", "ou-b"] {
        let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .expect("收到群事件前超时")
            .expect("飞书通道未关闭");
        assert_eq!(event.event_type.as_deref(), Some("member_joined"));
        assert_eq!(event.conversation_external_id, "oc-http-1");
        assert_eq!(event.sender_id, expected);
        assert_eq!(event.reply_to, None);
    }
}

#[tokio::test]
async fn feishu_acknowledges_events_it_does_not_handle() {
    const VERIFICATION_TOKEN: &str = "verification-token";
    let config = FeishuConfig::new("cli_test", "secret", VERIFICATION_TOKEN, 0);
    let (client, mut events) = FeishuClient::start(config).await.expect("start feishu");
    let addr = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        client.local_addr().port(),
    );

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "evt-bot-added",
            "event_type": "im.chat.member.bot.added_v1",
            "create_time": "1700000000000",
            "token": VERIFICATION_TOKEN,
        },
        "event": {"chat_id": "oc-http-2"}
    })
    .to_string();
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let nonce = "nonce-ignored";
    let signature = sha256_hex(format!("{timestamp}{nonce}{VERIFICATION_TOKEN}{body}").as_bytes());
    let headers = vec![
        ("X-Lark-Request-Timestamp".to_owned(), timestamp),
        ("X-Lark-Request-Nonce".to_owned(), nonce.to_owned()),
        ("X-Lark-Signature".to_owned(), signature),
    ];
    let path = "/feishu/events".to_owned();
    let response = tokio::task::spawn_blocking(move || post_raw(addr, &path, &headers, &body))
        .await
        .expect("blocking task");
    assert!(
        response.contains("200"),
        "不处理的事件也要 200，避免飞书重投：{response}"
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(events.try_recv().is_err(), "不处理的事件不能进事件流");
}

#[tokio::test]
async fn feishu_decrypts_encrypted_callbacks_and_rejects_garbage_ciphertext() {
    const ENCRYPT_KEY: &str = "feishu-encrypt-key";
    const VERIFICATION_TOKEN: &str = "verification-token";
    let mut config = FeishuConfig::new("cli_test", "secret", VERIFICATION_TOKEN, 0);
    config.encrypt_key = Some(ENCRYPT_KEY.to_owned());
    let (client, mut events) = FeishuClient::start(config)
        .await
        .expect("start encrypted feishu");
    let addr = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        client.local_addr().port(),
    );

    let plaintext = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "evt-encrypted-1",
            "event_type": "im.message.receive_v1",
            "token": VERIFICATION_TOKEN,
        },
        "event": {
            "type": "im.message.receive_v1",
            "message": {
                "message_id": "om-encrypted-1",
                "chat_id": "oc-1",
                "chat_type": "p2p",
                "content": "{\"text\":\"加密消息\"}",
            },
            "sender": {"sender_id": {"open_id": "ou-1"}},
        },
    })
    .to_string();
    let body = feishu_encrypted_body(ENCRYPT_KEY, &plaintext);
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let nonce = "nonce-encrypted";
    // 加密回调的签名密钥是 Encrypt Key，不是 Verification Token。
    let signature = sha256_hex(format!("{timestamp}{nonce}{ENCRYPT_KEY}{body}").as_bytes());
    let headers = vec![
        ("X-Lark-Request-Timestamp".to_owned(), timestamp),
        ("X-Lark-Request-Nonce".to_owned(), nonce.to_owned()),
        ("X-Lark-Signature".to_owned(), signature),
    ];
    let path = "/feishu/events".to_owned();
    let response = tokio::task::spawn_blocking(move || post_raw(addr, &path, &headers, &body))
        .await
        .expect("blocking task");
    assert!(response.contains("200"), "加密事件必须 200：{response}");

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到解密事件前超时")
        .expect("飞书通道未关闭");
    assert_eq!(event.text, "加密消息");
    assert_eq!(event.conversation_external_id, "oc-1");
    assert_eq!(event.sender_id, "ou-1");

    let bad = r#"{"encrypt":"not-base64"}"#;
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let signature = sha256_hex(format!("{timestamp}n{ENCRYPT_KEY}{bad}").as_bytes());
    let headers = vec![
        ("X-Lark-Request-Timestamp".to_owned(), timestamp),
        ("X-Lark-Request-Nonce".to_owned(), "n".to_owned()),
        ("X-Lark-Signature".to_owned(), signature),
    ];
    let path = "/feishu/events".to_owned();
    let response = tokio::task::spawn_blocking(move || post_raw(addr, &path, &headers, bad))
        .await
        .expect("blocking task");
    assert!(response.contains("400"), "坏密文必须 400：{response}");
}

#[tokio::test]
async fn dingtalk_stream_opens_a_socket_and_acks_a_callback() {
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::Message;

    let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind dingtalk ws");
    let ws_addr = ws_listener.local_addr().expect("ws addr");
    let ack = Arc::new(Mutex::new(None::<serde_json::Value>));
    let seen = Arc::clone(&ack);
    let server = tokio::spawn(async move {
        let Ok((stream, _)) = ws_listener.accept().await else {
            return;
        };
        let Ok(mut socket) = accept_async(stream).await else {
            return;
        };
        let frame = serde_json::json!({
            "type": "CALLBACK",
            "headers": {"topic": "/v1.0/im/bot/messages/get", "messageId": "mid-1"},
            "data": serde_json::json!({
                "msgtype": "text",
                "text": {"content": "钉钉在吗"},
                "conversationId": "cid-1",
                "conversationType": "2",
                "senderStaffId": "staff-1",
                "msgId": "dm-1",
            }).to_string(),
        });
        let _ = socket.send(Message::Text(frame.to_string())).await;
        if let Ok(Some(Ok(Message::Text(text)))) =
            tokio::time::timeout(Duration::from_secs(3), socket.next()).await
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
        {
            *seen.lock().expect("ack lock") = Some(value);
        }
    });

    let http_listener = TcpListener::bind("127.0.0.1:0").expect("bind dingtalk open api");
    let http_addr = http_listener.local_addr().expect("open api addr");
    let response = serde_json::json!({
        "endpoint": format!("ws://{ws_addr}"),
        "ticket": "ticket-1",
    })
    .to_string();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = http_listener.accept() {
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });

    let mut config = DingTalkConfig::new("ding-id", "ding-secret");
    config.api_base = format!("http://{http_addr}");
    let (client, mut events) = DingTalkClient::start(config).await.expect("start dingtalk");

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到钉钉事件前超时")
        .expect("钉钉通道未关闭");
    assert_eq!(event.text, "钉钉在吗");
    assert_eq!(event.sender_id, "staff-1");
    assert_eq!(event.conversation_external_id, "cid-1");
    assert_eq!(event.kind, ConversationKind::Group);
    assert_eq!(event.external_id, "dm-1");

    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .expect("等待钉钉假服务端收 ACK 超时")
        .expect("钉钉假服务端任务失败");
    let ack = ack.lock().expect("ack lock").clone().expect("钉钉 ACK 帧");
    assert_eq!(ack["code"], 200);
    assert_eq!(ack["headers"]["messageId"], "mid-1");
    drop(client);
}

#[tokio::test]
async fn feishu_group_actions_kick_recall_admin_and_moderation() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path.contains("/tenant_access_token/internal") {
            r#"{"code":0,"tenant_access_token":"tok","expire":7200}"#.to_owned()
        } else {
            r#"{"code":0,"data":{}}"#.to_owned()
        }
    });
    let mut config = FeishuConfig::new("cli_test", "secret", "verification-token", 0);
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = FeishuClient::start(config).await.expect("start feishu");

    client
        .kick_member("oc_chat", "ou_user")
        .await
        .expect("kick");
    client.recall_message("om_msg").await.expect("recall");
    client
        .set_admin("oc_chat", "ou_user", true)
        .await
        .expect("add admin");
    client
        .set_admin("oc_chat", "ou_user", false)
        .await
        .expect("remove admin");
    client
        .set_whole_ban("oc_chat", true)
        .await
        .expect("whole ban");
    client.set_whole_ban("oc_chat", false).await.expect("unban");

    let requests = captured.lock().expect("feishu capture").clone();
    let find = |method: &str, path: &str| {
        requests
            .iter()
            .find(|request| {
                request
                    .headers
                    .lines()
                    .next()
                    .is_some_and(|line| line == format!("{method} {path} HTTP/1.1"))
            })
            .unwrap_or_else(|| panic!("缺少 {method} {path}"))
    };

    let kick = find(
        "DELETE",
        "/open-apis/im/v1/chats/oc_chat/members?member_id_type=open_id",
    );
    let body: serde_json::Value = serde_json::from_str(&kick.body).expect("kick JSON");
    assert_eq!(body["id_list"], serde_json::json!(["ou_user"]));

    find("DELETE", "/open-apis/im/v1/messages/om_msg");

    let add = find(
        "POST",
        "/open-apis/im/v1/chats/oc_chat/managers/add_managers?member_id_type=open_id",
    );
    let body: serde_json::Value = serde_json::from_str(&add.body).expect("add manager JSON");
    assert_eq!(body["manager_ids"], serde_json::json!(["ou_user"]));

    find(
        "POST",
        "/open-apis/im/v1/chats/oc_chat/managers/delete_managers?member_id_type=open_id",
    );

    let ban = find(
        "PUT",
        "/open-apis/im/v1/chats/oc_chat/moderation?user_id_type=open_id",
    );
    let requests: Vec<_> = requests
        .iter()
        .filter(|request| {
            request
                .headers
                .lines()
                .next()
                .is_some_and(|line| {
                    line == "PUT /open-apis/im/v1/chats/oc_chat/moderation?user_id_type=open_id HTTP/1.1"
                })
        })
        .collect();
    assert_eq!(requests.len(), 2, "必须分别写入禁言和恢复");
    let first: serde_json::Value = serde_json::from_str(&ban.body).expect("ban JSON");
    assert_eq!(first["moderation_setting"], "only_owner");
    let last: serde_json::Value = serde_json::from_str(&requests[1].body).expect("unban JSON");
    assert_eq!(last["moderation_setting"], "all_members");
}

#[tokio::test]
async fn feishu_member_list_pages_and_filters_roles_to_unknown() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path.contains("/tenant_access_token/internal") {
            r#"{"code":0,"tenant_access_token":"tok","expire":7200}"#.to_owned()
        } else if path.contains("/members?") {
            r#"{"code":0,"data":{"items":[{"member_id":"ou_1","name":"成员一"},{"member_id":"ou_2","name":""}],"page_token":"page-2","has_more":true}}"#.to_owned()
        } else {
            r#"{"code":0,"data":{}}"#.to_owned()
        }
    });
    let mut config = FeishuConfig::new("cli_test", "secret", "verification-token", 0);
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = FeishuClient::start(config).await.expect("start feishu");

    let page = client
        .list_members("oc_chat", None, 20)
        .await
        .expect("member list");
    assert_eq!(page.members.len(), 2);
    assert_eq!(page.members[0].user, "ou_1");
    assert_eq!(page.members[0].username, "成员一");
    assert_eq!(page.members[0].role, hbot_core::GroupMemberRole::Unknown);
    assert_eq!(page.members[1].username, "ou_2", "空名字退回 member_id");
    assert_eq!(page.next_cursor, "page-2");

    client
        .list_members("oc_chat", Some("page-2"), 5)
        .await
        .expect("cursored member list");
    let requests = captured.lock().expect("feishu capture").clone();
    let paths: Vec<&str> = requests
        .iter()
        .filter_map(|request| request.headers.lines().next())
        .filter(|line| line.contains("/members?"))
        .collect();
    assert_eq!(
        paths,
        vec![
            "GET /open-apis/im/v1/chats/oc_chat/members?member_id_type=open_id&page_size=20 HTTP/1.1",
            "GET /open-apis/im/v1/chats/oc_chat/members?member_id_type=open_id&page_size=5&page_token=page-2 HTTP/1.1",
        ]
    );
}

#[tokio::test]
async fn feishu_uploads_an_image_key_then_sends_an_image_message() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path.contains("/tenant_access_token/internal") {
            r#"{"code":0,"tenant_access_token":"tok","expire":7200}"#.to_owned()
        } else if path.contains("/open-apis/im/v1/images") {
            r#"{"code":0,"data":{"image_key":"img-key"}}"#.to_owned()
        } else {
            r#"{"code":0}"#.to_owned()
        }
    });
    let mut config = FeishuConfig::new("cli_test", "secret", "verification-token", 0);
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = FeishuClient::start(config).await.expect("start feishu");
    let path = std::env::temp_dir().join(format!(
        "hbot-feishu-{}-{}.png",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"feishu-image-bytes").expect("write image");

    client
        .send_attachment(
            "oc-1",
            ConversationKind::Group,
            AttachmentKind::Image,
            path.to_str().expect("path"),
            None,
        )
        .await
        .expect("飞书图片发送应成功");
    let requests = captured.lock().expect("feishu capture").clone();
    let upload = requests
        .iter()
        .find(|request| request.headers.contains("/open-apis/im/v1/images"))
        .expect("必须先上传图片");
    assert!(upload.body.contains("name=\"image_type\""));
    assert!(upload.body.contains("message"));
    assert!(upload.body.contains("feishu-image-bytes"));
    let send = requests
        .iter()
        .find(|request| request.headers.contains("/open-apis/im/v1/messages"))
        .expect("上传后必须发消息");
    let body = serde_json::from_str::<serde_json::Value>(&send.body).expect("send JSON");
    assert_eq!(body["msg_type"], "image");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body["content"].as_str().expect("content"))
            .expect("content JSON")["image_key"],
        "img-key"
    );
    assert_eq!(body["receive_id"], "oc-1");
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn wecom_uploads_media_then_sends_an_image_message() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path.contains("/cgi-bin/gettoken") {
            r#"{"errcode":0,"access_token":"tok","expires_in":7200}"#.to_owned()
        } else if path.contains("/cgi-bin/media/upload") {
            r#"{"errcode":0,"media_id":"media-1"}"#.to_owned()
        } else {
            r#"{"errcode":0}"#.to_owned()
        }
    });
    let mut config = WecomConfig::new(
        "ww-corp",
        1000002,
        "secret",
        "callback-token",
        "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFA",
        0,
    );
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = WecomClient::start(config).await.expect("start wecom");
    let path = std::env::temp_dir().join(format!(
        "hbot-wecom-{}-{}.png",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"wecom-image-bytes").expect("write image");

    client
        .send_attachment(
            "user-1",
            ConversationKind::Private,
            AttachmentKind::Image,
            path.to_str().expect("path"),
        )
        .await
        .expect("企业微信图片发送应成功");
    let requests = captured.lock().expect("wecom capture").clone();
    let upload = requests
        .iter()
        .find(|request| request.headers.contains("/cgi-bin/media/upload"))
        .expect("必须先上传媒体");
    assert!(upload.headers.to_ascii_lowercase().contains("type=image"));
    assert!(upload.body.contains("name=\"media\""));
    assert!(upload.body.contains("wecom-image-bytes"));
    let send = requests
        .iter()
        .find(|request| request.headers.contains("/cgi-bin/message/send"))
        .expect("上传后必须发消息");
    let body = serde_json::from_str::<serde_json::Value>(&send.body).expect("send JSON");
    assert_eq!(body["msgtype"], "image");
    assert_eq!(body["image"]["media_id"], "media-1");
    assert_eq!(body["touser"], "user-1");
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn wecom_removes_a_chat_member_via_appchat_update() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path.contains("/cgi-bin/gettoken") {
            r#"{"errcode":0,"access_token":"tok","expires_in":7200}"#.to_owned()
        } else {
            r#"{"errcode":0}"#.to_owned()
        }
    });
    let mut config = WecomConfig::new(
        "ww-corp",
        1000002,
        "secret",
        "callback-token",
        "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFA",
        0,
    );
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = WecomClient::start(config).await.expect("start wecom");

    client
        .remove_chat_member("chat-1", "user-1")
        .await
        .expect("appchat/update 踢人应成功");

    let requests = captured.lock().expect("wecom capture").clone();
    let update = requests
        .iter()
        .find(|request| request.headers.contains("/cgi-bin/appchat/update"))
        .expect("必须调用 appchat/update");
    let body: serde_json::Value = serde_json::from_str(&update.body).expect("update JSON");
    assert_eq!(body["chatid"], "chat-1");
    assert_eq!(body["del_user_list"], serde_json::json!(["user-1"]));
    assert!(body.get("add_user_list").is_none(), "踢人不能顺手加人");
}

#[tokio::test]
async fn wecom_member_list_reads_appchat_and_marks_the_owner() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path.contains("/cgi-bin/gettoken") {
            r#"{"errcode":0,"access_token":"tok","expires_in":7200}"#.to_owned()
        } else if path.contains("/cgi-bin/appchat/get") {
            r#"{"errcode":0,"chat_info":{"chatid":"chat-1","name":"值班群","owner":"owner-1","userlist":["owner-1","user-2"]}}"#.to_owned()
        } else {
            r#"{"errcode":0}"#.to_owned()
        }
    });
    let mut config = WecomConfig::new(
        "ww-corp",
        1000002,
        "secret",
        "callback-token",
        "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFA",
        0,
    );
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = WecomClient::start(config).await.expect("start wecom");

    let members = client
        .list_chat_members("chat-1")
        .await
        .expect("appchat/get 应成功");
    assert_eq!(members.len(), 2, "群主不能重复出现");
    assert_eq!(members[0].user, "owner-1");
    assert_eq!(members[0].role, hbot_core::GroupMemberRole::Owner);
    assert_eq!(members[1].user, "user-2");
    assert_eq!(members[1].role, hbot_core::GroupMemberRole::Member);

    let requests = captured.lock().expect("wecom capture").clone();
    let get = requests
        .iter()
        .find(|request| request.headers.contains("/cgi-bin/appchat/get"))
        .expect("必须调用 appchat/get");
    assert!(
        get.headers.contains("chatid=chat-1"),
        "必须把 chatid 放进 query：{}",
        get.headers.lines().next().unwrap_or_default()
    );
}

#[tokio::test]
async fn dingtalk_single_chat_uses_sender_staff_id_and_session_webhook_reply() {
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::Message;

    let http_listener = TcpListener::bind("127.0.0.1:0").expect("bind dingtalk open api");
    let http_addr = http_listener.local_addr().expect("open api addr");
    let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind dingtalk ws");
    let ws_addr = ws_listener.local_addr().expect("ws addr");
    let frame_webhook = format!("http://{http_addr}/robot/sendBySession?session=secret");
    let server = tokio::spawn(async move {
        let Ok((stream, _)) = ws_listener.accept().await else {
            return;
        };
        let Ok(mut socket) = accept_async(stream).await else {
            return;
        };
        let frame = serde_json::json!({
            "type": "CALLBACK",
            "headers": {"topic": "/v1.0/im/bot/messages/get", "messageId": "mid-dm"},
            "data": serde_json::json!({
                "msgtype": "text",
                "text": {"content": "单聊在吗"},
                "conversationId": "cid-dm-1",
                "conversationType": "1",
                "senderStaffId": "staff-1",
                "msgId": "dm-1",
                "sessionWebhook": frame_webhook,
                "sessionWebhookExpiredTime": hbot_adapters::platforms::common::now_millis() + 3_600_000,
            }).to_string(),
        });
        let _ = socket.send(Message::Text(frame.to_string())).await;
        if let Ok(Some(Ok(Message::Text(_)))) =
            tokio::time::timeout(Duration::from_secs(3), socket.next()).await
        {}
        tokio::time::sleep(Duration::from_secs(2)).await;
    });

    let requests = Arc::new(Mutex::new(Vec::<(String, serde_json::Value)>::new()));
    let capture = Arc::clone(&requests);
    let endpoint = format!("ws://{ws_addr}");
    let _server_thread = std::thread::spawn(move || {
        for stream in http_listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let mut raw = Vec::new();
            let mut buffer = [0u8; 4096];
            let mut header_end = None;
            let mut length = 0usize;
            while header_end.is_none() || raw.len() < header_end.unwrap() + length {
                let Ok(read) = stream.read(&mut buffer) else {
                    break;
                };
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&buffer[..read]);
                if header_end.is_none()
                    && let Some(end) = raw.windows(4).position(|window| window == b"\r\n\r\n")
                {
                    let head = end + 4;
                    header_end = Some(head);
                    let headers = String::from_utf8_lossy(&raw[..head]).to_ascii_lowercase();
                    length = headers
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")
                                .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                }
            }
            let header_end = header_end.unwrap_or(raw.len());
            let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
            let path = head
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            let body = String::from_utf8_lossy(&raw[header_end..]).to_string();
            let payload = if path.contains("/gateway/connections/open") {
                serde_json::json!({"endpoint": endpoint, "ticket": "ticket-dm"}).to_string()
            } else if path.contains("/oauth2/accessToken") {
                serde_json::json!({"accessToken": "tok-dm", "expireIn": 7200}).to_string()
            } else if path.contains("/media/upload") {
                serde_json::json!({"errcode": 0, "media_id": "media-dm"}).to_string()
            } else {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) {
                    capture
                        .lock()
                        .expect("dingtalk requests")
                        .push((path.clone(), value));
                }
                serde_json::json!({"processQueryKey": "pq", "errcode": 0}).to_string()
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });

    let mut config = DingTalkConfig::new("ding-id", "ding-secret");
    config.api_base = format!("http://{http_addr}");
    config.media_base = format!("http://{http_addr}");
    let (client, mut events) = DingTalkClient::start(config)
        .await
        .expect("start dingtalk single chat");

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到钉钉单聊事件前超时")
        .expect("钉钉通道未关闭");
    assert_eq!(event.kind, ConversationKind::Private);
    assert_eq!(
        event.sender_id, "staff-1",
        "钉钉单聊必须落 senderStaffId，不能拿会话 ID 冒充"
    );

    client
        .send_message("cid-dm-1", ConversationKind::Private, "主动", None, None)
        .await
        .expect("单聊主动发送应成功");
    let captured = requests.lock().expect("dingtalk requests").clone();
    let (_path, body) = captured
        .iter()
        .find(|(path, _)| path.contains("/oToMessages/batchSend"))
        .expect("必须走 batchSend");
    assert_eq!(body["userIds"][0], "staff-1");
    assert_ne!(body["userIds"][0], "cid-dm-1", "不能拿会话 ID 冒充 userId");
    assert_eq!(body["msgKey"], "sampleText");

    client
        .send_message(
            "cid-dm-1",
            ConversationKind::Private,
            "回复",
            None,
            Some("dm-1"),
        )
        .await
        .expect("sessionWebhook 被动回复应成功");
    let captured = requests.lock().expect("dingtalk requests").clone();
    let (path, body) = captured
        .iter()
        .find(|(path, _)| path.contains("/robot/sendBySession"))
        .expect("必须走 sessionWebhook");
    assert!(path.contains("session=secret"));
    assert_eq!(body["msgtype"], "text");
    assert_eq!(body["text"]["content"], "回复");

    let image = std::env::temp_dir().join(format!(
        "hbot-dingtalk-{}-{}.png",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&image, b"dingtalk-image").expect("write image");
    client
        .send_attachment(
            "cid-dm-1",
            ConversationKind::Private,
            AttachmentKind::Image,
            image.to_str().expect("path"),
            None,
        )
        .await
        .expect("钉钉图片发送应成功");
    let captured = requests.lock().expect("dingtalk requests").clone();
    let (_, body) = captured
        .iter()
        .rfind(|(path, _)| path.contains("/oToMessages/batchSend"))
        .expect("图片必须走 batchSend");
    assert_eq!(body["msgKey"], "sampleImageMsg");
    assert!(
        body["msgParam"]
            .as_str()
            .unwrap_or_default()
            .contains("media-dm"),
        "图片参数必须带上传得到的 media_id：{}",
        body["msgParam"]
    );
    let _ = std::fs::remove_file(image);

    drop(client);
    let _ = server.await;
}

#[tokio::test]
async fn discord_gateway_identifies_and_receives_a_message() {
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::Message;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind discord gateway");
    let addr = listener.local_addr().expect("gateway addr");
    let identify = Arc::new(Mutex::new(None::<serde_json::Value>));
    let seen = Arc::clone(&identify);

    tokio::spawn(async move {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let Ok(mut socket) = accept_async(stream).await else {
            return;
        };
        let _ = socket
            .send(Message::Text(
                r#"{"op":10,"d":{"heartbeat_interval":45000}}"#.into(),
            ))
            .await;
        if let Some(Ok(Message::Text(frame))) = socket.next().await
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&frame)
        {
            *seen.lock().expect("identify lock") = Some(value);
        }
        let _ = socket
            .send(Message::Text(
                r#"{"op":0,"t":"MESSAGE_CREATE","s":1,"d":{"id":"m-1","channel_id":"chan-1","guild_id":"guild-1","content":"hi","author":{"id":"user-1","bot":false},"message_reference":{"message_id":"old-1"}}}"#.into(),
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
    });

    let mut config = DiscordConfig::new("bot-token", "app-id");
    config.gateway_url = Some(format!("ws://{addr}"));
    let (client, mut events) = DiscordClient::start(config).await.expect("start discord");

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到 Discord 事件前超时")
        .expect("Discord 通道未关闭");
    assert_eq!(event.text, "hi");
    assert_eq!(event.sender_id, "user-1");
    assert_eq!(event.conversation_external_id, "chan-1");
    assert_eq!(event.kind, ConversationKind::Group);
    assert_eq!(event.reply_to.as_deref(), Some("old-1"));

    let frame = identify
        .lock()
        .expect("identify lock")
        .clone()
        .expect("Identify 帧");
    assert_eq!(frame["op"], 2);
    assert_eq!(frame["d"]["token"], "bot-token");
    assert_eq!(frame["d"]["intents"], 1 | 2 | 512 | 4096 | 32768);
    drop(client);
}

#[tokio::test]
async fn discord_gateway_member_event_uses_the_guild_create_channel_cache() {
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::Message;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind discord gateway");
    let addr = listener.local_addr().expect("gateway addr");

    tokio::spawn(async move {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let Ok(mut socket) = accept_async(stream).await else {
            return;
        };
        let _ = socket
            .send(Message::Text(
                r#"{"op":10,"d":{"heartbeat_interval":45000}}"#.into(),
            ))
            .await;
        let _ = socket.next().await;
        let _ = socket
            .send(Message::Text(
                r#"{"op":0,"t":"GUILD_CREATE","s":1,"d":{"id":"guild-1","system_channel_id":"chan-system","channels":[]}}"#.into(),
            ))
            .await;
        let _ = socket
            .send(Message::Text(
                r#"{"op":0,"t":"GUILD_MEMBER_ADD","s":2,"d":{"guild_id":"guild-1","joined_at":"2026-12-04T08:00:00.000000+00:00","user":{"id":"user-9","username":"new"}}}"#.into(),
            ))
            .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
    });

    let mut config = DiscordConfig::new("bot-token", "app-id");
    config.gateway_url = Some(format!("ws://{addr}"));
    let (client, mut events) = DiscordClient::start(config).await.expect("start discord");

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到 Discord 成员事件前超时")
        .expect("Discord 通道未关闭");
    assert_eq!(event.event_type.as_deref(), Some("member_joined"));
    assert_eq!(event.conversation_external_id, "chan-system");
    assert_eq!(event.target_id.as_deref(), Some("user-9"));
    assert_eq!(event.reply_to, None);
    drop(client);
}

#[tokio::test]
async fn discord_uploads_a_file_with_payload_json_and_message_reference() {
    use tokio_tungstenite::accept_async;
    use tokio_tungstenite::tungstenite::Message;

    let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind discord gateway");
    let ws_addr = ws_listener.local_addr().expect("gateway addr");
    tokio::spawn(async move {
        let Ok((stream, _)) = ws_listener.accept().await else {
            return;
        };
        let Ok(mut socket) = accept_async(stream).await else {
            return;
        };
        let _ = socket
            .send(Message::Text(
                r#"{"op":10,"d":{"heartbeat_interval":45000}}"#.into(),
            ))
            .await;
        let _ = socket.next().await;
        tokio::time::sleep(Duration::from_secs(1)).await;
    });

    let gateway = format!("ws://{ws_addr}");
    let (api_addr, captured) = api_server(move |path, _body| {
        if path.contains("/gateway/bot") {
            serde_json::json!({"url": gateway}).to_string()
        } else {
            r#"{"id":"m-2"}"#.to_owned()
        }
    });
    let mut config = DiscordConfig::new("bot-token", "app-id");
    config.api_base = format!("http://{api_addr}");
    let (client, _events) = DiscordClient::start(config).await.expect("start discord");
    let path = std::env::temp_dir().join(format!(
        "hbot-discord-{}-{}.txt",
        std::process::id(),
        hbot_adapters::platforms::common::now_millis()
    ));
    std::fs::write(&path, b"discord-file-bytes").expect("write file");

    client
        .send_attachment(
            "chan-1",
            AttachmentKind::File,
            path.to_str().expect("path"),
            "文件说明",
            Some("m-1"),
        )
        .await
        .expect("Discord 文件上传应成功");
    let requests = captured.lock().expect("discord capture").clone();
    let send = requests
        .iter()
        .find(|request| request.headers.contains("/channels/chan-1/messages"))
        .expect("必须发消息");
    assert!(send.headers.contains("Authorization: Bot bot-token"));
    assert!(send.body.contains("name=\"payload_json\""));
    assert!(send.body.contains("name=\"files[0]\""));
    assert!(send.body.contains("discord-file-bytes"));
    assert!(send.body.contains("message_reference"));
    assert!(send.body.contains("文件说明"));
    assert!(send.body.contains("discord-file-bytes"));
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn discord_member_event_conversation_resolves_to_the_guild_system_channel() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path == "/guilds/guild-1" {
            r#"{"id":"guild-1","system_channel_id":"chan-system","channels":[]}"#.to_owned()
        } else if path == "/channels/chan-system/messages" {
            r#"{"id":"m-welcome"}"#.to_owned()
        } else {
            "{}".to_owned()
        }
    });
    let mut config = DiscordConfig::new("bot-token", "app-id");
    config.api_base = format!("http://{api_addr}");
    config.gateway_url = Some("ws://127.0.0.1:9".to_owned());
    let (client, _events) = DiscordClient::start(config).await.expect("start discord");

    client
        .send_message("guild:guild-1", "欢迎新成员", None)
        .await
        .expect("成员事件的合成会话必须能解析到系统频道");

    let requests = captured.lock().expect("discord capture").clone();
    assert!(
        requests
            .iter()
            .any(|request| request.headers.contains("GET /guilds/guild-1 HTTP/1.1")),
        "必须先解析 guild 的系统频道"
    );
    let send = requests
        .iter()
        .find(|request| request.headers.contains("/channels/chan-system/messages"))
        .expect("必须发到系统频道");
    let body: serde_json::Value = serde_json::from_str(&send.body).expect("send JSON");
    assert_eq!(body["content"], "欢迎新成员");
    assert!(
        body.get("message_reference").is_none(),
        "成员事件没有可回复的消息，不应带 message_reference"
    );
}

#[tokio::test]
async fn discord_group_actions_lookup_guild_then_timeout_kick_and_delete() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path == "/channels/chan-1" {
            r#"{"guild_id":"guild-1"}"#.to_owned()
        } else {
            "{}".to_owned()
        }
    });
    let mut config = DiscordConfig::new("bot-token", "app-id");
    config.api_base = format!("http://{api_addr}");
    // 不让 start 去解析真实网关；本用例只验证 REST 群管请求。
    config.gateway_url = Some("ws://127.0.0.1:9".to_owned());
    let (client, _events) = DiscordClient::start(config).await.expect("start discord");

    client
        .timeout_member("chan-1", "user-1", 60)
        .await
        .expect("mute");
    client
        .clear_timeout("chan-1", "user-1")
        .await
        .expect("unmute");
    client.kick_member("chan-1", "user-1").await.expect("kick");
    client
        .delete_message("chan-1", "msg-1")
        .await
        .expect("recall");
    client
        .modify_member_nick("chan-1", "user-1", "值班")
        .await
        .expect("set card");

    let requests = captured.lock().expect("discord capture").clone();
    let find = |method: &str, path: &str| {
        requests
            .iter()
            .find(|request| {
                request
                    .headers
                    .lines()
                    .next()
                    .is_some_and(|line| line == format!("{method} {path} HTTP/1.1"))
            })
            .unwrap_or_else(|| panic!("缺少 {method} {path}"))
    };

    find("GET", "/channels/chan-1");
    let mute = find("PATCH", "/guilds/guild-1/members/user-1");
    let mute_body: serde_json::Value = serde_json::from_str(&mute.body).expect("mute JSON");
    let until = mute_body["communication_disabled_until"]
        .as_str()
        .expect("mute 必须有 communication_disabled_until");
    assert!(
        until.ends_with("+00:00"),
        "mute 时间必须是 RFC3339：{until}"
    );
    assert!(until.contains('T'));

    let unmute_requests: Vec<_> = requests
        .iter()
        .filter(|request| {
            request.body.contains("communication_disabled_until")
                && request
                    .headers
                    .lines()
                    .next()
                    .is_some_and(|line| line == "PATCH /guilds/guild-1/members/user-1 HTTP/1.1")
        })
        .collect();
    assert_eq!(unmute_requests.len(), 2, "先 mute 再 unmute");
    let unmute_body: serde_json::Value =
        serde_json::from_str(&unmute_requests[1].body).expect("unmute JSON");
    assert!(unmute_body["communication_disabled_until"].is_null());

    find("DELETE", "/guilds/guild-1/members/user-1");
    find("DELETE", "/channels/chan-1/messages/msg-1");
    let nick = requests
        .iter()
        .find(|request| request.body.contains("\"nick\""))
        .expect("set_card 必须 PATCH nick");
    let nick_body: serde_json::Value = serde_json::from_str(&nick.body).expect("nick JSON");
    assert_eq!(nick_body["nick"], "值班");

    let error = client
        .timeout_member("chan-1", "user-1", MAX_DISCORD_MUTE_SECONDS + 1)
        .await
        .expect_err("超过 28 天的 timeout 必须被本地拒绝");
    assert!(matches!(
        error,
        hbot_adapters::AdapterError::Protocol { .. }
    ));

    let error = client
        .modify_member_nick("chan-1", "user-1", "123456789012345678901234567890123")
        .await
        .expect_err("超过 32 字符的昵称必须被本地拒绝");
    assert!(matches!(
        error,
        hbot_adapters::AdapterError::Protocol { .. }
    ));
}

#[tokio::test]
async fn discord_member_list_resolves_guild_and_pages_with_after() {
    let (api_addr, captured) = api_server(|path, _body| {
        if path == "/channels/chan-1" {
            r#"{"guild_id":"guild-1"}"#.to_owned()
        } else if path.starts_with("/guilds/guild-1/members?") {
            r#"[
                {"user":{"id":"100","username":"alice","global_name":"Alice","bot":false},"nick":"值班"},
                {"user":{"id":"200","username":"bob","bot":true}}
            ]"#
            .to_owned()
        } else {
            "{}".to_owned()
        }
    });
    let mut config = DiscordConfig::new("bot-token", "app-id");
    config.api_base = format!("http://{api_addr}");
    config.gateway_url = Some("ws://127.0.0.1:9".to_owned());
    let (client, _events) = DiscordClient::start(config).await.expect("start discord");

    let page = client
        .list_members("chan-1", None, 2)
        .await
        .expect("member list");
    assert_eq!(page.members.len(), 2);
    assert_eq!(page.members[0].user, "100");
    assert_eq!(page.members[0].username, "值班");
    assert_eq!(page.members[0].bot, Some(false));
    assert_eq!(page.members[1].username, "bob");
    assert_eq!(page.members[1].bot, Some(true));
    assert_eq!(page.next_cursor, "200", "满页时用最后一个用户 ID 续页");

    client
        .list_members("chan-1", Some("200"), 2)
        .await
        .expect("cursored member list");
    let requests = captured.lock().expect("discord capture").clone();
    let paths: Vec<&str> = requests
        .iter()
        .filter_map(|request| request.headers.lines().next())
        .filter(|line| line.contains("/members?"))
        .collect();
    assert_eq!(
        paths,
        vec![
            "GET /guilds/guild-1/members?limit=2 HTTP/1.1",
            "GET /guilds/guild-1/members?limit=2&after=200 HTTP/1.1",
        ]
    );
}

#[tokio::test]
async fn wecom_decrypts_an_encrypted_text_callback() {
    const CORP_ID: &str = "ww-test-corp";
    const TOKEN: &str = "callback-token";
    const ENCODING_KEY: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFA";
    let config = WecomConfig::new(CORP_ID, 1000002, "secret", TOKEN, ENCODING_KEY, 0);
    let (client, mut events) = WecomClient::start(config).await.expect("start wecom");
    let addr = SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        client.local_addr().port(),
    );
    let key = decode_aes_key(ENCODING_KEY).expect("43 字符 key");

    let inner_xml = "<xml><ToUserName><![CDATA[corp]]></ToUserName>\
         <FromUserName><![CDATA[user-1]]></FromUserName>\
         <CreateTime>1700000000</CreateTime>\
         <MsgType><![CDATA[text]]></MsgType>\
         <Content><![CDATA[在吗]]></Content>\
         <MsgId>msg-1</MsgId>\
         <AgentID>1000002</AgentID></xml>"
        .to_string();
    let mut plain = vec![0u8; 16];
    for (index, byte) in plain.iter_mut().enumerate() {
        *byte = index as u8;
    }
    plain.extend_from_slice(&(inner_xml.len() as u32).to_be_bytes());
    plain.extend_from_slice(inner_xml.as_bytes());
    plain.extend_from_slice(CORP_ID.as_bytes());
    let cipher = aes256_cbc_encrypt(&key, &plain).expect("encrypt");
    let encrypt = base64::engine::general_purpose::STANDARD.encode(cipher);
    let body = format!("<xml><Encrypt><![CDATA[{encrypt}]]></Encrypt></xml>");
    let timestamp = "1700000000";
    let nonce = "nonce-2";
    let signature = wecom_signature(TOKEN, timestamp, nonce, &encrypt);
    let path =
        format!("/wecom/events?msg_signature={signature}&timestamp={timestamp}&nonce={nonce}");
    let headers = Vec::new();
    let response = tokio::task::spawn_blocking(move || post_raw(addr, &path, &headers, &body))
        .await
        .expect("blocking task");
    assert!(response.contains("200"), "企微回调必须 200：{response}");
    assert!(
        response.contains("success"),
        "企微回调必须回 success：{response}"
    );

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("收到企微事件前超时")
        .expect("企微事件通道未关闭");
    assert_eq!(event.text, "在吗");
    assert_eq!(event.sender_id, "user-1");
    assert_eq!(event.conversation_external_id, "user-1");
    assert_eq!(event.kind, ConversationKind::Private);
    assert_eq!(event.external_id, "msg-1");
}
