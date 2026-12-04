//! 文件读写、目录操作与回收站。
//!
//! 所有写盘都是 **同目录 tmp → 写入 → fsync → rename 覆盖**（`AGENTS.md` §7 第 14 条：
//! Windows 上目标被占用时 rename 会 EPERM，因此有界重试，失败则清理 tmp）。
//! 本模块不做路径解析：入口一律先经 [`Workspace`] 的守卫。

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hbot_core::HbotError;

use crate::project::{MAX_READ_BYTES, Workspace, io_error};

/// rename 的重试次数（Windows 上杀软/编辑器短暂占用会让首次失败）。
const RENAME_ATTEMPTS: u32 = 5;

/// 一次读取的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileContent {
    /// UTF-8 文本内容。
    pub content: String,
    /// 内容的 blake3 十六进制哈希（乐观并发的版本标识）。
    pub hash: String,
    /// 字节数。
    pub size: u64,
}

/// 一次二进制写入的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenFile {
    /// 写入内容的 blake3 十六进制哈希。
    pub hash: String,
    /// 字节数。
    pub size: u64,
}

/// 目录条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntryInfo {
    /// 条目名（不含父目录）。
    pub name: String,
    /// 相对项目根的路径，`/` 分隔。
    pub path: String,
    /// 是否目录（符号链接解析到根内后判断）。
    pub is_dir: bool,
    /// 文件字节数；目录为 0。
    pub size: u64,
}

/// 计算 blake3 十六进制哈希。
pub fn hash_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

impl Workspace {
    /// 读取 UTF-8 文本文件。
    ///
    /// `max_bytes` 与硬上限 [`MAX_READ_BYTES`]（2 MiB）取较小值；超过返回
    /// [`HbotError::Invalid`]（UI 显示“只读，用外部工具打开”）。非 UTF-8 同样返回
    /// `Invalid`，不静默替换字符。
    pub fn read_file(&self, rel: &Path, max_bytes: u64) -> Result<FileContent, HbotError> {
        let limit = max_bytes.min(MAX_READ_BYTES);
        let path = self.resolve_existing(rel)?;
        let meta = fs::metadata(&path).map_err(|err| io_error(self.root(), "file", &path, err))?;
        if meta.is_dir() {
            return Err(HbotError::invalid(format!(
                "`{}` is a directory, not a file",
                self.display_path(&path)
            )));
        }
        if !meta.is_file() {
            return Err(HbotError::invalid(format!(
                "`{}` is not a regular file",
                self.display_path(&path)
            )));
        }
        if meta.len() > limit {
            return Err(HbotError::invalid(format!(
                "file `{}` is {} bytes, which exceeds the read limit of {limit} bytes",
                self.display_path(&path),
                meta.len()
            )));
        }
        let bytes = fs::read(&path).map_err(|err| io_error(self.root(), "file", &path, err))?;
        if bytes.len() as u64 > limit {
            return Err(HbotError::invalid(format!(
                "file `{}` grew to {} bytes while reading, which exceeds the read limit of {limit} bytes",
                self.display_path(&path),
                bytes.len()
            )));
        }
        let size = bytes.len() as u64;
        let hash = hash_bytes(&bytes);
        let content = String::from_utf8(bytes).map_err(|_| {
            HbotError::invalid(format!(
                "file `{}` is not valid UTF-8; open it with an external tool",
                self.display_path(&path)
            ))
        })?;
        Ok(FileContent {
            content,
            hash,
            size,
        })
    }

    /// 原子写入 UTF-8 文本，**按需创建缺失的父目录**（`create_dir_all` 语义）。
    ///
    /// 给了 `expected_hash` 时做乐观并发校验：当前内容哈希不匹配返回
    /// [`HbotError::Conflict`]（文件不存在也算冲突）。校验在**建父目录之前**跑，
    /// 所以冲突路径不会顺手留下一串空目录。
    ///
    /// 父目录缺失不再是错误：路径先过 [`Workspace::resolve_write_target`]（对**每一段**
    /// 做 `..` / 绝对路径 / 盘符 / `.git` / `.hbot` / Windows 保留名检查，并把最深的
    /// 已存在祖先规范化到根内），**越界路径在创建任何目录之前就被拒绝**，之后才逐级建
    /// 父目录。文件本身仍然原子（同目录 tmp → fsync → rename），失败不会留下半截内容。
    ///
    /// 失败时可能留下刚建的空父目录（幂等，后续写入或 [`Workspace::create_dir`] 可复用）
    /// —— 这是有意的取舍：不为“绝对干净”再做一轮回滚删除，删除本身也可能失败。
    pub fn write_file(
        &self,
        rel: &Path,
        content: &str,
        expected_hash: Option<&str>,
    ) -> Result<FileContent, HbotError> {
        // 守卫先跑完（含尚不存在的父目录段）：越界在这里被拒，走不到建目录那一步。
        let path = self.resolve_write_target(rel)?;
        if path.is_dir() {
            return Err(HbotError::invalid(format!(
                "`{}` is a directory",
                self.display_path(&path)
            )));
        }
        let written = self.write_resolved_bytes(&path, content.as_bytes(), expected_hash)?;
        Ok(FileContent {
            content: content.to_owned(),
            hash: written.hash,
            size: written.size,
        })
    }

