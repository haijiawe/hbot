//! One QuickJS isolate on its own OS thread.
//!
//! Threading model (per `docs/02-architecture.md` §6.3): `rquickjs::Runtime` is
//! `!Send` unless the `parallel` feature is enabled, and we deliberately do not
//! enable it. So the runtime never leaves its thread; the rest of the process
//! talks to it through a bounded channel of commands and receives results on
//! one-shot channels.
//!
//! Inside the thread we run a `current_thread` tokio runtime plus a [`LocalSet`].
//! The `LocalSet` is what lets `sleep` await a tokio timer while the isolate's
//! `AsyncContext` future is being polled (`WithFuture` drives spawned futures).
//!
//! Module loading uses QuickJS' native ES module loader: [`ProjectResolver`]
//! maps a specifier to a project-relative module name (rejecting bare packages
//! with `HBOT_BARE_IMPORT`), and [`ProjectLoader`] hands QuickJS the stripped
//! JavaScript that `compile` already produced. There is no bundling step and no
//! `node_modules` lookup, matching `docs/02-architecture.md` §6.2.
//!
//! [`LocalSet`]: tokio::task::LocalSet

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::promise::MaybePromise;
use rquickjs::{
    AsyncContext, AsyncRuntime, Ctx, Exception, Function, Module, Object, Persistent, Value,
};

use crate::ai::AiSlot;
use crate::compile::CompiledProject;
use crate::device::DeviceSlot;
use crate::dispatch::EventFailure;
use crate::error::CodeError;
use crate::file::FileSlot;
use crate::http::HttpConfig;
use crate::instrument;
use crate::jobs::JobSlot;
use crate::limits::{Deadline, Limits};
use crate::modules;
use crate::send::SendSlot;
use crate::state::StateSlot;
use crate::timer::TimerSlot;
use hbot_core::debug::{Breakpoints, DebugSink};
use hbot_core::{AiClient, BotState, DeviceBackend, DeviceGate, HistoryReader};

use super::cpu_time;
use super::debug_host::{DebugControl, DebugRuntime};
use super::host_api::{self, HostOutput};
use super::{EventOutcome, MemoryReport, js_error};

mod event;
mod hooks;
mod loader;
mod worker;

#[cfg(test)]
use event::{classify, is_out_of_memory};
use worker::{Command, payload_of, worker};

/// 启动阶段 trace：只在 `HBOT_S1_TRACE` 打开时写 stderr。
fn trace(step: &str) {
    if std::env::var_os("HBOT_S1_TRACE").is_some() {
        eprintln!("[s1] {step}");
    }
}

/// How many commands may queue up before `dispatch` blocks.
///
/// Per-conversation serialization lives one layer up (`hbot-bot`); this is only
/// the isolate's inbox, and it stays small on purpose so a burst cannot grow
/// host memory without bound.
const COMMAND_BUFFER: usize = 8;

/// How long [`Sandbox::send`] waits between `try_send` retries once the inbox
/// is full (`std`'s `SyncSender::send_timeout` is still unstable).
const SEND_RETRY: Duration = Duration::from_millis(2);

/// How often [`Sandbox::dispatch_with_debug`] re-checks whether the delay it is
/// waiting on is a user looking at a paused frame or a genuinely wedged worker.
///
/// A normal dispatch answers immediately: `recv_timeout` returns as soon as the
/// reply arrives, so this interval is only the granularity of that one check and
/// never a per-event cost.
const DEBUG_POLL: Duration = Duration::from_millis(50);

/// Prefix that turns a project-relative module name into a relative specifier.
///
/// QuickJS resolves the entry against an empty base when the import comes from
/// Rust, so it must read `./src/main.ts` to take the relative branch of
/// [`modules::resolve_module`].
const ENTRY_SPECIFIER_PREFIX: &str = "./";

