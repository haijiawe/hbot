//! 路径边界：把已归一的相对路径接到项目根，并验证真实位置仍在根内。

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use hbot_core::{FileEntry, FileError, MAX_FILE_REMOVE_ENTRIES};

use super::ProjectFiles;

impl ProjectFiles {
    /// 把一条已归一的相对路径接到根上，并验证真实位置仍在根内。
    ///
    /// 最深的已存在祖先做 canonicalize 后必须仍以根开头；剩余（不存在的）段
    /// 只能是普通相对段 —— 它们来自 `normalize_path`，不会含 .. 。
    pub(super) fn resolve(&self, relative: &str) -> Result<PathBuf, FileError> {
        let mut resolved = self.root.clone();
        let mut missing: Vec<&str> = Vec::new();
        let mut parts = relative
            .split('/')
            .filter(|part| !part.is_empty())
            .peekable();
        while let Some(part) = parts.next() {
            let candidate = resolved.join(part);
            if candidate.exists() {
                resolved =
                    fs::canonicalize(&candidate).map_err(|error| self.failed(&candidate, error))?;
                if !resolved.starts_with(&self.root) {
                    return Err(FileError::Denied {
                        path: relative.to_owned(),
                    });
                }
            } else {
                missing.push(part);
                missing.extend(parts);
                break;
            }
        }
        for part in missing {
            if Path::new(part)
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
            {
                return Err(FileError::Denied {
                    path: relative.to_owned(),
                });
            }
            resolved.push(part);
        }
        Ok(resolved)
    }

    pub(super) fn failed(&self, path: &Path, error: io::Error) -> FileError {
        FileError::Failed {
            message: format!("{}: {error}", self.display(path)),
        }
    }

    /// 只暴露相对项目根的路径：绝对路径进日志等于把用户的目录结构写进排障记录。
    pub(super) fn display(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub(super) fn symlink_denied(&self, path: &Path) -> FileError {
        FileError::Denied {
            path: format!(
                "{}（是符号链接：递归删除不跟进链接，请先手动处理）",
                self.display(path)
            ),
        }
    }

    /// 数一棵树有多少条（含根）、文件一共多少字节，顺带拒绝符号链接与超上限。
    ///
    /// 目录本身不占配额，只有文件占 —— 账本记的是「这个 bot 写了多少字节」。
    pub(super) fn count_tree(
        &self,
        path: &Path,
        count: &mut u32,
        bytes: &mut u64,
    ) -> Result<(), FileError> {
        *count += 1;
        if *count as usize > MAX_FILE_REMOVE_ENTRIES {
            return Err(FileError::TooMany {
                path: self.display(path),
                limit: MAX_FILE_REMOVE_ENTRIES,
            });
        }
        let metadata = fs::symlink_metadata(path).map_err(|error| self.failed(path, error))?;
        if metadata.file_type().is_symlink() {
            return Err(self.symlink_denied(path));
        }
        if metadata.is_dir() {
            let reader = fs::read_dir(path).map_err(|error| self.failed(path, error))?;
            for entry in reader {
                let entry = entry.map_err(|error| self.failed(path, error))?;
                self.count_tree(&entry.path(), count, bytes)?;
            }
        } else {
            *bytes = (*bytes).saturating_add(metadata.len());
        }
        Ok(())
    }

    /// 自底向上删一棵已经数过的树。`remove_file` / `remove_dir` 不跟随链接（与 `rm -r` 不同）；
    /// 扫描阶段已经拒绝过链接，这里只是保持同一口径。
    pub(super) fn delete_tree(&self, path: &Path) -> Result<(), FileError> {
        let metadata = fs::symlink_metadata(path).map_err(|error| self.failed(path, error))?;
        if metadata.is_dir() {
            let reader = fs::read_dir(path).map_err(|error| self.failed(path, error))?;
            for entry in reader {
                let entry = entry.map_err(|error| self.failed(path, error))?;
                self.delete_tree(&entry.path())?;
            }
            fs::remove_dir(path).map_err(|error| self.failed(path, error))
        } else {
            fs::remove_file(path).map_err(|error| self.failed(path, error))
        }
    }

    pub(super) fn entry_of(&self, path: &Path) -> Result<FileEntry, FileError> {
        let metadata = fs::metadata(path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => FileError::NotFound {
                path: self.display(path),
            },
            _ => self.failed(path, error),
        })?;
        let relative = self.display(path);
        if metadata.is_dir() {
            Ok(FileEntry::dir(relative))
        } else {
            Ok(FileEntry::file(relative, metadata.len()))
        }
    }
}
