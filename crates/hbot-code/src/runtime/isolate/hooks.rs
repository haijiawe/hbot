use super::event::*;
use super::*;

/// The hooks a project's default export provides, saved across dispatches.
pub(super) struct Hooks {
    /// `onMessage`, always required.
    pub(super) message: Persistent<Function<'static>>,
    /// `groupEvents`: 项目是否接收非消息的群事件。缺省 `false`，老的
    /// `onMessage`-only 项目不会因为适配器开始上报入群/撤回而突然回复每一条通知。
    pub(super) group_events: bool,
    /// `onSchedule`（旧名 `onTimer`），可选：没声明 `capabilities.timer` 的项目
    /// 没有理由定义它，而计划表晚于 isolate 出生装配时也不该要求重启。
    ///
    /// 两个名字在 `bootstrap` 里合并成这一个字段 —— 同一条执行路径，不复制派发。
    pub(super) timer: Option<Persistent<Function<'static>>>,
    /// `onJob`，可选：没声明 `capabilities.jobs` 的项目没有理由定义它。
    ///
    /// 与 `onTimer` 一样在 boot 时保存，不在 `defineBot` 里校验：清单与钩子
    /// 可以任一方先到，而一个不是函数的 `onJob` 值得在开机时点名，
    /// 而不是留到第一条作业才 TypeError。
    pub(super) job: Option<Persistent<Function<'static>>>,
    /// `onResume`，可选：没声明 `capabilities.state.session` 的项目没有理由定义它。
    ///
    /// 缺它时不是开机错误：与 `onJob` 同一处理 —— 第一次唤醒会报一条点名
    /// `onResume` 的错（见 `run_resume`）。
    pub(super) resume: Option<Persistent<Function<'static>>>,
    /// `onWebhook`，可选：没声明 `capabilities.webhook` 的项目没有理由定义它。
    ///
    /// 缺它时不是开机错误：与 `onJob` 同一处理 —— 第一条外部请求会报一条点名
    /// `onWebhook` 的错（见 `run_webhook`），而不是让调用方收到一个看起来成功的空应答。
    pub(super) webhook: Option<Persistent<Function<'static>>>,
    /// `onStart`，可选：没有它项目照样能跑（只是没有「启动时初始化」这个口子）。
    ///
    /// 与 `onTimer` / `onJob` 不同，清单里**没有**「声明生命周期钩子」这一项，所以不能把
    /// 「没写」当成配置错误 —— 缺 `onStart` 是最常见的情况，静默跳过即可。
    pub(super) start: Option<Persistent<Function<'static>>>,
    /// `onStop`，可选；同 `start`。失败时只落一行 error 日志：停机路径上没有任何人在等
    /// 它的结果，给调用方一个错误只会诱使它去判断「停得好不好」，而那件事无法恢复。
    pub(super) stop: Option<Persistent<Function<'static>>>,
}

