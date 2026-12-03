//! 正在运行的 bot 登记表。
//!
//! 一个 bot 从 `bot_start` 到 `bot_stop` 之间是"运行中"：它有一个后台任务（supervisor
//! 的读循环 + 会话队列）和一条停止信号。这里只做**登记**，不实现启动逻辑——启动需要
//! 适配器、执行器、store 三样东西，由 [`crate::app::handlers::bots`] 装配。
//!
//! 为什么不让 `hbot-bot` 自己保存这张表：`hbot-bot` 不认识 `BotId` 之外的进程状态
//! （它被设计成可在测试里跑多个实例），"哪些 bot 在本进程里活着"是应用层的事实。
//!
//! ## 停止顺序
//!
//! `bot_stop` 先发停止信号让 supervisor 停止读取、排空队列、flush outbox，再等它
//! 退出；超过宽限期才 abort。反过来（先 abort）会丢队列里没处理完的消息
//! （`docs/02-architecture.md` §4.5）。
//!
//! ## 启动中的预留（reservation）
//!
//! `bot_start` 是异步的（读配置、连 WS、起 supervisor），两次 `bot_start` 并发进来时
//! 它们都还没 `insert`，只看 `is_running` 会双双通过、最后起两个读循环，同一会话的消息
//! 就会乱序。所以"启动中"也要占位：[`BotRegistry::reserve`] 失败即 -32003，启动结束
//! （成功或失败）都必须 [`BotRegistry::release`]。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use hbot_bot::Supervisor;
use hbot_contract::dto::BotRuntimeEventView;
use hbot_core::{BotId, Timestamp};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use std::sync::Arc;

/// 每个 Bot 最近运行事件的环形上限。
///
/// 这是宿主进程里的「现场」而不是审计日志：20 条足以覆盖一次启动失败、一次
/// 适配器断开和随后的人工停止；更久远的记录去 `logs_tail` 查。落盘仍沿用这个
/// 上限，避免诊断文件无限增长。
pub const BOT_DIAGNOSTIC_EVENT_LIMIT: usize = 20;

/// 项目内诊断文件（相对 `.hbot/`）。
///
/// 只保存最近事件与最后错误，不放日志正文、密钥或会话；跨重启恢复的是
/// `bot_runtime` 本来就会展示的那一份现场。
pub const DIAGNOSTICS_FILE: &str = "bot_diagnostics.json";

/// 一个 Bot 的运行诊断快照。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotDiagnostics {
    /// 最近一条真实错误；正常停止不会清掉它。
    #[serde(default)]
    pub last_error: Option<String>,
    /// 该错误的发生时间。
    #[serde(default)]
    pub last_error_at: Option<Timestamp>,
    /// 最近事件，新的在前。
    #[serde(default)]
    pub events: Vec<BotRuntimeEventView>,
}

/// 诊断文件的磁盘形状；带版本号，后续扩展不误读旧文件。
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedDiagnostics {
    #[serde(default = "diagnostics_version")]
    version: u32,
    #[serde(default)]
    bots: BTreeMap<String, BotDiagnostics>,
}

const fn diagnostics_version() -> u32 {
    1
}

/// 停止一个 bot 时等它自己收尾的宽限期。
pub const STOP_GRACE: Duration = Duration::from_secs(5);

/// 一个运行中的 bot。
pub struct RunningBot {
    /// 平台标识（`onebot11`），日志与状态面板用。
    pub platform: String,
    /// 启动时间。
    pub started_at: Timestamp,
    /// supervisor 本体：`bot_inject` 要借它走"落库 → 入队"的同一条路，
    /// 而不是直接调执行器（那样就绕过了去重与串行）。
    pub supervisor: Arc<Supervisor>,
    /// 这个 bot 的 QuickJS 执行器。读运行指标（isolate 堆占用）时直接问它，
    /// 不走 supervisor 的 trait object；执行器与 supervisor 持有的是同一个
    /// `Arc<SandboxHandler>`。测试里用 fake supervisor 时没有执行器，留 `None`。
    pub executor: Option<Arc<crate::app::runtime::sandbox_handler::SandboxHandler>>,
    /// 停止信号：supervisor 收到后停止读取并排空。
    stop: oneshot::Sender<()>,
    /// 等待停止信号并调用 `supervisor.stop()` 的后台任务。
    task: JoinHandle<()>,
    /// 跟着这个 bot 一起起的辅助任务（目前只有定时器 tick 循环）。
    ///
    /// 与 `task` 分开存：`task` 是优雅停止（等 supervisor 排空），辅助任务只需要在
    /// 停止时被 abort —— 它们的循环体每轮都从零开始，没有要收尾的状态。
    aux: Vec<JoinHandle<()>>,
}

