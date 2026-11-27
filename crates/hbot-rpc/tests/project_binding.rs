//! `project_open` 的项目绑定：`hbot serve --project` 起的是**单项目 runtime**。
//!
//! `AppState::open` 把 `store` 固定在 `<data_dir>/hbot.db`，而 `hbot serve` 的
//! `data_dir` 来自 `--project` 的 `.hbot/`。所以绑定之后再 `project_open` 到另一个
//! 目录，`bot_start` / `bot_inject` 的 bots、conversation、outbound 都会写进**第一个**
//! 项目的库（audit A-01 的实测：p1 库多出 `跨项目 bot`，p2 库仍为空）。
//!
//! 这里钉三件事：
//! 1. 绑定后切换到其它项目 → `-32003`，且不改变当前 workspace；
//! 2. 绑定后重新打开同一路径仍然成功（幂等）；
//! 3. 未绑定（桌面壳形态）可以自由切换。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hbot_adapters::SystemClock;
use hbot_rpc::app::AppState;
use hbot_rpc::app::ids::UuidIds;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hbot-project-binding-{label}-{}-{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn project(&self, name: &str) -> PathBuf {
        let project = self.path.join(name);
        std::fs::create_dir_all(&project).expect("创建项目目录");
        project
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn state(dir: &TempDir) -> AppState {
    AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("打开 AppState")
}

#[tokio::test]
async fn bound_runtime_refuses_to_switch_project() {
    let dir = TempDir::new("switch");
    let p1 = dir.project("p1");
    let p2 = dir.project("p2");
    let state = state(&dir);

    let root = state.open_project(&p1).await.expect("打开 p1");
    state.bind_project(&root).expect("绑定 p1");

    let error = state
        .open_project(&p2)
        .await
        .expect_err("绑定后不能切到 p2");
    assert_eq!(
        error.code(),
        -32003,
        "应是 conflict（-32003），实际：{error}"
    );
    // 拒绝发生在改动状态之前：当前 workspace 仍是 p1。
    assert_eq!(
        state.project_root().as_deref(),
        Some(root.as_path()),
        "拒绝切换后 workspace 必须仍是 p1"
    );
}

#[tokio::test]
async fn bound_runtime_reopens_the_same_project() {
    let dir = TempDir::new("same");
    let p1 = dir.project("p1");
    let state = state(&dir);

    let root = state.open_project(&p1).await.expect("打开 p1");
    state.bind_project(&root).expect("绑定 p1");
    state.open_project(&p1).await.expect("同一路径可以重开");
    assert_eq!(state.project_root().as_deref(), Some(root.as_path()));
}

#[tokio::test]
async fn unbound_runtime_still_switches() {
    let dir = TempDir::new("unbound");
    let p1 = dir.project("p1");
    let p2 = dir.project("p2");
    let state = state(&dir);

    // 未绑定 = 桌面壳形态：切项目由新 runtime 承接，这里只验证旧行为没被改坏。
    state.open_project(&p1).await.expect("打开 p1");
    state.open_project(&p2).await.expect("未绑定时可以打开 p2");
    assert!(state.bound_project().is_none());
}
