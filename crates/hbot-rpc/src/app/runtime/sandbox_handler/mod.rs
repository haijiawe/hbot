//! [`HandlerExecutor`] 的真实现：把一条消息编译 + 丢进 QuickJS isolate，再把
//! `ctx.reply()` 的结果送回 outbox。
//!
//! ## 数据流（与 `docs/02-architecture.md` §6.3 对齐）
//!
//! ```text
//! MessageCtx ─► 事件 JSON ─► worker[k]（每 bot ≤2 个 isolate）─► Sandbox::dispatch
//!                                                                   │
//!                      replies ─► mpsc<OutboundRequest> ─► Supervisor::send ─► outbox
//!                      logs    ─► 日志表 + Event::RunLog
//! ```
//!
//! ## 模块结构
//!
//! * `assembly.rs`：装配参数与能力端口（谁必须被接进来）；
//! * `compile.rs`：编译与 isolate 生命周期（代码变了怎么办）；
//! * `hot.rs`：热重载状态机（纯状态转换，不碰 I/O）；
//! * `tests.rs`：单元测试。
//!
//! ## 三条硬约束
//!
//! 1. **编译与 dispatch 都是阻塞的**（SWC 解析 + QuickJS 单线程运行时），必须走
//!    `tokio::task::spawn_blocking`，否则会把整个 tokio reactor 卡住。
//! 2. **会话亲和**：`conversation_id` 稳定哈希到固定 worker，同一会话永远落在同一个
//!    isolate 上（§6.3）；一个 worker 同时只跑一个 dispatch，所以同会话不可能并发。
//! 3. **不绕过沙箱**：沙箱起不来、handler 超时一律返回真错误，让 supervisor 不标记
//!    inbound 已处理（重启后可重放）。不要在这里"先回个 ok 让它过"。
//!
//! ## 内容指纹（D1：热路径零内容读）
//!
//! 判断"代码变了没有"用的是 [`FingerprintCache`]：元数据 TTL（默认 2s）内只 `stat`，
//! 内容地板（默认 5s）才重读文件内容。**稳态每条消息不读任何文件内容**——
//! 旧实现每条消息都 `blake3` 全部源码，1000 msg/min 就是每分钟几万次文件读。
//! 盲区与兜底写在 [`crate::app::runtime::fingerprint_cache`] 的模块文档里。
//!
//! ## 热重载语义（D2：§6.2 / §6.4）
//!
//! * **编译失败不换版本**：记 error 日志（日志表 + `Event::RunLog`），继续用上一次编译
//!   成功的项目服务；`onMessage` 不失败（否则一个错别字会让之后每条消息都失败）。
//! * **第一次编译就失败**（还没有任何可用版本）：这条消息确实处理不了，返回真错误让它
//!   保持未处理并在修好代码后重试，错误文案里明确写出这一点。
//! * **去抖 300ms**：连续保存只编译一次（[`HOT_RELOAD_DEBOUNCE`]）。
//! * **崩溃预算**：同一指纹连续 3 次 isolate 崩溃就停止自动重启，写 error 日志与事件，
//!   改代码（新指纹）自动重置（[`CRASH_BUDGET_LIMIT`]，风格对齐 `queue.rs` 的
//!   `FailureTracker`）。

mod assembly;
mod compile;
mod hot;
mod tick;

pub use assembly::{DeviceAssembly, SandboxCapabilities, SandboxHandlerConfig};

use compile::Worker;
#[cfg(test)]
use hot::CrashBudget;
use hot::HotReload;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hbot_bot::{EventSource, HandlerExecutor, MessageCtx, OutboundRequest, event_json};
use hbot_code::{CodeError, CompiledProject, Limits};
use hbot_core::{BotId, Clock, EventSink, HbotError};
use hbot_store::{NewLog, Store};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::app::debug::DebugRegistry;
use crate::app::debug::sink::BotDebugSink;
use crate::app::runtime::fingerprint_cache::FingerprintCache;
use crate::app::runtime::waits::declared_session;
use crate::app::{EventBus, store_failed};
use crate::dto::{Event, LogLevel};

/// 每个 bot 最多几个 isolate（§6.3：默认 2 个 worker）。
///
/// 2 个 isolate = 2×32 MiB 堆上限；再多只会放大会话争抢 CPU 的窗口，不会提高吞吐
/// （一个 bot 的流量本质上是一个群/一个私聊的串行对话）。
pub const MAX_ISOLATES: usize = 2;

/// 回复通道容量。outbox 自己是串行单 worker，这里只负责解耦
/// "handler 产出一个回复" 与 "发送器把它写进 outbound 表"。
pub const REPLY_CAPACITY: usize = 64;

/// 热重载去抖窗口（§6.4）。
///
/// 编辑器的连番保存（或"保存全部"）在 300ms 内会连续改变指纹；每次变化都编译 + 预热新
/// isolate 是纯浪费。新指纹第一次被观测到后先等这么久，再取**当次**指纹编译一次。
pub const HOT_RELOAD_DEBOUNCE: Duration = Duration::from_millis(300);

/// 同一指纹允许的连续 isolate 崩溃次数（§6.4：连续 3 次就停止自动重启）。
pub const CRASH_BUDGET_LIMIT: u32 = 3;

/// 定时器 tick 的宿主侧周期（1 秒）。
///
/// 与 `hbot-code` 的 [`hbot_code::timer::TICK`] 是**同一个值**：那边是计划表最小间隔
/// （`MIN_INTERVAL_MS`）的地板价，这边是宿主的轮询周期。轮询周期比最小间隔大，就等于
/// 让所有小间隔计划系统性迟到，所以两者必须相等；取值只在这里定义一次。
pub const TICK_INTERVAL: Duration = hbot_code::timer::TICK;

/// 一次作业 tick 最多认领几条。
///
/// 与定时器不同：定时器的"一批"由计划表长度决定（最多 16），作业的到期行可能有几百条。
/// 每认领一条就占住一个 isolate 跑一路（最长 10 分钟），所以一拍最多取
/// [`MAX_ISOLATES`] 条 —— 再多也只是排队等下一拍，而不是把 isolate 队列撑爆。
pub const JOB_CLAIM_LIMIT: u32 = MAX_ISOLATES as u32;