/// 登记表。
#[derive(Default)]
pub struct BotRegistry {
    inner: Mutex<HashMap<BotId, RunningBot>>,
    /// 正在启动（尚未 `insert`）的 bot。
    reserved: Mutex<HashSet<BotId>>,
    /// 已发生的启动次数（诊断用：反复启停不泄漏任务时这个数会长，表不会）。
    starts: AtomicU64,
    /// 已停止 Bot 的错误与最近事件；故意不随 `stop` 删除。
    diagnostics: Mutex<HashMap<BotId, BotDiagnostics>>,
    /// 当前项目的诊断文件；`None` = 还没打开项目 / 测试不落盘。
    persistence: Mutex<Option<PathBuf>>,
    /// 串行化“快照 + 写盘”，避免两个并发事件各自拿到旧快照后互相覆盖。
    persist_lock: Mutex<()>,
}

impl BotRegistry {
    /// 空表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 切换诊断落盘目标，并读取该文件里已有的诊断。
    ///
    /// 一个进程只服务一个当前项目，所以切换项目时内存里的旧诊断必须一起换掉：
    /// 否则 B 项目的 `bot_runtime` 会读到 A 项目同一 `BotId` 的事件。文件不存在、
    /// 读不动或 JSON 坏掉都从空诊断开始，只记 warn；坏文件不会被这里覆盖，直到
    /// 新事件真的发生才重写。
    pub fn attach_persistence(&self, path: Option<PathBuf>) {
        // 与 persist 共用同一把锁：切换项目期间不许旧项目的事件把快照写进新文件。
        let _guard = self
            .persist_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let loaded = path.as_deref().map(load_diagnostics).unwrap_or_default();
        {
            let mut diagnostics = self
                .diagnostics
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            diagnostics.clear();
            diagnostics.extend(loaded);
        }
        *self
            .persistence
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = path;
    }

