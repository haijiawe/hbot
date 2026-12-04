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
//! * `feedback.rs`：日志落表、崩溃记账、回复投递；`hot.rs`：热重载状态机；
//! * `lifecycle.rs`：启动期 SQL 迁移与生命周期引导；`message.rs`：入站消息路径；
//! * `tick.rs`：周期路径（定时器、会话等待、作业、webhook 派发）；
//! * `util.rs`：错误映射、稳定哈希、锁与 isolate 回收；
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
mod feedback;
mod hot;
mod lifecycle;
mod message;
mod tick;
mod util;

pub use assembly::{DeviceAssembly, SandboxCapabilities, SandboxHandlerConfig};

use compile::Worker;
#[cfg(test)]
use hot::CrashBudget;
use hot::HotReload;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hbot_bot::OutboundRequest;
use hbot_code::Limits;
use hbot_core::{BotId, Clock, HbotError};
use hbot_store::Store;
use tokio::sync::mpsc;

use crate::app::EventBus;
use crate::app::debug::DebugRegistry;
use crate::app::runtime::fingerprint_cache::FingerprintCache;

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
    /// 群管动作端口（`None` = 未装配，`ctx.group.perform` 报 `HBOT_GROUP_UNAVAILABLE`）。
    ///
    /// 与其它能力同一条纪律：**每次新建 isolate 时**才 `set_group`，所以清单里
    /// `capabilities.group` 的改动会在热重载后生效。
    group: Option<Arc<dyn hbot_core::GroupActionSink>>,
    /// 入群申请/黑名单查询端口（`None` = 未装配，`ctx.group.listJoinRequests` / `listBlacklist` 报 `HBOT_GROUP_UNAVAILABLE`）。
    group_requests: Option<Arc<dyn hbot_core::GroupQuerySink>>,
    /// 机器人级入群自动审批策略端口（`None` = 未装配，`ctx.group.*JoinApprovalStrategy` 报 `HBOT_GROUP_UNAVAILABLE`）。
    group_approval: Option<Arc<dyn hbot_core::GroupApprovalStrategySink>>,
    /// 功能包命令限流窗口（进程内，按 bot 实例）。
    ///
    /// 只统计**已启用功能包声明的命令**；普通聊天不经过这里。窗口是滑动一分钟，
    /// 不落库：重启清空是可以接受的（限流是保护，不是计费）。
    feature_limits: hbot_code::FeatureRateLimiter,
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
            group,
            group_requests,
            group_approval,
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
            group,
            group_requests,
            group_approval,
            feature_limits: hbot_code::FeatureRateLimiter::default(),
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

#[cfg(test)]
mod tests;