/// 一次等待 tick 最多结算几条超时。
///
/// 与 `JOB_CLAIM_LIMIT` 不同，这里**不**受 isolate 数限制：结算一条超时只是改一行并
/// 写一行日志，不占 isolate。取 32 是为了让「一秒内能记完的日志行」有个上界。
pub const WAIT_EXPIRE_LIMIT: u32 = 32;

/// QuickJS 沙箱执行器（每 bot 一个实例）。
pub struct SandboxHandler {
    bot_id: BotId,
    project_root: std::path::PathBuf,
    limits: Limits,
    store: Arc<Store>,
    events: Arc<EventBus>,
    clock: Arc<dyn Clock>,
    replies: mpsc::Sender<OutboundRequest>,
    /// 内容指纹缓存（D1：稳态零内容读）。
    fingerprints: Arc<FingerprintCache>,
    /// 热重载状态（D2：旧版本兜底 / 去抖 / 崩溃预算）。
    hot: Mutex<HotReload>,
    /// 编译串行化：并发消息同时发现缓存失效时，只让一个去编译，其余等结果。
    compile_lock: tokio::sync::Mutex<()>,
    /// 去抖窗口（生产恒为 [`HOT_RELOAD_DEBOUNCE`]；测试可缩短以免拖慢用例）。
    debounce: Duration,
    /// 真正执行过几次编译（测试断言"连番保存只编译一次"用）。
    compiles: AtomicU64,
    workers: Vec<tokio::sync::Mutex<Option<Worker>>>,
    /// 每个 worker 槽位最近一次成功执行后的 QuickJS `malloc_size`（字节）。
    ///
    /// 读侧（`bot_runtime` / 巡检）只拿这个缓存，**不**在 UI 线程上发
    /// `Sandbox::memory()` 命令：那会排队等当前 dispatch，既慢又可能把面板拖住。
    /// 未执行的槽位保持 0；是否算作"活 isolate"看 `worker_live`。
    worker_memory: Vec<AtomicU64>,
    /// 每个 worker 槽位是否有活 isolate。与 `workers[i]` 的 `Some` 同步维护，
    /// 这样读侧不用等槽位锁，busy 的 isolate 也不会从统计里消失。
    worker_live: Vec<AtomicBool>,
    /// 每个 worker 槽位共用的 CPU 计数器；换 isolate 时复用，不因换线程清零。
    ///
    /// `hbot-code` 的 worker 线程在每条命令前后采样本线程 CPU，累加到
    /// 这个原子量。读侧不跨线程读 `GetThreadTimes`，也不碰槽位锁。
    worker_cpu: Vec<Arc<AtomicU64>>,
    /// 调试登记表：新 isolate 出生时从这里取断点，dispatch 时把
    /// [`BotDebugSink`] 挂上去（§6.5.1）。
    ///
    /// 存的是进程级单例（[`crate::app::debug::registry`]），不是配置注入的字段：
    /// [`SandboxHandlerConfig`] 由 `commands::bots` 用完整结构体字面量构造，那条装配缝
    /// 属于别的单元（见 `crate::app::debug` 的模块文档）。
    debug: Arc<DebugRegistry>,
    /// 设备能力的闸与后端（§11.1 的"装配方必须调两个方法"）。
    ///
    /// `None` = 这台宿主没有装配设备能力（测试、`hbot-bench`、以及任何没走
    /// `AppState::start_bot` 的路径）。此时生成代码里 `ctx.device.*` 每次调用都回
    /// `HBOT_DEVICE_UNAVAILABLE`，**不是**静默成功。
    ///
    /// 存的是 `Arc<dyn …>`，在**每次新建 isolate 时**才装进沙箱（`:509` 那段），
    /// 这样热重载换版本时会连白名单一起重读（清单可能刚被 Agent 改过）。
    device: Option<DeviceAssembly>,
    /// 状态能力（`ctx.kv` / `ctx.history`）的装配工厂（`None` = 未装配）。
    ///
    /// 在**每次新建 isolate 时**才调 `handles()` 并 `set_state`（下面 `worker` 那段），
    /// 所以清单里 `capabilities.state` 的改动会在热重载后生效。
    state: Option<Arc<dyn crate::app::state::StateSource>>,
    /// 智能能力（`ctx.ai.complete`）的装配工厂（`None` = 未装配）。
    ///
    /// 与 [`Self::state`] 同一条纪律：在**每次新建 isolate 时**才调 `client()` 并
    /// `set_ai`，所以清单里 `capabilities.ai` 的改动会在热重载后生效。
    ai: Option<Arc<dyn crate::app::ai::AiSource>>,
    /// 作业能力的入队端口（`None` = 未装配，`ctx.jobs.enqueue` 报 `HBOT_JOBS_UNAVAILABLE`）。
    ///
    /// 与 [`Self::state`] 同一条纪律：**每次新建 isolate 时**才 `set_jobs`，所以清单里
    /// `capabilities.jobs` 的改动会在热重载后生效。
    jobs: Option<Arc<crate::app::runtime::jobs::StoreJobQueue>>,
    /// 会话等待端口（`None` = 未装配，`ctx.session.*` 报 `HBOT_SESSION_UNAVAILABLE`）。
    ///
    /// 与其它能力同一条纪律：**每次新建 isolate 时**才 `set_session`，所以清单里
    /// `capabilities.state.session` 的改动会在热重载后生效。
    waits: Option<Arc<crate::app::runtime::waits::StoreWaitQueue>>,
    /// 出站端口（`None` = 未装配，`ctx.send` / `ctx.notify` 报 `HBOT_SEND_UNAVAILABLE`）。
    ///
    /// 与其它能力同一条纪律：**每次新建 isolate 时**才 `set_egress`，所以清单里
    /// `capabilities.send` / `capabilities.notify` 的改动会在热重载后生效。
    send: Option<Arc<dyn hbot_code::send::SendQueue>>,
    /// SQL 后端（`None` = 未装配，`ctx.sql.*` 报 `HBOT_SQL_UNAVAILABLE`）。
    ///
    /// 与其它能力同一条纪律：**每次新建 isolate 时**才 `set_sql`，所以清单里
    /// `capabilities.state.sql` 的改动会在热重载后生效。
    sql: Option<Arc<crate::app::runtime::sql::StoreSqlBackend>>,
    /// 文件端口（`None` = 未装配，`ctx.files.*` 报 `HBOT_FILE_UNAVAILABLE`）。
    ///
    /// 与其它能力同一条纪律：**每次新建 isolate 时**才 `set_files`，所以清单里
    /// `capabilities.state.files` 的改动会在热重载后生效。
    files: Option<Arc<crate::app::runtime::files::ProjectFiles>>,
}

