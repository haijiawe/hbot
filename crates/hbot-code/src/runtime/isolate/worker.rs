use super::event::*;
use super::hooks::*;
use super::loader::*;
use super::*;

/// Serialise one event payload for the worker.
///
/// Shared by every dispatch entry point so the "not JSON-serialisable" failure
/// is byte-identical whichever one the caller uses.
pub(super) fn payload_of(event: &serde_json::Value) -> Result<String, EventFailure> {
    serde_json::to_string(event).map_err(|error| {
        EventFailure::without_output(CodeError::JsException {
            message: format!("event is not JSON-serialisable: {error}"),
            stack: None,
        })
    })
}

/// A request from the owner thread to the isolate thread.
pub(super) enum Command {
    /// Run the handler for `payload` and answer on `reply`.
    Event {
        payload: String,
        /// The outcome *or* the failure with the handler's collected logs, so
        /// the error path does not throw away what the handler printed.
        reply: Sender<Result<EventOutcome, EventFailure>>,
        /// Whether the caller attached a [`DebugSink`], i.e. whether probes may
        /// stop during this event. `false` for [`Sandbox::dispatch`], so a
        /// debug build runs uninstrumented unless someone is watching.
        debug: bool,
    },
    /// Report heap usage.
    Memory {
        reply: Sender<Result<MemoryReport, CodeError>>,
    },
    /// Run `onTimer(ctx, name)` for one schedule and answer on `reply`.
    ///
    /// A separate command rather than a synthesised `Event`: a timer has no
    /// inbound message, so it must not go through `build_event` (which would
    /// clear the device/state identity and hand the handler a fake payload).
    ///
    /// `conversation` is the plan's declared reply target, straight from
    /// [`hbot_core::DueSchedule`]. `None` means the plan named none, and then
    /// `ctx.reply` throws `HBOT_TIMER_NO_TARGET` instead of letting the host
    /// guess a destination: guessing wrong means posting into a stranger's
    /// group.
    Timer {
        name: String,
        conversation: Option<String>,
        reply: Sender<Result<EventOutcome, EventFailure>>,
    },
    /// 跑一次 `onJob(ctx, name)`：宿主取到一条到期作业后派发，答案回 `reply`。
    ///
    /// 与 `Timer` 同理，是独立变体而不是合成的 `Event`：作业没有入站消息，
    /// 走 `build_event` 会清空设备/状态身份并给作业一个假 payload。
    ///
    /// `idempotency_key` 是落库时用的那一个（默认取原消息的 messageId）：作业体
    /// 拿它做自己的幂等判断，因为**宿主保证的是至少一次**，不是恰好一次。
    Job {
        job_id: hbot_core::JobId,
        /// 这条作业属于哪个 bot：`ctx.kv` 的键空间按 bot 隔离，作业没有入站会话，
        /// 但仍必须知道自己的 bot，否则状态能力只能一律清空。
        bot_id: hbot_core::BotId,
        /// 该作业类型的预算（毫秒），来自入队时那一行的 `budget_ms`。
        ///
        /// 跟着行走而不是跟着清单走：改清单不该让已经排队的那条作业换一个预算。
        budget_ms: u64,
        name: String,
        payload: serde_json::Value,
        idempotency_key: String,
        conversation: Option<String>,
        reply: Sender<Result<EventOutcome, EventFailure>>,
    },

