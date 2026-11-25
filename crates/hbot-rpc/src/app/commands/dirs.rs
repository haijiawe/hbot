//! 目录选择器命令：`dir_list`。
//!
//! **唯一一条不经过 workspace 的读命令**，理由写在 [`Command::DirList`] 上：选项目的时候
//! 还没有项目，而 `file_list` 的路径守卫只在项目根内放行。所以这里直接读宿主文件系统，
//! 但只读**目录项**（名字、是否目录、绝对路径）：不读文件内容、不递归、不建任何索引。
//!
//! ## 三条边界
//!
//! * `path` 为空 → 返回「起点」：家目录与当前工作目录（去重、只留真实存在的）。
//! * **不猜盘符**：逐个探测 A:–Z: 在断连的网络盘上会卡住界面（一次 `is_dir()` 就够挂几秒）。
//!   往上走靠 `parent`，用户还能直接粘绝对路径。
//! * 排序与资源管理器一致：目录在前，再按名字（忽略大小写）；同一条目读失败只记日志、
//!   不拖垮整层 —— 断掉的软链接不该让选择器一片空白。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use hbot_core::HbotError;

use super::{failed, ok_data, unimplemented};
use crate::app::AppState;
use crate::dto::{Command, DirEntry, DirListing, Response};

/// 路由入口：由 [`crate::Dispatcher`] 调用。
pub async fn handle(state: &AppState, command: Command) -> Response {
    match command {
        Command::DirList { path } => list(state, path).await,
        other => unimplemented(other.kind()),
    }
}

/// `dir_list`。
pub async fn list(state: &AppState, path: Option<String>) -> Response {
    let requested = path.unwrap_or_default();
    // 列目录是同步阻塞 IO（网络盘上可能几秒），必须离开 tokio worker。
    match state.blocking(move || listing(&requested)).await {
        Ok(listing) => ok_data(&listing),
        Err(error) => failed(error),
    }
}

/// 纯逻辑部分：可单测（不碰 [`AppState`]）。
fn listing(requested: &str) -> Result<DirListing, HbotError> {
    let trimmed = requested.trim();
    if trimmed.is_empty() {
        return Ok(starts());
    }
    let dir = PathBuf::from(trimmed);
    if !dir.is_absolute() {
        // 相对路径没有意义：这条命令不挂在任何项目根上，没有可相对的东西。
        return Err(HbotError::invalid(format!(
            "目录选择器只接受绝对路径：{trimmed}"
        )));
    }
    read_dir(&dir)
}

/// 起点列表：家目录 + 当前工作目录。
fn starts() -> DirListing {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for candidate in start_paths() {
        if !candidate.is_dir() {
            continue;
        }
        let text = candidate.display().to_string();
        if !seen.insert(text.clone()) {
            continue;
        }
        // 起点列表的 `name` 就是完整路径：UI 直接把它显示成一行，没有父目录可省。
        entries.push(DirEntry {
            name: text.clone(),
            path: text,
            is_dir: true,
        });
    }
    DirListing {
        path: String::new(),
        parent: None,
        entries,
    }
}

/// 家目录与当前工作目录（不存在的由调用方过滤）。
fn start_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(home) = home_dir() {
        paths.push(home);
    }
    if let Ok(cwd) = std::env::current_dir() {
        paths.push(cwd);
    }
    paths
}

fn home_dir() -> Option<PathBuf> {
    // Windows 上是 `USERPROFILE`，其它平台是 `HOME`；两个都试一遍，不平台分叉。
    for key in ["USERPROFILE", "HOME"] {
        match std::env::var_os(key) {
            Some(value) if !value.is_empty() => return Some(PathBuf::from(value)),
            _ => continue,
        }
    }
    None
}