impl SandboxHandler {
    /// 用装配参数构造（不编译、不建 isolate：第一条消息到来时才做）。
    pub fn new(config: SandboxHandlerConfig) -> Self {
        let fingerprints = Arc::new(FingerprintCache::new(config.project_root.clone()));
        let workers = (0..MAX_ISOLATES)
            .map(|_| tokio::sync::Mutex::new(None))
            .collect();
        let worker_memory = (0..MAX_ISOLATES).map(|_| AtomicU64::new(0)).collect();
        let worker_live = (0..MAX_ISOLATES).map(|_| AtomicBool::new(false)).collect();
        let worker_cpu = (0..MAX_ISOLATES)
            .map(|_| Arc::new(AtomicU64::new(0)))
            .collect();
        let SandboxCapabilities {
            state,
            ai,
            jobs,
            waits,
            send,
            sql,
            files,
            device,
        } = config.capabilities;
        Self {
            bot_id: config.bot_id,
            project_root: config.project_root,
            limits: config.limits,
            store: config.store,
            events: config.events,
            clock: config.clock,
            replies: config.replies,
            fingerprints,
            hot: Mutex::new(HotReload::default()),
            compile_lock: tokio::sync::Mutex::new(()),
            debounce: HOT_RELOAD_DEBOUNCE,
            compiles: AtomicU64::new(0),
            workers,
            worker_memory,
            worker_live,
            worker_cpu,
            debug: crate::app::debug::registry(),
            device,
            state,
            ai,
            jobs,
            waits,
            send,
            sql,
            files,
        }
    }

    /// 这个 Bot 当前所有活 isolate 的堆占用（字节）与 isolate 数。
    ///
    /// 只读缓存：`worker_memory[i]` 是第 i 个槽位最近一次成功执行的
    /// QuickJS `malloc_size`，`worker_live[i]` 由创建 / 回收路径同步维护。
    /// 没有活 isolate 时返回 `(0, 0)`——这是真实状态，不是缺数据。
    pub fn isolate_usage(&self) -> (u64, u32) {
        let mut bytes = 0_u64;
        let mut count = 0_u32;
        for (memory, live) in self.worker_memory.iter().zip(&self.worker_live) {
            if live.load(Ordering::Acquire) {
                count = count.saturating_add(1);
                bytes = bytes.saturating_add(memory.load(Ordering::Relaxed));
            }
        }
        (bytes, count)
    }

    /// 这个 Bot 当前所有活 isolate 线程累计消耗的 CPU 纳秒。
    ///
    /// 每个 isolate 在独立 OS 线程上跑，所以这是**真正按 Bot 拆分**的 CPU，
    /// 不是宿主进程总量。只统计命令循环里的执行（不含宿主 UI、编译、DB）；没有
    /// 活 isolate 或非 Windows 平台返回 `None`，不要当 0。
    pub fn isolate_cpu_nanos(&self) -> Option<u64> {
        if !cfg!(target_os = "windows") {
            return None;
        }
        let mut nanos = 0_u64;
        let mut count = 0_u32;
        for (cpu, live) in self.worker_cpu.iter().zip(&self.worker_live) {
            if live.load(Ordering::Acquire) {
                count = count.saturating_add(1);
                nanos = nanos.saturating_add(cpu.load(Ordering::Relaxed));
            }
        }
        (count > 0).then_some(nanos)
    }

    /// 标记槽位有活 isolate；新 isolate 的堆从 0 开始，等第一次执行后再采样。
    ///
    /// CPU 计数器**故意不清零**：它按 Bot 本轮运行累计（分母是 Bot 的
    /// `uptime`，不是这个 isolate 的年龄）。换 isolate 只是换线程，旧线程已经
    /// 消耗的 CPU 仍属于这个 Bot；在这里清零会让热重载后的平均 CPU 突然变小。
    fn isolate_started(&self, index: usize) {
        if let Some(memory) = self.worker_memory.get(index) {
            memory.store(0, Ordering::Relaxed);
        }
        if let Some(live) = self.worker_live.get(index) {
            live.store(true, Ordering::Release);
        }
    }

    /// 标记槽位的 isolate 已回收（或即将回收）。
    ///
    /// CPU 不清零，理由同 [`Self::isolate_started`]：崩溃/替换前已经跑掉的
    /// CPU 是真实成本，不能从平均占用里抹掉。
    fn isolate_stopped(&self, index: usize) {
        if let Some(live) = self.worker_live.get(index) {
            live.store(false, Ordering::Release);
        }
        if let Some(memory) = self.worker_memory.get(index) {
            memory.store(0, Ordering::Relaxed);
        }
    }

    /// 记录一次成功执行的堆采样。失败路径不更新：isolate 可能已经死了，
    /// 保留上一次成功读数比写入一个坏的 0 更诚实。
    fn note_memory(&self, index: usize, report: hbot_code::MemoryReport) {
        if let Some(memory) = self.worker_memory.get(index) {
            let bytes = u64::try_from(report.heap_bytes.max(0)).unwrap_or(u64::MAX);
            memory.store(bytes, Ordering::Relaxed);
        }
    }

    /// 覆盖去抖窗口（测试用；生产不要调，§6.4 的 300ms 是验过的值）。
    pub fn with_debounce(mut self, debounce: Duration) -> Self {
        self.debounce = debounce;
        self
    }