    /// 跑一次 `onResume(ctx, message)`：一条消息命中了一个等待，宿主把这条消息交给
    /// 恢复钩子而不是 `onMessage`。
    ///
    /// 与 `Timer` / `Job` 同理是独立变体：恢复事件既有入站消息（`message`），又没有
    /// 「这个 handler 在回答当前消息」这层语义 —— 它回答的是**之前**那次提问。走
    /// `build_event` 会让 `ctx.session.prompt` 挂到这条消息自己身上，形成自唤醒。
    Resume {
        /// 唤醒它的那条消息的完整事件 JSON（`event_json` 的产物）。
        message_payload: String,
        wait_key: String,
        wait_prompt: String,
        /// 回复目标（等待行里的 `conversation_external_id`）。
        conversation: Option<String>,
        reply: Sender<Result<EventOutcome, EventFailure>>,
    },
    /// 跑一次 `onWebhook(ctx)`：外部系统的一次 HTTP 请求，handler 的返回值就是应答。
    ///
    /// 与 `Timer` / `Job` 同理是独立变体：webhook 既没有入站消息也没有会话，走
    /// `build_event` 会给它一个假 payload，还会把设备/状态身份留在槽位上。
    ///
    /// 应答体不走 `HostOutput`（那是日志与回复的收集器），而是随这条命令的 `reply`
    /// 一起回来：调用方在等 HTTP 响应，晚一步就没有意义了。
    Webhook {
        route: String,
        method: String,
        content_type: Option<String>,
        /// 请求体（传输层已按 UTF-8 校验过，这里不会拿到半截字符）。
        body: String,
        /// 这条路由自己的预算（毫秒）；`None` = 用 `limits.handlerTimeout`。
        budget_ms: Option<u64>,
        reply: Sender<Result<(EventOutcome, Option<serde_json::Value>), EventFailure>>,
    },
    /// 跑一次生命周期钩子（`onStart` / `onStop`）。
    ///
    /// 一个变体带阶段而不是两个：两者的预算、ctx 与失败处理不同，但派发路径完全一样
    /// （编译 → 取 worker → 在 isolate 上跑一个可选钩子），而那段是最容易写错的地方。
    Lifecycle {
        phase: hbot_core::LifecyclePhase,
        /// `onStop` 的原因；`onStart` 时为 `None`。
        reason: Option<hbot_core::StopReason>,
        reply: Sender<Result<EventOutcome, EventFailure>>,
    },
    /// Stop the worker loop.
    Shutdown,
}

/// 一条命令的 CPU 采样守卫：Drop 时把本线程 CPU 增量加到 isolate 计数器。
///
/// 采样失败（非 Windows 或系统调用失败）就不加，读侧会看到 `None`，不会把
/// “没测到”伪装成“0”。
struct CpuScope<'a> {
    counter: &'a AtomicU64,
    start: Option<u64>,
}

impl<'a> CpuScope<'a> {
    fn new(counter: &'a AtomicU64) -> Self {
        Self {
            counter,
            start: cpu_time::thread_cpu_nanos(),
        }
    }
}

impl Drop for CpuScope<'_> {
    fn drop(&mut self) {
        if let (Some(start), Some(end)) = (self.start, cpu_time::thread_cpu_nanos()) {
            self.counter
                .fetch_add(end.saturating_sub(start), Ordering::Relaxed);
        }
    }
}

/// Thread body: build the realm once, then serve commands until shutdown.
#[allow(clippy::too_many_arguments)]
pub(super) fn worker(
    inbox: &Receiver<Command>,
    project: Arc<CompiledProject>,
    limits: Limits,
    debug: Arc<Mutex<DebugState>>,
    control: Arc<DebugControl>,
    http: Arc<HttpConfig>,
    device: Arc<DeviceSlot>,
    state: Arc<StateSlot>,
    ai: Arc<AiSlot>,
    jobs: Arc<JobSlot>,
    session: Arc<crate::session::SessionSlot>,
    send: Arc<SendSlot>,
    sql: Arc<crate::sql::SqlSlot>,
    files: Arc<FileSlot>,
    group: Arc<crate::group::GroupSlot>,
    feature: Arc<crate::feature::FeatureSlot>,
    cpu: Arc<AtomicU64>,
    started: &Sender<Result<(), CodeError>>,
    finished: &Sender<()>,
) {
    if let Err(error) = serve(
        inbox, project, limits, debug, control, http, device, state, ai, jobs, session, send, sql,
        files, group, feature, cpu, started,
    ) {
        tracing::error!(
            code = error.code(),
            error = %error,
            "hbot-code isolate worker stopped"
        );
        let code = error.code();
        let message = error.to_string();
        // Tell `Sandbox::spawn` if it is still waiting for the entry module.
        let _ = started.send(Err(error));
        // Callers blocked on a reply must not wait for their backstop.
        let failure = CodeError::SandboxDead {
            message: format!("{code}: {message}"),
        };
        // Reject queued commands until the owner shuts us down. `Shutdown` must
        // end this loop: the owner joins this thread while it still holds the
        // command sender, so the channel never disconnects on its own — a worker
        // that ignores the shutdown message deadlocks the host on drop.
        while let Ok(command) = inbox.recv() {
            match command {
                Command::Shutdown => break,
                other => reject(other, &failure),
            }
        }
    }

    // Tell `Sandbox::drop` the thread is about to end so it stops waiting.
    let _ = finished.send(());
}

