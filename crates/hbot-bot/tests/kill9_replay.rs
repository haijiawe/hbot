//! A3-02：崩溃窗口（handler 已产生副作用、`mark_processed` 尚未落库）的**真进程**
//! kill -9 回归。
//!
//! 父测试把同一个 SQLite 交给子进程；子进程用一个会写 `outbound` 行、然后永久挂起的
//! handler 跑重放。父进程看到副作用后强杀子进程，再用同一个库启动 supervisor：
//!
//! * `inbound.processed_at` 仍是 NULL，所以同一条消息必须被重放；
//! * 重放会再写一条 `outbound`，于是同一个入站的副作用出现**两次** —— 这就是
//!   at-least-once 语义，不是 bug；业务侧用 `ctx.messageId` 幂等。
//!
//! 不使用 sleep 猜时机：子进程写副作用文件后父进程才动手；子进程 handler 在
//! `mark_processed` 之前永不返回，窗口是确定的。
//!
//! 子进程就是本测试二进制自身（`--exact kill9_replay_child_driver --ignored`），
//! 不需要额外 bin target，也不会在普通 `cargo test` 里单独跑。

mod common;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use common::{Fixture, TestAdapter, TestClock, TestIds};
use hbot_bot::ConversationRef;
use hbot_bot::handler::{HandlerExecutor, MessageCtx};
use hbot_bot::supervisor::{BotSpec, Supervisor, SupervisorDeps};
use hbot_core::{
    BotId, ConversationId, ConversationKind, HbotError, InboundId, OutboundId, ProjectId,
};
use hbot_store::{NewInbound, NewOutbound, Store};
use uuid::Uuid;

const BOT_UUID: u128 = 0xB07;
const PROJECT_UUID: u128 = 0x5151;

fn bot_id() -> BotId {
    BotId::from_uuid(Uuid::from_u128(BOT_UUID))
}

fn project_id() -> ProjectId {
    ProjectId::from_uuid(Uuid::from_u128(PROJECT_UUID))
}

fn conversation_id() -> ConversationId {
    hbot_bot::conversation_id_for(&bot_id(), "kill9-chat")
}

fn inbound_id() -> InboundId {
    InboundId::from_uuid(Uuid::from_u128(0xDEAD_BEEF))
}

/// 父进程重放用的 handler：与子进程做同一个副作用（再写一条 outbound），但正常返回，
/// 让 `mark_processed` 落库。这样“同一个入站产生两条 outbound”才是可断言的
/// at-least-once，而不是只证明“消息被读到了”。
struct ReplaySideEffect {
    store: Arc<Store>,
    executed: Arc<std::sync::Mutex<Vec<String>>>,
}

#[async_trait]
impl HandlerExecutor for ReplaySideEffect {
    async fn on_message(&self, ctx: MessageCtx) -> Result<(), HbotError> {
        self.store
            .enqueue_outbound(NewOutbound {
                id: OutboundId::from_uuid(Uuid::new_v4()),
                bot_id: ctx.bot_id,
                conversation_id: ctx.conversation_id(),
                text: format!("side-effect:{}", ctx.external_id()),
                created_at: 2,
            })
            .map_err(|error| HbotError::internal(format!("enqueue replay side effect: {error}")))?;
        self.executed
            .lock()
            .expect("executed lock")
            .push(ctx.external_id().to_owned());
        Ok(())
    }
}

/// 从 `outbound` 表捞 pending 的 `PendingOutboxSource`（与生产 `hbot-rpc` 的
/// `StorePendingOutbox` 同构）。不接这个，`SupervisorDeps` 默认 `NoPendingOutbox`
/// 会返回空集，重启后的 outbox 恢复根本不会发生。
struct StorePendingOutbox {
    store: Arc<Store>,
}

