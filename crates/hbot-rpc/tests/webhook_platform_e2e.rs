//! Webhook 平台的全链路 loopback 测试。
//!
//! `platforms_http.rs` 已经覆盖适配器自己的协议；`bot_runtime.rs` 用 fake adapter
//! 覆盖 supervisor / 沙箱 / outbox。这里补的是两者之间唯一没被覆盖的一段：
//!
//! `bots.json(platform=webhook)` → `bot_start` → 真 HTTP 监听 → 外部签名 POST
//! → supervisor → QuickJS `onMessage` → `ctx.reply` → outbox → 真 HTTP 回调。
//!
//! 不 mock socket，也不依赖外网凭据：这是本地真实收发，用来证明“外部平台消息
//! 进来后，Bot 的回复真的会按平台协议发出去”，而不是只停在日志里。

use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hbot_adapters::SystemClock;
use hbot_adapters::platforms::signing::hmac_sha256_hex;
use hbot_core::BotId;
use hbot_rpc::dto::{AdapterView, Command, Response};
use hbot_rpc::{AppState, Dispatcher, UuidIds};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const BOT_UUID: &str = "77777777-7777-4777-8777-777777777777";
const SECRET: &str = "loopback-webhook-secret";

const HANDLER: &str = r#"
import { defineBot } from 'hbot';

export default defineBot({
  onMessage(ctx) {
    ctx.reply('pong:' + ctx.text);
  },
});
"#;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hbot-webhook-platform-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn bot_id() -> BotId {
    BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid"))
}

/// 回调服务：收一次出站 POST，返回 200；测试结束后由 `Drop` 关掉。
struct Callback {
    addr: SocketAddr,
    body: tokio::sync::oneshot::Receiver<String>,
}

fn callback_server() -> Callback {
    let listener = StdTcpListener::bind("127.0.0.1:0").expect("bind callback");
    let addr = listener.local_addr().expect("callback addr");
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut raw = Vec::new();
        let mut buffer = [0u8; 4096];
        let mut header_end = None;
        let mut length = 0usize;
        loop {
            let Ok(read) = std::io::Read::read(&mut stream, &mut buffer) else {
                return;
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
            if let Some(head) = header_end
                && raw.len() >= head + length
            {
                break;
            }
        }
        let head = header_end.unwrap_or(raw.len());
        let body = String::from_utf8_lossy(&raw[head..]).to_string();
        let _ = tx.send(body);
        let _ = std::io::Write::write_all(
            &mut stream,
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",
        );
    });
    Callback { addr, body: rx }
}

