//! ctx.files 的宿主后端：一个把路径钉在项目根里的 std::fs 实现（C3.file）。
//!
//! 四条不变量：
//! 1. 用户给的路径已经被 `normalize_path` 归一过（相对、/ 分隔、没有 .. 与盘符），
//!    本模块只负责把它接到项目根上；
//! 2. 接上之后还要再验一次真实位置 —— 符号链接可以把 a/b 指到项目外，
//!    归一化只能挡住字面上的 ..，挡不住链接；
//! 3. 文本读（`read`）要求内容真的是 UTF-8；二进制走 `readBytes`，原样字节不校验编码。
//! 4. 递归删除前先扫一遍整棵树：符号链接一律拒绝（不跟进），条目数超上限报
//!    `TooMany`，扫完再删 —— 扫和删分开，才不会有「删到一半遇到链接停下」的半残状态。

use std::fs;
use std::io;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hbot_core::{
    BotId, Clock, FileEntry, FileError, FileStore, LineRange, ReadBytes, ReadFile,
    validate_file_list, validate_file_read, validate_file_write, validate_file_write_bytes,
    validate_file_write_range,
};
use hbot_store::Store;

mod lines;
mod paths;
mod quota;

use lines::{char_boundary, read_line_range, write_line_range};
use quota::FileQuota;

/// 以项目根为唯一可写目录的文件后端。
pub struct ProjectFiles {
    root: PathBuf,
    /// 磁盘配额账本；`None` = 不记账（测试与不关心配额的宿主）。
    quota: Option<FileQuota>,
}

impl std::fmt::Debug for ProjectFiles {
    /// 手写而不是 derive：`Arc<dyn Clock>` 没有 `Debug`，而把账本整个打出来也没有意义。
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProjectFiles")
            .field("root", &self.root)
            .field("quota_limit", &self.quota.as_ref().map(|quota| quota.limit))
            .finish()
    }
}

impl ProjectFiles {
    /// 用项目根建一个后端；根必须已经存在（调用方在拿到项目根时才建它）。
    ///
    /// 不带配额：不记账也就不会因为累计体积拒绝写入。生产装配走 [`Self::with_quota`]。
    pub fn new(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = fs::canonicalize(root.into())?;
        Ok(Self { root, quota: None })
    }

    /// 接上磁盘配额（`limit == 0` = 不限，但仍然记账 —— 账本本身对排障有用）。
    #[must_use]
    pub fn with_quota(
        mut self,
        bot_id: BotId,
        store: Arc<Store>,
        clock: Arc<dyn Clock>,
        limit: u64,
    ) -> Self {
        self.quota = Some(FileQuota {
            bot_id,
            store,
            clock,
            limit,
        });
        self
    }

