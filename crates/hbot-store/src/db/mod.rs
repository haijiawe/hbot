//! 连接、PRAGMA、单 db 线程与只读连接。
//!
//! ## 为什么是“一个写线程 + 只读连接”
//!
//! `rusqlite` 是同步 API，SQLite 的写事务本身也只能串行。`docs/02-architecture.md` §7、§10
//! 要求：写走**专用 `std::thread` + 有界 mpsc**，读用独立连接。这样做的收益：
//!
//! * 写永不占用 tokio worker（`AGENTS.md` §5：阻塞操作不放 reactor）；
//! * 写队列有界（[`WRITE_QUEUE_CAPACITY`]），满时对上游施加背压而不是无限增长；
//! * 读路径不排队等写，`busy_timeout` 只影响真正争锁的那一条语句。
//!
//! ## 两条读路径（有意不同，改动前先读这段）
//!
//! 1. [`Store::get_bot`] / [`Store::list_bots`] 走**只读连接池**（WAL 下读不阻塞写），
//!    适合 UI/状态面板这种“随时可读、不必看到刚入队写”的查询；
//! 2. 续发/排空类读（[`Store::list_pending_outbound`]、[`Store::list_unprocessed_inbound`]、
//!    [`Store::count_pending_outbound`] 等）走**db 线程**，与写排队同序——调用方读到的一定
//!    包含自己在这之前入队的写，避免“刚 enqueue 完立刻 list 却是空的”这种续发漏写。
//!
//! 代价：第 2 类读会排在已入队的写后面。单 bot 每秒几十条消息时这是亚毫秒级；若将来出现
//! 长事务导致读饥饿，再把这几个查询迁到只读连接池（必须同时接受“可能看不到刚入队写”）。
//!
//! ## 调用约定（重要）
//!
//! 本 crate 的公开方法**全是同步阻塞**的。异步调用方必须把它们放进
//! `tokio::task::spawn_blocking`，不要在 async 任务里直接调用——否则会把 tokio worker
//! 卡住，表现为 Agent 流式输出停顿（`docs/02-architecture.md` §7 复核补充）。

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::error::{Result, StoreError};
use crate::ids::{BotId, ConversationId, InboundId, JobId, OutboundId, ProjectId, WaitId};
use crate::migrations;
use crate::models::{
    BOT_STATUSES, Bot, BotFeatureRow, BotStatusRow, Conversation, DeviceAuditRow, DeviceSessionRow,
    HistoryRow, InboundReplayRow, InboundRow, InspectionAlertState, JobRow, KvRow, LogRow,
    NewAgentLog, NewDeviceAudit, NewDeviceSession, NewInbound, NewJob, NewKvEntry, NewLog,
    NewOutbound, NewWait, OutboundRow, OutboundTarget, Project, WaitRow, is_valid_bot_status,
};
use crate::repositories;
use crate::startup_trace;

/// 写/读连接统一的忙等窗口（毫秒）：遇到锁时最多重试 5s，再报 `SQLITE_BUSY`。
pub const BUSY_TIMEOUT_MS: u32 = 5_000;

/// 只读连接数量（`docs/02-architecture.md` §7 建议 2–4）。
///
/// `pub(crate)`：启动路径的回归闸门要按它断言"只开 1 条写连接 + 这么多条只读连接"
/// （`crate::tests::startup_opens_only_the_writer_and_read_connections`）。
pub(crate) const READ_CONNECTIONS: usize = 2;

/// 写队列容量。满载时 `send` 阻塞，形成背压（`AGENTS.md` §5：通道一律有界）。
const WRITE_QUEUE_CAPACITY: usize = 1_024;

/// WAL 模式的规范化名字，用于校验 `PRAGMA journal_mode` 的返回值。
const JOURNAL_MODE_WAL: &str = "wal";

mod api;
mod ops;
mod thread;

use ops::{Reply, StoreOp};
use thread::store_loop;

/// SQLite 存储句柄：一个 db 线程 + 一个小只读连接池。
///
/// 克隆无意义（`Store` 内含通道与线程句柄），共享请用 `Arc<Store>`。
pub struct Store {
    // 字段顺序即析构顺序：先停 db 线程并 join，再关只读连接。
    ops: Mutex<Option<SyncSender<StoreOp>>>,
    ops_thread: Mutex<Option<JoinHandle<()>>>,
    reads: ReadPool,
}

impl Store {
    /// 把操作投递给 db 线程并等回复。
    ///
    /// `op` 在持有通道锁时构造，保证 `Shutdown` 之后不会再有请求入队。
    /// 阻塞到 db 线程执行完为止——**异步上下文里必须包 `tokio::task::spawn_blocking`**，
    /// 否则会占住 tokio worker（见 crate 文档）。
    #[must_use = "操作结果必须检查，否则失败会被静默丢掉"]
    fn submit<T>(&self, op: impl FnOnce(Reply<T>) -> StoreOp) -> Result<T> {
        let (reply_sender, reply_receiver) = mpsc::sync_channel(1);
        {
            let guard = self
                .ops
                .lock()
                .map_err(|_| StoreError::Poisoned("store op channel"))?;
            let sender = guard.as_ref().ok_or(StoreError::WriterStopped)?;
            sender
                .send(op(reply_sender))
                .map_err(|_| StoreError::WriterStopped)?;
        }
        reply_receiver
            .recv()
            .map_err(|_| StoreError::WriterStopped)?
    }