/// A handle to a running isolate.
///
/// Dropping the handle asks the isolate to stop and waits for it, but only for
/// [`Limits::handler_timeout`] plus a grace second: a worker wedged inside
/// QuickJS is detached and logged instead of hanging the host.
pub struct Sandbox {
    commands: SyncSender<Command>,
    /// Fires once the worker thread body is about to return.
    ///
    /// [`Drop`] uses it to bound its wait: the thread may be wedged inside
    /// QuickJS (or awaiting a promise that never settles), and joining such a
    /// thread hangs the host forever — the S1 bug this channel exists to kill.
    ///
    /// The receiver sits behind a [`Mutex`] only for auto-trait reasons:
    /// [`Receiver`] is `!Sync`, which would make `Sandbox: !Sync`, which would
    /// make `Arc<Sandbox>: !Send` and leave no `Send + Sync` executor able to
    /// hold one (`crates/hbot-rpc/src/app/runtime/sandbox_handler.rs` needs
    /// exactly that). The mutex is never a serialization point: the receiver is
    /// taken out exactly once, by [`Drop`], which already has `&mut self`. If it
    /// did serialize anything, that would defeat the per-conversation
    /// parallelism the bot layer relies on.
    finished: Mutex<Option<Receiver<()>>>,
    worker: Option<JoinHandle<()>>,
    /// 这个 isolate 线程累计消耗的 CPU 纳秒（见 [`cpu_time`]）。
    ///
    /// 由 worker 线程从启动到 shutdown 采样并累加：启动 / 模块求值 / onStart
    /// 与每条命令分开累计；宿主侧只读这个原子量，不跨线程调用
    /// `GetThreadTimes`，也不阻塞正在跑的 handler。
    cpu: Arc<AtomicU64>,
    limits: Limits,
    /// Breakpoints for the instrumented (`debug`) build, and whether the worker
    /// is parked at one. Shared with the worker thread through an `Arc` so
    /// `set_breakpoints` needs no round-trip.
    ///
    /// Only consulted by `__hbot_trace`/`__hbot_pause` in a debug build
    /// (`crate::instrument`, `docs/02-architecture.md` §6.5); a release build has
    /// no probes, so this is inert there.
    debug: Arc<Mutex<DebugState>>,
    /// The debugger's atomics, sink slot and step session.
    ///
    /// Separate from [`Sandbox::debug`] because the probe fast path reads
    /// atomics and must not take the `DebugState` mutex, and because the sink is
    /// only meaningful for the duration of one [`Sandbox::dispatch_with_debug`].
    control: Arc<DebugControl>,
    /// The device slot: gate + backend, replaceable at any time.
    ///
    /// Deliberately **not** copied into the isolate at spawn: every
    /// `ctx.device.*` call re-reads it, so revoking a device session takes effect
    /// on the next call rather than on the next isolate (`docs/09` §4.2). Kept as
    /// an `Arc` so [`Sandbox::set_device`] needs no command round-trip and cannot
    /// be blocked by a wedged worker.
    device: Arc<DeviceSlot>,
    /// The state slot: `kv` + `history` backends and this event's identity,
    /// replaceable at any time.
    ///
    /// Same reason as [`Sandbox::device`]: the spawn signatures are frozen, so
    /// the only way in is a slot the worker re-reads per call — never a
    /// spawn-time snapshot (`docs/09` §4.2). The identity (`botId` /
    /// `conversationId`) lives here too, because the isolate is reused across
    /// events and `ctx.kv`/`ctx.history` are installed once at bootstrap.
    state: Arc<StateSlot>,
    /// The intelligence slot: the model client and this event's call budget,
    /// replaceable at any time.
    ///
    /// Same reason as [`Sandbox::device`] and [`Sandbox::state`]: spawn
    /// signatures are frozen, so the worker re-reads the slot per call instead of
    /// capturing a client at spawn. Replacing it therefore points the very next
    /// `ctx.ai.complete` at the new model without restarting the bot.
    ai: Arc<AiSlot>,
    /// The timer slot: the declared schedule table, replaceable at any time.
    ///
    /// Same reason as the other slots, plus one of its own: the host asks this
    /// slot "what is due" once per tick, so the clock lives in the owner thread
    /// and the isolate itself never needs a JS `setTimeout` (which the sandbox
    /// does not expose anyway).
    timer: Arc<TimerSlot>,
    /// 作业槽：声明表 + 入队端口，随事件替换。
    ///
    /// 与 [`Sandbox::timer`] 相反，这个槽**必须** clone 给 worker 线程：`ctx.jobs`
    /// 是在 handler 体内被调用的（`onMessage` 里入队），而入队要读到「本事件的
    /// messageId」与声明表，两样都在 worker 侧。宿主线程只用它装配与读
    /// [`Sandbox::is_jobs_assembled`]。
    jobs: Arc<JobSlot>,
    /// 会话等待槽：声明开关 + 等待端口 + 本事件的身份，随事件替换。
    ///
    /// 与 [`Sandbox::jobs`] 同一理由 clone 给 worker：`ctx.session.prompt` 是在 handler
    /// 体内被调用的，它要读「本事件属于哪个会话、谁在说话」，两样都在 worker 侧。
    session: Arc<crate::session::SessionSlot>,
    /// 出站槽：声明开关 + 清单目标 + 出站端口，随事件替换。
    ///
    /// 与 [`Sandbox::jobs`] 同一理由 clone 给 worker：`ctx.send` / `ctx.notify`
    /// 是在 handler 体内被调用的，它们读的是**这个槽**，不是事件里那份快照 ——
    /// 改清单（声明 / 通知目标）之后下一次调用就按新清单判，不需要重启 bot。
    send: Arc<SendSlot>,
    /// SQL 槽：声明开关 + 后端 + 本事件的 bot 身份，随事件替换。
    ///
    /// 与 [`Sandbox::state`] 同一理由 clone 给 worker：`ctx.sql.*` 在 handler 体内执行，
    /// 它要读「本事件属于哪个 bot」（每 bot 一个库文件），而那只有 worker 侧知道。
    sql: Arc<crate::sql::SqlSlot>,
    /// 文件槽：声明（读 / 写分开）+ 端口。
    ///
    /// 不需要事件身份（文件属于项目而不是某个会话），所以只在 worker 侧装一次，
    /// `build_event` 只把宿主对象挂上去。
    files: Arc<FileSlot>,
    /// 群管槽：声明白名单 + 平台动作端口。
    ///
    /// 与 `files` 同一理由：群管动作只认目标群，不需要“当前事件”身份；调用方
    /// 显式给出 `conversationId`。
    group: Arc<crate::group::GroupSlot>,
    /// 功能包槽：本事件的功能开关与配置快照。
    ///
    /// 每事件由 `build_event` 从事件 JSON 的 `features` 字段覆盖；`ctx.feature.*`
    /// 只读它，不碰数据库。
    feature: Arc<crate::feature::FeatureSlot>,
}

/// Mutable debug state shared with the worker thread.
#[derive(Debug, Default)]
pub struct DebugState {
    /// Breakpoints, per project-relative path.
    pub breakpoints: Breakpoints,
    /// Set while the worker is parked at a breakpoint.
    pub paused: bool,
    /// `"<path>:<line>"` of conditional breakpoints whose condition already
    /// failed to compile or evaluate.
    ///
    /// A broken condition fails on *every* hit of its line, so warning each time
    /// would flood the log (and compete with the user's own events for IO).
    /// One warning per line is enough to make the mistake visible.
    pub(crate) warned_conditions: std::collections::BTreeSet<String>,
    /// `"<path>:<line>"` of logpoints whose message template already failed to
    /// compile.
    ///
    /// Same reason as [`Self::warned_conditions`]: a broken template is broken on
    /// every hit, so the warning is emitted once and the logpoint then stays
    /// silent instead of switching the whole probe path off.
    pub(crate) warned_logs: std::collections::BTreeSet<String>,
}

impl Sandbox {
    /// Start an isolate for `project` and evaluate its entry module.
    ///
    /// `project` is already compiled JavaScript; the isolate only loads and
    /// evaluates it. This call therefore reports the two failure classes that
    /// can only be seen at runtime: the isolate could not start at all
    /// ([`CodeError::SandboxDead`]) or the entry module itself misbehaved —
    /// threw ([`CodeError::JsException`]), looped ([`CodeError::Timeout`]) or
    /// exhausted the heap ([`CodeError::MemoryLimit`]).
    ///
    /// # Errors
    ///
    /// See above; a project whose `src/main.ts` does not default-export
    /// `defineBot({ onMessage })` is reported as [`CodeError::JsException`] with
    /// an explanatory message, because that is how the isolate sees it.
    pub fn spawn(project: CompiledProject, limits: Limits) -> Result<Self, CodeError> {
        Self::spawn_with_http(project, limits, HttpConfig::deny_all())
    }