    /// 原子写入任意字节（PNG 等二进制文件）；路径守卫与乐观并发校验和
    /// [`Workspace::write_file`] 相同。
    ///
    /// 这是角色卡导入导出用的窄入口，返回哈希与字节数；它不把内容解释成 UTF-8，
    /// 也不绕过 `.git` / `.hbot` / `..` / 绝对路径与符号链接逃逸检查。
    pub fn write_bytes(
        &self,
        rel: &Path,
        bytes: &[u8],
        expected_hash: Option<&str>,
    ) -> Result<WrittenFile, HbotError> {
        let path = self.resolve_write_target(rel)?;
        if path.is_dir() {
            return Err(HbotError::invalid(format!(
                "`{}` is a directory",
                self.display_path(&path)
            )));
        }
        self.write_resolved_bytes(&path, bytes, expected_hash)
    }

    /// 已过守卫的原子字节写入；调用方负责解析路径与目录检查。
    fn write_resolved_bytes(
        &self,
        path: &Path,
        bytes: &[u8],
        expected_hash: Option<&str>,
    ) -> Result<WrittenFile, HbotError> {
        let parent = path
            .parent()
            .ok_or_else(|| HbotError::invalid("path has no parent directory"))?
            .to_path_buf();
        let _guard = self.lock_writes()?;
        if let Some(expected) = expected_hash {
            let current = match fs::read(path) {
                Ok(bytes) => Some(hash_bytes(&bytes)),
                Err(err) if err.kind() == io::ErrorKind::NotFound => None,
                Err(err) => return Err(io_error(self.root(), "file", path, err)),
            };
            match current {
                Some(actual) if actual.eq_ignore_ascii_case(expected) => {}
                Some(actual) => {
                    return Err(HbotError::conflict(format!(
                        "file `{}` changed on disk (expected hash {expected}, found {actual})",
                        self.display_path(path)
                    )));
                }
                None => {
                    return Err(HbotError::conflict(format!(
                        "file `{}` does not exist, but hash {expected} was supplied",
                        self.display_path(path)
                    )));
                }
            }
        }

        // 乐观并发校验通过后再建父目录：冲突路径不留下空目录。
        if !parent.is_dir() {
            fs::create_dir_all(&parent)
                .map_err(|err| io_error(self.root(), "parent directory", &parent, err))?;
        }

        let tmp = parent.join(format!(".hbot-tmp-{}", uuid::Uuid::new_v4()));
        write_atomic(self.root(), &tmp, path, bytes)?;
        Ok(WrittenFile {
            hash: hash_bytes(bytes),
            size: bytes.len() as u64,
        })
    }

    /// 核心内部状态写入：与 [`Workspace::write_file`] 同样原子、同样的乐观并发校验，
    /// 但允许 `.hbot/`（只用于 `.hbot/studio.json` 这类核心自有文件）。
    ///
    /// 普通文件与模型工具仍必须走 [`Workspace::write_file`]；这个入口不对外开放
    /// `.hbot/` 的读写能力。父目录按需创建，创建后重新解析一次以拒绝 `.hbot` 被
    /// 符号链接到根外的情况。
    pub fn write_internal_file(
        &self,
        rel: &Path,
        content: &str,
        expected_hash: Option<&str>,
    ) -> Result<FileContent, HbotError> {
        let _guard = self.lock_writes()?;
        let path = self.resolve_internal_write_target(rel)?;
        let parent = path
            .parent()
            .ok_or_else(|| HbotError::invalid("path has no parent directory"))?
            .to_path_buf();
        if path.is_dir() {
            return Err(HbotError::invalid(format!(
                "`{}` is a directory",
                self.display_path(&path)
            )));
        }

        if let Some(expected) = expected_hash {
            let current = match fs::read(&path) {
                Ok(bytes) => Some(hash_bytes(&bytes)),
                Err(err) if err.kind() == io::ErrorKind::NotFound => None,
                Err(err) => return Err(io_error(self.root(), "file", &path, err)),
            };
            match current {
                Some(actual) if actual.eq_ignore_ascii_case(expected) => {}
                Some(actual) => {
                    return Err(HbotError::conflict(format!(
                        "file `{}` changed on disk (expected hash {expected}, found {actual})",
                        self.display_path(&path)
                    )));
                }
                None => {
                    return Err(HbotError::conflict(format!(
                        "file `{}` does not exist, but hash {expected} was supplied",
                        self.display_path(&path)
                    )));
                }
            }
        }

        if !parent.is_dir() {
            fs::create_dir_all(&parent)
                .map_err(|err| io_error(self.root(), "parent directory", &parent, err))?;
        }
        // 目录创建后再解析一次：如果 `.hbot` 是符号链接且指到根外，这里会拒绝。
        let path = self.resolve_internal_write_target(rel)?;
        let parent = path
            .parent()
            .ok_or_else(|| HbotError::invalid("path has no parent directory"))?
            .to_path_buf();
        if let Ok(meta) = fs::symlink_metadata(&path)
            && meta.file_type().is_symlink()
        {
            return Err(HbotError::invalid(format!(
                "`{}` is a symlink; refusing to write through internal state paths",
                self.display_path(&path)
            )));
        }

        let tmp = parent.join(format!(".hbot-tmp-{}", uuid::Uuid::new_v4()));
        write_atomic(self.root(), &tmp, &path, content.as_bytes())?;
        Ok(FileContent {
            content: content.to_owned(),
            hash: hash_bytes(content.as_bytes()),
            size: content.len() as u64,
        })
    }