fn read_dir(dir: &Path) -> Result<DirListing, HbotError> {
    let metadata = std::fs::metadata(dir).map_err(|error| io_error(dir, &error))?;
    if !metadata.is_dir() {
        return Err(HbotError::invalid(format!(
            "这里不是目录：{}",
            dir.display()
        )));
    }
    let mut entries = Vec::new();
    let iter = std::fs::read_dir(dir).map_err(|error| io_error(dir, &error))?;
    for item in iter {
        let item = match item {
            Ok(item) => item,
            Err(error) => {
                // 单个条目读不出来（权限、坏链接）：跳过并留痕，不让整层变空白。
                tracing::debug!(path = %dir.display(), %error, "dir_list 跳过读不出的条目");
                continue;
            }
        };
        let path = item.path();
        // `file_type()` 不跟随链接：断掉的软链接不算目录，但仍然列出来（用户能看见它）。
        let is_dir = item.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
        let name = item.file_name().to_string_lossy().into_owned();
        entries.push(DirEntry {
            name,
            path: path.display().to_string(),
            is_dir,
        });
    }
    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    Ok(DirListing {
        path: dir.display().to_string(),
        parent: dir.parent().map(|parent| parent.display().to_string()),
        entries,
    })
}

/// 把 `std::io::Error` 换成领域错误：认路失败是 `not_found`，其余是 `internal`。
fn io_error(dir: &Path, error: &std::io::Error) -> HbotError {
    if error.kind() == std::io::ErrorKind::NotFound {
        HbotError::not_found("目录", dir.display().to_string())
    } else {
        HbotError::internal(format!("读目录失败 {}：{error}", dir.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 临时目录（测试结束删掉；失败时留下也无妨）。
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("hbot-dirlist-{label}-{}-{seq}", std::process::id()));
            std::fs::create_dir_all(&path).expect("建临时目录");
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

    #[test]
    fn the_start_list_holds_only_real_directories() {
        let listing = listing("").expect("起点列表不该失败");
        assert_eq!(listing.path, "", "起点列表没有具体目录");
        assert_eq!(listing.parent, None);
        assert!(!listing.entries.is_empty(), "至少应该给出家目录或工作目录");
        for entry in &listing.entries {
            assert!(entry.is_dir);
            // 起点列表的名字就是完整路径：UI 把它当一行直接显示。
            assert_eq!(entry.name, entry.path);
            assert!(Path::new(&entry.path).is_absolute());
        }
    }

    #[test]
    fn directories_come_first_then_names_case_insensitively() {
        let dir = TempDir::new("order");
        std::fs::create_dir_all(dir.path().join("zd")).expect("建子目录");
        std::fs::create_dir_all(dir.path().join("Ad")).expect("建子目录");
        std::fs::write(dir.path().join("b.txt"), "").expect("写文件");
        std::fs::write(dir.path().join("A.txt"), "").expect("写文件");

        let listing = listing(&dir.path().display().to_string()).expect("列目录");
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Ad", "zd", "A.txt", "b.txt"]);
        assert!(listing.entries[0].is_dir);
        assert!(!listing.entries[2].is_dir);
        assert_eq!(
            listing.parent.as_deref(),
            Some(
                dir.path()
                    .parent()
                    .expect("临时目录有父目录")
                    .display()
                    .to_string()
                    .as_str()
            ),
            "`parent` 要能让 UI 往上走一层"
        );
    }

    #[test]
    fn relative_paths_are_rejected() {
        let error = listing("src").expect_err("相对路径没有可相对的根");
        assert_eq!(error.code(), HbotError::invalid("x").code());
        assert!(error.to_string().contains("绝对路径"), "实际：{error}");
    }

    #[test]
    fn a_missing_directory_is_not_found() {
        let dir = TempDir::new("missing");
        let ghost = dir.path().join("nope");
        let error = listing(&ghost.display().to_string()).expect_err("不存在的目录必须报错");
        assert_eq!(error.code(), HbotError::not_found("目录", "x").code());
    }

    #[test]
    fn a_file_is_not_a_directory() {
        let dir = TempDir::new("file");
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "hi").expect("写文件");
        let error = listing(&file.display().to_string()).expect_err("文件不是目录");
        assert_eq!(error.code(), HbotError::invalid("x").code());
        assert!(error.to_string().contains("不是目录"), "实际：{error}");
    }
}