    /// [`Sandbox::spawn`], with `http.get` allowed to reach the hosts `http`
    /// lists.
    ///
    /// [`Sandbox::spawn`] is this call with a deny-all [`HttpConfig`]: a caller
    /// that does not think about the network gets no network, which is the
    /// fail-closed default `hbot.json`'s empty `permissions.http` already
    /// implies.
    ///
    /// # Errors
    ///
    /// As [`Sandbox::spawn`].
    pub fn spawn_with_http(
        project: CompiledProject,
        limits: Limits,
        http: HttpConfig,
    ) -> Result<Self, CodeError> {
        Self::spawn_with_http_and_cpu(project, limits, http, Arc::new(AtomicU64::new(0)))
    }

    /// [`Sandbox::spawn_with_http`]，但由调用方提供 CPU 计数器。
    ///
    /// 宿主侧每个 worker 槽位持有一个计数器；换 isolate 时复用同一个 `Arc`，
    /// 计数器按 Bot 运行累计，不因换线程清零。读侧只读原子量，不用锁住正在
    /// 跑 handler 的槽位。
    ///
    /// # Errors
    ///
    /// 同 [`Sandbox::spawn_with_http`]。
    pub fn spawn_with_http_and_cpu(
        project: CompiledProject,
        limits: Limits,
        http: HttpConfig,
        cpu: Arc<AtomicU64>,
    ) -> Result<Self, CodeError> {
        let http = Arc::new(http);
        let (commands, inbox) = std::sync::mpsc::sync_channel(COMMAND_BUFFER);
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (finished_tx, finished_rx) = std::sync::mpsc::channel();
        let worker_project = Arc::new(project);
        // Built before the thread starts: the worker needs both, and the debug
        // state has to be observable through `Sandbox` while the entry module is
        // still evaluating.
        let debug = Arc::new(Mutex::new(DebugState::default()));
        let control = Arc::new(DebugControl::new());
        let device = Arc::new(DeviceSlot::new());
        let state = Arc::new(StateSlot::new());
        let ai = Arc::new(AiSlot::new());
        let timer = Arc::new(TimerSlot::new());
        let jobs = Arc::new(JobSlot::new());
        let worker_jobs = Arc::clone(&jobs);
        let session = Arc::new(crate::session::SessionSlot::new());
        let worker_session = Arc::clone(&session);
        let send = Arc::new(SendSlot::new());
        let worker_send = Arc::clone(&send);
        let sql = Arc::new(crate::sql::SqlSlot::new());
        let worker_sql = Arc::clone(&sql);
        let files = Arc::new(FileSlot::new());
        let worker_files = Arc::clone(&files);
        let group = Arc::new(crate::group::GroupSlot::new(Vec::new(), None, None));
        let worker_group = Arc::clone(&group);
        let feature = Arc::new(crate::feature::FeatureSlot::new());
        let worker_feature = Arc::clone(&feature);
        let worker_cpu = Arc::clone(&cpu);
        let worker_debug = Arc::clone(&debug);
        let worker_control = Arc::clone(&control);
        let worker_http = Arc::clone(&http);
        let worker_device = Arc::clone(&device);
        let worker_state = Arc::clone(&state);
        let worker_ai = Arc::clone(&ai);
        let worker = std::thread::Builder::new()
            .name("hbot-isolate".to_owned())
            .spawn(move || {
                worker(
                    &inbox,
                    worker_project,
                    limits,
                    worker_debug,
                    worker_control,
                    worker_http,
                    worker_device,
                    worker_state,
                    worker_ai,
                    worker_jobs,
                    worker_session,
                    worker_send,
                    worker_sql,
                    worker_files,
                    worker_group,
                    worker_feature,
                    worker_cpu,
                    &started_tx,
                    &finished_tx,
                )
            })
            .map_err(|error| CodeError::SandboxDead {
                message: format!("cannot spawn isolate thread: {error}"),
            })?;

        let sandbox = Self {
            commands,
            finished: Mutex::new(Some(finished_rx)),
            worker: Some(worker),
            cpu,
            limits,
            debug,
            control,
            device,
            state,
            ai,
            timer,
            jobs,
            session,
            send,
            sql,
            files,
            group,
            feature,
        };

        // Wait for the entry module to finish evaluating before handing out a
        // handle: "the bot started" must mean "onMessage is callable".
        match started_rx.recv_timeout(sandbox.backstop()) {
            Ok(Ok(())) => Ok(sandbox),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(CodeError::SandboxDead {
                message: "isolate did not finish loading the entry module in time".to_owned(),
            }),
        }
    }

    /// Assemble device capability into this sandbox (or replace the assembly).
    ///
    /// The gate and the backend are **ports** (`hbot_core::device`); the host owns
    /// the implementations. Nothing is judged here: a handler that calls
    /// `ctx.device.screen()` still goes through the one gate on every call, and an
    /// all-allowing gate is the only way a call reaches `backend`.
    ///
    /// Safe to call at any time, including between two dispatches: the isolate
    /// reads the slot per call, never a spawn-time snapshot (`docs/09` §4.2), so
    /// replacing a gate with a denying one makes the *next* call fail.
    ///
    /// Because the spawn signatures are frozen (`hbot-rpc` and the S1 bench call
    /// them), this is the only way in: a sandbox without it answers
    /// `HBOT_DEVICE_UNAVAILABLE` and never fabricates an empty result.
    pub fn set_device(&self, gate: Arc<dyn DeviceGate>, backend: Arc<dyn DeviceBackend>) {
        self.device.set_device(gate, backend);
    }

    /// Set the application allow-list handed to [`DeviceBackend::input`].
    ///
    /// The whitelist is the intersection the *host* already approved
    /// (`hbot.json`'s `permissions.device.apps` ∩ the user's setting); the backend
    /// only uses it as the last foreground check, it does not judge again.
    /// Empty (the default) means "no application may receive input": a sandbox
    /// that never sets this cannot type into anything, which is the fail-closed
    /// direction.
    pub fn set_device_apps(&self, apps: Vec<String>) {
        self.device.set_apps(apps);
    }

    /// Whether [`Sandbox::set_device`] has been called on this sandbox.
    pub fn is_device_assembled(&self) -> bool {
        self.device.is_assembled()
    }