    /// 列出目录条目：目录在前，再按名字排序；跳过策略里配置的名字（默认 `.hbot`）、
    /// `.git/`、临时文件与逃逸的符号链接。不可读/非 UTF-8 的条目跳过并记 `tracing`。
    pub fn list_dir(&self, rel: &Path) -> Result<Vec<DirEntryInfo>, HbotError> {
        let dir = self.resolve_existing(rel)?;
        if !dir.is_dir() {
            return Err(HbotError::invalid(format!(
                "`{}` is not a directory",
                self.display_path(&dir)
            )));
        }
        let prefix = self.relative_path(&dir)?;
        let mut entries = Vec::new();
        let reading =
            fs::read_dir(&dir).map_err(|err| io_error(self.root(), "directory", &dir, err))?;
        for item in reading {
            let entry = match item {
                Ok(entry) => entry,
                Err(err) => {
                    tracing::debug!(path = %dir.display(), error = %err, "skipping unreadable directory entry");
                    continue;
                }
            };
            let name = match entry.file_name().into_string() {
                Ok(name) => name,
                Err(_) => {
                    tracing::debug!(path = %dir.display(), "skipping non-UTF-8 directory entry name");
                    continue;
                }
            };
            if self.is_skipped_name(&name) {
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(err) => {
                    tracing::debug!(path = %entry.path().display(), error = %err, "skipping entry with unknown type");
                    continue;
                }
            };
            let (is_dir, size) = if file_type.is_symlink() {
                let real = match fs::canonicalize(entry.path()) {
                    Ok(real) => real,
                    Err(err) => {
                        tracing::debug!(path = %entry.path().display(), error = %err, "skipping dangling symlink");
                        continue;
                    }
                };
                if !self.is_within(&real) {
                    tracing::debug!(path = %entry.path().display(), "skipping symlink escaping workspace root");
                    continue;
                }
                match fs::metadata(&real) {
                    Ok(meta) => (meta.is_dir(), if meta.is_dir() { 0 } else { meta.len() }),
                    Err(err) => {
                        tracing::debug!(path = %real.display(), error = %err, "skipping unreadable symlink target");
                        continue;
                    }
                }
            } else {
                match entry.metadata() {
                    Ok(meta) => (meta.is_dir(), if meta.is_dir() { 0 } else { meta.len() }),
                    Err(err) => {
                        tracing::debug!(path = %entry.path().display(), error = %err, "skipping entry without metadata");
                        continue;
                    }
                }
            };
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            entries.push(DirEntryInfo {
                name,
                path,
                is_dir,
                size,
            });
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(entries)
    }

    /// 建目录（`create_dir_all` 语义，逐级创建）；返回根内规范化绝对路径。
    ///
    /// - **幂等**：目标已存在且是目录 → `Ok`（不报 `Conflict`）。
    /// - 路径上已存在**文件**（不只是最后一段）→ [`HbotError::Invalid`]（`is not a directory`）。
    /// - 越界 / `..` / 绝对路径 / `.git` / `.hbot` → [`HbotError::Invalid`]，且**不建任何目录**：
    ///   守卫（[`Workspace::resolve_new_dir`]）先跑完，`create_dir_all` 在后。
    ///
    /// 这个方法是 `create_dir` 工具（`crates/hbot-agent/src/tools/fs.rs`）的落点，
    /// 也是 [`Workspace::write_file`] 隐式建父目录用的同一条守卫。
    pub fn create_dir(&self, rel: &Path) -> Result<PathBuf, HbotError> {
        let path = self.resolve_new_dir(rel)?;
        fs::create_dir_all(&path).map_err(|err| io_error(self.root(), "directory", &path, err))?;
        let canonical = fs::canonicalize(&path)
            .map_err(|err| io_error(self.root(), "directory", &path, err))?;
        if !self.is_within(&canonical) {
            return Err(HbotError::invalid(format!(
                "directory `{}` escaped the workspace root",
                self.display_path(&canonical)
            )));
        }
        Ok(canonical)
    }

    /// 重命名/移动（同盘）。目标已存在返回 `Conflict`，不静默覆盖。
    ///
    /// 移动的是**条目本身**：`from` 是符号链接时移动链接，不跟随（见
    /// [`Workspace::resolve_entry`]）。
    pub fn rename(&self, from: &Path, to: &Path) -> Result<(), HbotError> {
        let source = self.resolve_entry(from)?;
        if source == self.root() {
            return Err(HbotError::invalid("cannot rename the workspace root"));
        }
        let destination = self.resolve_new(to)?;
        if source == destination {
            return Ok(());
        }
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(HbotError::conflict(format!(
                    "destination `{}` already exists",
                    self.display_path(&destination)
                )));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(io_error(self.root(), "path", &destination, err)),
        }

        let _guard = self.lock_writes()?;
        rename_with_retry(&source, &destination).map_err(|err| {
            if is_cross_device(&err) {
                HbotError::invalid(format!(
                    "cannot rename `{}` across devices; copy it into the workspace first",
                    self.display_path(&source)
                ))
            } else {
                io_error(self.root(), "rename", &destination, err)
            }
        })?;
        sync_parent_dir(&destination);
        Ok(())
    }

    /// 移动到 `<root>/.hbot/trash/<timestamp>-<name>`（**不真删**）。
    ///
    /// 同盘用 rename；跨盘退回“复制整棵树 + 删除源”。返回回收站里的绝对路径。
    /// 移入的是**条目本身**：符号链接只移动链接，不动它指向的文件。
    pub fn delete_to_trash(&self, rel: &Path) -> Result<PathBuf, HbotError> {
        let source = self.resolve_entry(rel)?;
        if source == self.root() {
            return Err(HbotError::invalid(
                "cannot move the workspace root to trash",
            ));
        }
        let name = source
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| HbotError::invalid("path has no file name"))?
            .to_owned();