    /// 覆盖指纹缓存的两个 TTL（测试用）。
    ///
    /// 生产恒为 [`DEFAULT_METADATA_TTL`]（2s）/ [`DEFAULT_CONTENT_FLOOR`]（5s）。用例里把
    /// 元数据 TTL 设成零（每轮都 stat）可以把"改文件后多久被看见"从秒级压到即时，否则每个
    /// 改文件的用例都要真等 2 秒。
    #[cfg(test)]
    pub fn with_fingerprint_ttls(
        mut self,
        metadata_ttl: Duration,
        content_floor: Duration,
    ) -> Self {
        self.fingerprints = Arc::new(FingerprintCache::with_ttls(
            self.project_root.clone(),
            metadata_ttl,
            content_floor,
        ));
        self
    }

    /// 测试用：累计读过的文件内容次数（D1「稳态零内容读」的观测点）。
    #[cfg(test)]
    pub fn content_reads(&self) -> u64 {
        self.fingerprints.content_reads()
    }

    /// 项目根（诊断用）。
    pub fn project_root(&self) -> &std::path::Path {
        &self.project_root
    }

    /// 已执行编译次数（测试观测点：[`FingerprintCache::content_reads`] 的编译侧对应物）。
    pub fn compile_count(&self) -> u64 {
        self.compiles.load(Ordering::Relaxed)
    }

    /// 当前项目内容指纹（走 [`FingerprintCache`]，稳态不读内容）。
    async fn fingerprint(&self) -> Result<String, HbotError> {
        let cache = Arc::clone(&self.fingerprints);
        tokio::task::spawn_blocking(move || cache.current())
            .await
            .map_err(|error| {
                HbotError::internal(format!(
                    "计算项目指纹任务失败（bot {}）：{error}",
                    self.bot_id
                ))
            })?
    }

    /// 把 `EventOutcome.logs` 落到日志表并推 `RunLog` 事件。
    ///
    /// 日志写失败不改变 handler 结果（回复已经产出），但必须留痕——不许静默吞。
    pub(super) async fn record_logs(&self, logs: Vec<String>) {
        if logs.is_empty() {
            return;
        }
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let at = self.clock.now().unix_millis();
        // 落库用副本：`lines` 之后还要拿去推 `RunLog`，不能 move 进阻塞任务。
        let to_write = logs.clone();
        let written = tokio::task::spawn_blocking(move || {
            for line in &to_write {
                store.append_log(NewLog {
                    bot_id,
                    level: "info".to_owned(),
                    line: line.clone(),
                    at,
                })?;
            }
            Ok::<(), hbot_store::StoreError>(())
        })
        .await;
        match written {
            Err(error) => tracing::error!(bot = %bot_id, error = %error, "日志写入任务失败"),
            Ok(Err(error)) => {
                tracing::error!(bot = %bot_id, error = %store_failed(error), "日志写入失败");
            }
            Ok(Ok(())) => {}
        }
        let at = self.clock.now();
        for line in logs {
            self.events.emit(Event::RunLog {
                bot_id,
                level: LogLevel::Info,
                line,
                at,
            });
        }
    }

    /// 写一条 `error` 级日志（日志表 + `Event::RunLog`）。
    ///
    /// 平台自身的问题（编译失败、崩溃预算封顶）走这里：UI 的日志面板与
    /// `bot_logs_tail` 读的是同一份数据。写失败只 warn，但 warn 本身不会被吞。
    pub(super) async fn record_error_line(&self, line: String) {
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let at = self.clock.now().unix_millis();
        let to_write = line.clone();
        let written = tokio::task::spawn_blocking(move || {
            store.append_log(NewLog {
                bot_id,
                level: "error".to_owned(),
                line: to_write,
                at,
            })
        })
        .await;
        match written {
            Err(error) => tracing::error!(bot = %bot_id, error = %error, "错误日志写入任务失败"),
            Ok(Err(error)) => {
                tracing::error!(bot = %bot_id, error = %store_failed(error), "错误日志写入失败");
            }
            Ok(Ok(())) => {}
        }
        self.events.emit(Event::RunLog {
            bot_id,
            level: LogLevel::Error,
            line,
            at: self.clock.now(),
        });
    }

    /// 记一次 isolate 崩溃；连续崩溃达到预算时写 error 日志与事件（停止自动重启）。
    pub(super) async fn record_crash(&self, fingerprint: &str) {
        let (exhausted, consecutive) = { lock(&self.hot).record_crash(fingerprint) };
        if exhausted {
            tracing::error!(
                bot = %self.bot_id,
                consecutive,
                limit = CRASH_BUDGET_LIMIT,
                "isolate crash budget exhausted; auto-restart disabled"
            );
            self.record_error_line(format!(
                "isolate 连续崩溃 {consecutive} 次（指纹 {fingerprint}）：已停止自动重启，\
                 请查看日志定位代码问题；改动代码（新指纹）会自动重置预算"
            ))
            .await;
        } else {
            tracing::warn!(
                bot = %self.bot_id,
                consecutive,
                limit = CRASH_BUDGET_LIMIT,
                "isolate 崩溃，丢弃后重建"
            );
        }
    }

    /// 把 handler 产出的回复交给 supervisor 的 outbox 通道。
    ///
    /// 每条回复都带上触发它的**平台消息 ID**（`AGENTS.md` §4.1 被动回复语义）：
    /// 缺了它，OneBot 侧无法组 `reply` 段，也就无法计入被动回复配额。
    pub(super) async fn deliver_replies(
        &self,
        ctx: &MessageCtx,
        replies: Vec<String>,
    ) -> Result<(), HbotError> {
        let reply_to = passive_reply_id(ctx);
        for text in replies {
            let request = OutboundRequest {
                conversation: ctx.conversation.clone(),
                text,
                reply_to: reply_to.clone(),
                attachment: None,
            };
            self.replies.send(request).await.map_err(|_| {
                HbotError::internal(format!(
                    "回复通道已关闭（bot {}）：supervisor 已停止，这条回复没有进入 outbox",
                    self.bot_id
                ))
            })?;
        }
        Ok(())
    }

