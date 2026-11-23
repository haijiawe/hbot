//! BotDeck 运行层的桌面侧启动器。
//!
//! 桌面壳只负责把 `botdeck-runtime/start.mjs` 拉起来；Bot / Agent / 工坊逻辑
//! 全部留在 Node 运行层（`runtime/supervisor.mjs` + `server/studio-api.mjs`），
//! 不在 Rust 侧重复实现。
//!
//! 端口已存在时跳过，避免开发时手动起的后端被桌面端再踢一次。

use std::fs::OpenOptions;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager, Runtime};

/// 被桌面端拉起的 Node 运行层；退出时按进程树收掉 supervisor 与 bot worker。
pub struct BackendProcess(Mutex<Option<Child>>);

impl Drop for BackendProcess {
    fn drop(&mut self) {
        let Ok(mut guard) = self.0.lock() else {
            return;
        };
        let Some(child) = guard.take() else {
            return;
        };
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &child.id().to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(not(windows))]
        {
            let mut child = child;
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn port_open(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(350)).is_ok()
}

fn runtime_root<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return Some(root.join("botdeck-runtime"));
    }
    if let Ok(dir) = app.path().resource_dir() {
        let candidate = dir.join("botdeck-runtime");
        if candidate.join("start.mjs").is_file() {
            return Some(candidate);
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .map(|dir| dir.join("botdeck-runtime"))
}

fn node_binary() -> String {
    std::env::var("HBOT_NODE").unwrap_or_else(|_| "node".to_string())
}

/// 启动 BotDeck 运行层；失败只记录日志，不阻断桌面壳本身。
pub fn start<R: Runtime>(app: &AppHandle<R>, data_dir: &Path) {
    if port_open(8787) && port_open(8788) {
        tracing::info!("BotDeck 运行层已在 8787/8788 运行，桌面端跳过启动");
        return;
    }

    let Some(root) = runtime_root(app) else {
        tracing::warn!("找不到 botdeck-runtime 目录，BotDeck 运行层未启动");
        return;
    };
    let entry = root.join("start.mjs");
    if !entry.is_file() {
        tracing::warn!(path = %entry.display(), "找不到 botdeck-runtime/start.mjs");
        return;
    }

    let log_path = data_dir.join("botdeck-runtime.log");
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    let (stdout, stderr) = match log {
        Some(file) => match file.try_clone() {
            Ok(clone) => (Stdio::from(file), Stdio::from(clone)),
            Err(_) => (Stdio::null(), Stdio::null()),
        },
        None => (Stdio::null(), Stdio::null()),
    };

    let mut command = Command::new(node_binary());
    command
        .arg(&entry)
        .current_dir(&root)
        .env("BOTDECK_EXTERNAL_SERVICES", "1")
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);

    match command.spawn() {
        Ok(child) => {
            tracing::info!(pid = child.id(), root = %root.display(), log = %log_path.display(), "BotDeck 运行层已启动");
            app.manage(BackendProcess(Mutex::new(Some(child))));
        }
        Err(error) => {
            tracing::warn!(%error, "BotDeck 运行层启动失败（需要本机 Node 22+，可用 HBOT_NODE 指定路径）");
        }
    }
}
