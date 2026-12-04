//! OneBot 群事件的**真实 socket** 端到端回归。
//!
//! 这里不是适配器单测：mock 协议端在一条真实 WebSocket 上先发 lifecycle，再发
//! `notice.group_increase`；事件经过 `classify_frame` → `normalize_event` →
//! `OneBotAdapter` → supervisor 去重/落库/队列 → 真实 isolate，最后由宿主通过
//! `send_group_msg` 发回协议端。断言三件事：
//!
//! 1. 群事件能穿过整条 runtime 链路（不是只测归一化函数）；
//! 2. `ctx.eventType` / `ctx.actorId` 在 isolate 里可读；
//! 3. 回复是**主动消息**：`message` 是纯文本，不带 `reply` 段（群事件没有可引用的
//!    平台消息 id，伪造引用会被平台判参数非法）。
//!
//! 协议端只在第一条连接上工作：probe → handoff 让 `bot_start` 只开一条连接。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use hbot_adapters::SystemClock;
use hbot_rpc::dto::{Command, Response};
use hbot_rpc::{AppState, Dispatcher, UuidIds};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMessage;

static SEQ: AtomicU64 = AtomicU64::new(0);

const BOT_UUID: &str = "33333333-3333-4333-8333-333333333333";
const GROUP_ID: i64 = 30001;
const JOINED_USER: i64 = 20009;

const HANDLER: &str = r#"
import { defineBot } from 'hbot';

export default defineBot({
  groupEvents: true,
  onMessage(ctx) {
    if (ctx.eventType === 'member_joined') {
      ctx.reply('welcome ' + ctx.actorId);
    }
  },
});
"#;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hbot-onebot-group-{label}-{}-{seq}",
            std::process::id()
        ));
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

struct Harness {
    _dir: TempDir,
    dispatcher: Dispatcher,
}

impl Harness {
    async fn new(label: &str, ws_url: &str) -> Self {
        let dir = TempDir::new(label);
        let project = dir.path().join("project");
        std::fs::create_dir_all(project.join("src")).expect("建项目目录");
        std::fs::write(project.join("src").join("main.ts"), HANDLER).expect("写 handler");
        let bots = json!({
            "bots": [{ "id": BOT_UUID, "url": ws_url, "selfId": 10000 }]
        });
        std::fs::write(
            project.join("bots.json"),
            serde_json::to_string_pretty(&bots).expect("序列化 bots.json"),
        )
        .expect("写 bots.json");

        let state = Arc::new(
            AppState::open(
                dir.path().join("data"),
                Arc::new(SystemClock),
                Arc::new(UuidIds),
            )
            .expect("AppState::open"),
        );
        state.open_project(&project).await.expect("open_project");
        let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
        Self {
            _dir: dir,
            dispatcher,
        }
    }

    async fn start(&self) -> Response {
        self.dispatcher
            .dispatch(Command::BotStart { bot_id: bot_id() })
            .await
    }

    async fn stop(&self) {
        let _ = self
            .dispatcher
            .dispatch(Command::BotStop { bot_id: bot_id() })
            .await;
    }
}

fn bot_id() -> hbot_core::BotId {
    hbot_core::BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid"))
}

/// 协议端记录下来的 `send_group_msg.params`。
type SentParams = Arc<Mutex<Vec<Value>>>;

/// 起一个只在第一条连接上工作的 OneBot mock：
/// lifecycle 立即发，入群 notice 稍后发；之后对每个客户端 action 回 echo。
async fn spawn_group_event_server() -> (String, SentParams) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("绑定端口");
    let addr = listener.local_addr().expect("本地地址");
    let sent: SentParams = Arc::new(Mutex::new(Vec::new()));
    let sent_clone = Arc::clone(&sent);

    tokio::spawn(async move {
        let (stream, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => return,
        };
        let Ok(ws) = tokio_tungstenite::accept_async(stream).await else {
            return;
        };
        let (mut sink, mut incoming) = ws.split();

        let lifecycle = json!({
            "post_type": "meta_event",
            "meta_event_type": "lifecycle",
            "sub_type": "connect",
            "time": 1_731_653_600,
            "self_id": 10000
        });
        if sink
            .send(WsMessage::Text(lifecycle.to_string()))
            .await
            .is_err()
        {
            return;
        }

        // probe 在生命周期确认后立刻把同一条连接交给常驻客户端；这里等一小会儿，
        // 保证 notice 是在会话 reader 已接管之后才到。
        tokio::time::sleep(Duration::from_millis(200)).await;
        let notice = json!({
            "post_type": "notice",
            "notice_type": "group_increase",
            "sub_type": "approve",
            "time": 1_731_653_601,
            "self_id": 10000,
            "user_id": JOINED_USER,
            "group_id": GROUP_ID,
            "operator_id": 10001
        });
        if sink
            .send(WsMessage::Text(notice.to_string()))
            .await
            .is_err()
        {
            return;
        }

        while let Some(Ok(message)) = incoming.next().await {
            let WsMessage::Text(text) = message else {
                continue;
            };
            let Ok(frame) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if frame.get("action").and_then(Value::as_str) == Some("send_group_msg")
                && let Some(params) = frame.get("params")
                && let Ok(mut rows) = sent_clone.lock()
            {
                rows.push(params.clone());
            }
            let reply = json!({
                "status": "ok",
                "retcode": 0,
                "data": { "message_id": 12345 },
                "echo": frame.get("echo").cloned().unwrap_or(Value::Null)
            });
            if sink.send(WsMessage::Text(reply.to_string())).await.is_err() {
                return;
            }
        }
    });

    (format!("ws://{addr}"), sent)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_group_notice_reaches_the_handler_and_sends_an_active_reply() {
    let (url, sent) = spawn_group_event_server().await;
    let harness = Harness::new("group-event", &url).await;

    match harness.start().await {
        Response::Ok { .. } => {}
        other => panic!("OneBot 端点应当启动成功，实际 {other:?}"),
    }

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(rows) = sent.lock()
            && !rows.is_empty()
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "10 秒内没有收到 send_group_msg；群事件没有走到出站"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let params = sent.lock().expect("sent 锁").first().cloned().unwrap();
    assert_eq!(
        params.get("group_id").and_then(Value::as_i64),
        Some(GROUP_ID),
        "回复必须发回事件所在的群：{params}"
    );
    assert_eq!(
        params.get("message"),
        Some(&Value::String(format!("welcome {JOINED_USER}"))),
        "群事件回复必须是主动纯文本，不能带 reply 引用段：{params}"
    );

    harness.stop().await;
}