/// Evaluate `src/main.ts` and capture its hooks.
#[allow(clippy::too_many_arguments)]
pub(super) async fn bootstrap<'js>(
    ctx: &Ctx<'js>,
    entry: &str,
    output: &Arc<Mutex<HostOutput>>,
    deadline: &Arc<Deadline>,
    project: &Arc<CompiledProject>,
    debug: &Arc<Mutex<DebugState>>,
    control: &Arc<DebugControl>,
    http: &Arc<HttpConfig>,
    device: &Arc<DeviceSlot>,
    state: &Arc<StateSlot>,
    ai: &Arc<AiSlot>,
    jobs: &Arc<JobSlot>,
    session: &Arc<crate::session::SessionSlot>,
    send: &Arc<SendSlot>,
    sql: &Arc<crate::sql::SqlSlot>,
    files: &Arc<FileSlot>,
    group: &Arc<crate::group::GroupSlot>,
    feature: &Arc<crate::feature::FeatureSlot>,
    limits: Limits,
) -> Result<Hooks, CodeError> {
    deadline.reset();
    deadline.arm(limits.handler_timeout);

    let result = async {
        host_api::install(
            ctx,
            Arc::clone(output),
            Arc::clone(deadline),
            Arc::clone(http),
            Arc::clone(device),
            Arc::clone(state),
            Arc::clone(ai),
            Arc::clone(jobs),
            Arc::clone(session),
            Arc::clone(send),
            Arc::clone(sql),
            Arc::clone(files),
            Arc::clone(group),
            Arc::clone(feature),
        )?;
        // The probe functions exist in both builds so the loader never has to
        // care, but `__hbot_dbg` starts `false`: a release build never emits a
        // call, and a debug build never pays for one until a sink is attached.
        DebugRuntime::new(
            Arc::clone(control),
            Arc::clone(debug),
            Arc::clone(project),
            Arc::clone(deadline),
        )
        .install(ctx)?;
        trace("host api installed");

        // The single `Module::import` that kicks off the loader chain; every
        // further module is pulled in by QuickJS itself through
        // `ProjectResolver`/`ProjectLoader`.
        //
        // A rejected import (syntax-level TypeError, `ReferenceError` from a
        // missing global, a throw at module top level) settles this promise with
        // an exception instead of staying pending, so `describe` — not `js_error`
        // — is what turns it into a message and a remapped TypeScript stack.
        let namespace = Module::import(ctx, entry.to_owned())
            .map_err(|error| describe(ctx, error, project))?
            .into_future::<Object<'js>>()
            .await
            .map_err(|error| describe(ctx, error, project))?;
        trace("entry module evaluated");

        let default = namespace
            .get::<_, Value<'js>>("default")
            .map_err(js_error)?;
        let config = Object::from_value(default).map_err(|_| CodeError::JsException {
            message: format!(
                "{entry} must `export default defineBot({{ onMessage }})`; its default export is not an object"
            ),
            stack: None,
        })?;

        let handler = config
            .get::<_, Option<Function<'js>>>("onMessage")
            .map_err(js_error)?
            .ok_or_else(|| CodeError::JsException {
                message: format!("{entry}: defineBot({{ ... }}) has no `onMessage` function"),
                stack: None,
            })?;
        // 群事件是 opt-in：`true` 才把非消息事件送进 `onMessage`。缺省 `false`
        // 保住旧项目的行为——适配器以前从不上报 notice/request，老 handler 里
        // 一句无条件的 `ctx.reply` 不应该突然对每个戳一戳都说话。
        let group_events = config
            .get::<_, Option<bool>>("groupEvents")
            .map_err(js_error)?
            .unwrap_or(false);
        // Optional, and validated here rather than in `defineBot`: a project may
        // declare `capabilities.timer` and define its hook in either order, and a
        // hook that is not callable is a programming error worth naming at boot,
        // not a TypeError deep inside the first tick.
        //
        // `onSchedule` and `onTimer` are **one execution path with two names**: the
        // requirement calls the hook `onSchedule` (FR-15) while the first release
        // called it `onTimer`, and inventing a second dispatch path for the rename
        // would mean two sets of budgets, timeouts and failure semantics for one
        // behaviour. Defining both is refused rather than silently preferring one —
        // otherwise a project that renamed its hook but left the old one behind gets
        // whichever branch the host happened to check first.
        let schedule = config
            .get::<_, Option<Function<'js>>>("onSchedule")
            .map_err(js_error)?;
        let legacy_timer = config
            .get::<_, Option<Function<'js>>>("onTimer")
            .map_err(js_error)?;
        let timer = match (schedule, legacy_timer) {
            (Some(_), Some(_)) => {
                return Err(CodeError::JsException {
                    message: format!(
                        "{entry}: defineBot({{ ... }}) defines both `onSchedule` and `onTimer`. \
                         它们是一条执行路径的两个名字（`onTimer` 是旧名）：留一个，删掉另一个"
                    ),
                    stack: None,
                });
            }
            (Some(function), None) | (None, Some(function)) => {
                Some(Persistent::save(ctx, function))
            }
            (None, None) => None,
        };
        // 同上，作业钩子也是可选的。缺它时不是开机错误：清单可能先声明了作业类型
        // 而代码还没写钩子，那时第一次派发会报一条点名 `onJob` 的错（见 run_job）。
        let job = config
            .get::<_, Option<Function<'js>>>("onJob")
            .map_err(js_error)?
            .map(|function| Persistent::save(ctx, function));

        // 同上：恢复钩子也是可选的。缺它时第一次唤醒会点名报错，不静默成功。
        let resume = config
            .get::<_, Option<Function<'js>>>("onResume")
            .map_err(js_error)?
            .map(|function| Persistent::save(ctx, function));

        // 同上：webhook 钩子可选。缺它时第一条外部请求点名报错 —— 否则调用方只会收到
        // 一个 204 空应答，看起来像成功了。
        let webhook = config
            .get::<_, Option<Function<'js>>>("onWebhook")
            .map_err(js_error)?
            .map(|function| Persistent::save(ctx, function));

        // 生命周期钩子：两个都可选，缺了不算错（清单里没有对应的声明项）。
        let start = config
            .get::<_, Option<Function<'js>>>("onStart")
            .map_err(js_error)?
            .map(|function| Persistent::save(ctx, function));
        let stop = config
            .get::<_, Option<Function<'js>>>("onStop")
            .map_err(js_error)?
            .map(|function| Persistent::save(ctx, function));

        Ok::<_, CodeError>(Hooks {
            message: Persistent::save(ctx, handler),
            group_events,
            timer,
            job,
            resume,
            webhook,
            start,
            stop,
        })
    }
    .await;

    deadline.disarm();
    let interrupted = deadline.take_interrupted();
    result.map_err(|error| classify(error, interrupted, limits))
}

