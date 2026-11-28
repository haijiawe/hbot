use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use hbot_core::EventSink;
use tokio::time::MissedTickBehavior;

use crate::dto::Event;

use super::{DeviceRegistry, DeviceSettings};

/// 到期结算的扫描间隔。
///
/// 1 秒是"用户能感知到的及时"与"SQLite 写入次数"的折中：真到期的那一刻最多晚 1 秒才落库，
/// 而闸门自己也会在发现过期时就地拒绝，所以这 1 秒只影响"状态栏什么时候变 expired"。
const SWEEP_INTERVAL: Duration = Duration::from_secs(1);

impl DeviceRegistry {
    /// 起 1 秒 tick（`AppState::open` 调用一次）。
    ///
    /// 每一轮干两件事：把到期会话结算成 `expired`，以及看 `device.json` 的字节内容
    /// 有没有被外部改动（变了就重载设置并广播 `device.settings`，见
    /// [`Self::reload_settings_if_changed`]）。两件事共用同一个 1 秒节拍，不另起任务。
    ///
    /// 持 [`std::sync::Weak`]：`AppState`/登记表一析构就自然退出，不需要额外的关停协议。
    /// 没有异步运行时（某些同步测试直接 `AppState::open`）时只 `warn` 不 panic ——
    /// 到期结算缺席不影响正确性，闸门自己会拒绝过期会话。
    pub fn spawn_expiry_tick(self: &Arc<Self>) {
        let handle = match tokio::runtime::Handle::try_current() {
            Ok(handle) => handle,
            Err(_) => {
                tracing::warn!(
                    "没有异步运行时，设备会话到期结算 tick 未启动（闸门仍会拒绝过期会话）"
                );
                return;
            }
        };
        let registry = Arc::downgrade(self);
        let cancel = Arc::clone(&self.cancel);
        let wake = Arc::clone(&self.wake);
        handle.spawn(async move {
            let mut interval = tokio::time::interval(SWEEP_INTERVAL);
            // 落后就跳过：宁可少扫几轮，不要为了"补扫"把一轮拆成几十次立即触发。
            interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = interval.tick() => {}
                    () = wake.notified() => break,
                }
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let Some(registry) = registry.upgrade() else {
                    break;
                };
                // 一次阻塞任务里做完两件事：到期结算 + 看一眼 `device.json` 的 mtime。
                // 后者是 `device_settings_set` 之外的**另一条生效路径**（用户手改文件、
                // 或另一个窗口写入）：没有它，内存里的设置会一直停在启动时读到的那份。
                let result = tokio::task::spawn_blocking(move || {
                    let swept = registry.sweep_expired();
                    if let Some(settings) = registry.reload_settings_if_changed() {
                        registry.events.emit(Event::DeviceSettings {
                            settings: settings.to_wire(),
                        });
                    }
                    swept
                })
                .await;
                match result {
                    Ok(Ok(_)) => {}
                    Ok(Err(error)) => {
                        tracing::warn!(%error, "设备会话到期结算失败，下一秒重试");
                    }
                    Err(error) => {
                        tracing::warn!(%error, "设备会话到期结算任务被中止");
                    }
                }
            }
        });
    }

    /// 外部改了 `device.json` 就重新载入一份，换掉内存并返回**需要广播的新设置**。
    ///
    /// 判据是**文件字节内容**而不是 mtime：mtime 有「同一时间戳刻度内的两次写」这个
    /// 真实存在的盲区（见 `settings_bytes` 字段的注释），那一刻只比 mtime 会把一次改动
    /// 静默吞掉；而 `device.json` 不到 1 KB、每秒最多读一次，读全文的代价可以忽略。
    /// 也**不引入 `notify`**（新增依赖过不了 `xtask deps` 与体积预算）。文件被删掉 /
    /// 改成坏 JSON 都按 [`DeviceSettings::load`] 的既有口径处理：退回默认（全拒）+ `warn`。
    ///
    /// **只在字节变化时处理一次**：新字节在读文件之前就记账，所以坏文件不会每秒
    /// 重放一条事件（内存里那时已经是默认值，本来也不该再变）。内容与内存里那份相同时
    /// 也不广播 —— 自己刚 `save` 过一份一样的设置时，不值得再推一条 `device.settings`。
    ///
    /// 同步且会阻塞（读文件）：只该从 `spawn_blocking` 或测试里调用。
    pub fn reload_settings_if_changed(&self) -> Option<DeviceSettings> {
        let bytes = settings_bytes_of(&self.data_dir);
        {
            let mut last = self
                .settings_bytes
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if *last == bytes {
                return None;
            }
            // 先记账再读：读失败 / 坏文件也只处理这一次。
            *last = bytes;
        }
        let loaded = DeviceSettings::load(&self.data_dir);
        if loaded == self.settings() {
            return None;
        }
        self.replace_settings(loaded.clone());
        Some(loaded)
    }
}

/// `device.json` 的字节内容；读不到（文件不存在 / 权限）就是 `None`。
///
/// 读失败不再区分原因：watcher 的语义是"看着变过就重读一次"，而真正的读失败由
/// [`DeviceSettings::load`] 自己 `warn`（它会把默认值退回并留痕）。
pub(super) fn settings_bytes_of(data_dir: &Path) -> Option<Vec<u8>> {
    std::fs::read(DeviceSettings::path(data_dir)).ok()
}