        let _guard = self.lock_writes()?;
        let trash = self.root().join(".hbot").join("trash");
        fs::create_dir_all(&trash)
            .map_err(|err| io_error(self.root(), "trash directory", &trash, err))?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis())
            .unwrap_or(0);
        let destination = unique_trash_path(&trash, stamp, &name)?;

        match rename_with_retry(&source, &destination) {
            Ok(()) => {
                sync_parent_dir(&destination);
                Ok(destination)
            }
            Err(err) if is_cross_device(&err) => {
                copy_tree_then_remove(&source, &destination)
                    .map_err(|err| io_error(self.root(), "move to trash", &destination, err))?;
                Ok(destination)
            }
            Err(err) => Err(io_error(self.root(), "move to trash", &destination, err)),
        }
    }

    /// 永久删除一个**已存在**的条目（文件、目录或符号链接本身）。
    ///
    /// 不跟随最后一段符号链接：链接只删链接，目标文件不动。目录递归删除；
    /// 根目录、`.hbot/`、`.git/` 与越界路径在 [`Workspace::resolve_entry`] 已被拒绝。
    pub fn delete_permanent(&self, rel: &Path) -> Result<(), HbotError> {
        let source = self.resolve_entry(rel)?;
        if source == self.root() {
            return Err(HbotError::invalid("cannot delete the workspace root"));
        }
        let meta = fs::symlink_metadata(&source)
            .map_err(|err| io_error(self.root(), "path", &source, err))?;

        let _guard = self.lock_writes()?;
        let removed = if meta.file_type().is_dir() {
            fs::remove_dir_all(&source)
        } else {
            fs::remove_file(&source)
        };
        removed.map_err(|err| io_error(self.root(), "delete", &source, err))?;
        sync_parent_dir(&source);
        Ok(())
    }
}

/// 同目录 tmp → 写入 → fsync → rename 覆盖；失败清理 tmp。
///
/// `root` 只用于把错误里的路径相对化（[`io_error`] / [`crate::project::display_rel`]）；
/// tmp 的名字形如 `.hbot-tmp-<uuid>`，本来就只该在内部错误里出现。
fn write_atomic(root: &Path, tmp: &Path, target: &Path, bytes: &[u8]) -> Result<(), HbotError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
        .map_err(|err| io_error(root, "temporary file", tmp, err))?;
    let written = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    if let Err(err) = written {
        cleanup_tmp(tmp);
        return Err(io_error(root, "write temporary file", tmp, err));
    }
    match rename_with_retry(tmp, target) {
        Ok(()) => {
            sync_parent_dir(target);
            Ok(())
        }
        Err(err) => {
            cleanup_tmp(tmp);
            Err(io_error(root, "replace file", target, err))
        }
    }
}

fn cleanup_tmp(tmp: &Path) {
    if let Err(err) = fs::remove_file(tmp) {
        tracing::debug!(path = %tmp.display(), error = %err, "failed to remove temporary file");
    }
}

/// rename 的有界重试：Windows 上目标被占用会短暂失败（EPERM / 共享冲突）。
fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last_error = None;
    for attempt in 0..RENAME_ATTEMPTS {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err) if is_retryable(&err) && attempt + 1 < RENAME_ATTEMPTS => {
                last_error = Some(err);
                std::thread::sleep(Duration::from_millis(20 * u64::from(attempt + 1)));
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("rename failed without an error")))
}

fn is_retryable(err: &io::Error) -> bool {
    // ERROR_ACCESS_DENIED=5 / ERROR_SHARING_VIOLATION=32 / ERROR_LOCK_VIOLATION=33
    matches!(err.raw_os_error(), Some(5) | Some(32) | Some(33))
        || matches!(
            err.kind(),
            io::ErrorKind::PermissionDenied | io::ErrorKind::WouldBlock
        )
}

fn is_cross_device(err: &io::Error) -> bool {
    // Windows ERROR_NOT_SAME_DEVICE=17，Unix EXDEV=18
    matches!(err.raw_os_error(), Some(17) | Some(18))
}

fn unique_trash_path(trash: &Path, stamp: u128, name: &str) -> Result<PathBuf, HbotError> {
    for attempt in 0..1000u32 {
        let candidate = if attempt == 0 {
            trash.join(format!("{stamp}-{name}"))
        } else {
            trash.join(format!("{stamp}-{name}-{attempt}"))
        };
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(HbotError::internal(
        "could not allocate a unique trash path",
    ))
}

/// 跨盘兜底：整树复制后删除源。符号链接不跟随，直接报错（不猜语义）。
fn copy_tree_then_remove(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::other("cannot move a symlink across devices"));
    }
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree_then_remove(&entry.path(), &to.join(entry.file_name()))?;
        }
        fs::remove_dir(from)
    } else {
        fs::copy(from, to)?;
        fs::remove_file(from)
    }
}

/// rename 的持久化依赖父目录 fsync；Windows 不支持目录 fsync，跳过。
#[cfg(unix)]
fn sync_parent_dir(target: &Path) {
    let Some(parent) = target.parent() else {
        return;
    };
    match std::fs::File::open(parent) {
        Ok(dir) => {
            if let Err(err) = dir.sync_all() {
                tracing::debug!(path = %parent.display(), error = %err, "directory fsync failed");
            }
        }
        Err(err) => {
            tracing::debug!(path = %parent.display(), error = %err, "cannot open directory for fsync");
        }
    }
}