/// 事件 JSON 是否是非消息群事件。缺 `eventType` 视为普通消息（旧宿主/测试载荷）。
fn is_group_event(payload: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(payload)
        .ok()
        .and_then(|value| {
            value
                .get("eventType")
                .and_then(serde_json::Value::as_str)
                .map(|kind| kind != "message")
        })
        .unwrap_or(false)
}

/// One handler invocation, with the deadline armed and host output captured.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_event<'js>(
    ctx: &Ctx<'js>,
    payload: &str,
    handler: &Persistent<Function<'static>>,
    output: &Arc<Mutex<HostOutput>>,
    deadline: &Arc<Deadline>,
    project: &CompiledProject,
    control: &Arc<DebugControl>,
    device: &Arc<DeviceSlot>,
    state: &Arc<StateSlot>,
    ai: &Arc<AiSlot>,
    jobs: &Arc<JobSlot>,
    session: &Arc<crate::session::SessionSlot>,
    sql: &Arc<crate::sql::SqlSlot>,
    feature: &Arc<crate::feature::FeatureSlot>,
    group_events: bool,
    instrumented: bool,
    limits: Limits,
) -> RawEvent {
    if !group_events && is_group_event(payload) {
        return RawEvent {
            logs: Vec::new(),
            replies: Vec::new(),
            keyboards: Vec::new(),
            duration: Duration::ZERO,
            interrupted: false,
            result: Ok(()),
        };
    }

    deadline.reset();
    deadline.arm(limits.handler_timeout);
    output
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();

    // `armed` is what the Rust fast path reads; `__hbot_dbg` is what makes the
    // emitted probe skip the call entirely. Both are per event: a debug build
    // dispatched without a sink must cost what the release build costs.
    control.begin_event(instrumented);
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, instrumented);

    let started = Instant::now();
    let result = invoke(
        ctx, payload, handler, project, device, state, ai, jobs, session, sql, feature,
    )
    .await;
    let duration = started.elapsed();

    control.end_event();
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);
    deadline.disarm();
    let interrupted = deadline.take_interrupted();
    let (logs, replies, keyboards) = output.lock().unwrap_or_else(PoisonError::into_inner).take();

    RawEvent {
        logs,
        replies,
        keyboards,
        duration,
        interrupted,
        result,
    }
}

/// Call `onMessage(event)` and drive the returned value to completion.
#[allow(clippy::too_many_arguments)]
async fn invoke<'js>(
    ctx: &Ctx<'js>,
    payload: &str,
    handler: &Persistent<Function<'static>>,
    project: &CompiledProject,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
    jobs: &JobSlot,
    session: &crate::session::SessionSlot,
    sql: &crate::sql::SqlSlot,
    feature: &crate::feature::FeatureSlot,
) -> Result<(), CodeError> {
    match invoke_inner(
        ctx, payload, handler, device, state, ai, jobs, session, sql, feature,
    )
    .await
    {
        Ok(()) => Ok(()),
        Err(error) => Err(describe(ctx, error, project)),
    }
}

