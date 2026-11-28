//! C-04 多 Bot soak：一个项目、5 个真实 `Supervisor`、每个 3 个会话、真实 SQLite。
//!
//! 这不是单元测试里的 fake 计时：每个 bot 都走 `Supervisor::inject → 有界会话队列
//! → handler → mark_processed` 的同一条生产路径，库是真的，涨到磁盘上。
//!
//! 用法（由 `scripts/soak-multi.ps1` 调起）：
//! `cargo run -p hbot-bot --release --example soak_multi -- --minutes 10 --out report.json`
//!
//! 输出字段：
//! * `eventsSent` / `eventsCompleted` / `eventsDropped`（入队失败、重复、handler 失败）；
//! * `p50Ms` / `p95Ms` / `maxMs`：注入时刻 → handler 完成，含排队时间；
//! * `dbBytes`：soak 结束时库文件大小；
//! * `memory`：进程 Private 由外层脚本采样，这里不重复算（同一份 RSS 两套口径会打架）。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hbot_bot::InjectOutcome;
use hbot_bot::adapter::{AdapterSubscription, BotAdapter, OutboundEnvelope};
use hbot_bot::event::{ConversationRef, PlatformEvent};
use hbot_bot::handler::{HandlerExecutor, MessageCtx};
use hbot_bot::supervisor::{BotSpec, Supervisor, SupervisorDeps};
use hbot_core::{
    ApprovalId, BotId, Clock, ConversationId, ConversationKind, EditId, HbotError, IdGenerator,
    InboundId, JobId, MessageId, OutboundId, ProjectId, SearchId, SessionId, Timestamp, WaitId,
};
use hbot_store::{Project, Store};
use tokio::sync::mpsc;
use uuid::Uuid;

struct SoakClock;

impl Clock for SoakClock {
    fn now(&self) -> Timestamp {
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        Timestamp::from_unix_millis(i64::try_from(millis).unwrap_or(i64::MAX))
    }
}

/// 递增 UUID；soak 不需要可复现，只需要不撞。
struct SoakIds {
    next: AtomicU64,
}

impl SoakIds {
    fn new() -> Self {
        Self {
            next: AtomicU64::new(1),
        }
    }

    fn uuid(&self) -> Uuid {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        Uuid::from_u128(u128::from(n) | (1 << 120))
    }
}

impl IdGenerator for SoakIds {
    fn project_id(&self) -> ProjectId {
        ProjectId::from_uuid(self.uuid())
    }
    fn bot_id(&self) -> BotId {
        BotId::from_uuid(self.uuid())
    }
    fn conversation_id(&self) -> ConversationId {
        ConversationId::from_uuid(self.uuid())
    }
    fn session_id(&self) -> SessionId {
        SessionId::from_uuid(self.uuid())
    }
    fn message_id(&self) -> MessageId {
        MessageId::from_uuid(self.uuid())
    }
    fn inbound_id(&self) -> InboundId {
        InboundId::from_uuid(self.uuid())
    }
    fn outbound_id(&self) -> OutboundId {
        OutboundId::from_uuid(self.uuid())
    }
    fn approval_id(&self) -> ApprovalId {
        ApprovalId::from_uuid(self.uuid())
    }
    fn edit_id(&self) -> EditId {
        EditId::from_uuid(self.uuid())
    }
    fn search_id(&self) -> SearchId {
        SearchId::from_uuid(self.uuid())
    }
    fn job_id(&self) -> JobId {
        JobId::from_uuid(self.uuid())
    }
    fn wait_id(&self) -> WaitId {
        WaitId::from_uuid(self.uuid())
    }
}

/// 3 个声明会话的假平台；只用于把“5 bot × 3 会话”放进同一进程。
/// 入站不经过 `adapter.push`，而是直接 `supervisor.inject`（同一条队列路径），
/// 这样 15 路会话的并发才是由 supervisor 的每会话串行保证，而不是脚本自己串行。
struct SoakAdapter {
    declared: Vec<ConversationRef>,
    sender: Mutex<Option<mpsc::Sender<PlatformEvent>>>,
    sends: AtomicUsize,
}