    /// Assemble the state backend (`kv` + `history`) into this sandbox, or
    /// replace the current one.
    ///
    /// The two arguments are **ports** (`hbot_core::BotState`,
    /// `hbot_core::HistoryReader`); the host owns the implementations (SQLite in
    /// `hbot-store`, injected by `hbot-rpc`). Nothing is judged here, but nothing
    /// is fabricated either: a sandbox that was never assembled answers
    /// `HBOT_STATE_UNAVAILABLE` on every call rather than keeping the data in a
    /// map that would vanish with the process.
    ///
    /// Safe to call at any time, including between two dispatches: the isolate
    /// re-reads the slot per call, never a spawn-time snapshot (`docs/09` §4.2),
    /// so a host that assembles late (or replaces the backend) takes effect on
    /// the *next* call. Same reason as [`Sandbox::set_device`], and the same
    /// constraint: the spawn signatures are frozen, so a slot is the only way in.
    ///
    /// The bot and conversation a call acts on are **not** set here — they come
    /// from each event's `botId` / `conversationId` payload fields, so one
    /// isolate can serve many conversations without re-assembling.
    pub fn set_state(&self, state: Arc<dyn BotState>, history: Arc<dyn HistoryReader>) {
        self.state.set(state, history);
    }

    /// Whether [`Sandbox::set_state`] has been called on this sandbox.
    pub fn is_state_assembled(&self) -> bool {
        self.state.is_assembled()
    }

    /// Assemble (or replace) the model client used by `ctx.ai.complete`.
    ///
    /// The argument is a **port** (`hbot_core::AiClient`); the host owns the
    /// implementation (`hbot-agent`'s provider, injected by `hbot-rpc`). Nothing
    /// is judged here: whether the project may call it at all is a manifest
    /// question answered by the implementation, and a sandbox that was never
    /// assembled answers `HBOT_AI_UNAVAILABLE` rather than inventing a reply.
    ///
    /// Safe to call at any time, including between two dispatches: the isolate
    /// re-reads the slot per call, so switching models in the IDE takes effect on
    /// the *next* call without restarting the bot. Same constraint as
    /// [`Sandbox::set_device`]: the spawn signatures are frozen, so a slot is the
    /// only way in.
    pub fn set_ai(&self, client: Arc<dyn AiClient>) {
        self.ai.set(client);
    }

    /// Whether [`Sandbox::set_ai`] has been called on this sandbox.
    pub fn is_ai_assembled(&self) -> bool {
        self.ai.is_assembled()
    }

    /// Replace the declared schedule table.
    ///
    /// `schedules` comes from `hbot.json`'s `capabilities.timer`; `now` is the
    /// moment the table is installed, so the first fire is strictly after it.
    /// Empty is valid and means "no timers" — that is also the state right after
    /// [`Sandbox::spawn`], before the host has read the manifest.
    ///
    /// Safe to call while a dispatch is in flight: `due()` is a separate tick,
    /// and the worker never reads this slot on the handler path.
    pub fn set_schedules(&self, schedules: &[hbot_core::ScheduleSpec], now: hbot_core::Timestamp) {
        self.timer.set_schedules(schedules, now);
    }

    /// How many schedules are installed (0 before assembly).
    #[must_use]
    pub fn schedule_count(&self) -> usize {
        self.timer.len()
    }

    /// The schedules due at `now`, advancing each one's grid.
    ///
    /// The host calls this once per tick and dispatches one
    /// [`Sandbox::dispatch_timer`] per entry. It mutates the table, so a name
    /// comes back at most once per grid point.
    ///
    /// Returns [`hbot_core::DueSchedule`] rather than a bare name because the
    /// host also needs to know **which conversation** the plan replies to: a
    /// timer has no inbound message, so without a declared target the only
    /// honest thing `ctx.reply` can do is refuse (`HBOT_TIMER_NO_TARGET`).
    #[must_use]
    pub fn due(&self, now: hbot_core::Timestamp) -> Vec<hbot_core::DueSchedule> {
        self.timer.due(now)
    }

    /// The earliest pending fire, or `None` with no schedules.
    ///
    /// Lets a host sleep until the next fire instead of polling, without
    /// duplicating the schedule arithmetic.
    #[must_use]
    pub fn next_fire(&self) -> Option<hbot_core::Timestamp> {
        self.timer.next_at()
    }

    /// Run `onTimer(ctx, name)` for one schedule.
    ///
    /// Same blocking contract, deadline handling, log collection and failure
    /// shape as [`Sandbox::dispatch_collecting`]: a timer that throws must
    /// produce a log the user can see, not silently vanish into the tick.
    ///
    /// # Errors
    ///
    /// [`EventFailure`] carrying the same [`CodeError`] classes as a message
    /// event — plus one of its own: a project whose default export has no
    /// `onTimer` reports a [`CodeError::JsException`] naming the missing hook,
    /// rather than pretending the timer fired successfully.
    pub fn dispatch_timer_collecting(
        &self,
        due: &hbot_core::DueSchedule,
    ) -> Result<EventOutcome, EventFailure> {
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Timer {
            name: due.name.clone(),
            conversation: due.conversation.clone(),
            reply,
        })
        .map_err(EventFailure::without_output)?;