    /// 已规范化的项目根（绝对路径）。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl FileStore for ProjectFiles {
    fn read(
        &self,
        path: &str,
        max_bytes: usize,
        range: Option<LineRange>,
    ) -> Result<ReadFile, FileError> {
        validate_file_read(path, max_bytes, range)?;
        let resolved = self.resolve(path)?;
        let metadata = fs::metadata(&resolved).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => FileError::NotFound {
                path: path.to_owned(),
            },
            _ => self.failed(&resolved, error),
        })?;
        if metadata.is_dir() {
            return Err(FileError::Invalid {
                message: format!("{path} 是目录，不是文件：要列目录请用 list()"),
            });
        }
        let (bytes, truncated) = match range {
            None => {
                let bytes = fs::read(&resolved).map_err(|error| self.failed(&resolved, error))?;
                let truncated = bytes.len() > max_bytes;
                (bytes, truncated)
            }
            Some(range) => read_line_range(&resolved, path, range, max_bytes)?,
        };
        // 截断点退到字符边界：切在字符中间会让整段读变成「不是 UTF-8 文本」，
        // 而文件本身明明是 UTF-8。
        let slice = &bytes[..char_boundary(&bytes, max_bytes)];
        let text = String::from_utf8(slice.to_vec()).map_err(|_| FileError::Invalid {
            message: format!(
                "{path} 不是 UTF-8 文本：文本读只接受 UTF-8，二进制请用 readBytes（回来是 base64）"
            ),
        })?;
        Ok(ReadFile {
            path: path.to_owned(),
            text,
            bytes: slice.len(),
            truncated,
        })
    }

    fn read_bytes(&self, path: &str, max_bytes: usize) -> Result<ReadBytes, FileError> {
        validate_file_read(path, max_bytes, None)?;
        let resolved = self.resolve(path)?;
        let metadata = fs::metadata(&resolved).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => FileError::NotFound {
                path: path.to_owned(),
            },
            _ => self.failed(&resolved, error),
        })?;
        if metadata.is_dir() {
            return Err(FileError::Invalid {
                message: format!("{path} 是目录，不是文件：要列目录请用 list()"),
            });
        }
        let file = fs::File::open(&resolved).map_err(|error| self.failed(&resolved, error))?;
        // 多读 1 字节只为判断「后面还有」：max_bytes 本身不设上限，但不会把整个大文件
        // 读进内存后再截断。
        let mut bytes = Vec::new();
        file.take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| self.failed(&resolved, error))?;
        let truncated = bytes.len() > max_bytes;
        bytes.truncate(max_bytes);
        Ok(ReadBytes {
            path: path.to_owned(),
            bytes,
            truncated,
        })
    }

    fn write(&self, path: &str, text: &str) -> Result<FileEntry, FileError> {
        validate_file_write(path, text)?;
        let resolved = self.resolve(path)?;
        if let Some(parent) = resolved.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| self.failed(parent, error))?;
        }
        // 整文件覆盖：写后大小已知，按**差值**记账 —— 覆盖写只占新增的那部分，改短反而退账。
        let before = self.existing_bytes(&resolved)?;
        let after = text.len() as u64;
        let adjust = self.adjust_quota(path, before, after)?;
        if let Err(error) = fs::write(&resolved, text.as_bytes()) {
            let failure = self.failed(&resolved, error);
            self.undo_quota(&adjust, &failure);
            return Err(failure);
        }
        self.entry_of(&resolved)
    }

    fn write_bytes(&self, path: &str, bytes: &[u8]) -> Result<FileEntry, FileError> {
        validate_file_write_bytes(path, bytes)?;
        let resolved = self.resolve(path)?;
        if let Some(parent) = resolved.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| self.failed(parent, error))?;
        }
        let before = self.existing_bytes(&resolved)?;
        let after = bytes.len() as u64;
        let adjust = self.adjust_quota(path, before, after)?;
        if let Err(error) = fs::write(&resolved, bytes) {
            let failure = self.failed(&resolved, error);
            self.undo_quota(&adjust, &failure);
            return Err(failure);
        }
        self.entry_of(&resolved)
    }

    fn write_range(
        &self,
        path: &str,
        text: &str,
        range: LineRange,
    ) -> Result<FileEntry, FileError> {
        validate_file_write_range(path, text, range)?;
        let resolved = self.resolve(path)?;
        // 最终大小写前算不出来（替换段与原文的行数、行尾都可能不同），所以按上界预留：
        // 新文本 + 最多两字节行尾；写完再按实际大小对账退回多留的那部分。
        let before = self.existing_bytes(&resolved)?;
        let upper = before.saturating_add(text.len() as u64).saturating_add(2);
        let adjust = self.adjust_quota(path, before, upper)?;
        if let Err(failure) = write_line_range(&resolved, path, text, range) {
            self.undo_quota(&adjust, &failure);
            return Err(failure);
        }
        match self.existing_bytes(&resolved) {
            Ok(actual) => self.settle_quota(path, before, adjust.reserved, actual),
            Err(error) => tracing::warn!(%error, path, "写完之后读不到文件大小：配额账本会偏高"),
        }
        self.entry_of(&resolved)
    }

    fn remove(&self, path: &str, recursive: bool) -> Result<u32, FileError> {
        let resolved = self.resolve(path)?;
        let metadata = fs::symlink_metadata(&resolved).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => FileError::NotFound {
                path: path.to_owned(),
            },
            _ => self.failed(&resolved, error),
        })?;
        if resolved == self.root {
            return Err(FileError::Denied {
                path: path.to_owned(),
            });
        }
        if metadata.file_type().is_symlink() {
            return Err(self.symlink_denied(&resolved));
        }
        if metadata.is_dir() {
            if !recursive {
                // 不递归时只删空目录：生成代码手里的递归删除等于一次静默的批量数据丢失。
                fs::remove_dir(&resolved).map_err(|error| match error.kind() {
                    io::ErrorKind::NotFound => FileError::NotFound {
                        path: path.to_owned(),
                    },
                    io::ErrorKind::DirectoryNotEmpty => FileError::Denied {
                        path: format!("{path}（目录非空：加 recursive: true，或先删里面的东西）"),
                    },
                    _ => self.failed(&resolved, error),
                })?;
                return Ok(1);
            }
            // 先数一遍再删：中途发现链接或超上限时树还是完整的，账本也还没动。
            // 计数与字节在同一次遍历里拿到 —— 删掉之后字节数就量不到了。
            let mut count = 0_u32;
            let mut bytes = 0_u64;
            self.count_tree(&resolved, &mut count, &mut bytes)?;
            self.delete_tree(&resolved)?;
            self.release_after_remove(path, bytes);
            Ok(count)
        } else {
            let bytes = metadata.len();
            fs::remove_file(&resolved).map_err(|error| self.failed(&resolved, error))?;
            self.release_after_remove(path, bytes);
            Ok(1)
        }
    }

    fn list(&self, path: &str, limit: usize) -> Result<Vec<FileEntry>, FileError> {
        validate_file_list(limit)?;
        let resolved = self.resolve(path)?;
        let mut entries = Vec::new();
        let reader = fs::read_dir(&resolved).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => FileError::NotFound {
                path: path.to_owned(),
            },
            io::ErrorKind::NotADirectory => FileError::Invalid {
                message: format!("{path} 不是目录"),
            },
            _ => self.failed(&resolved, error),
        })?;
        for entry in reader {
            let entry = entry.map_err(|error| self.failed(&resolved, error))?;
            if entries.len() >= limit {
                break;
            }
            entries.push(self.entry_of(&entry.path())?);
        }
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(entries)
    }
}

/// 清单里 files 能力的声明（读 / 写两半）。
#[must_use]
pub fn declared_files(root: &Path) -> hbot_core::FilesCapability {
    hbot_code::manifest::load(root)
        .map(|manifest| manifest.capabilities.files())
        .unwrap_or_default()
}

/// 清单里的磁盘配额（字节）；`0` = 不限。
///
/// 读不到清单时按 0（不限）而不是报错：这个函数在 `start_bot` 里装配后端时调用，
/// 而清单读不了的情况已经由 `declared_files` / 编译那一路报过了 —— 在这里再造一个
/// 失败点只会让「项目根没问题但清单暂时坏掉」变成起不来。
#[must_use]
pub fn declared_file_quota(root: &Path) -> u64 {
    hbot_code::manifest::load(root)
        .map(|manifest| manifest.limits.file_quota_bytes())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