#[cfg(not(unix))]
fn sync_parent_dir(_target: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;
    use std::path::PathBuf;

    fn leftover_tmp_files(dir: &Path) -> Vec<PathBuf> {
        let mut leftovers = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(".hbot-tmp-") {
                    leftovers.push(entry.path());
                }
            }
        }
        leftovers
    }

    #[test]
    fn read_file_reports_hash_and_content() {
        let temp = TestDir::new("read");
        let workspace = temp.workspace();
        temp.write("hello.txt", "你好\nworld");
        let read = workspace
            .read_file(Path::new("hello.txt"), MAX_READ_BYTES)
            .expect("read");
        assert_eq!(read.content, "你好\nworld");
        assert_eq!(read.size, "你好\nworld".len() as u64);
        assert_eq!(read.hash, hash_bytes("你好\nworld".as_bytes()));
        assert_eq!(read.hash.len(), 64);
    }

    #[test]
    fn read_file_rejects_missing_and_directory() {
        let temp = TestDir::new("read-errors");
        let workspace = temp.workspace();
        temp.write("dir/keep.txt", "x");
        let missing = workspace
            .read_file(Path::new("nope.txt"), MAX_READ_BYTES)
            .expect_err("missing file");
        assert!(
            matches!(missing, HbotError::NotFound { .. }),
            "got {missing:?}"
        );
        let directory = workspace
            .read_file(Path::new("dir"), MAX_READ_BYTES)
            .expect_err("directory");
        assert!(
            matches!(directory, HbotError::Invalid { .. }),
            "got {directory:?}"
        );
    }

    #[test]
    fn read_file_enforces_two_mib_limit() {
        let temp = TestDir::new("read-limit");
        let workspace = temp.workspace();
        let big = vec![b'a'; (MAX_READ_BYTES + 1) as usize];
        fs::write(temp.path().join("big.txt"), &big).unwrap();
        let err = workspace
            .read_file(Path::new("big.txt"), u64::MAX)
            .expect_err("must exceed hard limit");
        assert!(matches!(err, HbotError::Invalid { .. }), "got {err:?}");

        let exactly = vec![b'a'; MAX_READ_BYTES as usize];
        fs::write(temp.path().join("exact.txt"), &exactly).unwrap();
        assert!(
            workspace
                .read_file(Path::new("exact.txt"), MAX_READ_BYTES)
                .is_ok(),
            "exactly 2 MiB must be readable"
        );

        let err = workspace
            .read_file(Path::new("exact.txt"), 10)
            .expect_err("caller limit must win");
        assert!(matches!(err, HbotError::Invalid { .. }), "got {err:?}");
    }

    #[test]
    fn read_file_rejects_non_utf8() {
        let temp = TestDir::new("read-non-utf8");
        let workspace = temp.workspace();
        fs::write(temp.path().join("latin1.txt"), [0x66, 0xFF, 0x6F]).unwrap();
        let err = workspace
            .read_file(Path::new("latin1.txt"), MAX_READ_BYTES)
            .expect_err("non-UTF-8 must be rejected");
        assert!(matches!(err, HbotError::Invalid { .. }), "got {err:?}");
    }

    /// 内部状态写入是唯一允许 `.hbot/` 的入口；普通写入仍必须拒绝。
    #[test]
    fn internal_write_allows_dot_hbot_but_regular_write_does_not() {
        let temp = TestDir::new("internal-dot-hbot");
        let workspace = temp.workspace();
        let written = workspace
            .write_internal_file(Path::new(".hbot/studio.json"), "{}", None)
            .expect("internal write");
        assert_eq!(
            fs::read_to_string(temp.path().join(".hbot/studio.json")).unwrap(),
            "{}"
        );
        assert_eq!(written.hash, hash_bytes(b"{}"));

        let regular = workspace
            .write_file(Path::new(".hbot/studio.json"), "{}", None)
            .expect_err("regular write must reject .hbot");
        assert!(
            matches!(regular, HbotError::Invalid { .. }),
            "got {regular:?}"
        );

        let escape = workspace
            .write_internal_file(Path::new(".hbot/../escape.txt"), "x", None)
            .expect_err("internal write must still reject ..");
        assert!(
            matches!(escape, HbotError::Invalid { .. }),
            "got {escape:?}"
        );
        assert!(!temp.path().join("escape.txt").exists());
    }

    /// 越界写入被拒，且**不留临时文件**（旧版这里还断言「父目录必须已存在」，那是
    /// 2026-11-16 之前的行为；现在父目录按需创建，见下一个测试）。
    #[test]
    fn write_file_rejects_escaping_path() {
        let temp = TestDir::new("write-guard");
        let workspace = temp.workspace();
        let escape = workspace
            .write_file(Path::new("../escape.txt"), "x", None)
            .expect_err("escape must fail");
        assert!(
            matches!(escape, HbotError::Invalid { .. }),
            "got {escape:?}"
        );
        assert!(!temp.path().parent().unwrap().join("escape.txt").exists());
        assert!(leftover_tmp_files(temp.path()).is_empty());
    }

    /// 父目录缺失不再是错误：逐级建出来再落盘（真机上模型写 `src/lib/x.ts` 的路径）。
    #[test]
    fn write_file_creates_missing_parent_directories() {
        let temp = TestDir::new("write-implicit-parents");
        let workspace = temp.workspace();
        let written = workspace
            .write_file(
                Path::new("src/lib/format.ts"),
                "export const x = 1;\n",
                None,
            )
            .expect("missing parents must be created");
        assert!(temp.path().join("src").is_dir());
        assert!(temp.path().join("src").join("lib").is_dir());
        assert_eq!(
            fs::read_to_string(temp.path().join("src/lib/format.ts")).unwrap(),
            "export const x = 1;\n"
        );
        let read = workspace
            .read_file(Path::new("src/lib/format.ts"), MAX_READ_BYTES)
            .expect("read");
        assert_eq!(read.hash, written.hash);
        assert!(leftover_tmp_files(temp.path().join("src/lib").as_path()).is_empty());
    }

    /// 二进制写入与文本写入共用路径守卫；PNG 字节不会被 UTF-8 解释掉。
    #[test]
    fn write_bytes_preserves_binary_content() {
        let temp = TestDir::new("write-bytes");
        let workspace = temp.workspace();
        let bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let written = workspace
            .write_bytes(Path::new("cards/hero.png"), bytes, None)
            .expect("binary write");
        assert_eq!(fs::read(temp.path().join("cards/hero.png")).unwrap(), bytes);
        assert_eq!(written.size, bytes.len() as u64);
        assert_eq!(written.hash, hash_bytes(bytes));
        assert!(leftover_tmp_files(temp.path().join("cards").as_path()).is_empty());
    }

    /// **重点**：每一种越界写法都在建父目录**之前**被拒，磁盘上不留任何新目录
    /// （隐式建父目录绝不能成为越界后门）。
    #[test]
    fn write_file_rejects_every_escape_shape_before_creating_parents() {
        let temp = TestDir::new("write-escape-shapes");
        let workspace = temp.workspace();
        let bad = [
            "../escape/x.ts",
            r"C:\x.ts",
            "/abs/x.ts",
            "src/../../../x.ts",
            "src/.git/x.ts",
            ".hbot/x.ts",
        ];
        for rel in bad {
            let error = workspace
                .write_file(Path::new(rel), "x", None)
                .expect_err(rel);
            assert!(
                matches!(error, HbotError::Invalid { .. }),
                "{rel}: expected Invalid, got {error:?}"
            );
            assert!(
                !temp.path().join("src").exists() && !temp.path().join(".git").exists(),
                "{rel}: must be rejected before any directory is created"
            );
        }
        assert!(!temp.path().parent().unwrap().join("escape").exists());
        assert!(leftover_tmp_files(temp.path()).is_empty());
    }

    /// 乐观并发语义不因建父目录而改变：冲突不建目录、不改文件；哈希对上才落盘。
    #[test]
    fn write_file_parent_creation_keeps_optimistic_concurrency() {
        let temp = TestDir::new("write-hash-parents");
        let workspace = temp.workspace();

        // 文件不存在却给了哈希 → Conflict，且不留下空目录。
        let conflict = workspace
            .write_file(Path::new("src/lib/x.ts"), "v1", Some("deadbeef"))
            .expect_err("new file with hash must conflict");
        assert!(
            matches!(conflict, HbotError::Conflict { .. }),
            "got {conflict:?}"
        );
        assert!(
            !temp.path().join("src").exists(),
            "conflict must not create parent directories"
        );

        let first = workspace
            .write_file(Path::new("src/lib/x.ts"), "v1", None)
            .expect("first write creates parents");
        let stale = workspace
            .write_file(Path::new("src/lib/x.ts"), "v2", Some("deadbeef"))
            .expect_err("stale hash must conflict");
        assert!(matches!(stale, HbotError::Conflict { .. }), "got {stale:?}");
        assert_eq!(
            fs::read_to_string(temp.path().join("src/lib/x.ts")).unwrap(),
            "v1"
        );

        let second = workspace
            .write_file(Path::new("src/lib/x.ts"), "v2", Some(&first.hash))
            .expect("matching hash");
        assert_eq!(second.size, 2);
        assert_eq!(
            fs::read_to_string(temp.path().join("src/lib/x.ts")).unwrap(),
            "v2"
        );
    }

    #[test]
    fn write_file_then_read_roundtrip() {
        let temp = TestDir::new("write-roundtrip");
        let workspace = temp.workspace();
        let written = workspace
            .write_file(Path::new("src/main.ts"), "export default 1;\n", None)
            .expect("write creates the parent directory");
        let read = workspace
            .read_file(Path::new("src/main.ts"), MAX_READ_BYTES)
            .expect("read");
        assert_eq!(read.content, written.content);
        assert_eq!(read.hash, written.hash);
        assert!(leftover_tmp_files(temp.path().join("src").as_path()).is_empty());
    }

    #[test]
    fn write_file_optimistic_concurrency() {
        let temp = TestDir::new("write-hash");
        let workspace = temp.workspace();
        let first = workspace
            .write_file(Path::new("a.txt"), "one", None)
            .expect("first write");

        let conflict = workspace
            .write_file(Path::new("a.txt"), "two", Some("deadbeef"))
            .expect_err("wrong hash must conflict");
        assert!(
            matches!(conflict, HbotError::Conflict { .. }),
            "got {conflict:?}"
        );
        assert_eq!(
            fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "one"
        );

        let updated = workspace
            .write_file(Path::new("a.txt"), "two", Some(&first.hash))
            .expect("matching hash must write");
        assert_eq!(
            fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "two"
        );
        assert_ne!(updated.hash, first.hash);

        let missing = workspace
            .write_file(Path::new("b.txt"), "x", Some(&first.hash))
            .expect_err("missing file with hash must conflict");
        assert!(
            matches!(missing, HbotError::Conflict { .. }),
            "got {missing:?}"
        );
    }

    #[test]
    fn write_file_is_atomic_on_failure() {
        let temp = TestDir::new("write-atomic");
        let workspace = temp.workspace();
        // 目标是一个目录：tmp 已写入，rename 必然失败，必须清理 tmp 且原目录不受伤。
        std::fs::create_dir_all(temp.path().join("target-dir")).unwrap();
        let err = workspace
            .write_file(Path::new("target-dir"), "boom", None)
            .expect_err("cannot replace a directory");
        assert!(matches!(err, HbotError::Invalid { .. }), "got {err:?}");
        assert!(temp.path().join("target-dir").is_dir());
        assert!(
            leftover_tmp_files(temp.path()).is_empty(),
            "temporary files must be cleaned up"
        );
    }

    #[test]
    fn atomic_write_cleans_tmp_when_rename_fails() {
        let temp = TestDir::new("write-rename-fail");
        // 目标是非空目录：tmp 能写成，finish 的 rename 必然失败 → 必须清理 tmp、不动目录。
        let target = temp.path().join("occupied");
        std::fs::create_dir_all(target.join("inner")).unwrap();
        let tmp = temp.path().join(".hbot-tmp-direct-test");
        let err = write_atomic(temp.path(), &tmp, &target, b"data")
            .expect_err("rename onto a directory fails");
        assert!(
            matches!(err, HbotError::Internal { .. } | HbotError::Denied { .. }),
            "got {err:?}"
        );
        assert!(
            !tmp.exists(),
            "temporary file must be removed after failure"
        );
        assert!(target.is_dir(), "target directory must survive");
        assert!(
            target.join("inner").is_dir(),
            "target contents must survive"
        );
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
        assert!(leftover_tmp_files(temp.path()).is_empty());
    }

    #[test]
    fn write_file_never_leaves_partial_content() {
        let temp = TestDir::new("write-partial");
        let workspace = temp.workspace();
        let original = workspace
            .write_file(Path::new("keep.txt"), "original", None)
            .expect("write");
        let err = workspace
            .write_file(Path::new("keep.txt"), "replacement", Some("bad-hash"))
            .expect_err("conflict");
        assert!(matches!(err, HbotError::Conflict { .. }));
        let read = workspace
            .read_file(Path::new("keep.txt"), MAX_READ_BYTES)
            .expect("read");
        assert_eq!(read.content, "original");
        assert_eq!(read.hash, original.hash);
    }

    #[test]
    fn list_dir_skips_hbot_and_sorts() {
        let temp = TestDir::new("list");
        let workspace = temp.workspace();
        temp.write(".hbot/hbot.db", "db");
        temp.write(".git/config", "[core]");
        temp.write("b.txt", "b");
        temp.write("a.txt", "a");
        temp.write("dir/inner.txt", "i");
        let entries = workspace.list_dir(Path::new(".")).expect("list");
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["dir", "a.txt", "b.txt"]);
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].path, "a.txt");
        assert_eq!(entries[1].size, 1);
    }

    #[test]
    fn create_dir_creates_nested_directories() {
        let temp = TestDir::new("mkdir");
        let workspace = temp.workspace();
        let created = workspace
            .create_dir(Path::new("a/b/c"))
            .expect("create nested");
        assert!(created.is_dir());
        assert_eq!(created, workspace.root().join("a").join("b").join("c"));
        assert!(workspace.create_dir(Path::new("a/b/c")).is_ok());
        let escape = workspace
            .create_dir(Path::new("../escape"))
            .expect_err("escape must fail");
        assert!(matches!(escape, HbotError::Invalid { .. }));
    }

    /// 已存在的是**文件**时不能当成目录：末段或中间段都要 `Invalid`，且文件原样保留。
    #[test]
    fn create_dir_rejects_existing_file_path() {
        let temp = TestDir::new("mkdir-file");
        let workspace = temp.workspace();
        temp.write("a.txt", "x");

        let last = workspace
            .create_dir(Path::new("a.txt"))
            .expect_err("existing file must not become a directory");
        assert!(matches!(last, HbotError::Invalid { .. }), "got {last:?}");

        let middle = workspace
            .create_dir(Path::new("a.txt/sub"))
            .expect_err("file in the middle must be rejected");
        assert!(
            matches!(middle, HbotError::Invalid { .. }),
            "got {middle:?}"
        );

        assert_eq!(fs::read_to_string(temp.path().join("a.txt")).unwrap(), "x");
    }

    /// 保留目录（`.git` / `.hbot`）在没有放开策略时一律拒绝，且不建任何目录。
    #[test]
    fn create_dir_rejects_reserved_directories() {
        let temp = TestDir::new("mkdir-reserved");
        let workspace = temp.workspace();
        for rel in [".git", ".git/hooks", ".hbot", ".hbot/trash"] {
            let error = workspace.create_dir(Path::new(rel)).expect_err(rel);
            assert!(
                matches!(error, HbotError::Invalid { .. }),
                "{rel}: got {error:?}"
            );
        }
        assert!(!temp.path().join(".git").exists());
        assert!(!temp.path().join(".hbot").exists());
    }

    #[test]
    fn rename_moves_file_and_rejects_conflicts() {
        let temp = TestDir::new("rename");
        let workspace = temp.workspace();
        temp.write("a.txt", "a");
        temp.write("b.txt", "b");
        workspace
            .rename(Path::new("a.txt"), Path::new("c.txt"))
            .expect("rename");
        assert!(!temp.path().join("a.txt").exists());
        assert_eq!(fs::read_to_string(temp.path().join("c.txt")).unwrap(), "a");

        let conflict = workspace
            .rename(Path::new("c.txt"), Path::new("b.txt"))
            .expect_err("destination exists");
        assert!(
            matches!(conflict, HbotError::Conflict { .. }),
            "got {conflict:?}"
        );
        assert_eq!(fs::read_to_string(temp.path().join("b.txt")).unwrap(), "b");
    }

    #[test]
    fn trash_moves_instead_of_deleting() {
        let temp = TestDir::new("trash");
        let workspace = temp.workspace();
        temp.write("doomed.txt", "keep me");
        let destination = workspace
            .delete_to_trash(Path::new("doomed.txt"))
            .expect("trash");
        assert!(!temp.path().join("doomed.txt").exists());
        assert!(destination.starts_with(workspace.root().join(".hbot").join("trash")));
        assert_eq!(fs::read_to_string(&destination).unwrap(), "keep me");
        assert!(
            destination
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains("doomed.txt")
        );

        temp.write("dir/inner.txt", "inner");
        let destination = workspace
            .delete_to_trash(Path::new("dir"))
            .expect("trash dir");
        assert!(!temp.path().join("dir").exists());
        assert!(destination.join("inner.txt").is_file());

        let escape = workspace
            .delete_to_trash(Path::new("../outside.txt"))
            .expect_err("escape must fail");
        assert!(matches!(escape, HbotError::Invalid { .. }));
    }

    #[test]
    fn permanent_delete_removes_files_and_directories_but_not_protected_roots() {
        let temp = TestDir::new("delete-permanent");
        let workspace = temp.workspace();
        temp.write("doomed.txt", "gone");
        workspace
            .delete_permanent(Path::new("doomed.txt"))
            .expect("delete file");
        assert!(!temp.path().join("doomed.txt").exists());

        temp.write("dir/inner.txt", "inner");
        workspace
            .delete_permanent(Path::new("dir"))
            .expect("delete dir");
        assert!(!temp.path().join("dir").exists());

        let root = workspace
            .delete_permanent(Path::new(""))
            .expect_err("root must not be deletable");
        assert!(matches!(root, HbotError::Invalid { .. }));

        let reserved = workspace
            .delete_permanent(Path::new(".hbot/hbot.db"))
            .expect_err(".hbot must stay reserved");
        assert!(matches!(reserved, HbotError::Invalid { .. }));

        let missing = workspace
            .delete_permanent(Path::new("missing.txt"))
            .expect_err("missing path must fail");
        assert!(matches!(missing, HbotError::NotFound { .. }));
    }

    #[test]
    fn permanent_delete_removes_the_symlink_not_its_target() {
        let temp = TestDir::new("symlink-delete");
        let workspace = temp.workspace();
        temp.write("real/secret.txt", "keep me");
        let make_link = |name: &str| -> std::io::Result<()> {
            #[cfg(windows)]
            {
                std::os::windows::fs::symlink_file(
                    temp.path().join("real").join("secret.txt"),
                    temp.path().join(name),
                )
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(
                    temp.path().join("real").join("secret.txt"),
                    temp.path().join(name),
                )
            }
            #[cfg(not(any(windows, unix)))]
            {
                let _ = name;
                Err(std::io::Error::other("unsupported platform"))
            }
        };
        if make_link("link.txt").is_err() {
            eprintln!("skipping symlink delete test: cannot create symlink (needs privileges)");
            return;
        }

        workspace
            .delete_permanent(Path::new("link.txt"))
            .expect("delete symlink");
        assert!(fs::symlink_metadata(temp.path().join("link.txt")).is_err());
        assert!(temp.path().join("real").join("secret.txt").is_file());
    }

    #[test]
    fn rename_and_trash_move_the_symlink_itself() {
        let temp = TestDir::new("symlink-move");
        let workspace = temp.workspace();
        temp.write("real/secret.txt", "keep me");

        let make_link = |name: &str| -> std::io::Result<()> {
            #[cfg(windows)]
            {
                std::os::windows::fs::symlink_file(
                    temp.path().join("real").join("secret.txt"),
                    temp.path().join(name),
                )
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(
                    temp.path().join("real").join("secret.txt"),
                    temp.path().join(name),
                )
            }
            #[cfg(not(any(windows, unix)))]
            {
                let _ = name;
                Err(std::io::Error::other("unsupported platform"))
            }
        };

        if make_link("link.txt").is_err() {
            eprintln!("skipping symlink move test: cannot create symlink (needs privileges)");
            return;
        }

        let destination = workspace
            .delete_to_trash(Path::new("link.txt"))
            .expect("trash symlink");
        assert!(
            fs::symlink_metadata(temp.path().join("link.txt")).is_err(),
            "the link itself must be moved out"
        );
        assert!(
            temp.path().join("real").join("secret.txt").is_file(),
            "the link target must survive"
        );
        assert!(
            destination
                .symlink_metadata()
                .expect("trash entry")
                .file_type()
                .is_symlink(),
            "trash entry must still be a symlink"
        );

        if make_link("second.txt").is_err() {
            return;
        }
        workspace
            .rename(Path::new("second.txt"), Path::new("moved.txt"))
            .expect("rename symlink");
        assert!(temp.path().join("moved.txt").is_symlink());
        assert!(temp.path().join("real").join("secret.txt").is_file());
    }

    #[test]
    fn trash_keeps_unique_names() {
        let temp = TestDir::new("trash-unique");
        let workspace = temp.workspace();
        temp.write("same.txt", "one");
        let first = workspace
            .delete_to_trash(Path::new("same.txt"))
            .expect("first");
        temp.write("same.txt", "two");
        let second = workspace
            .delete_to_trash(Path::new("same.txt"))
            .expect("second");
        assert_ne!(first, second);
        assert!(first.is_file() && second.is_file());
    }
}