impl hbot_bot::PendingOutboxSource for StorePendingOutbox {
    fn pending(&self, bot_id: &BotId) -> Result<Vec<hbot_bot::PendingOutbound>, HbotError> {
        let rows = self
            .store
            .list_pending_outbound_for_bot(bot_id, 64)
            .map_err(|error| HbotError::internal(error.to_string()))?;
        let mut pending = Vec::with_capacity(rows.len());
        for row in rows {
            let conversation = self
                .store
                .get_conversation(&row.conversation_id)
                .map_err(|error| HbotError::internal(error.to_string()))?
                .ok_or_else(|| HbotError::internal("conversation row missing"))?;
            pending.push(hbot_bot::PendingOutbound {
                id: row.id,
                bot_id: row.bot_id,
                conversation: ConversationRef::new(
                    conversation.external_id,
                    ConversationKind::Group,
                ),
                text: row.text,
                attempts: row.attempts,
                reply_to: row.reply_to,
                attachment: None,
                keyboard: None,
            });
        }
        Ok(pending)
    }
}

/// handler 先落一条 `outbound`（真实副作用），再永久挂起：模拟“handler 做完了、
/// 进程在 `mark_processed` 前被 kill -9”。永不返回 ⇒ `processed_at` 一定没写。
struct SideEffectThenHang {
    store: Arc<Store>,
    marker: PathBuf,
}

#[async_trait]
impl HandlerExecutor for SideEffectThenHang {
    async fn on_message(&self, ctx: MessageCtx) -> Result<(), HbotError> {
        self.store
            .enqueue_outbound(NewOutbound {
                id: OutboundId::from_uuid(Uuid::new_v4()),
                bot_id: ctx.bot_id,
                conversation_id: ctx.conversation_id(),
                text: format!("side-effect:{}", ctx.external_id()),
                created_at: 1,
            })
            .expect("enqueue side effect");
        std::fs::write(&self.marker, b"side-effect-written\n").expect("write marker");
        // 关键：不返回，`mark_processed` 不会执行。
        loop {
            tokio::time::sleep(Duration::from_secs(3_600)).await;
        }
    }
}

fn build_supervisor(
    store: Arc<Store>,
    bot: BotId,
    executor: Arc<dyn HandlerExecutor>,
    declared: Vec<ConversationRef>,
) -> Arc<Supervisor> {
    let deps = SupervisorDeps::new(
        store,
        Arc::new(TestIds::new()),
        Arc::new(TestClock::new()),
        Arc::new(TestAdapter::new(declared)),
        executor,
    );
    Arc::new(Supervisor::new(
        BotSpec::new(bot, project_id(), "kill9 bot", "test"),
        deps,
    ))
}

/// 子进程入口：只在父进程设置了 `HBOT_KILL9_DB` 时工作。
#[test]
#[ignore = "driven by kill9_between_handler_and_mark_replays_at_least_once"]
fn kill9_replay_child_driver() {
    let Ok(db) = std::env::var("HBOT_KILL9_DB") else {
        return;
    };
    let marker = std::env::var("HBOT_KILL9_MARKER").expect("marker env");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("child runtime");
    rt.block_on(async {
        let store = Arc::new(Store::open(PathBuf::from(db)).expect("open child store"));
        let supervisor = build_supervisor(
            Arc::clone(&store),
            bot_id(),
            Arc::new(SideEffectThenHang {
                store,
                marker: PathBuf::from(marker),
            }),
            vec![ConversationRef::new("kill9-chat", ConversationKind::Group)],
        );
        supervisor.start().await.expect("child start");
        // handler 会挂在这里；父进程看到 marker 后强杀本进程。
        tokio::time::sleep(Duration::from_secs(600)).await;
    });
}

fn spawn_child(db: &PathBuf, marker: &PathBuf) -> Child {
    let exe = std::env::current_exe().expect("current test exe");
    Command::new(exe)
        .args([
            "--exact",
            "kill9_replay_child_driver",
            "--ignored",
            "--test-threads=1",
        ])
        .env("HBOT_KILL9_DB", db)
        .env("HBOT_KILL9_MARKER", marker)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn child test process")
}

