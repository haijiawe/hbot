//! `hbot serve --project` 的项目边界：每个项目进程只在自己的 `.hbot/` 里开库。
//!
//! 这是 A 路线的第一块真实证据：不是“宿主记得切项目”，而是进程启动时就
//! 把 `hbot.db` / `bot_sql/` 放在项目文件夹内；两个项目不会共用一份库。

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn temp_project(tag: &str) -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "hbot-cli-serve-{tag}-{}-{sequence}",
        std::process::id()
    ));
    std::fs::create_dir_all(&path).expect("建临时项目目录");
    path
}

/// 拉起一个项目 runtime，读它的 ready 行；返回 `(child, addr)`。
///
/// `hbot serve` 的 stdout 在 ready 之前不应有其他内容（契约见 `serve.rs` 顶部）；
/// 这里用单独线程读，避免测试在坏进程上永久阻塞。
fn spawn_serve(project: &Path) -> (Child, SocketAddr) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hbot"))
        .args([
            "serve",
            "--bind",
            "127.0.0.1:0",
            "--token",
            "project-boundary-test-token",
            "--project",
            project.to_str().expect("临时路径是 UTF-8"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("启动 hbot serve");

    let stdout = child.stdout.take().expect("stdout 被捕获");
    let (sender, receiver) = mpsc::channel::<Result<SocketAddr, String>>();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let result = match reader.read_line(&mut line) {
            Ok(0) => Err("serve 在 ready 之前退出了（stdout 关闭）".to_owned()),
            Ok(_) => {
                let value: serde_json::Value = match serde_json::from_str(line.trim()) {
                    Ok(value) => value,
                    Err(error) => {
                        let _ = sender.send(Err(format!("ready 行不是 JSON：{error}: {line}")));
                        return;
                    }
                };
                if value["type"] != "ready" {
                    Err(format!("首行不是 ready：{line}"))
                } else {
                    value["addr"]
                        .as_str()
                        .ok_or_else(|| format!("ready 行没有 addr：{line}"))
                        .and_then(|addr| {
                            addr.parse::<SocketAddr>()
                                .map_err(|error| format!("ready addr 非法：{error}"))
                        })
                }
            }
            Err(error) => Err(format!("读 ready 行失败：{error}")),
        };
        let _ = sender.send(result);
    });

    let addr = receiver
        .recv_timeout(Duration::from_secs(30))
        .expect("30 秒内应读到 ready 行")
        .unwrap_or_else(|error| panic!("{error}"));
    (child, addr)
}

fn wait_for_file(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if path.is_file() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("10 秒内没有生成 {}", path.display());
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn a_second_runtime_for_the_same_project_is_refused() {
    let project = temp_project("writer-lock");
    let db = project.join(".hbot").join("hbot.db");

    let (first, _) = spawn_serve(&project);
    wait_for_file(&db);

    // 同一个项目目录再起一个 runtime：必须在迁移/开库之前失败，而不是两个写者。
    let second = Command::new(env!("CARGO_BIN_EXE_hbot"))
        .args([
            "serve",
            "--bind",
            "127.0.0.1:0",
            "--project",
            project.to_str().expect("临时路径是 UTF-8"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("启动第二个 hbot serve");

    assert!(!second.status.success(), "第二个同项目 runtime 必须被拒绝");
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(
        stderr.contains("已被另一个 runtime 占用"),
        "错误必须说清是项目已被占用，而不是含糊的 SQLite busy：{stderr}"
    );

    stop(first);
    // 第一个进程退出后锁必须释放，第三个 runtime 才能起来。
    let (third, _) = spawn_serve(&project);
    stop(third);
    let _ = std::fs::remove_dir_all(&project);
}

#[test]
fn a_missing_project_is_refused_without_creating_a_folder() {
    let parent = temp_project("missing-parent");
    let missing = parent.join("does-not-exist");

    let output = Command::new(env!("CARGO_BIN_EXE_hbot"))
        .args([
            "serve",
            "--project",
            missing.to_str().expect("临时路径是 UTF-8"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("启动 hbot serve");

    assert!(!output.status.success(), "不存在的项目不能启动");
    assert!(
        !missing.exists(),
        "失败的启动不能顺手造出项目目录：{}",
        missing.display()
    );
    let _ = std::fs::remove_dir_all(&parent);
}

#[test]
fn a_project_serve_opens_its_own_database_under_the_project_folder() {
    let project = temp_project("db");
    let db = project.join(".hbot").join("hbot.db");

    let (child, addr) = spawn_serve(&project);
    assert!(addr.ip().is_loopback(), "默认只绑回环：{addr}");
    wait_for_file(&db);

    // 项目库、SQL 目录都在项目根，不在全局 `<data_dir>`。
    assert!(project.join(".hbot").join("bot_sql").is_dir());
    stop(child);

    // 清理临时项目；进程已退出，Windows 上文件锁也应释放。
    let _ = std::fs::remove_dir_all(&project);
}

#[test]
fn two_project_runtimes_do_not_share_the_same_database_file() {
    let first = temp_project("first");
    let second = temp_project("second");

    let first_db = first.join(".hbot").join("hbot.db");
    let second_db = second.join(".hbot").join("hbot.db");
    assert_ne!(first_db, second_db);

    let (first_child, _) = spawn_serve(&first);
    wait_for_file(&first_db);
    let (second_child, _) = spawn_serve(&second);
    wait_for_file(&second_db);

    assert!(first_db.is_file());
    assert!(second_db.is_file());

    stop(first_child);
    stop(second_child);
    let _ = std::fs::remove_dir_all(&first);
    let _ = std::fs::remove_dir_all(&second);
}