/// One timer fire, with the deadline armed and host output captured.
///
/// Deliberately the same shape as [`run_event`]: the whole point of arming the
/// deadline is that a runaway `onTimer` is stopped by the same interrupt
/// handler, and the point of collecting output is that `ctx.log` inside a timer
/// still reaches the run log instead of vanishing into the tick.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_timer<'js>(
    ctx: &Ctx<'js>,
    name: &str,
    conversation: Option<&str>,
    handler: &Option<Persistent<Function<'static>>>,
    output: &Arc<Mutex<HostOutput>>,
    deadline: &Arc<Deadline>,
    project: &CompiledProject,
    control: &Arc<DebugControl>,
    device: &Arc<DeviceSlot>,
    state: &Arc<StateSlot>,
    ai: &Arc<AiSlot>,
    limits: Limits,
) -> RawEvent {
    let started = Instant::now();
    let Some(handler) = handler else {
        // Not a timeout and not a runtime crash: the project simply has no timer
        // hook while its manifest declared a schedule. Naming that plainly is
        // the difference between "your schedule is fine, your code is missing
        // the hook" and a mute tick the user can never diagnose.
        let error = CodeError::JsException {
            message: format!(
                "定时器 `{name}` 到点了，但项目的默认导出没有 `onSchedule` 函数（defineBot 里要写 `async onSchedule(ctx, name)`；`onTimer` 是同一条路径的旧名）"
            ),
            stack: None,
        };
        return RawEvent {
            logs: Vec::new(),
            replies: Vec::new(),
            keyboards: Vec::new(),
            duration: started.elapsed(),
            interrupted: false,
            result: Err(error),
        };
    };

    deadline.reset();
    deadline.arm(limits.handler_timeout);
    output
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();

    control.begin_event(true);
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, true);

    let result = invoke_timer(
        ctx,
        name,
        conversation,
        handler,
        output,
        project,
        device,
        state,
        ai,
    )
    .await;
    let duration = started.elapsed();

    control.end_event();
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);
    deadline.disarm();
    let interrupted = deadline.take_interrupted();
    let (logs, replies, keyboards) = output.lock().unwrap_or_else(PoisonError::into_inner).take();

    RawEvent {
        logs,
        replies,
        keyboards,
        duration,
        interrupted,
        result,
    }
}

/// 一次作业执行：预算来自作业行，日志收集与失败形状照 `run_timer`。
///
/// 与定时器的三处不同：
/// ① 预算来自**作业类型**（`JobSpec::budget_ms`，核心契约最长 10 分钟），不是 handler
///   的 2 秒。这正是 C4 存在的理由：`onMessage` 里入队后立刻返回，重活在别处跑。
///   仍然用同一个 deadline 槽与同一个 interrupt 处理器 —— 超预算的作业要被内核打断，
///   而不是把 isolate 线程占住到宿主关停。
/// ② 作业带 `payload` 与幂等键，两者都挂到 ctx 上；作业体拿它们决定自己做什么，
///   而不是靠全局状态去猜。
/// ③ 作业**不是**调试会话的一部分：调用方没有 sink，探针恒关（`instrumented=false`）。
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_job<'js>(
    ctx: &Ctx<'js>,
    job_id: hbot_core::JobId,
    bot_id: hbot_core::BotId,
    name: &str,
    payload: &serde_json::Value,
    idempotency_key: &str,
    conversation: Option<&str>,
    budget: Duration,
    handler: &Option<Persistent<Function<'static>>>,
    output: &Arc<Mutex<HostOutput>>,
    deadline: &Arc<Deadline>,
    project: &CompiledProject,
    control: &Arc<DebugControl>,
    device: &Arc<DeviceSlot>,
    state: &Arc<StateSlot>,
    ai: &Arc<AiSlot>,
    jobs: &Arc<JobSlot>,
) -> RawEvent {
    let started = Instant::now();
    let Some(handler) = handler else {
        // 与缺 `onTimer` 同一处理：清单声明了作业类型、代码没写钩子，要点名说清楚，
        // 而不是让作业循环把它当成「跑成功了」然后标 done。
        let error = CodeError::JsException {
            message: format!(
                "作业 `{name}`（{job_id}）要跑了，但项目的默认导出没有 `onJob` 函数（defineBot 里要写 `async onJob(ctx, name)`）"
            ),
            stack: None,
        };
        return RawEvent {
            logs: Vec::new(),
            replies: Vec::new(),
            keyboards: Vec::new(),
            duration: started.elapsed(),
            interrupted: false,
            result: Err(error),
        };
    };

    deadline.reset();
    deadline.arm(budget);
    output
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();

    control.begin_event(false);
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);

    let result = invoke_job(
        ctx,
        bot_id,
        name,
        payload,
        idempotency_key,
        conversation,
        handler,
        output,
        project,
        device,
        state,
        ai,
        jobs,
    )
    .await;
    let duration = started.elapsed();

    control.end_event();
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);
    deadline.disarm();
    let interrupted = deadline.take_interrupted();
    let (logs, replies, keyboards) = output.lock().unwrap_or_else(PoisonError::into_inner).take();

    RawEvent {
        logs,
        replies,
        keyboards,
        duration,
        interrupted,
        result,
    }
}

