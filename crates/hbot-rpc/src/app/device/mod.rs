//! 设备能力的**进程级登记表**：宿主设置 + 内存里的 live 会话 + 闸门 + 到期结算。
//!
//! ## 为什么是进程级
//!
//! `docs/09-device-capability.md` §4.3 要求"每一次宿主调用都查这个 Arc"，而不是把授权结果
//! 快照进隔离环境：撤销必须立刻生效，快照会让"用户刚点了撤销、脚本还在动鼠标"成为可能。
//! 所以登记表挂在 `AppState` 上，`DeviceGate` 拿的是它的 `Weak`，每个动作都回来问一次。
//!
//! ## 内存与库的分工
//!
//! * **内存**（`sessions`）只放每个 bot **最近一条**会话，是 `device_status` 与闸门的唯一真源；
//!   这样查询不用碰库，闸门也不用为一次鼠标移动去查一次 SQLite。
//! * **库**（`device_sessions`）是历史：授予、撤销、到期各落一行，用来事后查"那天谁开了多久"。
//! * 两者顺序永远是**先落库、再改内存**：写库失败时内存还是旧状态，重启后库里也是旧状态，
//!   两边一致地"没发生"。反过来会出现"库里还是 active、内存说已撤销"，重启就复活了。
//!
//! ## 锁的纪律
//!
//! 只有一把会话锁，而且**同步**（`std::sync::Mutex`）：`DeviceGate::authorize` 是 `&self` 的
//! 同步方法（`hbot-core` 已冻结），注入路径上不能 `.await`。所有落库调用都来自
//! `spawn_blocking`（命令层走 `AppState::blocking`，tick 走 `tokio::task::spawn_blocking`），
//! 所以锁里做同步 SQLite 调用是这条链路上唯一能保证"内存与库同一步"的写法 —— 代价是
//! 一次会话的写库期间同 bot 的闸门要等，这是有意的（同一 bot 不该并发改同一条会话）。
//!
//! 唯一**不**在锁里做 IO 的是审计（[`grants::append_audit`]）：它是"事后能查"而不是
//! "动手的前提"，不能因为写一条审计就把鼠标动作串行化。
//!
//! ## 到期结算
//!
//! 契约（§7）没有自动续期：到期就是到期。结算有两个入口：
//!
//! 1. `AppState::open` 起的 1 秒 tick（[`DeviceRegistry::spawn_expiry_tick`]）—— 正常情况下
//!    由它把状态推到 `expired` 并落库；
//! 2. 闸门发现"已经过了 deadline 但 tick 还没扫到"—— 就地收尾，然后拒绝。
//!
//! tick 持 [`std::sync::Weak`] 而不是 `Arc`：`AppState` 一析构，登记表就没了，下一轮 `upgrade()` 失败
//! 自然退出 —— 不需要 `AppState` 加 `Drop`，也不需要 `tokio_util` 之类的取消令牌。
//!
//! ## 模块边界
//!
//! * `mod.rs`：`DeviceRegistry` 字段、构造、基础访问器和锁守卫；
//! * `session.rs`：`status` / `grant` / `revoke` / `sweep_expired` 与空状态；
//! * `gate.rs`：`DeviceGate` 的 `Weak` 包装和四步判据；
//! * `agent_auth.rs`：Agent 工具授权（会话 + 限速 + 目标进程）；
//! * `policy.rs`：清单声明、生效子能力 / 应用 / 时长；
//! * `settings_watch.rs`：1 秒到期 tick 与 `device.json` 热载。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use hbot_core::{BotId, Clock};
use hbot_store::Store;

use crate::app::events::EventBus;

use grants::LiveSession;

mod agent_auth;
pub mod agent_backend;
pub mod capabilities;
mod gate;
mod grants;
mod policy;
mod session;
pub mod settings;
mod settings_watch;

pub use settings::DeviceSettings;

/// 设备能力的进程级登记表（`AppState` 上唯一的那一个）。
pub struct DeviceRegistry {
    /// 数据目录（`device.json` 在它下面）。
    data_dir: PathBuf,
    /// 当前生效的宿主设置。启动时 [`settings::DeviceSettings::load`] 读一次；之后由
    /// 1 秒 tick 盯着 `device.json` 的 mtime，外部改动会被重新载入（见
    /// [`Self::reload_settings_if_changed`]）。
    settings: RwLock<DeviceSettings>,
    /// `device.json` 上次被观察到的**字节内容**（`None` = 文件不存在 / 读不到）。
    ///
    /// 这是 watcher 的**变更判据**。为什么比字节而不是比 mtime：mtime 的分辨率虽然细，
    /// 但「同一时间戳刻度内的两次写」真实存在（NTFS 上连写两千次有约 2% 落在同一个
    /// 时间戳上，CI 负载高时更容易撞），那一刻只比 mtime 就会**静默漏掉一次改动**——
    /// 文件已经换成了坏 JSON，内存里还是旧设置，用户以为改了没生效。`device.json` 不到
    /// 1 KB 且每秒最多读一次，读全文的代价可以忽略。
    ///
    /// 于是坏文件也只会被处理一次（退回默认 + 广播一条 `device.settings`），不会每秒重放一条。
    settings_bytes: Mutex<Option<Vec<u8>>>,
    /// 每个 bot 最近一条会话（内存真源）。
    sessions: Mutex<HashMap<BotId, LiveSession>>,
    /// 落库用（`device_sessions` / `device_audit`）。
    store: Arc<Store>,
    /// 时间源。`ManualClock` 让到期测试不必真的等 30 分钟。
    clock: Arc<dyn Clock>,
    /// 发 `device.status` 事件。与 `AppState` 用的是同一个 `EventBus`。
    events: Arc<EventBus>,
    /// 当前项目根（闸门用来读 `hbot.json` 的 `permissions.device.sub`）。
    ///
    /// 为什么不是每次去问 `AppState`：`DeviceGate::authorize` 只有 `&self`，拿不到 `AppState`。
    /// 命令层每次进来先把 `AppState::project_root()` 抄进来（[`Self::note_project_root`]）。
    project_root: RwLock<Option<PathBuf>>,
    /// tick 的取消标记（`Drop` 里置位，循环里检查）。
    cancel: Arc<AtomicBool>,
    /// 唤醒 tick 用：`Drop` 之后不用等满 1 秒才发现该退出。
    wake: Arc<tokio::sync::Notify>,
    /// Agent 侧的一秒滑动窗口（`docs/09` §13 问 7）。
    ///
    /// 为什么 Agent 侧要有自己的一份、而不是复用 bot 代码那个「槽位窗口」：
    /// 两条路径各自的窗口实例互不相干——bot 的 isolate 里狂调设备不该吃掉 Agent 的配额，
    /// 反过来也一样。判据实现仍然只有一份（`hbot_core::DeviceRateWindow`）。
    rate: hbot_core::DeviceRateWindow,
}

