//! 当前线程的 CPU 时间采样。
//!
//! 每个 QuickJS isolate 都在自己的 OS 线程上跑（`runtime::isolate`），所以
//! `GetThreadTimes` 能给出**这个 isolate** 真正消耗的 CPU，而不是宿主进程总量。
//! 这比“把宿主 CPU 平均分给几个 Bot”可靠：空闲线程不会凭空占份额。
//!
//! 非 Windows 平台返回 `None`；调用方必须把“没有数据”显示成 `—`，不能补 0。

/// 当前线程从启动以来消耗的 CPU 纳秒数（内核 + 用户）。
///
/// 只在 isolate 线程里调用。返回 `None` 表示平台没有实现，或系统调用失败；
/// 这不是 0。
#[cfg(target_os = "windows")]
pub(crate) fn thread_cpu_nanos() -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn to_u64(&self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }

    // SAFETY: 这里的符号声明与 kernel32 的线程时间 API 一致（名称、参数、返回类型
    // 均取自 Windows SDK）；调用方只在 Windows 上、且遵守各函数的前置条件时使用。
    #[link(name = "kernel32")]
    unsafe extern "system" {
        /// `GetCurrentThread` 返回当前线程的伪句柄（值为 -2），不需要关闭。
        fn GetCurrentThread() -> isize;
        fn GetThreadTimes(
            thread: isize,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }

    let mut creation = FileTime::default();
    let mut exit = FileTime::default();
    let mut kernel = FileTime::default();
    let mut user = FileTime::default();
    // SAFETY: 伪句柄属于当前线程；四个 FILETIME 都是本栈上的有效可写内存，
    // 生命周期覆盖整个调用。失败时函数返回 0，不写输出。
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    // FILETIME 的单位是 100ns；换成纳秒。100ns -> 100_000_000 分母的关系是
    // `ticks * 100`，这里直接乘，溢出用 saturating。
    let ticks = kernel.to_u64().saturating_add(user.to_u64());
    Some(ticks.saturating_mul(100))
}

/// 非 Windows：没有线程 CPU 采样，明确返回 `None`。
#[cfg(not(target_os = "windows"))]
pub(crate) fn thread_cpu_nanos() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::thread_cpu_nanos;

    #[test]
    fn sampling_never_panics_and_is_monotonic_when_supported() {
        let before = thread_cpu_nanos();
        let mut spin = 0_u64;
        for index in 0..2_000_000_u64 {
            spin = spin.wrapping_add(index);
        }
        assert!(spin > 0);
        let after = thread_cpu_nanos();
        if let (Some(before), Some(after)) = (before, after) {
            assert!(after >= before, "同一线程的 CPU 时间不能倒退");
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_thread_cpu_time_moves_after_work() {
        let before = thread_cpu_nanos().expect("Windows must sample thread CPU");
        let mut spin = 0_u64;
        for index in 0..10_000_000_u64 {
            // `black_box` 防止优化器把整段循环折叠成常量：测试要制造**真实**的
            // 线程 CPU 时间，否则并行跑全量时可能采到 0 而假红。
            spin = std::hint::black_box(spin.wrapping_add(index));
        }
        std::hint::black_box(spin);
        let after = thread_cpu_nanos().expect("Windows must sample thread CPU");
        assert!(
            after > before,
            "10M 次循环没有让线程 CPU 前进：before={before}, after={after}"
        );
    }
}
