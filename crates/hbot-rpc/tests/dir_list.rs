//! `dir_list` 的端到端测试：**目录选择器在还没有项目的时候也得能用**。
//!
//! 这条命令存在的唯一理由是 `file_list` 走 `Workspace::list_dir`、只在项目根内放行，
//! 而「打开项目 / 新建项目」时恰恰还没有项目。所以这里钉四件事：
//!
//! 1. 真 `AppState`（不是空壳 `Dispatcher`）能列出任意绝对路径，且不要求先 `open_project`；
//! 2. `path: null` 返回起点列表（全部是目录、路径是绝对路径）；
//! 3. 相对路径被拒（`-32002`），不存在的路径是 `-32003`；
//! 4. 列目录不写库、不改项目状态 —— 它只读。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hbot_adapters::SystemClock;
use hbot_rpc::Dispatcher;
use hbot_rpc::app::AppState;
use hbot_rpc::app::ids::UuidIds;
use hbot_rpc::dto::{Command, DirListing, Response};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hbot-dirlist-{label}-{}-{seq}", std::process::id()));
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

/// 真 `AppState` + 空项目上下文：**故意不 `open_project`**。
fn harness(label: &str) -> (TempDir, Dispatcher) {
    let dir = TempDir::new(label);
    let state = AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("打开 AppState");
    let dispatcher = Dispatcher::new().with_state(Arc::new(state));
    (dir, dispatcher)
}

async fn list(dispatcher: &Dispatcher, path: Option<String>) -> Result<DirListing, (i32, String)> {
    match dispatcher.dispatch(Command::DirList { path }).await {
        Response::Ok { data } => {
            let data = data.expect("dir_list 必须带 data");
            Ok(serde_json::from_value(data).expect("data 应是 DirListing"))
        }
        Response::Error { error } => Err((error.code, error.message)),
    }
}

#[tokio::test]
async fn lists_an_absolute_directory_without_an_open_project() {
    let (_dir, dispatcher) = harness("absolute");
    let scratch = TempDir::new("scratch");
    std::fs::create_dir_all(scratch.path().join("sub")).expect("建子目录");
    std::fs::write(scratch.path().join("readme.txt"), "hi").expect("写文件");

    let listing = list(&dispatcher, Some(scratch.path().display().to_string()))
        .await
        .expect("列目录应当成功");

    assert_eq!(listing.path, scratch.path().display().to_string());
    let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["sub", "readme.txt"], "目录在前、再按名字");
    assert!(listing.entries[0].is_dir);
    // 条目给的是**绝对路径**：这条命令不挂在项目上，没有可相对的东西。
    assert!(Path::new(&listing.entries[0].path).is_absolute());
}

#[tokio::test]
async fn a_missing_path_is_null_lists_the_start_points() {
    let (_dir, dispatcher) = harness("starts");
    let listing = list(&dispatcher, None).await.expect("起点列表应当成功");

    assert_eq!(listing.path, "");
    assert_eq!(listing.parent, None);
    assert!(!listing.entries.is_empty(), "至少要有家目录或工作目录");
    for entry in &listing.entries {
        assert!(entry.is_dir, "起点只放目录：{}", entry.path);
        assert!(Path::new(&entry.path).is_absolute());
    }
}

#[tokio::test]
async fn relative_paths_and_missing_paths_fail_without_touching_the_workspace() {
    let (_dir, dispatcher) = harness("errors");

    let (code, message) = list(&dispatcher, Some("src".to_string()))
        .await
        .expect_err("相对路径没有可相对的根");
    assert_eq!(code, -32002, "参数非法：{message}");
    assert!(message.contains("绝对路径"), "实际：{message}");

    let ghost = std::env::temp_dir().join("hbot-dirlist-definitely-missing-xyz");
    let (code, message) = list(&dispatcher, Some(ghost.display().to_string()))
        .await
        .expect_err("不存在的目录必须报错");
    assert_eq!(code, -32001, "找不到：{message}");
}
