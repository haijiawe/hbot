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
use hbot_adapters::platforms::discord::{DiscordClient, DiscordConfig};
use hbot_adapters::platforms::feishu::{FeishuClient, FeishuConfig};
use hbot_adapters::platforms::signing::{
    aes256_cbc_encrypt, decode_aes_key, hmac_sha256_hex, sha256_hex, wecom_signature,
};
use hbot_adapters::platforms::telegram::{TelegramClient, TelegramConfig};
use hbot_adapters::platforms::webhook::{WebhookClient, WebhookConfig};
use hbot_adapters::platforms::wecom::{WecomClient, WecomConfig};
use hbot_core::ConversationKind;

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
            } else if path.contains("/sendMessage") {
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
    assert_eq!(frame["d"]["intents"], 1 | 512 | 4096 | 32768);
    drop(client);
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
