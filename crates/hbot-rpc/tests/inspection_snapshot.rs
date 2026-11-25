//! `inspection_snapshot` 的集成测试：只读聚合，不派发恢复。
//!
//! 钉住三件事：
//!
//! 1. 没有打开项目 → `-32002`（与其他 `bot_list` 系命令同一语义）；
//! 2. 已声明的 bot 即使没启动也出现在快照里（状态 `stopped`、运行指标为 `null`）；
//! 3. 最近日志按级别计数（`error` / `warn`），`window` 是本函数实际取的条数上限。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hbot_adapters::SystemClock;
use hbot_rpc::Dispatcher;
use hbot_rpc::app::AppState;
use hbot_rpc::app::ids::UuidIds;
use hbot_rpc::dto::{
    Command, InspectionAlertAction, InspectionAlertPhase, InspectionSnapshot, Response,
};
use hbot_store::NewLog;

const BOT_UUID: &str = "22222222-2222-4222-8222-222222222222";

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hbot-inspection-{label}-{}-{seq}",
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

fn handler() -> &'static str {
    r#"
import { defineBot, reply } from 'hbot';

export default defineBot({
  async onMessage(ctx) {
    reply(`收到：${ctx.text}`);
  },
});
"#
}

struct Harness {
    _dir: TempDir,
    state: Arc<AppState>,
    dispatcher: Dispatcher,
}

impl Harness {
    async fn new(label: &str) -> Self {
        let dir = TempDir::new(label);
        let project = dir.path().join("project");
        std::fs::create_dir_all(project.join("src")).expect("创建 src");
        std::fs::write(project.join("src").join("main.ts"), handler()).expect("写 handler");
        let bots_json =
            format!(r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"local","name":"本地试跑"}}]}}"#);
        std::fs::write(project.join("bots.json"), bots_json).expect("写 bots.json");

        let state = AppState::open(
            dir.path().join("data"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState");
        state.open_project(&project).await.expect("打开项目");
        let state = Arc::new(state);
        let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
        Self {
            _dir: dir,
            state,
            dispatcher,
        }
    }

    fn bot(&self) -> hbot_core::BotId {
        hbot_core::BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("uuid"))
    }

    async fn snapshot(&self) -> InspectionSnapshot {
        match self.dispatcher.dispatch(Command::InspectionSnapshot).await {
            Response::Ok { data } => serde_json::from_value(data.expect("巡检快照必须有 data"))
                .expect("InspectionSnapshot"),
            other => panic!("inspection_snapshot 失败了：{other:?}"),
        }
    }
}

#[tokio::test]
async fn inspection_snapshot_counts_recent_logs_by_level() {
    let harness = Harness::new("logs").await;
    let bot = harness.bot();
    // `logs.bot_id` 有外键：先启动一次把 bot 行落库，再停掉，快照里就是"停着但有历史日志"。
    let started = harness
        .dispatcher
        .dispatch(Command::BotStart { bot_id: bot })
        .await;
    assert!(
        !matches!(started, Response::Error { .. }),
        "bot_start 失败：{started:?}"
    );
    let stopped = harness
        .dispatcher
        .dispatch(Command::BotStop { bot_id: bot })
        .await;
    assert!(
        !matches!(stopped, Response::Error { .. }),
        "bot_stop 失败：{stopped:?}"
    );
    let at = 1_700_000_000_000_i64;
    for (level, line) in [
        ("error", "启动失败：暗号不对"),
        ("warn", "队列接近上限"),
        ("info", "收到一条消息"),
        ("error", "沙箱超时"),
    ] {
        harness
            .state
            .store()
            .append_log(NewLog {
                bot_id: bot,
                level: level.to_string(),
                line: line.to_string(),
                at,
            })
            .expect("写日志");
    }

    let snapshot = harness.snapshot().await;
    assert_eq!(snapshot.window, 200, "窗口是读取上限，不是实际条数");
    assert_eq!(
        snapshot.bots.len(),
        1,
        "声明的 bot 必须在快照里：{snapshot:?}"
    );
    let row = &snapshot.bots[0];
    assert_eq!(row.bot_id, bot);
    // 4 条手写日志 + `bot_start` 自己落的 1 条启动日志。
    assert_eq!(row.recent_logs, 5);
    assert_eq!(row.recent_errors, 2);
    assert_eq!(row.recent_warnings, 1);
    assert_eq!(row.status, hbot_core::BotStatus::Stopped);
    assert!(row.uptime_sec.is_none(), "没启动过就没有运行时长");
    assert_eq!(snapshot.running, 0);
    assert_eq!(snapshot.failing, 1, "有 error 日志就算 failing");
    assert!(row.last_log_at.expect("至少有一条日志").unix_millis() > 0);
}

