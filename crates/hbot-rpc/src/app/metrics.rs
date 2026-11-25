//! 宿主进程指标（`host_process`）。
//!
//! Bot 与桌面壳在**同一个进程**里，所以这里只给宿主进程的 PID / CPU / 内存。
//! 端口和网络延迟没有通用来源：不在这里用 0 或猜测值补位，UI 对缺失字段显示 `—`。

use std::sync::{Mutex, OnceLock};

use hbot_core::HbotError;
use sysinfo::{Pid, System};

use crate::dto::HostProcessView;

static SYSTEM: OnceLock<Mutex<System>> = OnceLock::new();

/// 采样一次宿主进程。
///
/// 第一次调用会建 `System` 并读全量进程表；之后复用同一实例。CPU 百分比依赖两次
/// 采样区间，刚启动或很久没采样时可能是 0，这不是"没有数据"。
pub fn host_process() -> Result<HostProcessView, HbotError> {
    let pid = Pid::from_u32(std::process::id());
    let system = SYSTEM.get_or_init(|| Mutex::new(System::new_all()));
    let mut system = system
        .lock()
        .map_err(|_| HbotError::internal("宿主进程指标采样器锁已损坏：无法读取 CPU/内存"))?;
    system.refresh_processes();
    let process = system.process(pid).ok_or_else(|| {
        HbotError::internal(format!(
            "宿主进程指标采样器找不到当前进程 pid={}：sysinfo 没有返回这一行",
            pid
        ))
    })?;
    Ok(HostProcessView {
        pid: pid.as_u32(),
        name: process.name().to_owned(),
        cpu_percent: process.cpu_usage(),
        memory_bytes: process.memory(),
        virtual_memory_bytes: process.virtual_memory(),
        uptime_sec: process.run_time(),
    })
}