/// 父测试：真进程强杀 + 同库重启，断言同一条入站被重放且副作用出现两次。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kill9_between_handler_and_mark_replays_at_least_once() {
    let fixture = Fixture::new(vec![ConversationRef::new(
        "kill9-chat",
        ConversationKind::Group,
    )]);
    let executed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let executor: Arc<dyn HandlerExecutor> = Arc::new(ReplaySideEffect {
        store: Arc::clone(&fixture.store),
        executed: Arc::clone(&executed),
    });
    let mut deps = SupervisorDeps::new(
        Arc::clone(&fixture.store),
        fixture.ids.clone(),
        fixture.clock.clone(),
        fixture.adapter.clone(),
        executor,
    );
    deps.pending_outbox = Arc::new(StorePendingOutbox {
        store: Arc::clone(&fixture.store),
    });
    let supervisor = Arc::new(Supervisor::new(
        BotSpec::new(bot_id(), fixture.project_id, "kill9 bot", "test"),
        deps,
    ));
    supervisor.start().await.expect("first start");
    supervisor.stop().await.expect("first stop");

    fixture
        .store
        .insert_inbound_if_new(NewInbound {
            id: inbound_id(),
            bot_id: bot_id(),
            conversation_id: conversation_id(),
            external_id: "evt-kill9".to_owned(),
            payload_json: serde_json::json!({ "text": "crash window" }).to_string(),
            received_at: 1_000,
        })
        .expect("seed inbound")
        .expect("inbound inserted");

    let db = fixture.db_path();
    let marker = db.with_extension("kill9-marker");
    let _ = std::fs::remove_file(&marker);
    let mut child = spawn_child(&db, &marker);

    // 等子进程真的产生副作用（不是等固定 sleep）：marker 在 outbound 插入之后写。
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if marker.exists() && fixture.store.count_pending_outbound().unwrap_or(0) >= 1 {
            break;
        }
        if let Some(status) = child.try_wait().expect("child status") {
            let _ = std::fs::remove_file(&marker);
            panic!("child exited before side effect: {status}");
        }
        assert!(
            Instant::now() < deadline,
            "child never reached the crash window (marker={})",
            marker.display()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // 强杀：handler 已经写了 outbound，但 processed_at 还没写。
    child.kill().expect("kill -9 child");
    let status = child.wait().expect("reap child");
    let _ = std::fs::remove_file(&marker);
    assert!(!status.success(), "child must die abruptly, got {status}");

    assert_eq!(
        fixture
            .store
            .list_unprocessed_inbound(10)
            .expect("list unprocessed")
            .len(),
        1,
        "崩溃窗口必须留下一条未处理入站"
    );
    assert_eq!(
        fixture.store.count_pending_outbound().expect("pending"),
        1,
        "崩溃窗口必须留下一条已产生但未发送的 outbound"
    );

    // 同库重启：重放未处理入站；之前 pending 的 outbound 也会被恢复。
    supervisor.start().await.expect("restart after kill -9");

    let wait_deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let unprocessed = fixture
            .store
            .list_unprocessed_inbound(10)
            .expect("list unprocessed");
        if unprocessed.is_empty() {
            break;
        }
        assert!(
            Instant::now() < wait_deadline,
            "replay did not finish: unprocessed={}, pending={}, steps={:?}",
            unprocessed.len(),
            fixture.store.count_pending_outbound().unwrap_or(u32::MAX),
            supervisor.snapshot().startup_steps
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // 重放 handler 是直接写库的（真实 handler 走 ctx.send），所以第二条 outbound
    // 仍 pending。再重启一次把两条都发出去，证明恢复路径能把崩溃前后产生的
    // outbound 都续完。
    supervisor.stop().await.expect("stop after replay");
    supervisor.start().await.expect("second restart for outbox");

    let wait_deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let pending = fixture.store.count_pending_outbound().expect("pending");
        let sent = fixture.adapter.sent().len();
        if pending == 0 && sent == 2 {
            break;
        }
        assert!(
            Instant::now() < wait_deadline,
            "outbox did not finish: sent={sent}, pending={pending}, steps={:?}",
            supervisor.snapshot().startup_steps
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    {
        let executed = executed.lock().expect("executed lock");
        assert_eq!(
            executed.len(),
            1,
            "崩溃窗口里的同一条入站必须在重启后被重放一次"
        );
        assert_eq!(executed[0], "evt-kill9", "重放的必须是崩溃前那条消息");
    }
    assert_eq!(
        fixture.adapter.sent().len(),
        2,
        "同一个入站的副作用出现两次 = at-least-once；业务侧必须用 ctx.messageId 幂等"
    );
    assert_eq!(
        fixture
            .store
            .count_pending_outbound()
            .expect("pending after"),
        0,
        "重启后两条 outbound 都应发出"
    );

    supervisor.stop().await.expect("stop");
}