fn signed_post(addr: SocketAddr, body: &str) -> String {
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let signature = hmac_sha256_hex(SECRET.as_bytes(), format!("{timestamp}.{body}").as_bytes());
    format!(
        "POST /webhook HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         X-HBot-Timestamp: {timestamp}\r\nX-HBot-Signature: {signature}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

async fn post_and_read(addr: SocketAddr, body: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(addr)
        .await
        .expect("connect webhook");
    stream
        .write_all(signed_post(addr, body).as_bytes())
        .await
        .expect("write webhook");
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .await
        .expect("read webhook response");
    response
}

fn endpoint_port(endpoint: &str) -> u16 {
    let without_scheme = endpoint
        .strip_prefix("http://")
        .unwrap_or(endpoint)
        .trim_end_matches('/');
    let authority = without_scheme.split('/').next().unwrap_or(without_scheme);
    authority
        .rsplit(':')
        .next()
        .and_then(|port| port.parse().ok())
        .unwrap_or_else(|| panic!("adapter endpoint 里没有端口：{endpoint}"))
}

async fn adapter_endpoint(dispatcher: &Dispatcher) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let response = dispatcher.dispatch(Command::AdapterList).await;
        if let Response::Ok {
            data: Some(data), ..
        } = response
        {
            let views: Vec<AdapterView> =
                serde_json::from_value(data).expect("adapter_list 的 data");
            if let Some(endpoint) = views
                .iter()
                .find(|view| view.bot_id == bot_id())
                .and_then(|view| view.endpoint.clone())
            {
                return endpoint;
            }
        }
        assert!(Instant::now() < deadline, "等待 webhook 监听地址超时");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// 假 Telegram Bot API：第一次 `getUpdates` 回一条真实形状的更新，后续空轮询；
/// `sendMessage` 把正文记下来并回一个合法 result。
async fn telegram_server() -> (String, Arc<Mutex<Vec<serde_json::Value>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind telegram");
    let base = format!("http://{}", listener.local_addr().expect("telegram addr"));
    let sent = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&sent);
    let polls = Arc::new(AtomicUsize::new(0));
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let mut raw = Vec::new();
            let mut buffer = [0u8; 4096];
            let mut header_end = None;
            let mut length = 0usize;
            while let Ok(read) = stream.read(&mut buffer).await {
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
                if let Some(head) = header_end
                    && raw.len() >= head + length
                {
                    break;
                }
            }
            let head = header_end.unwrap_or(raw.len());
            let request_line = String::from_utf8_lossy(&raw[..head])
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned();
            let body = String::from_utf8_lossy(&raw[head..]).to_string();
            eprintln!("telegram fake request: {request_line} body={body}");
            let payload = if request_line.contains("/getUpdates") {
                if polls.fetch_add(1, Ordering::Relaxed) == 0 {
                    serde_json::json!({
                        "ok": true,
                        "result": [{
                            "update_id": 1,
                            "message": {
                                "message_id": 11,
                                "date": 1_700_000_000,
                                "chat": { "id": 1001, "type": "private" },
                                "from": { "id": 1001, "is_bot": false, "first_name": "Tester" },
                                "text": "telegram 外部消息"
                            }
                        }]
                    })
                } else {
                    serde_json::json!({ "ok": true, "result": [] })
                }
            } else if request_line.contains("/sendMessage") {
                let value: serde_json::Value =
                    serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
                capture.lock().expect("telegram capture").push(value);
                serde_json::json!({ "ok": true, "result": { "message_id": 99 } })
            } else {
                serde_json::json!({ "ok": true, "result": true })
            };
            let payload = payload.to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    (base, sent)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn webhook_platform_inbound_reaches_bot_and_reply_posts_back() {
    let callback = callback_server();
    let dir = TempDir::new("e2e");
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join("src")).expect("创建 src");
    std::fs::write(project.join("src").join("main.ts"), HANDLER).expect("写 handler");
    std::fs::write(
        project.join("bots.json"),
        format!(
            r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"webhook","port":0,"token":"{SECRET}","url":"http://{}/hook","name":"webhook e2e"}}]}}"#,
            callback.addr
        ),
    )
    .expect("写 bots.json");

    let state = AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("打开 AppState");
    state.open_project(&project).await.expect("打开项目");
    let state = Arc::new(state);
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));

    let started = dispatcher
        .dispatch(Command::BotStart { bot_id: bot_id() })
        .await;
    assert!(
        matches!(started, Response::Ok { .. }),
        "bot_start 失败：{started:?}"
    );

    let endpoint = adapter_endpoint(&dispatcher).await;
    let port = endpoint_port(&endpoint);

    let incoming = serde_json::json!({
        "id": "evt-e2e-1",
        "conversation": { "id": "room-e2e", "kind": "group", "title": "回环验收" },
        "sender": { "id": "user-e2e" },
        "text": "收到请回复",
        "replyTo": null
    })
    .to_string();
    let response = post_and_read(
        format!("127.0.0.1:{port}").parse().expect("webhook addr"),
        &incoming,
    )
    .await;
    assert!(
        response.contains("202") || response.contains("200"),
        "webhook 入站应被接受：{response}"
    );

    let body = tokio::time::timeout(Duration::from_secs(10), callback.body)
        .await
        .expect("等回调超时")
        .expect("回调通道关闭");
    let sent: serde_json::Value = serde_json::from_str(&body).expect("回调正文必须是 JSON");
    assert_eq!(
        sent["text"], "pong:收到请回复",
        "Bot 回复应真的 POST 出站：{sent}"
    );
    assert_eq!(sent["conversation"]["id"], "room-e2e");

    let _ = dispatcher
        .dispatch(Command::BotStop { bot_id: bot_id() })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn telegram_platform_polls_an_external_update_and_posts_the_reply() {
    let (api_base, sent) = telegram_server().await;
    let dir = TempDir::new("telegram-e2e");
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join("src")).expect("创建 src");
    std::fs::write(project.join("src").join("main.ts"), HANDLER).expect("写 handler");
    std::fs::write(
        project.join("bots.json"),
        format!(
            r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"telegram","token":"123:abc","apiBase":"{api_base}","name":"telegram e2e"}}]}}"#
        ),
    )
    .expect("写 bots.json");

    let state = AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("打开 AppState");
    state.open_project(&project).await.expect("打开项目");
    let state = Arc::new(state);
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));

    let started = dispatcher
        .dispatch(Command::BotStart { bot_id: bot_id() })
        .await;
    assert!(
        matches!(started, Response::Ok { .. }),
        "bot_start 失败：{started:?}"
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let captured = sent.lock().expect("telegram capture").clone();
        if let Some(reply) = captured.first() {
            assert_eq!(reply["text"], "pong:telegram 外部消息");
            assert_eq!(reply["chat_id"], 1001);
            assert_eq!(reply["reply_to_message_id"], 11);
            break;
        }
        if Instant::now() >= deadline {
            let logs = state
                .store()
                .list_logs(Some(&bot_id()), 64)
                .expect("read logs");
            let history = state
                .store()
                .list_inbound_history_for_bot(&bot_id(), None, 16)
                .expect("read inbound history");
            let runtime = dispatcher
                .dispatch(Command::BotRuntime { bot_id: bot_id() })
                .await;
            panic!(
                "等待 Telegram 出站回复超时；captured={captured:?} logs={:?} inbound={:?} runtime={runtime:?}",
                logs.iter()
                    .map(|row| (row.level.clone(), row.line.clone()))
                    .collect::<Vec<_>>(),
                history
                    .iter()
                    .map(|row| {
                        (
                            row.message.external_id.clone(),
                            row.message.received_at,
                            row.conversation_kind.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            );
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    let _ = dispatcher
        .dispatch(Command::BotStop { bot_id: bot_id() })
        .await;
}