    /// 把当前诊断原子写入目标文件；没有目标时什么也不做。
    ///
    /// 诊断是旁路观测量：写失败只记 warn，不能让一次启动/聊天因为诊断文件失败
    /// 而改变结果。
    fn persist_diagnostics(&self) {
        // 快照与落盘必须在同一把锁里完成；否则 A 事件先快照、B 事件后快照，
        // 两次写盘的顺序反过来就会把 B 丢掉。`persist_lock` 不参与读路径。
        let _guard = self
            .persist_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let path = self
            .persistence
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(path) = path else {
            return;
        };
        let snapshot: BTreeMap<String, BotDiagnostics> = self
            .diagnostics
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|(id, diagnostics)| (id.to_string(), diagnostics.clone()))
            .collect();
        let document = PersistedDiagnostics {
            version: diagnostics_version(),
            bots: snapshot,
        };
        if let Err(error) = write_diagnostics(&path, &document) {
            tracing::warn!(path = %path.display(), %error, "写 Bot 诊断文件失败");
        }
    }

    /// 占位：从"开始启动"到"登记完成"之间挡住第二次启动。
    ///
    /// 返回 `false` 表示已经在运行或正在启动——调用方应返回 -32003（conflict）。
    pub fn reserve(&self, bot_id: BotId) -> bool {
        if self.is_running(&bot_id) {
            return false;
        }
        self.reserved_lock().insert(bot_id)
    }

    /// 释放占位（启动成功或失败都必须调用）。
    pub fn release(&self, bot_id: &BotId) {
        self.reserved_lock().remove(bot_id);
    }

    /// 是否正在启动。
    pub fn is_reserved(&self, bot_id: &BotId) -> bool {
        self.reserved_lock().contains(bot_id)
    }

    /// 登记一个刚启动的 bot（并释放启动占位）。
    ///
    /// 同一个 `BotId` 已在表里时返回旧的那一条，调用方必须先 [`stop_all`] 或
    /// 自己处理——重复启动同一个 bot 会产生两个读循环，同一会话的消息就会乱序。
    ///
    /// [`stop_all`]: Self::stop_all
    pub fn insert(&self, bot_id: BotId, bot: RunningBot) -> Option<RunningBot> {
        self.starts.fetch_add(1, Ordering::Relaxed);
        self.release(&bot_id);
        self.lock().insert(bot_id, bot)
    }

    /// 是否在运行。
    pub fn is_running(&self, bot_id: &BotId) -> bool {
        self.lock().contains_key(bot_id)
    }

    /// 正在运行的 bot（按启动顺序无关的稳定顺序返回，便于断言）。
    pub fn running(&self) -> Vec<BotId> {
        let mut ids: Vec<BotId> = self.lock().keys().copied().collect();
        ids.sort_by_key(ToString::to_string);
        ids
    }

    /// 正在运行的 supervisor（`bot_inject` 用）。
    pub fn supervisor_of(&self, bot_id: &BotId) -> Option<Arc<Supervisor>> {
        self.lock()
            .get(bot_id)
            .map(|bot| Arc::clone(&bot.supervisor))
    }

    /// 正在运行的那个 bot 的启动时间。
    pub fn started_at(&self, bot_id: &BotId) -> Option<Timestamp> {
        self.lock().get(bot_id).map(|bot| bot.started_at)
    }

    /// 正在运行的 bot 的 isolate 堆占用（字节）与活 isolate 数。
    ///
    /// `None` = 这个 bot 没在跑，或者测试里的 fake supervisor 没挂执行器；
    /// `Some((0, 0))` = 在跑但还没起 isolate，是真实状态。
    pub fn isolate_usage(&self, bot_id: &BotId) -> Option<(u64, u32)> {
        self.lock().get(bot_id).and_then(|bot| {
            bot.executor
                .as_ref()
                .map(|executor| executor.isolate_usage())
        })
    }

    /// 这个 Bot 当前所有活 isolate 的累计 CPU 纳秒。
    ///
    /// `None` = 没有执行器 / 没有活 isolate / 该平台没有线程 CPU 采样；
    /// 调用方必须显示 `—`，不能补 0。
    pub fn isolate_cpu_nanos(&self, bot_id: &BotId) -> Option<u64> {
        self.lock().get(bot_id).and_then(|bot| {
            bot.executor
                .as_ref()
                .and_then(|executor| executor.isolate_cpu_nanos())
        })
    }

    /// 启动次数（含已停止的）。
    pub fn starts(&self) -> u64 {
        self.starts.load(Ordering::Relaxed)
    }

    /// 记一条运行事件（新的在前，最多 [`BOT_DIAGNOSTIC_EVENT_LIMIT`] 条）。
    ///
    /// 只写诊断环，不碰运行表：启动失败时 Bot 还没有 `RunningBot` 可写；
    /// 停止之后也要能回看原因。
    pub fn record_diagnostic(
        &self,
        bot_id: BotId,
        kind: &str,
        message: impl Into<String>,
        at: Timestamp,
    ) {
        let entry = BotRuntimeEventView {
            kind: kind.to_owned(),
            at,
            message: message.into(),
        };
        let mut diagnostics = self
            .diagnostics
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let record = diagnostics.entry(bot_id).or_default();
        record.events.insert(0, entry);
        record.events.truncate(BOT_DIAGNOSTIC_EVENT_LIMIT);
        drop(diagnostics);
        self.persist_diagnostics();
    }

    /// 记一条真实错误：同时追加事件并更新 `last_error`。
    ///
    /// 正常停止不应调用这个；它只用于启动失败、读循环意外结束、适配器/模型报错
    /// 这类需要用户处理的现场。
    pub fn record_diagnostic_error(
        &self,
        bot_id: BotId,
        kind: &str,
        message: impl Into<String>,
        at: Timestamp,
    ) {
        let message = message.into();
        {
            let mut diagnostics = self
                .diagnostics
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let record = diagnostics.entry(bot_id).or_default();
            record.last_error = Some(message.clone());
            record.last_error_at = Some(at);
        }
        self.record_diagnostic(bot_id, kind, message, at);
    }

    /// 读一个 Bot 的诊断快照；从未有过事件时返回空快照。
    pub fn diagnostics(&self, bot_id: &BotId) -> BotDiagnostics {
        self.diagnostics
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(bot_id)
            .cloned()
            .unwrap_or_default()
    }

    /// 清掉一个 Bot 的错误标记（事件历史保留）。
    pub fn clear_last_error(&self, bot_id: &BotId) {
        let mut diagnostics = self
            .diagnostics
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(record) = diagnostics.get_mut(bot_id) {
            record.last_error = None;
            record.last_error_at = None;
        }
        drop(diagnostics);
        self.persist_diagnostics();
    }

    /// 停一个 bot：先发停止信号，宽限期内等它退出，超时才 abort。
    ///
    /// 返回 `false` 表示这个 bot 本来就没在跑（幂等：`bot_stop` 因此可以直接成功）。
    pub async fn stop(&self, bot_id: &BotId) -> bool {
        let Some(RunningBot {
            mut task,
            stop,
            aux,
            ..
        }) = self.lock().remove(bot_id)
        else {
            return false;
        };
        // 辅助任务先 abort：tick 循环每轮都可能持有槽位锁，让它先停下，
        // supervisor 的排空才不会被"定时器正在跑 handler"拖住。
        for handle in aux {
            handle.abort();
        }
        let _ = stop.send(());
        if tokio::time::timeout(STOP_GRACE, &mut task).await.is_err() {
            tracing::warn!(bot = %bot_id, "supervisor 未在宽限期内退出，abort");
            task.abort();
        }
        true
    }

    /// 停掉全部（切项目、退出、重载配置时用）。
    pub async fn stop_all(&self) {
        let ids = self.running();
        for id in ids {
            self.stop(&id).await;
        }
    }

    /// 给已登记的 bot 挂一个辅助任务（目前只有定时器 tick 循环）。
    ///
    /// 返回 `false` 表示这个 bot 已经不在登记表里（停止与挂载赛跑）：调用方应当立刻
    /// abort 自己的循环，否则会留下一个永远没人停的任务。
    pub fn attach_aux(&self, bot_id: &BotId, handle: JoinHandle<()>) -> bool {
        let mut bots = self.lock();
        let Some(bot) = bots.get_mut(bot_id) else {
            return false;
        };
        bot.aux.push(handle);
        true
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<BotId, RunningBot>> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn reserved_lock(&self) -> std::sync::MutexGuard<'_, HashSet<BotId>> {
        self.reserved
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// 读取诊断文件；任何读/解析问题都退回空表，不阻断项目打开。
fn load_diagnostics(path: &Path) -> HashMap<BotId, BotDiagnostics> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return HashMap::new(),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "读 Bot 诊断文件失败，从空诊断开始");
            return HashMap::new();
        }
    };
    let document: PersistedDiagnostics = match serde_json::from_slice(&bytes) {
        Ok(document) => document,
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                %error,
                "Bot 诊断文件不是合法 JSON，从空诊断开始（文件保持原样）"
            );
            return HashMap::new();
        }
    };
    if document.version > diagnostics_version() {
        tracing::warn!(
            path = %path.display(),
            version = document.version,
            supported = diagnostics_version(),
            "Bot 诊断文件版本比当前版本新，按已认识字段读取"
        );
    }
    let mut loaded = HashMap::new();
    for (raw_id, diagnostics) in document.bots {
        match raw_id.parse::<BotId>() {
            Ok(bot_id) => {
                loaded.insert(bot_id, diagnostics);
            }
            Err(error) => {
                tracing::warn!(id = %raw_id, %error, "跳过诊断文件里非法 Bot ID");
            }
        }
    }
    loaded
}