/// 跑一次生命周期钩子：{BT}onStart{BT}（失败即启动失败）或 {BT}onStop{BT}（失败只留痕）。
///
/// 缺钩子不报错：清单里没有「声明生命周期钩子」这一项，所以「没写」是最常见的情况。
/// 与 `onTimer` / `onJob` 的「点名缺钩子」不同 —— 那两个是清单说了有、代码没实现。
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_lifecycle<'js>(
    ctx: &Ctx<'js>,
    phase: hbot_core::LifecyclePhase,
    reason: Option<hbot_core::StopReason>,
    budget: Duration,
    start_handler: &Option<Persistent<Function<'static>>>,
    stop_handler: &Option<Persistent<Function<'static>>>,
    output: &Arc<Mutex<HostOutput>>,
    deadline: &Arc<Deadline>,
    project: &CompiledProject,
    control: &Arc<DebugControl>,
    ai: &AiSlot,
) -> RawEvent {
    let started = Instant::now();
    let handler = match phase {
        hbot_core::LifecyclePhase::Start => start_handler,
        hbot_core::LifecyclePhase::Stop => stop_handler,
    };
    let Some(handler) = handler else {
        // 没写就是没写：这是合法的项目形状，不是错误。
        return RawEvent {
            logs: Vec::new(),
            replies: Vec::new(),
            keyboards: Vec::new(),
            duration: started.elapsed(),
            interrupted: false,
            result: Ok(()),
        };
    };

    deadline.reset();
    deadline.arm(budget);
    output
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();

    control.begin_event(false);
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);

    let result = invoke_lifecycle(ctx, phase, reason, handler, output, project, ai).await;
    let duration = started.elapsed();

    control.end_event();
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);
    deadline.disarm();
    let interrupted = deadline.take_interrupted();
    let (logs, replies, keyboards) = output.lock().unwrap_or_else(PoisonError::into_inner).take();

    RawEvent {
        logs,
        replies,
        keyboards,
        duration,
        interrupted,
        result,
    }
}

#[allow(clippy::too_many_arguments)]
async fn invoke_lifecycle<'js>(
    ctx: &Ctx<'js>,
    phase: hbot_core::LifecyclePhase,
    reason: Option<hbot_core::StopReason>,
    handler: &Persistent<Function<'static>>,
    output: &Arc<Mutex<HostOutput>>,
    project: &CompiledProject,
    ai: &AiSlot,
) -> Result<(), CodeError> {
    let result = async {
        let event = build_lifecycle_event(ctx, phase, reason, output, ai)?;
        let function = handler.clone().restore(ctx)?;
        // {BT}onStop{BT} 拿原因作为第二个参数；{BT}onStart{BT} 只有一个参数。
        let pending: MaybePromise<'js> = match phase {
            hbot_core::LifecyclePhase::Start => function.call((event,))?,
            hbot_core::LifecyclePhase::Stop => {
                function.call((event, reason.map(|reason| reason.as_str())))?
            }
        };
        pending.into_future::<Value<'js>>().await?;
        Ok::<(), rquickjs::Error>(())
    }
    .await;
    result.map_err(|error| describe(ctx, error, project))
}
