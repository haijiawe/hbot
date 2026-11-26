//! 一个数据目录同一时间只允许一个 `hbot serve` 写者。
//!
//! A 路线下项目库是 `<project>/.hbot/hbot.db`，正常情况下由桌面 `ProjectSupervisor`
//! 拉起唯一一个项目 runtime。但宿主被任务管理器强杀后，项目 runtime 可能变成孤儿；
//! 下次启动若直接再拉一个进程，就会有两个进程打开同一个 SQLite 库。这个锁把
//! “一库一写者”从约定变成进程级事实：
//!
//! - 锁文件是 `<data_dir>/runtime.lock`，进程存活期间一直持有；
//! - 第二个 `hbot serve` 在迁移/打开库之前就被拒绝，不会出现两个写者；
//! - 进程退出（包括强杀）由 OS 释放锁，下一次启动自然可获取，不需要清理陈旧锁。
//!
//! 锁是**建议锁**（Windows `LockFileEx` / Unix `flock`），只约束本产品的 writer；
//! 不承诺挡住用户用 sqlite3 手工打开库。

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use anyhow::Context as _;

/// 进程存活期间持有的项目/数据目录写者锁。
pub struct ProjectLock {
    #[allow(dead_code)] // 字段只为 Drop 时释放；OS 关闭句柄也会释放。
    file: File,
    #[cfg(windows)]
    overlapped: Box<windows_sys::Win32::System::IO::OVERLAPPED>,
    path: PathBuf,
}

impl ProjectLock {
    /// 锁文件路径（错误信息与测试用）。
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        imp::unlock(self);
    }
}

impl std::fmt::Debug for ProjectLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectLock")
            .field("path", &self.path)
            .finish()
    }
}

/// 尝试独占一个数据目录。已有 runtime 持锁时返回带路径的错误。
pub fn acquire(data_dir: &Path) -> anyhow::Result<ProjectLock> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("创建数据目录失败：{}", data_dir.display()))?;
    let path = data_dir.join("runtime.lock");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .with_context(|| format!("打开 runtime 锁失败：{}", path.display()))?;
    #[cfg(windows)]
    let overlapped = Box::new(unsafe { std::mem::zeroed() });
    let mut lock = ProjectLock {
        file,
        #[cfg(windows)]
        overlapped,
        path,
    };
    imp::try_lock(&mut lock).with_context(|| {
        format!(
            "数据目录已被另一个 runtime 占用：{}（如果上一个进程已被强杀，等它退出或结束孤儿进程后重试）",
            data_dir.display()
        )
    })?;
    Ok(lock)
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{
        LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx, UnlockFileEx,
    };

    use super::ProjectLock;

    pub(super) fn try_lock(lock: &mut ProjectLock) -> io::Result<()> {
        let handle = lock.file.as_raw_handle() as HANDLE;
        let ok = unsafe {
            LockFileEx(
                handle,
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                1,
                0,
                std::ptr::from_mut(lock.overlapped.as_mut()),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn unlock(lock: &mut ProjectLock) {
        let handle = lock.file.as_raw_handle() as HANDLE;
        unsafe {
            UnlockFileEx(
                handle,
                0,
                1,
                0,
                std::ptr::from_mut(lock.overlapped.as_mut()),
            );
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::io;
    use std::os::fd::AsRawFd;

    use super::ProjectLock;

    // flock(2) 的三个常量在 Linux / macOS / BSD 上一致；只碰这三个符号，
    // 不值得为它引 libc（同 hbot-command 的 Landlock 处理）。
    const LOCK_EX: i32 = 2;
    const LOCK_NB: i32 = 4;
    const LOCK_UN: i32 = 8;

    unsafe extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
    }

    pub(super) fn try_lock(lock: &mut ProjectLock) -> io::Result<()> {
        let rc = unsafe { flock(lock.file.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn unlock(lock: &mut ProjectLock) {
        unsafe {
            flock(lock.file.as_raw_fd(), LOCK_UN);
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    use std::io;

    use super::ProjectLock;

    // 其它平台没有实现：宁可拒绝启动，也不假装拿到了“一库一写者”。
    pub(super) fn try_lock(_lock: &mut ProjectLock) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "当前平台没有 runtime 写者锁",
        ))
    }

    pub(super) fn unlock(_lock: &mut ProjectLock) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hbot-project-lock-{name}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    #[test]
    fn a_second_runtime_cannot_lock_the_same_data_dir() {
        let dir = temp_dir("second");
        let first = acquire(&dir).expect("第一个锁");
        let error = acquire(&dir).expect_err("第二个必须失败");
        assert!(
            format!("{error:#}").contains("已被另一个 runtime 占用"),
            "错误要能直接告诉用户原因：{error:#}"
        );
        drop(first);
        acquire(&dir).expect("第一个释放后必须能再拿");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lock_is_released_when_the_holder_drops() {
        let dir = temp_dir("drop");
        let lock = acquire(&dir).expect("拿锁");
        assert!(lock.path().ends_with("runtime.lock"));
        drop(lock);
        acquire(&dir).expect("drop 后必须能再拿");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