fn reject(command: Command, failure: &CodeError) {
    let message = failure.to_string();
    match command {
        Command::Event { reply, .. } => {
            // The isolate is gone, so no handler ran for this event: there is
            // nothing collected to report.
            let _ = reply.send(Err(EventFailure::without_output(CodeError::SandboxDead {
                message,
            })));
        }
        Command::Memory { reply } => {
            let _ = reply.send(Err(CodeError::SandboxDead { message }));
        }
        Command::Timer { reply, .. } => {
            let _ = reply.send(Err(EventFailure::without_output(CodeError::SandboxDead {
                message,
            })));
        }
        Command::Resume { reply, .. } => {
            let _ = reply.send(Err(EventFailure::without_output(CodeError::SandboxDead {
                message: message.clone(),
            })));
        }
        Command::Lifecycle { reply, .. } => {
            let _ = reply.send(Err(EventFailure::without_output(CodeError::SandboxDead {
                message,
            })));
        }
        Command::Webhook { reply, .. } => {
            let _ = reply.send(Err(EventFailure::without_output(CodeError::SandboxDead {
                message,
            })));
        }
        Command::Job { reply, .. } => {
            // 作业体没跑：宿主按失败计入 attempts，并按声明的重试次数退避。
            let _ = reply.send(Err(EventFailure::without_output(CodeError::SandboxDead {
                message,
            })));
        }
        Command::Shutdown => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn serve(
    inbox: &Receiver<Command>,
    project: Arc<CompiledProject>,
    limits: Limits,
    debug: Arc<Mutex<DebugState>>,
    control: Arc<DebugControl>,
    http: Arc<HttpConfig>,
    device: Arc<DeviceSlot>,
    state: Arc<StateSlot>,
    ai: Arc<AiSlot>,
    jobs: Arc<JobSlot>,
    session: Arc<crate::session::SessionSlot>,
    send: Arc<SendSlot>,
    sql: Arc<crate::sql::SqlSlot>,
    files: Arc<FileSlot>,
    group: Arc<crate::group::GroupSlot>,
    feature: Arc<crate::feature::FeatureSlot>,
    cpu: Arc<AtomicU64>,
    started: &Sender<Result<(), CodeError>>,
) -> Result<(), CodeError> {
    // 从线程启动到 entry 求值 / onStart 完成都算这个 isolate 的 CPU：这段时间
    // 不在命令循环里，但它是真实成本。`drop` 在 `started` 通知之前显式发生，
    // 避免和下面的逐命令 scope 重叠，也保证 spawn 返回时计数器已更新。
    let startup_cpu = CpuScope::new(&cpu);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| CodeError::SandboxDead {
            message: format!("cannot build isolate tokio runtime: {error}"),
        })?;
    let local = tokio::task::LocalSet::new();
    trace("runtime built");
    let quicksjs = AsyncRuntime::new().map_err(js_error)?;
    trace("async runtime created");
    let deadline = Arc::new(Deadline::new());
    let output = Arc::new(Mutex::new(HostOutput::default()));

    // Configure the realm before anything is evaluated: limits first, then the
    // loader, so even the entry module cannot dodge them.
    {
        let quicksjs_runtime = &quicksjs;
        let project = &project;
        let guard = Arc::clone(&deadline);
        let interrupt = Box::new(move || guard.check());
        local.block_on(&runtime, async move {
            quicksjs_runtime.set_memory_limit(limits.memory_bytes).await;
            quicksjs_runtime
                .set_max_stack_size(limits.stack_bytes)
                .await;
            quicksjs_runtime
                .set_interrupt_handler(Some(interrupt))
                .await;
            quicksjs_runtime
                .set_loader(
                    ProjectResolver::new(Arc::clone(project)),
                    ProjectLoader::new(Arc::clone(project)),
                )
                .await;
        });
    }

    let context = local
        .block_on(&runtime, async { AsyncContext::full(&quicksjs).await })
        .map_err(js_error)?;
    trace("async context ready");

    let entry = format!("{ENTRY_SPECIFIER_PREFIX}{}", project.entry());
    let boot_feature = Arc::clone(&feature);
    let boot = {
        let context = &context;
        let output = &output;
        let deadline = &deadline;
        let project = &project;
        let debug = &debug;
        let control = &control;
        let http = &http;
        let device = &device;
        let state = &state;
        let ai = &ai;
        let jobs = &jobs;
        let session = &session;
        let send = &send;
        let sql = &sql;
        local.block_on(&runtime, async move {
            context
                .async_with(async |ctx| {
                    bootstrap(
                        &ctx,
                        &entry,
                        output,
                        deadline,
                        project,
                        debug,
                        control,
                        http,
                        device,
                        state,
                        ai,
                        jobs,
                        session,
                        send,
                        sql,
                        &files,
                        &group,
                        &boot_feature,
                        limits,
                    )
                    .await
                })
                .await
        })
    };
    let hooks = boot?;
    let handler = hooks.message;
    let group_events = hooks.group_events;

    // 启动阶段到此结束；先落 CPU 再解除 `Sandbox::spawn`，这样调用方拿到
    // sandbox 时计数器已经包含模块求值 / onStart，不会读到「还没加上」。
    drop(startup_cpu);
    // Only now is the bot callable; unblock `Sandbox::spawn`.
    let _ = started.send(Ok(()));

    while let Ok(command) = inbox.recv() {
        // 只把这个 isolate 线程在命令处理期间消耗的 CPU 累加到自己的计数器；
        // 启动阶段的消耗已由 `startup_cpu` 先计入。计数发生在 worker 线程内，
        // 读侧不需要拿槽位锁。
        let _cpu_scope = CpuScope::new(&cpu);
        match command {
            Command::Shutdown => break,
            Command::Memory { reply } => {
                let usage = local.block_on(&runtime, async { quicksjs.memory_usage().await });
                let _ = reply.send(Ok(memory_report(usage, limits)));
            }
            Command::Event {
                payload,
                reply,
                debug: instrumented,
            } => {
                let event_feature = Arc::clone(&feature);
                let raw = {
                    let context = &context;
                    let handler = &handler;
                    let output = &output;
                    let deadline = &deadline;
                    let project = &project;
                    let control = &control;
                    let device = &device;
                    let state = &state;
                    let ai = &ai;
                    let jobs = &jobs;
                    let session = &session;
                    let sql = &sql;
                    local.block_on(&runtime, async move {
                        context
                            .async_with(async |ctx| {
                                run_event(
                                    &ctx,
                                    &payload,
                                    handler,
                                    output,
                                    deadline,
                                    project,
                                    control,
                                    device,
                                    state,
                                    ai,
                                    jobs,
                                    session,
                                    sql,
                                    &event_feature,
                                    group_events,
                                    instrumented,
                                    limits,
                                )
                                .await
                            })
                            .await
                    })
                };
                let usage = local.block_on(&runtime, async { quicksjs.memory_usage().await });
                let _ = reply.send(finish(raw, memory_report(usage, limits), limits));
            }
            Command::Timer {
                name,
                conversation,
                reply,
            } => {
                let raw = {
                    let context = &context;
                    let timer_handler = &hooks.timer;
                    let output = &output;
                    let deadline = &deadline;
                    let project = &project;
                    let control = &control;
                    let device = &device;
                    let state = &state;
                    let ai = &ai;
                    let conversation = conversation.as_deref();
                    local.block_on(&runtime, async move {
                        context
                            .async_with(async |ctx| {
                                run_timer(
                                    &ctx,
                                    &name,
                                    conversation,
                                    timer_handler,
                                    output,
                                    deadline,
                                    project,
                                    control,
                                    device,
                                    state,
                                    ai,
                                    limits,
                                )
                                .await
                            })
                            .await
                    })
                };
                let usage = local.block_on(&runtime, async { quicksjs.memory_usage().await });
                let _ = reply.send(finish(raw, memory_report(usage, limits), limits));
            }
            Command::Job {
                job_id,
                bot_id,
                budget_ms,
                name,
                payload,
                idempotency_key,
                conversation,
                reply,
            } => {
                let raw = {
                    let context = &context;
                    let job_handler = &hooks.job;
                    let output = &output;
                    let deadline = &deadline;
                    let project = &project;
                    let control = &control;
                    let device = &device;
                    let state = &state;
                    let ai = &ai;
                    let jobs = &jobs;
                    let conversation = conversation.as_deref();
                    let payload = &payload;
                    let idempotency_key = idempotency_key.as_str();
                    let budget = Duration::from_millis(budget_ms);
                    local.block_on(&runtime, async move {
                        context
                            .async_with(async |ctx| {
                                run_job(
                                    &ctx,
                                    job_id,
                                    bot_id,
                                    &name,
                                    payload,
                                    idempotency_key,
                                    conversation,
                                    budget,
                                    job_handler,
                                    output,
                                    deadline,
                                    project,
                                    control,
                                    device,
                                    state,
                                    ai,
                                    jobs,
                                )
                                .await
                            })
                            .await
                    })
                };
                let usage = local.block_on(&runtime, async { quicksjs.memory_usage().await });
                let _ = reply.send(finish(raw, memory_report(usage, limits), limits));
            }
            Command::Lifecycle {
                phase,
                reason,
                reply,
            } => {
                let raw = {
                    let context = &context;
                    let start_handler = &hooks.start;
                    let stop_handler = &hooks.stop;
                    let output = &output;
                    let deadline = &deadline;
                    let project = &project;
                    let control = &control;
                    let ai = &ai;
                    let budget = match phase {
                        hbot_core::LifecyclePhase::Start => limits.handler_timeout,
                        // 停机的预算与 handler 分开定：那个是「不拖住会话」，这个是「不拖住停机」。
                        hbot_core::LifecyclePhase::Stop => hbot_core::STOP_BUDGET,
                    };
                    local.block_on(&runtime, async move {
                        context
                            .async_with(async |ctx| {
                                run_lifecycle(
                                    &ctx,
                                    phase,
                                    reason,
                                    budget,
                                    start_handler,
                                    stop_handler,
                                    output,
                                    deadline,
                                    project,
                                    control,
                                    ai,
                                )
                                .await
                            })
                            .await
                    })
                };
                let usage = local.block_on(&runtime, async { quicksjs.memory_usage().await });
                let _ = reply.send(finish(raw, memory_report(usage, limits), limits));
            }
            Command::Webhook {
                route,
                method,
                content_type,
                body,
                budget_ms,
                reply,
            } => {
                let raw = {
                    let context = &context;
                    let webhook_handler = &hooks.webhook;
                    let output = &output;
                    let deadline = &deadline;
                    let project = &project;
                    let control = &control;
                    let ai = &ai;
                    let content_type = content_type.as_deref();
                    let host_budget = limits.handler_timeout;
                    let budget = budget_ms
                        .map_or(host_budget, |ms| Duration::from_millis(ms).min(host_budget));
                    local.block_on(&runtime, async move {
                        context
                            .async_with(async |ctx| {
                                run_webhook(
                                    &ctx,
                                    &route,
                                    &method,
                                    content_type,
                                    &body,
                                    budget,
                                    webhook_handler,
                                    output,
                                    deadline,
                                    project,
                                    control,
                                    ai,
                                )
                                .await
                            })
                            .await
                    })
                };
                let usage = local.block_on(&runtime, async { quicksjs.memory_usage().await });
                let RawWebhook { event, response } = raw;
                let finished = finish(event, memory_report(usage, limits), limits)
                    .map(|outcome| (outcome, response));
                let _ = reply.send(finished);
            }
            Command::Resume {
                message_payload,
                wait_key,
                wait_prompt,
                conversation,
                reply,
            } => {
                let raw = {
                    let context = &context;
                    let resume_handler = &hooks.resume;
                    let output = &output;
                    let deadline = &deadline;
                    let project = &project;
                    let control = &control;
                    let device = &device;
                    let state = &state;
                    let ai = &ai;
                    let jobs = &jobs;
                    let session = &session;
                    let conversation = conversation.as_deref();
                    let message_payload = message_payload.as_str();
                    let wait_key = wait_key.as_str();
                    let wait_prompt = wait_prompt.as_str();
                    local.block_on(&runtime, async move {
                        context
                            .async_with(async |ctx| {
                                run_resume(
                                    &ctx,
                                    message_payload,
                                    wait_key,
                                    wait_prompt,
                                    conversation,
                                    resume_handler,
                                    output,
                                    deadline,
                                    project,
                                    control,
                                    device,
                                    state,
                                    ai,
                                    jobs,
                                    session,
                                    limits,
                                )
                                .await
                            })
                            .await
                    })
                };
                let usage = local.block_on(&runtime, async { quicksjs.memory_usage().await });
                let _ = reply.send(finish(raw, memory_report(usage, limits), limits));
            }
        }
    }

    Ok(())
}

/// Turn QuickJS' allocator numbers into the host-facing report.
fn memory_report(usage: rquickjs::qjs::JSMemoryUsage, limits: Limits) -> MemoryReport {
    MemoryReport {
        used_bytes: usage.memory_used_size,
        heap_bytes: usage.malloc_size,
        // Echo our own cap rather than `malloc_limit`, so a report is always
        // consistent with the [`Limits`] the caller configured even if QuickJS
        // rounded the value.
        limit_bytes: i64::try_from(limits.memory_bytes).unwrap_or(i64::MAX),
    }
}