        match result.recv_timeout(self.backstop()) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => {
                Err(EventFailure::without_output(CodeError::SandboxDead {
                    message: format!(
                        "isolate did not answer within {:?}; the worker thread is wedged",
                        self.backstop()
                    ),
                }))
            }
            Err(RecvTimeoutError::Disconnected) => Err(EventFailure::without_output(self.dead())),
        }
    }

    /// [`Sandbox::dispatch_timer_collecting`] without the collected logs.
    ///
    /// # Errors
    ///
    /// Same as the collecting form, minus [`EventFailure`].
    pub fn dispatch_timer(&self, due: &hbot_core::DueSchedule) -> Result<EventOutcome, CodeError> {
        self.dispatch_timer_collecting(due)
            .map_err(|failure| *failure.error)
    }

    /// 一条消息命中了一个等待：跑 `onResume(ctx, message)`。
    ///
    /// **阻塞契约与 `dispatch_*_collecting` 相同**：从 `spawn_blocking` 里调，
    /// 失败路径带回 `ctx.log` 已经写出的行（与 `dispatch_timer_collecting` 同形）。
    ///
    /// # Errors
    ///
    /// 项目的默认导出没有 `onResume` 时报 [`CodeError::JsException`] 并点名缺的钩子
    /// 与等待键 —— 与缺 `onJob` 同一处理，不静默成功。
    pub fn dispatch_resume_collecting(
        &self,
        message_payload: &str,
        wait_key: &str,
        wait_prompt: &str,
        conversation: Option<String>,
    ) -> Result<EventOutcome, EventFailure> {
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Resume {
            message_payload: message_payload.to_owned(),
            wait_key: wait_key.to_owned(),
            wait_prompt: wait_prompt.to_owned(),
            conversation,
            reply,
        })
        .map_err(EventFailure::without_output)?;

        match result.recv_timeout(self.backstop()) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => {
                Err(EventFailure::without_output(CodeError::SandboxDead {
                    message: format!(
                        "isolate did not answer within {:?}; the worker thread is wedged",
                        self.backstop()
                    ),
                }))
            }
            Err(RecvTimeoutError::Disconnected) => Err(EventFailure::without_output(self.dead())),
        }
    }

    /// 装（或替换）SQL 能力的声明开关与后端。
    ///
    /// 声明与后端**一起**装：只装后端会让「声明了才准用 SQL」变成「装配了就能用」。
    pub fn set_sql(&self, declared: bool, backend: Arc<dyn crate::sql::SqlBackend>) {
        self.sql.set_declared(declared);
        self.sql.set_backend(backend);
    }

    /// 装（或替换）文件能力的声明与端口。
    ///
    /// 声明与端口**一起**装：只装端口会让「声明了才准读写」变成「装配了就能读写」。
    pub fn set_files(
        &self,
        declared: hbot_core::FilesCapability,
        store: Arc<dyn hbot_core::FileStore>,
    ) {
        self.files.set_declared(declared);
        self.files.set_backend(store);
    }

    /// 装（或替换）群管能力的动作白名单与平台动作端口。
    ///
    /// 白名单与端口**一起**装：只装端口会让「声明了才准踢人」变成「装配了就能踢」。
    /// 传空 `declared` 且 `sink = None` 表示这个项目没有群管能力。
    pub fn set_group(
        &self,
        declared: Vec<hbot_core::GroupActionKind>,
        sink: Option<Arc<dyn hbot_core::GroupActionSink>>,
        query_sink: Option<Arc<dyn hbot_core::GroupQuerySink>>,
        approval_sink: Option<Arc<dyn hbot_core::GroupApprovalStrategySink>>,
    ) {
        self.group.set(declared, sink, query_sink);
        self.group.set_approval_sink(approval_sink);
    }

    /// 替换本事件的功能包快照。
    ///
    /// 快照由宿主（`hbot-rpc`）在派发前合成，已含「会话开关 + 配置」；这里只
    /// 落槽。事件 JSON 里也会带同一份 `features`，但 `build_event` 仍以本方法
    /// 写入的为准 —— 这样以后给 `onTimer` / `onResume` 加功能面时，不必再改
    /// 事件字段就能复用同一个槽。
    pub fn set_features(&self, states: Vec<crate::feature::FeatureState>) {
        self.feature.set(states);
    }

    /// 装（或替换）会话等待的声明开关与端口。
    ///
    /// 声明与端口**一起**装：只装端口会让「声明了才准开等待」变成「装配了就能开」。
    pub fn set_session(&self, declared: bool, queue: Arc<dyn crate::session::WaitQueue>) {
        self.session.set_declared(declared);
        self.session.set_queue(queue);
    }

    /// 装（或替换）作业声明表与入队端口。
    ///
    /// `specs` 来自 `hbot.json` 的 `capabilities.jobs`，`queue` 是宿主实现的端口
    /// （`hbot-rpc` 那边落到 `bot_jobs` 表）。这里不判断任何规则：能不能入队由
    /// [`hbot_core::validate_request`] 与声明表在 [`crate::jobs::JobSlot`] 里判，
    /// 落不落库由端口决定。**没装配就入队**会得到 `HBOT_JOBS_UNAVAILABLE`，
    /// 而不是悄悄把作业收进内存（那样重启后消失会像正常行为）。
    ///
    /// 与其它槽位一样，可以在任何时刻替换：worker 每次 `ctx.jobs.enqueue` 都重读
    /// 这个槽，改清单后下一次入队就按新表判，不需要重启 bot。
    pub fn set_jobs(&self, specs: &[hbot_core::JobSpec], queue: Arc<dyn crate::jobs::JobQueue>) {
        self.jobs.set_specs(specs);
        self.jobs.set_queue(queue);
    }

    /// 作业端口是否装上了（声明表可以独立为空）。
    #[must_use]
    pub fn is_jobs_assembled(&self) -> bool {
        self.jobs.is_assembled()
    }

    /// 装（或替换）出口能力的声明开关、通知目标与出站端口。
    ///
    /// 三样**一起**装，理由同 [`Sandbox::set_session`]：只装端口会让「声明了才准发」
    /// 退化成「装配了就能发」，而只装声明会让清单说可以、调用报 `UNAVAILABLE`。
    ///
    /// `target` 是 `capabilities.notify` 里的目标；`None` 表示清单没声明该能力
    /// （`ctx.notify` 报 `HBOT_NOTIFY_NOT_DECLARED`，与「宿主没装队列」分开）。
    pub fn set_egress(
        &self,
        send_declared: bool,
        target: Option<hbot_core::NotifyTarget>,
        queue: Arc<dyn crate::send::SendQueue>,
    ) {
        self.send.set_send_declared(send_declared);
        self.send.set_notify_target(target);
        self.send.set_queue(queue);
    }

    /// 跑一次 `onJob(ctx, name)`：宿主的作业循环取到一条到期作业后调它。
    ///
    /// 阻塞契约、预算、日志收集与失败形状都与 [`Sandbox::dispatch_timer_collecting`]
    /// 相同。区别在参数：作业带 `payload` 与幂等键，两者都要出现在 ctx 上，否则
    /// 作业体只能靠全局状态猜自己该做什么。
    ///
    /// # Errors
    ///
    /// [`EventFailure`]：项目的默认导出没有 `onJob` 时报 [`CodeError::JsException`]
    /// 并点名缺的钩子与作业名 —— 与缺 `onTimer` 同一处理，不静默成功。
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_job_collecting(
        &self,
        job_id: hbot_core::JobId,
        bot_id: hbot_core::BotId,
        budget_ms: u64,
        name: &str,
        payload: serde_json::Value,
        idempotency_key: &str,
        conversation: Option<String>,
    ) -> Result<EventOutcome, EventFailure> {
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Job {
            job_id,
            bot_id,
            budget_ms,
            name: name.to_owned(),
            payload,
            idempotency_key: idempotency_key.to_owned(),
            conversation,
            reply,
        })
        .map_err(EventFailure::without_output)?;

        match result.recv_timeout(self.backstop()) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => {
                Err(EventFailure::without_output(CodeError::SandboxDead {
                    message: format!(
                        "isolate did not answer within {:?}; the worker thread is wedged",
                        self.backstop()
                    ),
                }))
            }
            Err(RecvTimeoutError::Disconnected) => Err(EventFailure::without_output(self.dead())),
        }
    }

    /// 跑一次生命周期钩子（{BT}onStart{BT} / {BT}onStop{BT}）。
    ///
    /// 缺钩子时**成功返回**（不报错）：清单里没有「声明生命周期钩子」这一项，所以「没写」
    /// 是最常见的情况。返回 `Ok` 意味着「该跑的都跑了」，而不是「一定写了钩子」。
    ///
    /// {BT}onStart{BT} 失败要当成启动失败处理（调用方负责回滚）；{BT}onStop{BT} 失败只该落一行
    /// error 日志 —— 停机路径上没有任何人在等它的结果。
    pub fn dispatch_lifecycle_collecting(
        &self,
        phase: hbot_core::LifecyclePhase,
        reason: Option<hbot_core::StopReason>,
    ) -> Result<EventOutcome, EventFailure> {
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Lifecycle {
            phase,
            reason,
            reply,
        })
        .map_err(EventFailure::without_output)?;

        match result.recv_timeout(self.backstop()) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => {
                Err(EventFailure::without_output(CodeError::SandboxDead {
                    message: format!(
                        "isolate did not answer within {:?}; the worker thread is wedged",
                        self.backstop()
                    ),
                }))
            }
            Err(RecvTimeoutError::Disconnected) => Err(EventFailure::without_output(self.dead())),
        }
    }
    /// 跑一次 `onWebhook`，把 handler 的返回值一并带回来。
    ///
    /// 与 `Sandbox::dispatch_job_collecting` 同形，区别在第二个返回值：webhook 的应答体是
    /// handler 的**返回值**，不是 `ctx.reply` 收集到的文本 —— 调用方在等 HTTP 响应，只有
    /// 返回值能当应答。
    ///
    /// `body` 已由传输层按 UTF-8 校验；非法编码在更外层就变成 400，走不到这里。
    pub fn dispatch_webhook_collecting(
        &self,
        route: &str,
        method: &str,
        content_type: Option<&str>,
        body: &str,
        budget_ms: Option<u64>,
    ) -> Result<(EventOutcome, Option<serde_json::Value>), EventFailure> {
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Webhook {
            route: route.to_owned(),
            method: method.to_owned(),
            content_type: content_type.map(str::to_owned),
            body: body.to_owned(),
            budget_ms,
            reply,
        })
        .map_err(EventFailure::without_output)?;

        match result.recv_timeout(self.backstop()) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => {
                Err(EventFailure::without_output(CodeError::SandboxDead {
                    message: format!(
                        "isolate did not answer within {:?}; the worker thread is wedged",
                        self.backstop()
                    ),
                }))
            }
            Err(RecvTimeoutError::Disconnected) => Err(EventFailure::without_output(self.dead())),
        }
    }
    /// Run `onMessage` for one JSON event.
    ///
    /// This is a blocking call: use it from `spawn_blocking` or a dedicated
    /// thread, never from an async reactor thread. The isolate enforces
    /// [`Limits::handler_timeout`]; this method only holds a longer backstop in
    /// case the worker thread is wedged.
    ///
    /// `Sandbox` is `Send + Sync`, so nothing stops several threads from calling
    /// this concurrently; the worker still runs one command at a time and answers
    /// them in arrival order. That is safe but not free: a burst deeper than the
    /// inbox turns into [`CodeError::SandboxDead`] instead of queueing forever.
    /// Per-conversation serialization upstream (`hbot-bot`) is what keeps that
    /// from happening in practice — do not rely on this type for it.
    ///
    /// # Errors
    ///
    /// [`CodeError::JsException`], [`CodeError::Timeout`],
    /// [`CodeError::MemoryLimit`], or [`CodeError::SandboxDead`] when the
    /// isolate is gone.
    ///
    /// This drops the logs a failed handler already wrote; call
    /// [`Sandbox::dispatch_collecting`] when they matter (the host does — see
    /// [`EventFailure`]).
    pub fn dispatch(&self, event: &serde_json::Value) -> Result<EventOutcome, CodeError> {
        // Thin wrapper over the collecting form: the isolate collects the logs
        // either way, and this signature predates `EventFailure`. Callers that
        // only care whether the event failed keep it unchanged.
        self.dispatch_collecting(event)
            .map_err(|failure| *failure.error)
    }

    /// [`Sandbox::dispatch`], keeping the `ctx.log()` lines a failed handler had
    /// already written.
    ///
    /// A handler that logs three lines and then throws must not lose them: the
    /// logs are usually the only clue to *why* it threw, and the isolate has
    /// already collected them by the time the exception surfaces. This is the
    /// same dispatch, with the collected output attached to the failure instead
    /// of dropped by [`Self::finish`].
    ///
    /// The successful path is byte-for-byte [`Sandbox::dispatch`]. On failure,
    /// `logs` is empty only when no handler ever ran: the payload did not
    /// serialise, the isolate was already gone, or its inbox stayed full.
    ///
    /// # Errors
    ///
    /// [`EventFailure`] carrying the same [`CodeError`] [`Sandbox::dispatch`]
    /// reports, plus everything `ctx.log()` captured before the failure.
    pub fn dispatch_collecting(
        &self,
        event: &serde_json::Value,
    ) -> Result<EventOutcome, EventFailure> {
        let payload = payload_of(event)?;
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Event {
            payload,
            reply,
            debug: false,
        })
        .map_err(EventFailure::without_output)?;

        match result.recv_timeout(self.backstop()) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => {
                Err(EventFailure::without_output(CodeError::SandboxDead {
                    message: format!(
                        "isolate did not answer within {:?}; the worker thread is wedged",
                        self.backstop()
                    ),
                }))
            }
            Err(RecvTimeoutError::Disconnected) => Err(EventFailure::without_output(self.dead())),
        }
    }

    /// Current heap usage of the isolate.
    ///
    /// # Errors
    ///
    /// [`CodeError::SandboxDead`] when the isolate is gone.
    pub fn memory(&self) -> Result<MemoryReport, CodeError> {
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Memory { reply })?;
        match result.recv_timeout(self.backstop()) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => Err(CodeError::SandboxDead {
                message: "isolate did not report memory in time".to_owned(),
            }),
            Err(RecvTimeoutError::Disconnected) => Err(self.dead()),
        }
    }

    /// 这个 isolate 线程累计消耗的 CPU 纳秒（内核 + 用户）。
    ///
    /// 只统计 isolate 线程自己的执行：线程启动 / runtime 构建 / 模块求值 /
    /// onStart 与命令循环都计入；宿主编译、UI、DB、其他线程不计。
    /// Windows 以外平台没有采样，返回 `None`，不要当成 0。
    #[must_use]
    pub fn cpu_nanos(&self) -> Option<u64> {
        if cfg!(target_os = "windows") {
            Some(self.cpu.load(Ordering::Relaxed))
        } else {
            None
        }
    }

    /// The limits this isolate was created with.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Replace this isolate's breakpoints.
    ///
    /// Takes effect on the next instrumented line the worker reaches, so a
    /// running handler is never interrupted mid-statement. Safe to call from any
    /// thread and while a dispatch is in flight — including from inside
    /// [`DebugSink::paused`], which is how a debugger UI changes breakpoints
    /// while parked.
    ///
    /// A release build has no probes, so this stores a set nothing will consult.
    pub fn set_breakpoints(&self, breakpoints: Breakpoints) {
        // Publish the cheap "is there anything at all" flag first: a probe that
        // sees an empty set must never take this mutex.
        self.control.note_breakpoints(!breakpoints.is_empty());
        let mut debug = self
            .debug
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        debug.breakpoints = breakpoints;
    }

    /// Current breakpoints (a snapshot; never blocks on the worker).
    #[must_use]
    pub fn breakpoints(&self) -> Breakpoints {
        self.debug
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .breakpoints
            .clone()
    }

    /// Whether the worker is parked at a breakpoint right now.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.debug
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .paused
    }

    /// Run `onMessage` with a debug sink attached.
    ///
    /// With `sink: None` this is exactly [`Sandbox::dispatch`]: no probe stops,
    /// and a debug build behaves like the release one.
    ///
    /// With a sink, every instrumented line the worker reaches asks the sink
    /// whether to stop; when it stops, the sink runs **on the worker thread** and
    /// blocks there until it returns a [`DebugAction`]
    /// (`docs/02-architecture.md` §6.5.1). So:
    ///
    /// * call this from `spawn_blocking` or a dedicated thread, never from an
    ///   async reactor;
    /// * the sink must bound itself — `hbot_core::debug` asks for 5 minutes —
    ///   because this call waits for it;
    /// * a sink that never returns keeps this call waiting. It is not reported as
    ///   [`CodeError::SandboxDead`] while the isolate says it is paused, because
    ///   a user staring at a paused frame is not a wedged worker. The
    ///   [`Limits::handler_timeout`] budget keeps running underneath, so the
    ///   handler is still cut off with [`CodeError::Timeout`] as soon as it
    ///   resumes — a paused debugger cannot disable the timeout.
    ///
    /// # Errors
    ///
    /// Same as [`Sandbox::dispatch`], plus the timeout behaviour above. Logs a
    /// failed handler already wrote are dropped here, exactly as in
    /// [`Sandbox::dispatch`]; use [`Sandbox::dispatch_with_debug_collecting`]
    /// to keep them.
    pub fn dispatch_with_debug(
        &self,
        event: &serde_json::Value,
        sink: Option<&dyn DebugSink>,
    ) -> Result<EventOutcome, CodeError> {
        self.dispatch_with_debug_collecting(event, sink)
            .map_err(|failure| *failure.error)
    }

    /// [`Sandbox::dispatch_with_debug`], keeping the logs of a failed handler.
    ///
    /// The debugger needs the same diagnostic output as the plain path: someone
    /// stepping through a handler that then throws wants the lines it printed
    /// before the throw. Blocking contract is identical to
    /// [`Sandbox::dispatch_with_debug`] — call it from `spawn_blocking` or a
    /// dedicated thread.
    ///
    /// # Errors
    ///
    /// [`EventFailure`] carrying the same [`CodeError`]
    /// [`Sandbox::dispatch_with_debug`] reports, plus everything `ctx.log()`
    /// captured before the failure.
    pub fn dispatch_with_debug_collecting(
        &self,
        event: &serde_json::Value,
        sink: Option<&dyn DebugSink>,
    ) -> Result<EventOutcome, EventFailure> {
        let payload = payload_of(event)?;
        let armed = sink.is_some();
        // The guard serializes debug dispatches and keeps the sink slot alive;
        // `clear_sink` below runs for every exit path, including errors.
        let guard = self.control.begin_dispatch(sink);
        let outcome = self.dispatch_instrumented(payload, armed);
        self.control.clear_sink();
        drop(guard);
        outcome
    }

    /// Queue an event whose probes may stop, and wait for the reply.
    ///
    /// Split out of [`Sandbox::dispatch_with_debug_collecting`] so the sink slot
    /// is cleared on every path, including [`Sandbox::send`] failing.
    fn dispatch_instrumented(
        &self,
        payload: String,
        armed: bool,
    ) -> Result<EventOutcome, EventFailure> {
        let (reply, result) = std::sync::mpsc::channel();
        self.send(Command::Event {
            payload,
            reply,
            debug: armed,
        })
        .map_err(EventFailure::without_output)?;

        let backstop = self.backstop();
        let mut wedged_for = Duration::ZERO;
        loop {
            match result.recv_timeout(DEBUG_POLL) {
                Ok(outcome) => return outcome,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(EventFailure::without_output(self.dead()));
                }
                Err(RecvTimeoutError::Timeout) => {
                    if self.is_paused() {
                        // Parked in the sink on purpose: restart the wedge clock
                        // instead of reporting a healthy isolate as dead.
                        wedged_for = Duration::ZERO;
                        continue;
                    }
                    wedged_for = wedged_for.saturating_add(DEBUG_POLL);
                    if wedged_for >= backstop {
                        return Err(EventFailure::without_output(CodeError::SandboxDead {
                            message: format!(
                                "isolate did not answer within {backstop:?}; the worker thread is wedged"
                            ),
                        }));
                    }
                }
            }
        }
    }

    fn backstop(&self) -> Duration {
        self.limits
            .handler_timeout
            .saturating_mul(3)
            .saturating_add(Duration::from_secs(1))
    }

    /// How long [`Drop`] waits for the worker to stop.
    ///
    /// The interrupt handler kills a spinning handler shortly after
    /// [`Limits::handler_timeout`], so that budget plus a grace second covers
    /// every case where QuickJS is actually executing code. Anything that takes
    /// longer is a worker wedged inside a host call or awaiting a promise that
    /// never settles, and waiting for it would hang the host.
    fn shutdown_budget(&self) -> Duration {
        self.limits
            .handler_timeout
            .saturating_add(Duration::from_secs(1))
    }

    /// Queue `command` for the worker without blocking forever.
    ///
    /// A blocking `send` on a full inbox is a host hang: the worker only drains
    /// it by executing commands, and a wedged worker never will. The backstop
    /// turns that into [`CodeError::SandboxDead`] instead.
    ///
    /// This polls because `std`'s `SyncSender::send_timeout` is still unstable;
    /// the retry interval is short enough that a healthy worker never notices,
    /// and the loop only runs when the inbox is actually full.
    fn send(&self, command: Command) -> Result<(), CodeError> {
        let backstop = self.backstop();
        let deadline = Instant::now() + backstop;
        let mut command = command;
        loop {
            match self.commands.try_send(command) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Disconnected(_)) => return Err(self.dead()),
                Err(TrySendError::Full(returned)) => {
                    if Instant::now() >= deadline {
                        return Err(CodeError::SandboxDead {
                            message: format!(
                                "isolate inbox is still full after {backstop:?}; the worker thread is wedged"
                            ),
                        });
                    }
                    command = returned;
                    std::thread::sleep(SEND_RETRY);
                }
            }
        }
    }

    fn dead(&self) -> CodeError {
        CodeError::SandboxDead {
            message: "isolate worker stopped".to_owned(),
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // Ask the worker to stop. `try_send` rather than `send`: a wedged worker
        // never drains the inbox, and blocking here is exactly the host hang
        // this method must not cause. A full inbox already means the worker is
        // wedged (one in-flight command plus a `COMMAND_BUFFER` sized backlog is
        // more than the per-conversation serialization upstream would produce);
        // a closed channel means it already stopped.
        let _ = self.commands.try_send(Command::Shutdown);

        // Joining unconditionally was the S1 bug: a worker stuck inside QuickJS
        // (or awaiting a promise that never settles) never returns, so dropping
        // a `Sandbox` hung the whole host with no output and no CPU use. Wait for
        // a bounded grace period, then detach the thread and leave a log line —
        // a leaked thread is bad, a frozen user application is worse.
        let budget = self.shutdown_budget();
        // Take the receiver out of its slot so the bounded wait below holds no
        // lock. Only this method ever takes it, so a second `Drop` cannot run and
        // a missing receiver can only mean "already stopped".
        let finished = self
            .finished
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let stopped = match finished {
            Some(finished) => finished.recv_timeout(budget),
            None => Err(RecvTimeoutError::Disconnected),
        };
        let Some(worker) = self.worker.take() else {
            return;
        };
        match stopped {
            // Normal stop — or the sender was dropped because the thread body
            // ended (including a panic), in which case joining cannot block.
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                if worker.join().is_err() {
                    // A panicking worker is a bug, and it is also invisible to
                    // the caller because the panic happened on another thread.
                    // Record it instead of swallowing it silently.
                    tracing::error!("hbot-isolate thread panicked");
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                tracing::error!(
                    budget_ms = budget.as_millis(),
                    "hbot-isolate thread did not stop within the shutdown budget; detaching it \
                     (the isolate may be blocked in JavaScript or waiting on a promise that never settles)"
                );
                // Dropping the handle detaches the thread instead of joining it.
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The acceptance point for `Sandbox`'s auto traits.
    ///
    /// `hbot-rpc` boxes a sandbox into an executor that must be `Send + Sync`,
    /// and `Arc<Sandbox>: Send` additionally requires `Sandbox: Sync`. This
    /// failed when `finished: Receiver<()>` was stored bare: `Receiver` is
    /// `!Sync`, so the whole chain `Sandbox -> Arc<Sandbox> -> Worker` was
    /// `!Send` and the RPC crate could not compile. It is a compile-time
    /// assertion on purpose — a runtime test could pass while the bound rots.
    #[test]
    fn sandbox_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        fn assert_send<T: Send>() {}

        assert_send_sync::<Sandbox>();
        // `Arc<T>: Send` needs `T: Send + Sync`, which is the bound the RPC
        // crate's executor actually requires of whatever it stores.
        assert_send::<Arc<Sandbox>>();
    }

    #[test]
    fn out_of_memory_messages_are_recognised() {
        assert!(is_out_of_memory("out of memory"));
        assert!(is_out_of_memory("InternalError: Out Of Memory"));
        assert!(!is_out_of_memory("timeout"));
        assert!(!is_out_of_memory("cannot read property of undefined"));
    }

    #[test]
    fn interrupt_flag_wins_over_the_message() {
        let limits = Limits::default();
        let error = CodeError::JsException {
            message: "timeout".to_owned(),
            stack: None,
        };
        assert_eq!(
            classify(error, true, limits).code(),
            crate::error::code::TIMEOUT
        );
    }

    #[test]
    fn out_of_memory_is_classified_as_memory_limit() {
        let limits = Limits::new().with_memory_bytes(1024);
        let error = CodeError::JsException {
            message: "out of memory".to_owned(),
            stack: None,
        };
        let classified = classify(error, false, limits);
        assert_eq!(classified.code(), crate::error::code::MEMORY_LIMIT);
        assert!(matches!(
            classified,
            CodeError::MemoryLimit { limit_bytes: 1024 }
        ));
    }
}