impl SoakAdapter {
    fn new(declared: Vec<ConversationRef>) -> Self {
        Self {
            declared,
            sender: Mutex::new(None),
            sends: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl BotAdapter for SoakAdapter {
    fn id(&self) -> &'static str {
        "soak"
    }

    fn declared_conversations(&self) -> Vec<ConversationRef> {
        self.declared.clone()
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        let (sender, subscription) = AdapterSubscription::channel(256);
        *self.sender.lock().expect("sender lock") = Some(sender);
        Ok(subscription)
    }

    async fn send(&self, _envelope: OutboundEnvelope) -> Result<(), HbotError> {
        self.sends.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

#[derive(Default)]
struct SoakMetrics {
    send_times: Mutex<HashMap<String, Instant>>,
    latencies_ms: Mutex<Vec<u64>>,
    completed: AtomicUsize,
}

struct SoakHandler {
    metrics: Arc<SoakMetrics>,
}

#[async_trait]
impl HandlerExecutor for SoakHandler {
    async fn on_message(&self, ctx: MessageCtx) -> Result<(), HbotError> {
        let started = self
            .metrics
            .send_times
            .lock()
            .expect("send_times")
            .remove(ctx.external_id());
        if let Some(started) = started {
            let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.metrics
                .latencies_ms
                .lock()
                .expect("latencies")
                .push(elapsed);
        }
        self.metrics.completed.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Report {
    bots: usize,
    sessions: usize,
    minutes: f64,
    interval_ms: u64,
    events_sent: usize,
    events_completed: usize,
    events_dropped: usize,
    p50_ms: Option<u64>,
    p95_ms: Option<u64>,
    max_ms: Option<u64>,
    elapsed_ms: u128,
    db_bytes: u64,
}

fn percentile(sorted: &[u64], fraction: f64) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let index = ((fraction * sorted.len() as f64).ceil() as usize).saturating_sub(1);
    sorted.get(index.min(sorted.len() - 1)).copied()
}

fn arg(name: &str, fallback: &str) -> String {
    let mut args = std::env::args();
    while let Some(item) = args.next() {
        if item == format!("--{name}") {
            return args.next().unwrap_or_else(|| fallback.to_owned());
        }
    }
    fallback.to_owned()
}

#[tokio::main(flavor = "multi_thread", worker_threads = 8)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bots: usize = arg("bots", "5").parse()?;
    let sessions_per_bot: usize = arg("sessions", "3").parse()?;
    let minutes: f64 = arg("minutes", "10").parse()?;
    let interval_ms: u64 = arg("interval-ms", "250").parse()?;
    let out = PathBuf::from(arg("out", "soak-multi-report.json"));

    let root = std::env::temp_dir().join(format!("hbot-soak-multi-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&root)?;
    let db_path = root.join("hbot.db");
    let store = Arc::new(Store::open(&db_path)?);
    let project_id = ProjectId::from_uuid(Uuid::from_u128(0x50A1));
    store.insert_project(&Project {
        id: project_id,
        name: "soak-multi".to_owned(),
        path: root.to_string_lossy().into_owned(),
        created_at: 0,
    })?;

    let metrics = Arc::new(SoakMetrics::default());
    // 15 个 supervisor 共用一个 IdGenerator：`inbound` 表的主键是全局的，
    // 每个 bot 各自从 1 开始递增会撞成“不同行同名 id”。
    let ids: Arc<dyn IdGenerator> = Arc::new(SoakIds::new());
    let clock: Arc<dyn Clock> = Arc::new(SoakClock);
    let mut supervisors = Vec::with_capacity(bots);
    let mut conversations = Vec::with_capacity(bots);
    let mut bot_ids = Vec::with_capacity(bots);

    for bot_index in 0..bots {
        let bot_id = BotId::from_uuid(Uuid::from_u128(0xB0A7_0000 + bot_index as u128));
        let declared: Vec<ConversationRef> = (0..sessions_per_bot)
            .map(|session| {
                ConversationRef::new(
                    format!("soak-bot{bot_index}-chat{session}"),
                    ConversationKind::Group,
                )
            })
            .collect();
        let adapter = Arc::new(SoakAdapter::new(declared.clone()));
        let deps = SupervisorDeps::new(
            Arc::clone(&store),
            Arc::clone(&ids),
            Arc::clone(&clock),
            adapter,
            Arc::new(SoakHandler {
                metrics: Arc::clone(&metrics),
            }),
        );
        let supervisor = Arc::new(Supervisor::new(
            BotSpec::new(bot_id, project_id, format!("soak-bot-{bot_index}"), "soak"),
            deps,
        ));
        supervisor.start().await?;
        supervisors.push(supervisor);
        conversations.push(declared);
        bot_ids.push(bot_id);
    }

    let started = Instant::now();
    let deadline = started + Duration::from_secs_f64(minutes * 60.0);
    let mut sent = 0usize;
    let mut dropped = 0usize;
    let mut seq = 0u64;

    while Instant::now() < deadline {
        let round_started = Instant::now();
        for (bot_index, supervisor) in supervisors.iter().enumerate() {
            for (session_index, conversation) in conversations[bot_index].iter().enumerate() {
                let external_id = format!("soak-{bot_index}-{session_index}-{seq:08}");
                let event = PlatformEvent::new(
                    &external_id,
                    conversation.clone(),
                    "soak-sender",
                    serde_json::json!({
                        "text": format!("soak message {seq}"),
                        "session": session_index,
                    }),
                );
                metrics
                    .send_times
                    .lock()
                    .expect("send_times")
                    .insert(external_id.clone(), Instant::now());
                match supervisor.inject(event).await {
                    Ok(InjectOutcome::Queued { .. }) => sent += 1,
                    Ok(InjectOutcome::Duplicate { .. }) => {
                        dropped += 1;
                        metrics
                            .send_times
                            .lock()
                            .expect("send_times")
                            .remove(&external_id);
                    }
                    Err(error) => {
                        dropped += 1;
                        metrics
                            .send_times
                            .lock()
                            .expect("send_times")
                            .remove(&external_id);
                        eprintln!("[soak] inject failed (bot {bot_index}): {error}");
                    }
                }
            }
        }
        seq += 1;
        let elapsed = round_started.elapsed();
        let interval = Duration::from_millis(interval_ms);
        if elapsed < interval {
            tokio::time::sleep(interval - elapsed).await;
        }
        if seq.is_multiple_of(60) {
            eprintln!(
                "[soak] seq={seq} sent={sent} dropped={dropped} completed={}",
                metrics.completed.load(Ordering::Relaxed)
            );
        }
    }

    // 等队列排空（最多 30 秒）：p95 必须包含“最后一批”的完成时间，不能提前截表。
    let drain_deadline = Instant::now() + Duration::from_secs(30);
    while metrics.completed.load(Ordering::Relaxed) < sent && Instant::now() < drain_deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    for supervisor in &supervisors {
        if let Err(error) = supervisor.stop().await {
            eprintln!("[soak] stop failed: {error}");
        }
    }

    let mut latencies = metrics.latencies_ms.lock().expect("latencies").clone();
    latencies.sort_unstable();
    let elapsed_ms = started.elapsed().as_millis();
    let db_bytes = std::fs::metadata(&db_path)
        .map(|item| item.len())
        .unwrap_or(0);
    let report = Report {
        bots,
        sessions: bots * sessions_per_bot,
        minutes,
        interval_ms,
        events_sent: sent,
        events_completed: metrics.completed.load(Ordering::Relaxed),
        events_dropped: dropped,
        p50_ms: percentile(&latencies, 0.50),
        p95_ms: percentile(&latencies, 0.95),
        max_ms: latencies.last().copied(),
        elapsed_ms,
        db_bytes,
    };
    let json = serde_json::json!({
        "bots": report.bots,
        "sessions": report.sessions,
        "minutes": report.minutes,
        "intervalMs": report.interval_ms,
        "eventsSent": report.events_sent,
        "eventsCompleted": report.events_completed,
        "eventsDropped": report.events_dropped,
        "p50Ms": report.p50_ms,
        "p95Ms": report.p95_ms,
        "maxMs": report.max_ms,
        "elapsedMs": report.elapsed_ms,
        "dbBytes": report.db_bytes,
    });
    let json = serde_json::to_string_pretty(&json)?;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&out, &json)?;
    println!("{json}");

    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}