#[tokio::test]
async fn inspection_alert_ack_and_silence_persist_and_new_error_reopens() {
    let harness = Harness::new("alerts").await;
    let bot = harness.bot();
    let started = harness
        .dispatcher
        .dispatch(Command::BotStart { bot_id: bot })
        .await;
    assert!(
        !matches!(started, Response::Error { .. }),
        "bot_start 失败：{started:?}"
    );
    let stopped = harness
        .dispatcher
        .dispatch(Command::BotStop { bot_id: bot })
        .await;
    assert!(
        !matches!(stopped, Response::Error { .. }),
        "bot_stop 失败：{stopped:?}"
    );

    let now = harness.state.clock().now().unix_millis();
    harness
        .state
        .store()
        .append_log(NewLog {
            bot_id: bot,
            level: "error".to_string(),
            line: "启动失败".to_string(),
            at: now.saturating_sub(1_000),
        })
        .expect("写 error 日志");

    let snapshot = harness.snapshot().await;
    assert_eq!(snapshot.bots[0].alert_phase, InspectionAlertPhase::Open);
    assert_eq!(snapshot.failing, 1);

    let acked = harness
        .dispatcher
        .dispatch(Command::InspectionAlertSet {
            bot_id: bot,
            action: InspectionAlertAction::Ack,
            silence_minutes: None,
        })
        .await;
    assert!(
        !matches!(acked, Response::Error { .. }),
        "确认失败：{acked:?}"
    );

    let snapshot = harness.snapshot().await;
    assert_eq!(
        snapshot.bots[0].alert_phase,
        InspectionAlertPhase::Acknowledged
    );
    assert!(
        snapshot.bots[0].acknowledged_at.is_some(),
        "确认时间要回读，不能只在内存里"
    );
    assert_eq!(snapshot.failing, 1, "确认不把 failing 计数抹成 0");

    // 确认之后的新 error 必须重新变成 Open，不能一次确认永久静音。
    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    let new_error_at = harness.state.clock().now().unix_millis();
    harness
        .state
        .store()
        .append_log(NewLog {
            bot_id: bot,
            level: "error".to_string(),
            line: "又失败了".to_string(),
            at: new_error_at,
        })
        .expect("写新 error 日志");
    let snapshot = harness.snapshot().await;
    assert_eq!(snapshot.bots[0].alert_phase, InspectionAlertPhase::Open);

    let silenced = harness
        .dispatcher
        .dispatch(Command::InspectionAlertSet {
            bot_id: bot,
            action: InspectionAlertAction::Silence,
            silence_minutes: Some(60),
        })
        .await;
    assert!(
        !matches!(silenced, Response::Error { .. }),
        "静默失败：{silenced:?}"
    );

    let snapshot = harness.snapshot().await;
    assert_eq!(snapshot.bots[0].alert_phase, InspectionAlertPhase::Silenced);
    assert!(
        snapshot.bots[0]
            .silenced_until
            .expect("静默必须有截止时间")
            .unix_millis()
            > now,
        "静默截止时间必须在未来"
    );

    let cleared = harness
        .dispatcher
        .dispatch(Command::InspectionAlertSet {
            bot_id: bot,
            action: InspectionAlertAction::Clear,
            silence_minutes: None,
        })
        .await;
    assert!(
        !matches!(cleared, Response::Error { .. }),
        "清除失败：{cleared:?}"
    );
    let snapshot = harness.snapshot().await;
    assert_eq!(snapshot.bots[0].alert_phase, InspectionAlertPhase::Open);
    assert!(snapshot.bots[0].acknowledged_at.is_none());
    assert!(snapshot.bots[0].silenced_until.is_none());
}

#[tokio::test]
async fn inspection_snapshot_requires_an_open_project() {
    let dir = TempDir::new("no-project");
    let state = AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("打开 AppState");
    let dispatcher = Dispatcher::new().with_state(Arc::new(state));

    match dispatcher.dispatch(Command::InspectionSnapshot).await {
        Response::Error { error, .. } => {
            assert_eq!(error.code, -32002, "没有项目要报 -32002：{error:?}");
        }
        other => panic!("没有项目时不该成功：{other:?}"),
    }
}