    /// 在只读连接上执行一次查询。
    ///
    /// 同样阻塞——异步上下文里必须包 `tokio::task::spawn_blocking`。
    #[must_use = "查询结果必须检查，否则读失败会被静默丢掉"]
    fn read<T>(&self, read: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        self.reads.with(read)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        // 先让 db 线程处理完已排队的操作并退出，再关闭只读连接（字段顺序保证后者）。
        match self.ops.lock() {
            Ok(mut guard) => {
                if let Some(sender) = guard.take()
                    && sender.send(StoreOp::Shutdown).is_err()
                {
                    tracing::debug!("store op channel already closed before shutdown");
                }
            }
            Err(poisoned) => {
                tracing::warn!("store op channel lock poisoned: {}", poisoned.to_string())
            }
        }

        match self.ops_thread.lock() {
            Ok(mut guard) => {
                if let Some(handle) = guard.take()
                    && handle.join().is_err()
                {
                    tracing::warn!("store db thread panicked");
                }
            }
            Err(poisoned) => {
                tracing::warn!("store db thread lock poisoned: {}", poisoned.to_string())
            }
        }
    }
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("read_connections", &READ_CONNECTIONS)
            .field("busy_timeout_ms", &BUSY_TIMEOUT_MS)
            .finish_non_exhaustive()
    }
}

/// 简单轮转的只读连接池：连接数固定，`Mutex<Connection>` 保证一次只被一条查询使用。
struct ReadPool {
    connections: Vec<Mutex<Connection>>,
    next: AtomicUsize,
}

impl ReadPool {
    /// `connections` 必须非空；本类型只在 `Store::open` 内以固定数量构造。
    fn new(connections: Vec<Mutex<Connection>>) -> Self {
        Self {
            connections,
            next: AtomicUsize::new(0),
        }
    }

    fn with<T>(&self, read: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let index = self.next.fetch_add(1, Ordering::Relaxed) % self.connections.len();
        let guard = self.connections[index]
            .lock()
            .map_err(|_| StoreError::Poisoned("read connection"))?;
        read(&guard)
    }
}

// 当前测试线程上打开过的连接数（仅 `cfg(test)` 编译）。
//
// 为什么需要这个探针：ADR-0002 §4 的启动预算靠"ready 之前只开必要连接"兜住，
// 而多开几条连接没有任何可观察的输出——功能测试照样全绿，只是 ready 晚几毫秒。
// 用它把"顺手加个预热连接/连接池"挡在启动路径外面（`crate::tests` 里断言）。
//
// 计到**线程本地**而不是全局 `AtomicUsize`：store 的单元测试是并行跑的，
// 别的测试同时 `Store::open` 会把全局计数抬高，断言就变成 flaky 的。
#[cfg(test)]
thread_local! {
    static CONNECTION_OPENS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 记一次连接打开（仅测试）。在 [`open_connection`] 里 `Connection::open` 成功之后调用。
#[cfg(test)]
fn note_connection_open() {
    CONNECTION_OPENS.with(|count| count.set(count.get() + 1));
}

/// 当前线程已打开的连接数（仅测试）。
#[cfg(test)]
pub(crate) fn connection_opens_on_this_thread() -> usize {
    CONNECTION_OPENS.with(|count| count.get())
}

/// 清零当前线程的连接计数（仅测试，断言前调用）。
#[cfg(test)]
pub(crate) fn reset_connection_opens_on_this_thread() {
    CONNECTION_OPENS.with(|count| count.set(0));
}

/// 打开一个连接并施加本层的 PRAGMA 契约。
///
/// `role` 只用于启动计时（`role=writer` / `role=read0` / `role=read1`），不参与逻辑。
pub(crate) fn open_connection(path: &Path, role: &'static str) -> Result<Connection> {
    let phase = startup_trace::Phase::start("store_conn_open");
    let connection = Connection::open(path)?;
    #[cfg(test)]
    note_connection_open();
    phase.done_with(role);

    // 先给忙等窗口，再切 WAL：切 journal_mode 需要短暂排他，否则并发启动会直接 SQLITE_BUSY。
    let phase = startup_trace::Phase::start("store_conn_wal");
    connection.execute_batch(&format!("PRAGMA busy_timeout = {BUSY_TIMEOUT_MS};"))?;

    let journal_mode: String =
        connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    if !journal_mode.eq_ignore_ascii_case(JOURNAL_MODE_WAL) {
        return Err(StoreError::JournalMode {
            actual: journal_mode,
        });
    }
    phase.done_with(role);

    // synchronous 与 foreign_keys 都是“每连接”设置，必须对每个连接显式施加。
    let phase = startup_trace::Phase::start("store_conn_pragmas");
    connection.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;
    phase.done_with(role);

    Ok(connection)
}

/// Unix 毫秒。仅用于迁移记账；业务时间一律由调用方传入，便于测试注入。
pub(crate) fn now_unix_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX),
        // 系统时钟早于 1970：退化成 0，不让记账逻辑 panic。
        Err(_) => 0,
    }
}