impl DeviceRegistry {
    /// 建登记表并读一次设置（`<data_dir>/device.json`）。
    ///
    /// 构造过程**不会**失败：设置文件坏掉只退回默认值 + `warn`，不阻塞宿主启动
    /// （与 `hbot-desktop` 的 `DesktopSettings::load` 同口径）。
    pub fn new(
        data_dir: PathBuf,
        store: Arc<Store>,
        clock: Arc<dyn Clock>,
        events: Arc<EventBus>,
    ) -> Self {
        let settings = DeviceSettings::load(&data_dir);
        // 基线字节与"已载入的那份设置"对齐：启动之后才发生的改动才算外部改动。
        let settings_bytes = Mutex::new(settings_watch::settings_bytes_of(&data_dir));
        Self {
            data_dir,
            settings: RwLock::new(settings),
            settings_bytes,
            sessions: Mutex::new(HashMap::new()),
            store,
            clock,
            events,
            project_root: RwLock::new(None),
            cancel: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(tokio::sync::Notify::new()),
            rate: hbot_core::DeviceRateWindow::default(),
        }
    }

    /// 数据目录（`device.json` 所在）。
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// 当前设置的快照（改设置不影响已开的会话，见 `LiveSession::max_actions`）。
    ///
    /// **对已开会话的生效范围**（`device_settings_set` 与 watcher 都是这一条）：会话的
    /// 时长与子能力不追溯（那是用户在不同时刻点头的两次决定），但 `allowedApps` 与总开关
    /// 的**收紧会在下一次设备调用上就生效** —— 闸门的 `host_ceiling_allows` /
    /// `authorize` 每次都重查这份快照。放宽（把名字加回去）不追溯，只影响之后的会话。
    pub fn settings(&self) -> DeviceSettings {
        self.settings_read().clone()
    }

    /// 换一份设置（内存里立即生效；落盘由调用方显式调 [`DeviceSettings::save`]）。
    pub fn replace_settings(&self, settings: DeviceSettings) {
        *self.settings_write() = settings;
    }

    /// 记下当前项目根，供闸门读清单。
    ///
    /// 命令层在每次进入时调用。**已知滞后**：`AppState::open_project` 切换项目时不会经过
    /// 这里（那条路径不在本单元的写域内），所以"刚切到新项目、还没调过任何设备命令"的窗口里，
    /// 闸门读的是上一个项目的清单。安全方向是收紧（旧项目没声明的能力会被拒），
    /// 但反过来"旧项目声明过、新项目没声明"时会多放一个能力 —— 集成阶段建议在
    /// `open_project` 里补一行 `self.device().note_project_root(self.project_root())`。
    pub fn note_project_root(&self, root: Option<PathBuf>) {
        let mut slot = self.project_root_write();
        if *slot != root {
            *slot = root;
        }
    }

    fn settings_read(&self) -> RwLockReadGuard<'_, DeviceSettings> {
        self.settings.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn settings_write(&self) -> RwLockWriteGuard<'_, DeviceSettings> {
        self.settings
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn sessions_read(&self) -> MutexGuard<'_, HashMap<BotId, LiveSession>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sessions_write(&self) -> MutexGuard<'_, HashMap<BotId, LiveSession>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn project_root_read(&self) -> RwLockReadGuard<'_, Option<PathBuf>> {
        self.project_root
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn project_root_write(&self) -> RwLockWriteGuard<'_, Option<PathBuf>> {
        self.project_root
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for DeviceRegistry {
    fn drop(&mut self) {
        // 让 tick 立刻醒来退出，而不是等下一次 interval 到期才发现 Weak 已经死了。
        self.cancel.store(true, Ordering::Relaxed);
        self.wake.notify_waiters();
    }
}

impl std::fmt::Debug for DeviceRegistry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DeviceRegistry")
            .field("data_dir", &self.data_dir)
            .field("settings", &self.settings_read())
            .field("sessions", &self.sessions_read().len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
