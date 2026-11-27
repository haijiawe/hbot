//! 项目 runtime 的宿主生命周期绑定。
//!
//! A 路线下项目 runtime 是桌面宿主的子进程。正常退出走 `shutdown_all()`；但宿主被
//! 任务管理器强杀时不会跑 `Drop`，子进程会变成孤儿并继续占着项目库的写者锁。
//! Windows 用 Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）把子进程绑在宿主上：
//! 宿主进程句柄一关闭（包括强杀），内核就杀掉 job 内所有进程。
//!
//! 其它平台没有等价的强制父死子亡原语；桌面宿主当前只发 Windows 安装包，所以
//! 非 Windows 上这是一个空实现，不能假装有保护。`hbot serve` 自己的
//! `runtime.lock` 仍是“一库一写者”的最后一道闸。

#[cfg(windows)]
mod windows_job {
    use std::io;
    use std::mem::size_of;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

    use tokio::process::Child;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    /// 宿主持有的 Job Object；`Drop` 关闭句柄时内核杀掉 job 内全部进程。
    pub(crate) struct RuntimeJob {
        handle: OwnedHandle,
    }

    // Job 句柄是内核对象，跨线程使用是安全的；`OwnedHandle` 本身已经 Send+Sync，
    // 这里显式写出来只是提醒：不要把它换成裸 HANDLE。
    impl RuntimeJob {
        pub(crate) fn create() -> io::Result<Self> {
            // SAFETY: 两个空指针都是 API 允许的（无安全属性、匿名 Job 对象）。
            let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: raw 刚由 CreateJobObjectW 返回且非空，所有权移交给 OwnedHandle，此前未关闭。
            let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };

            // SAFETY: JOBOBJECT_EXTENDED_LIMIT_INFORMATION 全 POD，零值合法，随后写 LimitFlags。
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: raw 是上面创建成功的句柄；info 是 POD，长度用 size_of 精确给出。
            let ok = unsafe {
                SetInformationJobObject(
                    raw as HANDLE,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { handle })
        }

        /// 把刚启动的子进程放进 job。失败必须拒绝继续启动：没有 job 的 runtime
        /// 会在宿主强杀后变成孤儿，重新打开项目时撞上写者锁。
        pub(crate) fn assign(&self, child: &Child) -> io::Result<()> {
            let raw_child = child.raw_handle().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "项目 runtime 已退出，拿不到进程句柄",
                )
            })?;
            // SAFETY: self.handle 由 create 持有且未关闭；raw_child 在 child 存活期间有效。
            let ok = unsafe {
                windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(
                    self.handle.as_raw_handle() as HANDLE,
                    raw_child as HANDLE,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod windows_job {
    use std::io;

    use tokio::process::Child;

    /// 非 Windows 没有父死子亡的强制绑定；返回一个明确的占位对象，调用方不得
    /// 因此声称“宿主被强杀也不会留孤儿”。
    pub(crate) struct RuntimeJob;

    impl RuntimeJob {
        pub(crate) fn create() -> io::Result<Self> {
            Ok(Self)
        }

        pub(crate) fn assign(&self, _child: &Child) -> io::Result<()> {
            Ok(())
        }
    }
}

pub(crate) use windows_job::RuntimeJob;

#[cfg(all(test, windows))]
mod tests {
    use std::process::Stdio;
    use std::time::Duration;

    use super::*;

    /// Job 的关键语义：句柄一关，job 里的进程被内核杀掉。
    ///
    /// 这条测试直接打原语，不依赖 Tauri/ProjectSupervisor；项目 runtime 的
    /// “宿主被强杀不留孤儿”建立在这条上。
    #[tokio::test]
    async fn closing_the_job_kills_the_assigned_child() {
        let job = RuntimeJob::create().expect("创建 Job");
        let mut child = tokio::process::Command::new("cmd")
            .args(["/C", "ping", "-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("启动测试子进程");
        job.assign(&child).expect("把子进程加入 Job");
        let pid = child.id().expect("子进程有 PID");
        assert!(pid > 0);

        drop(job);
        let started = std::time::Instant::now();
        let _status = tokio::time::timeout(Duration::from_secs(5), child.wait())
            .await
            .expect("Job 关闭后 5 秒内子进程必须退出")
            .expect("等待子进程");
        // `ping -n 30` 自然跑完要 ~29s；被 Job 杀掉才会这么快。Windows 的
        // TerminateProcess 退出码可能是 0，所以“成功退出”不能当判据。
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "子进程不是被 Job 杀的（自然退出至少要 29 秒）"
        );
    }
}