/// 同目录临时文件 + rename；Windows 上目标被短暂占用时有界重试。
fn write_diagnostics(path: &Path, document: &PersistedDiagnostics) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("diagnostics path `{}` has no parent", path.display()),
        )
    })?;
    std::fs::create_dir_all(parent)?;
    let temp = path.with_extension("json.tmp");
    let mut text = serde_json::to_string_pretty(document).map_err(std::io::Error::other)?;
    text.push('\n');
    {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    for attempt in 0..5 {
        match std::fs::rename(&temp, path) {
            Ok(()) => return Ok(()),
            Err(error)
                if attempt < 4
                    && matches!(
                        error.kind(),
                        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::WouldBlock
                    ) =>
            {
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                return Err(error);
            }
        }
    }
    unreachable!("rename retry loop always returns")
}

impl std::fmt::Debug for BotRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BotRegistry")
            .field("running", &self.running())
            .field("starts", &self.starts())
            .finish_non_exhaustive()
    }
}

/// 构造一个运行中的 bot（供 `bot_start` 使用）。
///
/// 它自己 spawn 收尾任务：等 `bot_stop` 的停止信号 → `Supervisor::stop()`（优雅停止：
/// 停止读取 → 排空队列 → flush outbox）。`bot_stop` 只需要发信号并等这个任务。
pub fn running_bot(
    platform: impl Into<String>,
    started_at: Timestamp,
    supervisor: Arc<Supervisor>,
    executor: Option<Arc<crate::app::runtime::sandbox_handler::SandboxHandler>>,
) -> RunningBot {
    let (stop, stopped) = oneshot::channel();
    let bot_id = supervisor.bot_id();
    let stopping = Arc::clone(&supervisor);
    let task = tokio::spawn(async move {
        // `Err` 表示发送端已消失（例如 Registry 被丢弃）：此时按"进程要退了"处理，
        // 照样优雅停止，不要泄漏读循环。
        let _ = stopped.await;
        if let Err(error) = stopping.stop().await {
            tracing::warn!(bot = %bot_id, error = %error, "supervisor 停止时返回错误");
        }
    });
    RunningBot {
        platform: platform.into(),
        started_at,
        supervisor,
        executor,
        stop,
        task,
        aux: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot() -> BotId {
        BotId::from_uuid(uuid::Uuid::nil())
    }

    fn temp_diagnostics_path(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};

        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "hbot-bot-diagnostics-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建测试目录");
        dir.join(DIAGNOSTICS_FILE)
    }

    #[test]
    fn diagnostics_keep_last_error_and_bound_the_event_ring() {
        let registry = BotRegistry::new();
        registry.record_diagnostic_error(
            bot(),
            "start_failed",
            "模型未配置",
            Timestamp::from_unix_millis(10),
        );
        registry.record_diagnostic(
            bot(),
            "started",
            "Bot 已启动",
            Timestamp::from_unix_millis(20),
        );

        let diagnostics = registry.diagnostics(&bot());
        assert_eq!(diagnostics.last_error.as_deref(), Some("模型未配置"));
        assert_eq!(
            diagnostics.last_error_at,
            Some(Timestamp::from_unix_millis(10))
        );
        assert_eq!(diagnostics.events.len(), 2);
        assert_eq!(diagnostics.events[0].kind, "started");

        for index in 0..(BOT_DIAGNOSTIC_EVENT_LIMIT + 5) {
            registry.record_diagnostic(
                bot(),
                "tick",
                format!("事件 {index}"),
                Timestamp::from_unix_millis(100 + index as i64),
            );
        }
        assert_eq!(
            registry.diagnostics(&bot()).events.len(),
            BOT_DIAGNOSTIC_EVENT_LIMIT
        );
    }

    #[test]
    fn a_stopped_bot_keeps_its_diagnostics() {
        let registry = BotRegistry::new();
        registry.record_diagnostic_error(
            bot(),
            "adapter_error",
            "连接被关闭",
            Timestamp::from_unix_millis(1),
        );
        // 诊断环独立于运行表：没有 insert 过 RunningBot 也能读到最后错误。
        assert_eq!(
            registry.diagnostics(&bot()).last_error.as_deref(),
            Some("连接被关闭")
        );
    }

    #[test]
    fn diagnostics_survive_a_new_registry_and_project_switch() {
        let path = temp_diagnostics_path("round-trip");
        let registry = BotRegistry::new();
        registry.attach_persistence(Some(path.clone()));
        registry.record_diagnostic_error(
            bot(),
            "model_error",
            "模型未配置",
            Timestamp::from_unix_millis(42),
        );

        // 模拟同一项目重启：新 registry 从磁盘读回最后错误与事件。
        let restarted = BotRegistry::new();
        restarted.attach_persistence(Some(path.clone()));
        let diagnostics = restarted.diagnostics(&bot());
        assert_eq!(diagnostics.last_error.as_deref(), Some("模型未配置"));
        assert_eq!(diagnostics.events.len(), 1);
        assert_eq!(diagnostics.events[0].kind, "model_error");

        // 切到别的项目时不能把 A 的诊断带过去；切回来再读回 A。
        let other = temp_diagnostics_path("other-project");
        restarted.attach_persistence(Some(other));
        assert!(restarted.diagnostics(&bot()).events.is_empty());
        restarted.attach_persistence(Some(path.clone()));
        assert_eq!(
            restarted.diagnostics(&bot()).last_error.as_deref(),
            Some("模型未配置")
        );

        // 清除错误也要落盘，重启后不能“复活”。
        restarted.clear_last_error(&bot());
        let after_clear = BotRegistry::new();
        after_clear.attach_persistence(Some(path.clone()));
        assert!(after_clear.diagnostics(&bot()).last_error.is_none());
        assert_eq!(after_clear.diagnostics(&bot()).events.len(), 1);

        let _ = std::fs::remove_dir_all(path.parent().expect("测试路径有父目录"));
    }

    #[test]
    fn a_broken_diagnostics_file_starts_empty_and_is_not_overwritten_by_reading() {
        let path = temp_diagnostics_path("broken");
        std::fs::write(&path, b"{ not json").expect("写坏文件");
        let registry = BotRegistry::new();
        registry.attach_persistence(Some(path.clone()));
        assert!(registry.diagnostics(&bot()).events.is_empty());
        assert_eq!(
            std::fs::read_to_string(&path).expect("坏文件保持原样"),
            "{ not json"
        );

        registry.record_diagnostic(
            bot(),
            "started",
            "Bot 已启动",
            Timestamp::from_unix_millis(1),
        );
        let after = BotRegistry::new();
        after.attach_persistence(Some(path.clone()));
        assert_eq!(after.diagnostics(&bot()).events.len(), 1);
        let _ = std::fs::remove_dir_all(path.parent().expect("测试路径有父目录"));
    }

    #[test]
    fn concurrent_diagnostics_writes_do_not_drop_events() {
        use std::sync::Arc;

        let path = temp_diagnostics_path("concurrent");
        let registry = Arc::new(BotRegistry::new());
        registry.attach_persistence(Some(path.clone()));
        let mut threads = Vec::new();
        for index in 0..8 {
            let registry = Arc::clone(&registry);
            threads.push(std::thread::spawn(move || {
                registry.record_diagnostic(
                    bot(),
                    "started",
                    format!("事件-{index}"),
                    Timestamp::from_unix_millis(index),
                );
            }));
        }
        for thread in threads {
            thread.join().expect("并发写线程");
        }

        let reloaded = BotRegistry::new();
        reloaded.attach_persistence(Some(path.clone()));
        let events = reloaded.diagnostics(&bot()).events;
        assert_eq!(events.len(), 8, "并发写不能丢事件：{events:?}");
        let mut messages: Vec<_> = events.into_iter().map(|event| event.message).collect();
        messages.sort();
        let expected: Vec<_> = (0..8).map(|index| format!("事件-{index}")).collect();
        assert_eq!(messages, expected);
        let _ = std::fs::remove_dir_all(path.parent().expect("测试路径有父目录"));
    }
}