    /// 执行项目的 `migrations/*.sql`（启动时调一次）。
    ///
    /// 这是 SQL 能力**唯一**允许建表结构的路径：运行时 `CREATE` 会被语句闸拒（`HBOT_SQL_DENIED`）。
    /// 没有 migrations 目录返回 0，不是错误 —— 不用 SQL 的项目本来就没有。
    ///
    /// # Errors
    ///
    /// 任一条迁移执行失败；失败时整条回滚（见 `BotSqlSchemas::apply_migrations`）。
    pub fn apply_sql_migrations(&self) -> Result<u32, hbot_core::SqlError> {
        let Some(backend) = &self.sql else {
            return Ok(0);
        };
        backend.apply_migrations()
    }
    /// 跑一次生命周期钩子（`onStart` / `onStop`）。
    ///
    /// 缺钩子时**成功返回**：清单里没有「声明生命周期钩子」这一项，所以「没写」是最常见
    /// 的情况，不该让每次启动都记一条错误。
    ///
    /// `onStart` 的失败要由调用方当成启动失败（回滚）；`onStop` 的失败只落一行 error 日志。
    pub async fn run_lifecycle(
        &self,
        phase: hbot_core::LifecyclePhase,
        reason: Option<hbot_core::StopReason>,
    ) -> Result<(), HbotError> {
        // 编译不出来就不跑：`onStart` 是「初始化一份能跑的代码」，现在没有代码可初始化。
        //
        // `compiled()` 已经分好了两种情况：有 last-good 就返回上一版（启动继续），
        // 从没编译成功过才返回 `Err`。后者发生在 `Start` 时必须原样返回 —— 否则
        // `bot_start` 会报成功、库里写 running，而第一条消息才暴露编译错误
        // （`AGENTS.md` 坑 24 的「只有从没成功过才真报错」）。`Stop` 不阻断停机，
        // 失败交给调用方落日志。
        let (fingerprint, project) = match self.compiled().await {
            Ok(pair) => pair,
            Err(error) => {
                tracing::warn!(
                    bot = %self.bot_id,
                    hook = phase.hook_name(),
                    error = %error,
                    "编译失败，跳过生命周期钩子"
                );
                if matches!(phase, hbot_core::LifecyclePhase::Start) {
                    return Err(error);
                }
                return Ok(());
            }
        };
        // 生命周期钩子不属于任何会话，用固定槽位 0：它每轮只跑一次，落在哪个 isolate
        // 上都行，但**必须在同一个**上（否则 `onStart` 初始化的东西与 `onStop` 收尾的
        // 东西会落在两个不同的 isolate 里，而它们不共享任何内存）。
        let mut guard = self.worker(0, &fingerprint, &project).await?;
        let Some(worker) = guard.as_mut() else {
            return Err(HbotError::internal(format!(
                "isolate 槽位 0 在生命周期钩子派发前被清空（bot {}）",
                self.bot_id
            )));
        };
        let sandbox = Arc::clone(&worker.sandbox);
        drop(guard);
        let dispatched = tokio::task::spawn_blocking(move || {
            sandbox.dispatch_lifecycle_collecting(phase, reason)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "生命周期钩子派发任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?;
        match dispatched {
            Ok(outcome) => {
                lock(&self.hot).record_success();
                self.note_memory(0, outcome.memory);
                self.record_logs(outcome.logs).await;
                Ok(())
            }
            Err(failure) => {
                let mapped = remap_error(&failure.error, &project);
                self.record_logs(failure.logs).await;
                self.record_error_line(format!(
                    "生命周期钩子 `{}` 执行失败：{mapped}",
                    phase.hook_name()
                ))
                .await;
                Err(mapped)
            }
        }
    }
}

/// 这条消息的回复应该挂在哪个平台消息 ID 上。
///
/// 有平台消息 ID 时才返回 `Some`，否则返回 `None`（降级为**不带引用**的普通回复）。
/// 两条"`external_id` 不是平台消息 ID"的路：
///
/// 1. **调试注入**（`bot_inject`）：不是平台事件，`external_id` 是合成的去重键
///    （`inject-…`），拿去当 `reply_to` 会被平台拒发。判定依据是注入方写进 payload 的
///    `injected` 标记（见 `crate::app::handlers::bots::inject`），另有 `inject-` 前缀兜底。
/// 2. **平台没给 `message_id`**：适配器会用兜底幂等键
///    `"{user_id}-{time}-{fnv1a64:016x}"` 填 `external_id`
///    （`hbot_adapters::platforms::onebot::normalize`）。那个键**只是本地的去重键**，
///    不是 OneBot `message_id`；拿它组 `{"type":"reply","data":{"id":"111-…-…"}}`
///    发给真网关，整条消息会被判参数非法而**发不出去**（"能回"变"回不出去"），
///    比"少一个引用"糟得多。所以按形状识别出来就降级为主动回复。
///
/// 判别采用**兜底键形状**而不是"必须是纯数字"，因为 `external_id` 不只有 OneBot：
/// QQ 官方适配器的 `external_id` 是 `ROBOT1.0_…`（非纯数字，见
/// `hbot_adapters::platforms::qq::normalize`），要求纯数字会把 QQ 的被动回复全打死；
/// 而本仓库既有断言（`replies_carry_the_platform_message_id`）用的也是 `msg-777`
/// 这种非数字 id。形状识别同时保住三边：OneBot 真 message_id（i64，纯数字）、
/// QQ 官方 id（`ROBOT1.0_…`）、兜底键（`数字-数字-16 位十六进制`）。
fn passive_reply_id(ctx: &MessageCtx) -> Option<String> {
    let injected = ctx
        .payload()
        .get("injected")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if injected {
        return None;
    }
    let external_id = ctx.external_id();
    if is_synthetic_external_id(external_id) {
        return None;
    }
    Some(external_id.to_owned())
}

/// `external_id` 是不是"本地合成的去重键"（而不是平台侧的消息 id）。
///
/// **形状判据只有一份，在适配器里**：`hbot_adapters::platforms::onebot::
/// is_synthetic_external_id` 与 `fallback_external_id` 的格式串相邻，改一处必须改另一处
/// （那边有往返测试 `synthetic_id_judgement_round_trips_the_fallback_format` 钉住）。
/// 这里只补两件**本层**才知道的合成键，不复制形状判断：
///
/// 1. `bot_inject` 的 `inject-…`（正常情况下 payload 里的 `injected` 标记已经拦住，
///    这里按前缀再兜一次，避免"标记丢了但键明显是合成的"时把合成键发回平台）；
/// 2. 空串——没有引用目标可言。
fn is_synthetic_external_id(external_id: &str) -> bool {
    external_id.trim().is_empty()
        || external_id.starts_with("inject-")
        || hbot_adapters::platforms::onebot::is_synthetic_external_id(external_id)
}

/// 把一个（崩溃的）worker 在阻塞线程里释放。
///
/// 必须整包 move 进 `spawn_blocking`：`Worker` 里那个 `Arc<Sandbox>` 的最后一次 drop
/// 会 join 隔离线程，在 reactor 线程上做会卡住整个运行时。
async fn release_isolate(worker: Worker) {
    if let Err(error) = tokio::task::spawn_blocking(move || drop(worker)).await {
        tracing::error!(error = %error, "崩溃 isolate 回收任务失败");
    }
}

#[async_trait]
impl HandlerExecutor for SandboxHandler {
    async fn on_message(&self, ctx: MessageCtx) -> Result<(), HbotError> {
        match self.run(&ctx).await {
            Ok(()) => Ok(()),
            Err(error) => {
                // 失败必须留痕：supervisor 只会把 inbound 留在"未处理"并累计连续失败，
                // 它不写日志表。这里补一条 error 日志 + RunLog，`logs_tail` 才能回答
                // "为什么这条消息没被处理"。
                self.record_failure(&ctx, &error).await;
                Err(error)
            }
        }
    }
}

impl SandboxHandler {
    /// 这条消息是否唤醒了一个等待；命中就返回它（`claim` 是一条 SQL，改状态与返回同一句）。
    ///
    /// 没装配等待端口、或清单没声明 `state.session` 时直接返回 `None`：那是「这个项目
    /// 不用等待」，不是错误。
    async fn claim_wait(&self, ctx: &MessageCtx) -> Result<Option<hbot_core::WaitHit>, HbotError> {
        if self.waits.is_none() && !declared_session(&self.project_root) {
            return Ok(None);
        }
        if !declared_session(&self.project_root) {
            return Ok(None);
        }
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let conversation_id = ctx.conversation_id();
        let sender_id = ctx.message.sender_id.clone();
        let message_id = ctx.message_id().to_string();
        let at = self.clock.now().unix_millis();
        let hit = tokio::task::spawn_blocking(move || {
            store.claim_wait(&bot_id, &conversation_id, &sender_id, &message_id, at)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "唤醒等待的任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?;
        let hit = hit.map_err(store_failed)?;
        Ok(hit.map(|row| hbot_core::WaitHit {
            id: row.id,
            key: row.key,
            prompt: row.prompt,
            owner: row.owner,
        }))
    }

    /// 跑一次 `onResume(ctx, message)`：等待被这条消息唤醒之后的路。
    ///
    /// 与 `on_message` 的差别只有钩子和 ctx：预算、日志落库、回复交付、崩溃预算都走
    /// 同一套（回复同样经 `replies` 通道进 outbox，`reply_to` 恒为 `None` —— 主动
    /// 消息不得冒用旧事件）。
    async fn resume(
        &self,
        ctx: &MessageCtx,
        event: &serde_json::Value,
        hit: hbot_core::WaitHit,
    ) -> Result<(), HbotError> {
        let payload = event.to_string();
        let conversation = ctx.conversation.external_id.clone();
        let (fingerprint, project) = self.compiled().await?;
        let index = stable_index(&ctx.conversation_id().to_string(), self.workers.len());
        let mut guard = self.worker(index, &fingerprint, &project).await?;
        let sandbox = guard
            .as_ref()
            .map(|worker| Arc::clone(&worker.sandbox))
            .ok_or_else(|| HbotError::internal("worker 槽位在持有期间被清空"))?;
        let wait_key = hit.key.clone();
        let dispatched = tokio::task::spawn_blocking(move || {
            sandbox.dispatch_resume_collecting(&payload, &hit.key, &hit.prompt, Some(conversation))
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!("恢复派发任务失败（bot {}）：{error}", self.bot_id))
        })?;

        match dispatched {
            Ok(outcome) => {
                lock(&self.hot).record_success();
                self.note_memory(index, outcome.memory);
                self.record_logs(outcome.logs).await;
                // 恢复事件的 `reply_to` 恒为 `None`：这条回复回答的是**之前**那次提问，
                // 冒用当前消息的 ID 会把它绑到一条错误的引用上。
                self.deliver_resume_replies(ctx, outcome.replies).await?;
                Ok(())
            }
            Err(failure) => {
                let mapped = remap_error(&failure.error, &project);
                let crash = is_crash_class(&failure.error);
                if crash {
                    self.isolate_stopped(index);
                }
                // 崩溃类的 isolate 已经不可用：清空槽位后再去阻塞线程里 drop。
                let dead = if crash { guard.take() } else { None };
                drop(guard);
                self.record_logs(failure.logs).await;
                if let Some(dead) = dead {
                    release_isolate(dead).await;
                }
                if crash {
                    self.record_crash(&fingerprint).await;
                }
                tracing::warn!(
                    bot = %self.bot_id,
                    wait = %wait_key,
                    error = %mapped,
                    "恢复钩子执行失败"
                );
                Err(mapped)
            }
        }
    }

    /// 把恢复产出的回复交给 outbox（`reply_to = None`）。
    async fn deliver_resume_replies(
        &self,
        ctx: &MessageCtx,
        replies: Vec<String>,
    ) -> Result<(), HbotError> {
        for text in replies {
            let request = OutboundRequest {
                conversation: ctx.conversation.clone(),
                text,
                reply_to: None,
                attachment: None,
            };
            self.replies.send(request).await.map_err(|_| {
                HbotError::internal(format!(
                    "回复通道已关闭（bot {}）：supervisor 已停止，这条恢复回复没有进入 outbox",
                    self.bot_id
                ))
            })?;
        }
        Ok(())
    }
    /// 一条消息的完整处理：编译 → 取 worker → dispatch → 日志 → 回复。
    async fn run(&self, ctx: &MessageCtx) -> Result<(), HbotError> {
        // 事件对象的唯一拼装在 `hbot-bot::event_json`（生产与回放共用）。
        let event = event_json(&EventSource {
            bot_id: ctx.bot_id,
            conversation_id: ctx.conversation_id(),
            message_id: ctx.message_id(),
            external_id: ctx.external_id(),
            sender_id: &ctx.message.sender_id,
            text: ctx.text(),
            kind: ctx.conversation_kind(),
            conversation_external_id: &ctx.conversation.external_id,
            received_at: ctx.received_at(),
            payload: ctx.payload(),
        });
        // **唤醒优先于 onMessage**：这条消息可能正是某个等待在等的那一句。
        //
        // 顺序不能反：先跑 `onMessage` 会让「用户在回答一个提问」与「用户发起新话题」
        // 走同一条路，而这两件事该做的事通常相反。命中之后就**不再**叫 `onMessage` ——
        // 一次唤醒只该唤醒一次（`claim_wait` 是一条 SQL，所以重投的消息也不会双唤醒）。
        if let Some(hit) = self.claim_wait(ctx).await? {
            return self.resume(ctx, &event, hit).await;
        }
        let conversation_id = ctx.conversation_id();
        let worker_index = stable_index(&conversation_id.to_string(), self.workers.len());

        let (fingerprint, project) = self.compiled().await?;
        let mut guard = self.worker(worker_index, &fingerprint, &project).await?;
        let sandbox = guard
            .as_ref()
            .map(|worker| Arc::clone(&worker.sandbox))
            .ok_or_else(|| HbotError::internal("worker 槽位在持有期间被清空"))?;

        let started = Instant::now();
        let bot_id = self.bot_id;
        let debug = Arc::clone(&self.debug);
        let events = Arc::clone(&self.events);
        // **没有断点就不 arm**：`dispatch_with_debug(Some(sink))` 会让隔离区里的
        // `__hbot_dbg` 为真，每条语句都走一次探针（probe-dense handler 实测 4.64×）。
        // 平时不给 sink，探针快路径退化成一次全局读（≈release），断点是"要用才付钱"。
        let has_breakpoints = !self.debug.breakpoints_of(&bot_id).is_empty();
        let dispatched = tokio::task::spawn_blocking(move || {
            // 守卫活到 dispatch 结束：调用方在 await 期间一直持有槽位锁，所以这里不会
            // 有第二个 dispatch 抢同一个 isolate（见本模块第 2 条硬约束）。
            //
            // **sink 必须在 blocking 线程里构造并使用**：`DebugSink::paused` 会同步阻塞
            // 到用户在 UI 点"继续"或 5 分钟超时。放到 reactor 线程上就绪会被钉死 5 分钟
            // （症状是整个应用没反应，而不是这个 bot 不回话）——见 `app::debug::sink`
            // 的模块文档「线程约束」。
            if !has_breakpoints {
                // `*_collecting`：失败路径也要拿回 handler 已经写出的 `ctx.log` 行，
                // 否则用户看到的是"我的 bot 出错了，但出错前那三行 log 一条都没有"。
                return sandbox.dispatch_collecting(&event);
            }
            let sink = BotDebugSink::new(bot_id, debug, events);
            let sink: Option<&dyn hbot_core::debug::DebugSink> = Some(&sink);
            sandbox.dispatch_with_debug_collecting(&event, sink)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!("dispatch 任务失败（bot {}）：{error}", self.bot_id))
        })?;
        let outcome = match dispatched {
            Ok(outcome) => {
                self.note_memory(worker_index, outcome.memory);
                drop(guard);
                lock(&self.hot).record_success();
                outcome
            }
            Err(failure) => {
                let mapped = remap_error(&failure.error, &project);
                let crash = is_crash_class(&failure.error);
                if crash {
                    self.isolate_stopped(worker_index);
                }
                // 崩溃类的 isolate 已经不可用：必须丢掉，否则下一条消息继续撞同一个死运行时。
                // 先把槽位清空、放开槽位锁，再去阻塞线程里 drop（isolate 的 Drop 会 join
                // 它的 OS 线程，不能在 reactor 线程上做，也不能持锁做）。
                let dead = if crash { guard.take() } else { None };
                drop(guard);
                // **失败路径也要落日志**，而且必须排在错误行之前：`on_message` 在
                // `run` 返回 Err 之后才写 "消息 … 处理失败" 那行，这里先 await 完
                // `record_logs`，日志表与 `RunLog` 流里"出错前打的那几行"就天然在前，
                // 用户读到的因果顺序才是对的。
                self.record_logs(failure.logs).await;
                if let Some(dead) = dead {
                    release_isolate(dead).await;
                }
                if crash {
                    self.record_crash(&fingerprint).await;
                }
                tracing::warn!(
                    bot = %self.bot_id,
                    conversation = %conversation_id,
                    elapsed_ms = started.elapsed().as_millis(),
                    error = %mapped,
                    "handler 执行失败"
                );
                return Err(mapped);
            }
        };

        let reply_count = outcome.replies.len();
        // 先落日志（诊据），再交付回复：回复进 outbox 后 RecordingHandler 才会标记
        // inbound 已处理，所以这两步的顺序是 "证据先于结果"。
        self.record_logs(outcome.logs).await;
        self.deliver_replies(ctx, outcome.replies).await?;

        tracing::debug!(
            bot = %self.bot_id,
            conversation = %conversation_id,
            replies = reply_count,
            elapsed_ms = started.elapsed().as_millis(),
            "handler 执行完成"
        );
        Ok(())
    }

    /// 把一次失败写成一行 `error` 日志，并推 `RunLog`（供 `logs_tail` 与 UI 查看）。
    async fn record_failure(&self, ctx: &MessageCtx, error: &HbotError) {
        self.record_error_line(format!("消息 {} 处理失败：{error}", ctx.message_id()))
            .await;
    }
}

impl std::fmt::Debug for SandboxHandler {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SandboxHandler")
            .field("bot_id", &self.bot_id)
            .field("project_root", &self.project_root)
            .field("isolates", &self.workers.len())
            .field("limits", &self.limits)
            .field("compiles", &self.compile_count())
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 清单里的设备应用白名单（`permissions.device.apps`），已归一化（trim + 小写 + 去重）。
///
/// 与 `crate::app::device::DeviceRegistry::declared_apps` **同一份口径**，但这里不能复用：
/// 那个方法在闸（`AppState` 侧）上，而装沙箱发生在 `spawn_blocking` 里、手上只有项目根。
///
/// 读不到清单 / 没写 `device` 段 → 空表。空表在设备后端就是"任何 `input` 目标都不放"
/// （fail-closed），与 `ctx.device.screen()` 无关（截屏不需要应用白名单）。
fn device_apps(root: &std::path::Path) -> Vec<String> {
    let Ok(manifest) = hbot_code::manifest::load(root) else {
        return Vec::new();
    };
    let Some(device) = manifest.permissions.device else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::with_capacity(device.apps.len());
    for app in device.apps {
        let app = app.trim().to_ascii_lowercase();
        if app.is_empty() || out.contains(&app) {
            continue;
        }
        out.push(app);
    }
    out
}

/// 清单里声明的定时计划（`capabilities.timer`），读不到就是空表。
///
/// 与 [`device_apps`] 同一口径：清单是项目文件，改它除了指纹没有别的信号，所以每次
/// 起 isolate 时现读一遍。空表 = 没有定时器，tick 循环据此**不编译、不建 isolate**。
fn declared_schedules(root: &std::path::Path) -> Vec<hbot_core::ScheduleSpec> {
    let Ok(manifest) = hbot_code::manifest::load(root) else {
        return Vec::new();
    };
    manifest.capabilities.timer().to_vec()
}

/// 会话 → worker 的稳定映射（FNV-1a，非加密；只要求同会话恒定）。
fn stable_index(key: &str, modulo: usize) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if modulo == 0 {
        0
    } else {
        usize::try_from(hash % modulo as u64).unwrap_or(0)
    }
}

/// isolate 起不来：没有隔离就不执行代码（§6.3），错误码按原因区分。
fn sandbox_start_error(error: CodeError) -> HbotError {
    match error {
        CodeError::MemoryLimit { .. } | CodeError::Timeout { .. } => {
            HbotError::invalid(error.to_string())
        }
        other => HbotError::internal(other.to_string()),
    }
}

/// 这次失败算不算"isolate 崩了"（要计崩溃预算、要丢弃 isolate）。
///
/// 只有运行时级的死亡算：超时被中断、内存超限、进程级死亡。用户代码抛异常（`JsException`）
/// 是**消息级**失败，同一个 isolate 还能继续服务，不该被计进崩溃预算。
fn is_crash_class(error: &CodeError) -> bool {
    matches!(
        error,
        CodeError::SandboxDead { .. } | CodeError::Timeout { .. } | CodeError::MemoryLimit { .. }
    )
}

/// dispatch 期错误 → wire 错误码。
///
/// 只做三件事：**超时 → -32004**（可重试的运行时问题）、**进程级死亡 → -32006**、
/// 其余（语法/JS 异常/内存超限）→ -32002。不要把它们都塞进 internal，否则 UI 分不出
/// "用户代码写错了"和"平台坏了"。
fn remap_error(error: &CodeError, project: &CompiledProject) -> HbotError {
    // 按引用匹配：`JsException` 里的 `stack` 要借用去重映射栈，move 出来会让
    // `error` 变成部分移动，后面 `error.to_string()` 就用不了了。
    match error {
        CodeError::Timeout { .. } => timeout_error(error),
        CodeError::SandboxDead { .. } => HbotError::internal(error.to_string()),
        CodeError::JsException {
            stack: Some(stack), ..
        } => {
            let remapped = project.remap_stack(stack);
            HbotError::invalid(format!("{error}\n{remapped}"))
        }
        _ => HbotError::invalid(error.to_string()),
    }
}

/// 超时 → `-32004`，**保留 `hbot-code` 的 `HBOT_TIMEOUT` 机器标识**。
///
/// 为什么不能只用 `HbotError::timeout("sandbox.dispatch", ms)`：那句的 Display 是
/// `timeout after 4000ms: sandbox.dispatch`，运维按 `HBOT_TIMEOUT` grep 超时会一条都
/// 搜不到（真正的原因文案在 `crates/hbot-code/src/error.rs` 的
/// `CodeError::Timeout`，是 `HBOT_TIMEOUT: handler exceeded the …`）。
///
/// 所以把原始的 `CodeError` 文案整段括在操作名后面：
/// `timeout after 4000ms: sandbox.dispatch (HBOT_TIMEOUT: handler exceeded the 4000 ms
/// budget and was interrupted)`。这样四处都还能定位：
/// * `HBOT_TIMEOUT` —— 运维/告警的机器标识（本函数存在的唯一理由）；
/// * `timeout after` + 毫秒数 —— 老的 grep 与 `crates/hbot-parity` 的用例；
/// * `sandbox.dispatch` —— 还看得出是 dispatch 阶段的超时，不是编译期。
///
/// 文案不在这里重抄：`{error}` 走 `CodeError` 的 Display，那段文字的唯一真源在
/// `hbot-code`；在这边手写第二份会在对方改措辞时悄悄漂移。
fn timeout_error(error: &CodeError) -> HbotError {
    match error {
        CodeError::Timeout { budget_ms } => HbotError::Timeout {
            operation: format!("sandbox.dispatch ({error})"),
            timeout_ms: *budget_ms,
        },
        // 只有 `Timeout` 会进来（上面的匹配臂决定）。保守回退成 internal 而不是 panic：
        // 这条路径在"处理消息失败"的日志链上，辅助函数不该因为将来多一个变体就把
        // bot 打死。
        other => HbotError::internal(other.to_string()),
    }
}

#[cfg(test)]
mod tests;
