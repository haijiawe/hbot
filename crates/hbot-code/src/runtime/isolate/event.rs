use super::*;

/// 生命周期钩子的 ctx：只有 {BT}phase{BT} / {BT}reason{BT} 与 {BT}log{BT} / {BT}sleep{BT} / {BT}ai{BT}。
///
/// 比所有其它事件都窄，理由同定时器：{BT}onStart{BT} / {BT}onStop{BT} 背后没有会话，也就没有
/// 回复目标与历史。**没有** {BT}reply{BT}（停机时发消息没有任何东西保证它发得出去），
/// 也没有 {BT}kv{BT} / {BT}history{BT} / {BT}device{BT} / {BT}jobs{BT} / {BT}session{BT} —— 它们都要一个 bot 身份，
/// 而生命周期钩子恰恰在身份建立之前 / 拆除之后跑。
pub(super) fn build_lifecycle_event<'js>(
    ctx: &Ctx<'js>,
    phase: hbot_core::LifecyclePhase,
    reason: Option<hbot_core::StopReason>,
    output: &Arc<Mutex<HostOutput>>,
    ai: &AiSlot,
) -> rquickjs::Result<Object<'js>> {
    let lifecycle_event = Object::new(ctx.clone())?;
    lifecycle_event.set("phase", phase.as_str())?;
    lifecycle_event.set("reason", reason.map(|reason| reason.as_str()))?;
    // 这一路没有 bot / 会话身份，任何残留都是「读到上一个人的东西」。
    ai.reset_event();
    let _ = output;

    let host: Object<'js> = ctx.globals().get("__hbot")?;
    lifecycle_event.set("log", host.get::<_, Function<'js>>("log")?)?;
    lifecycle_event.set("sleep", host.get::<_, Function<'js>>("sleep")?)?;
    lifecycle_event.set("ai", host.get::<_, Object<'js>>("ai")?)?;
    Ok(lifecycle_event)
}
/// 一次 webhook 调用的原始结果：常规事件结果 + handler 的返回值。
///
/// 与 [`RawEvent`] 分开是刻意的：只有这一路有返回值，给其余命令都挂一个恒为 `None`
/// 的字段会让人以为消息/定时器/作业的 handler 也能"回答"什么。
pub(super) struct RawWebhook {
    pub(super) event: RawEvent,
    pub(super) response: Option<serde_json::Value>,
}

/// 跑一次 `onWebhook`：预算、日志收集、返回值都归这里。
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_webhook<'js>(
    ctx: &Ctx<'js>,
    route: &str,
    method: &str,
    content_type: Option<&str>,
    body: &str,
    budget: Duration,
    handler: &Option<Persistent<Function<'static>>>,
    output: &Arc<Mutex<HostOutput>>,
    deadline: &Arc<Deadline>,
    project: &CompiledProject,
    control: &Arc<DebugControl>,
    ai: &AiSlot,
) -> RawWebhook {
    let started = Instant::now();
    let Some(handler) = handler else {
        // 清单声明了路由、代码没写钩子：点名说清楚。否则调用方只会收到一个 204 空应答，
        // 看起来像成功了 —— 这类"不报错的失效"比崩掉难查一个数量级。
        let error = CodeError::JsException {
            message: format!(
                "路由 `{route}` 收到请求了，但项目的默认导出没有 `onWebhook` 函数（defineBot 里要写 `async onWebhook(ctx)`）"
            ),
            stack: None,
        };
        return RawWebhook {
            event: RawEvent {
                logs: Vec::new(),
                replies: Vec::new(),
                keyboards: Vec::new(),
                duration: started.elapsed(),
                interrupted: false,
                result: Err(error),
            },
            response: None,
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

    let result = invoke_webhook(ctx, route, method, content_type, body, handler, project, ai).await;
    let duration = started.elapsed();

    control.end_event();
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);
    deadline.disarm();
    let interrupted = deadline.take_interrupted();
    let (logs, replies, keyboards) = output.lock().unwrap_or_else(PoisonError::into_inner).take();

    let (result, response) = match result {
        Ok(response) => (Ok(()), response),
        Err(error) => (Err(error), None),
    };

    RawWebhook {
        event: RawEvent {
            logs,
            replies,
            keyboards,
            duration,
            interrupted,
            result,
        },
        response,
    }
}

/// 调用 `onWebhook`，把返回值转成 JSON。
///
/// `undefined` / `null` 是合法的"无应答体"（204），不是错误；其余值走
/// `JSON.stringify`，所以 `{ status: 418, body: "teapot" }` 这类信封天然可表达。
#[allow(clippy::too_many_arguments)]
async fn invoke_webhook<'js>(
    ctx: &Ctx<'js>,
    route: &str,
    method: &str,
    content_type: Option<&str>,
    body: &str,
    handler: &Persistent<Function<'static>>,
    project: &CompiledProject,
    ai: &AiSlot,
) -> Result<Option<serde_json::Value>, CodeError> {
    let result = async {
        let request_event = build_webhook_event(ctx, route, method, content_type, body, ai)?;
        let function = handler.clone().restore(ctx)?;
        let pending: MaybePromise<'js> = function.call((request_event,))?;
        let value: Value<'js> = pending.into_future::<Value<'js>>().await?;
        json_of_return(ctx, &value)
    }
    .await;
    result.map_err(|error| describe(ctx, error, project))
}

/// 把 handler 的返回值转成 `serde_json::Value`；`undefined` / `null` → `None`。
fn json_of_return<'js>(
    ctx: &Ctx<'js>,
    value: &Value<'js>,
) -> Result<Option<serde_json::Value>, rquickjs::Error> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let Some(text) = ctx.json_stringify(value.clone())? else {
        return Ok(None);
    };
    let text = text.to_string()?;
    // 序列化已经成功，解析失败只可能是我们自己的类型问题；退化成 None（204）
    // 比把一条 500 抛给外部系统好，日志里仍能看到 handler 的 ctx.log。
    Ok(serde_json::from_str(&text).ok())
}
#[allow(clippy::too_many_arguments)]
pub(super) async fn invoke_job<'js>(
    ctx: &Ctx<'js>,
    bot_id: hbot_core::BotId,
    name: &str,
    payload: &serde_json::Value,
    idempotency_key: &str,
    conversation: Option<&str>,
    handler: &Persistent<Function<'static>>,
    output: &Arc<Mutex<HostOutput>>,
    project: &CompiledProject,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
    jobs: &JobSlot,
) -> Result<(), CodeError> {
    let result = async {
        let event = build_job_event(
            ctx,
            bot_id,
            name,
            payload,
            idempotency_key,
            conversation,
            output,
            device,
            state,
            ai,
            jobs,
        )?;
        let function = handler.clone().restore(ctx)?;
        let pending: MaybePromise<'js> = function.call((event, name))?;
        pending.into_future::<Value<'js>>().await?;
        Ok::<(), rquickjs::Error>(())
    }
    .await;
    result.map_err(|error| describe(ctx, error, project))
}

/// 一次等待被唤醒：跑 `onResume(ctx, message)`。
///
/// 与 [`run_timer`] / [`run_job`] 同一个形状（预算、日志收集、失败形状都一致），
/// 区别只在 ctx：恢复事件**有**入站消息，所以它比作业 ctx 宽 —— 挂 `ctx.message`
/// （唤醒它的那条）与 `ctx.waitKey` / `ctx.waitPrompt`，但**仍然不挂** `kv` /
/// `history` / `device` / `jobs` / `session`：
///
/// * 不挂 `kv`/`history`/`device`：恢复上下文里的「当前会话」是等待行声明的那个，
///   而不是这条消息自己的会话（用户可以换一个人来答 `scope: conversation`）；
/// * 不挂 `jobs`/`session`：一次唤醒不该再开新等待或新作业 —— 那会让「谁在等谁」
///   变成一棵树，而重建它需要读整张表。
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_resume<'js>(
    ctx: &Ctx<'js>,
    message_payload: &str,
    wait_key: &str,
    wait_prompt: &str,
    conversation: Option<&str>,
    handler: &Option<Persistent<Function<'static>>>,
    output: &Arc<Mutex<HostOutput>>,
    deadline: &Arc<Deadline>,
    project: &CompiledProject,
    control: &Arc<DebugControl>,
    device: &Arc<DeviceSlot>,
    state: &Arc<StateSlot>,
    ai: &Arc<AiSlot>,
    jobs: &Arc<JobSlot>,
    session: &Arc<crate::session::SessionSlot>,
    limits: Limits,
) -> RawEvent {
    let started = Instant::now();
    let Some(handler) = handler else {
        // 与缺 `onJob` 同一处理：项目声明了 session 却没人实现钩子，要点名说清楚，
        // 而不是让这次唤醒静默成功（那样用户会以为「我回的话 bot 收到了」）。
        let error = CodeError::JsException {
            message: format!(
                "等待 `{wait_key}` 被一条消息唤醒了，但项目的默认导出没有 `onResume` 函数（defineBot 里要写 `async onResume(ctx, message)`）"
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

    control.begin_event(false);
    let _ = ctx.globals().set(instrument::DEBUG_FLAG, false);

    let result = invoke_resume(
        ctx,
        message_payload,
        wait_key,
        wait_prompt,
        conversation,
        handler,
        output,
        project,
        device,
        state,
        ai,
        jobs,
        session,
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

#[allow(clippy::too_many_arguments)]
async fn invoke_resume<'js>(
    ctx: &Ctx<'js>,
    message_payload: &str,
    wait_key: &str,
    wait_prompt: &str,
    conversation: Option<&str>,
    handler: &Persistent<Function<'static>>,
    output: &Arc<Mutex<HostOutput>>,
    project: &CompiledProject,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
    jobs: &JobSlot,
    session: &crate::session::SessionSlot,
) -> Result<(), CodeError> {
    let result = async {
        let event = build_resume_event(
            ctx,
            message_payload,
            wait_key,
            wait_prompt,
            conversation,
            output,
            device,
            state,
            ai,
            jobs,
            session,
        )?;
        let function = handler.clone().restore(ctx)?;
        let message = event.get::<_, Value<'js>>("message")?;
        let pending: MaybePromise<'js> = function.call((event, message))?;
        pending.into_future::<Value<'js>>().await?;
        Ok::<(), rquickjs::Error>(())
    }
    .await;
    result.map_err(|error| describe(ctx, error, project))
}

/// 交给 `onResume(ctx, message)` 的 ctx。
///
/// 两个参数是**同一条消息**（`ctx` 是它的宿主面，`message` 是它的原始字段）：模板里
/// `ctx.text` 与 `message.text` 都能写，读的是同一份数据。
///
/// 身份仍然显式清空：恢复上下文里的「当前会话」是等待行声明的那个（可能不是这条
/// 消息的会话 —— `scope: conversation` 时任何人答都算），所以 `device` / `state` 的
/// 身份不能借自这条消息。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_resume_event<'js>(
    ctx: &Ctx<'js>,
    message_payload: &str,
    wait_key: &str,
    wait_prompt: &str,
    conversation: Option<&str>,
    output: &Arc<Mutex<HostOutput>>,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
    jobs: &JobSlot,
    session: &crate::session::SessionSlot,
) -> rquickjs::Result<Object<'js>> {
    let parsed: Value<'js> = ctx.json_parse(message_payload.to_owned())?;
    let message = match Object::from_value(parsed.clone()) {
        Ok(object) => object,
        Err(_) => {
            let wrapper = Object::new(ctx.clone())?;
            wrapper.set("payload", parsed)?;
            wrapper
        }
    };

    let resume_event = Object::new(ctx.clone())?;
    resume_event.set("waitKey", wait_key)?;
    resume_event.set("waitPrompt", wait_prompt)?;
    resume_event.set("message", message.clone())?;
    // 把这条消息的常用字段平铺到 ctx 上：模板里写 `ctx.text` 比 `ctx.message.text` 顺，
    // 而两者指向同一份数据（不是两份可以各自过期的拷贝）。
    for field in [
        "text",
        "senderId",
        "senderName",
        "conversationExternalId",
        "messageId",
    ] {
        if let Some(value) = message.get::<_, Option<Value<'js>>>(field)? {
            resume_event.set(field, value)?;
        }
    }

    // 每次显式清空：恢复事件的身份是等待行的那个会话，不是这条消息的。
    device.set_current_bot(None);
    state.set_current_bot(None, None);
    ai.reset_event();
    jobs.set_current_message(None);
    session.set_current(conversation.map(str::to_owned), None);

    let host: Object<'js> = ctx.globals().get("__hbot")?;
    let has_target = conversation.is_some();
    let reply = {
        let output = Arc::clone(output);
        Function::new(
            ctx.clone(),
            move |handle: Ctx<'js>, text: String| -> rquickjs::Result<()> {
                if !has_target {
                    return Err(Exception::throw_message(
                        &handle,
                        &format!(
                            "{}: 这次恢复没有声明回复目标，ctx.reply 不知道发给谁",
                            crate::session::NO_TARGET_CODE
                        ),
                    ));
                }
                output
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push_reply(text);
                Ok(())
            },
        )
        .and_then(|function| function.with_name("reply"))?
    };
    resume_event.set("reply", reply)?;
    resume_event.set("log", host.get::<_, Function<'js>>("log")?)?;
    resume_event.set("sleep", host.get::<_, Function<'js>>("sleep")?)?;
    resume_event.set("ai", host.get::<_, Object<'js>>("ai")?)?;
    // `sql` 与 `files` 是**按 bot 绑定**的，不借事件身份，所以恢复 ctx 里可以有：
    // 一条等待被唤醒之后最该做的事就是「把用户那句话存下来」，少了它这个能力
    // 只剩一句口头回复。`kv` / `history` / `device` / `jobs` 仍然不挂 —— 它们
    // 靠的是事件身份（会话、发送者、窗口），恢复事件不该替它们猜。
    resume_event.set("sql", host.get::<_, Object<'js>>("sql")?)?;
    resume_event.set("files", host.get::<_, Object<'js>>("files")?)?;
    Ok(resume_event)
}
/// 交给 `onJob` 的 ctx，作业名同时作为第二个参数。
///
/// 比消息 ctx 窄：**没有** `history` / `device` / `jobs` / `session` / `reply` 的会话身份。
/// 但作业仍然属于某个 bot，所以 `kv` 可以按 bot 隔离，`http` 也按项目的
/// `permissions.http` 授权；它们不依赖入站会话，不会让作业读到上一个人的东西。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_job_event<'js>(
    ctx: &Ctx<'js>,
    bot_id: hbot_core::BotId,
    name: &str,
    payload: &serde_json::Value,
    idempotency_key: &str,
    conversation: Option<&str>,
    output: &Arc<Mutex<HostOutput>>,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
    jobs: &JobSlot,
) -> rquickjs::Result<Object<'js>> {
    let job_event = Object::new(ctx.clone())?;
    job_event.set("name", name)?;
    job_event.set("payload", ctx.json_parse(payload.to_string())?)?;
    job_event.set("idempotencyKey", idempotency_key)?;
    // 设备面不挂：作业没有屏幕/窗口身份，清空避免继承上一条消息。
    // 状态面只记 bot（不记会话）：`ctx.kv` 的键空间按 bot 隔离，`history` 需要会话，
    // 因此作业能读写 bot 级 KV，但 `ctx.history` 仍不出现。
    device.set_current_bot(None);
    state.set_current_bot(Some(bot_id), None);
    ai.reset_event();
    // 幂等键也清掉：作业事件里 `ctx.jobs.enqueue` 没有消息 id 可兜底，
    // 不显式清就会拿上一条消息的 messageId 当新作业的幂等键（两条不同的活撞成一条）。
    jobs.set_current_message(None);

    let host: Object<'js> = ctx.globals().get("__hbot")?;
    let reply = {
        let output = Arc::clone(output);
        let has_target = conversation.is_some();
        Function::new(
            ctx.clone(),
            move |handle: Ctx<'js>, message: String| -> rquickjs::Result<()> {
                if !has_target {
                    return Err(Exception::throw_message(
                        &handle,
                        &format!("{}: 这条作业没有声明回复目标，ctx.reply 不知道发给谁。入队时写 options.conversation（群或私聊的 externalId），只想记日志就用 ctx.log", crate::jobs::NO_TARGET_CODE),
                    ));
                }
                output
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push_reply(message);
                Ok(())
            },
        )
        .and_then(|function| function.with_name("reply"))?
    };
    job_event.set("reply", reply)?;
    job_event.set("log", host.get::<_, Function<'js>>("log")?)?;
    job_event.set("sleep", host.get::<_, Function<'js>>("sleep")?)?;
    job_event.set("ai", host.get::<_, Object<'js>>("ai")?)?;
    // `http` 走项目级 permissions.http，和消息事件同一份实现；`kv` 走 bot 级
    // 状态槽（上面的 set_current_bot）。两者都不需要入站会话。
    job_event.set("http", host.get::<_, Object<'js>>("http")?)?;
    job_event.set("kv", host.get::<_, Object<'js>>("kv")?)?;
    Ok(job_event)
}
/// `onWebhook` 的上下文：请求字段 + `log` / `sleep` / `ai` / `notify`。
///
/// 比消息 ctx 窄得多，理由与 `build_timer_event` 相同：外部请求没有会话，也就没有
/// 回复目标。这里**没有** `ctx.reply`（不是"有但会报错"）—— webhook 的应答走 handler
/// 的返回值，多一个 `reply` 只会让人以为消息真发出去了。`device` / `kv` /
/// `history` / `jobs` / `session` 同样不挂：它们都要一个 bot 或会话身份，而这一路
/// 只有"哪个路由 + 一段体"。
///
/// `ctx.notify` 是**唯一**挂进来的出站口，而且它是安全的：收件人来自清单
/// `capabilities.notify`，不由这一路决定。外部请求因此能主动提醒运营，却没法把
/// 数据发到任意会话（那正是 `ctx.send` 不允许出现在这里的原因）。
pub(super) fn build_webhook_event<'js>(
    ctx: &Ctx<'js>,
    route: &str,
    method: &str,
    content_type: Option<&str>,
    body: &str,
    ai: &AiSlot,
) -> rquickjs::Result<Object<'js>> {
    let request_event = Object::new(ctx.clone())?;
    request_event.set("route", route)?;
    request_event.set("method", method)?;
    request_event.set("contentType", content_type)?;
    request_event.set("body", body)?;
    // 体是 JSON 就顺手给一份解析好的，省得每个项目自己 try/catch 一次；不是 JSON 就是
    // undefined —— 作者写 `ctx.bodyJson.x` 时能立刻看出"这不是 JSON"，而不是拿到 null。
    //
    // 先在 Rust 侧试一次 `serde_json`，成功了才交给 `json_parse`：非 JSON 的体是**正常形状**
    // （表单提交、纯文本回调），不该抛异常，也不该让 handler 每次自己 try/catch。
    let body_json: Option<Value<'js>> = match serde_json::from_str::<serde_json::Value>(body) {
        Ok(value) => ctx.json_parse(value.to_string()).ok(),
        Err(_) => None,
    };
    match body_json {
        Some(value) => request_event.set("bodyJson", value)?,
        None => request_event.set("bodyJson", Value::new_undefined(ctx.clone()))?,
    }
    // 这一路没有 bot / 会话，任何残留都是"读到上一个人的东西"。
    ai.reset_event();

    let host: Object<'js> = ctx.globals().get("__hbot")?;
    request_event.set("log", host.get::<_, Function<'js>>("log")?)?;
    request_event.set("sleep", host.get::<_, Function<'js>>("sleep")?)?;
    request_event.set("ai", host.get::<_, Object<'js>>("ai")?)?;
    // 收件人钉在清单里，所以这一路可以主动提醒，却没法指定发到哪。
    request_event.set("notify", host.get::<_, Function<'js>>("notify")?)?;
    Ok(request_event)
}
// Nine arguments like its siblings above: they are the same slot set (device / state /
// ai) threaded down from `serve`, and bundling them into a struct would only move the
// noise to every call site while making the ordering invisible.
#[allow(clippy::too_many_arguments)]
pub(super) async fn invoke_timer<'js>(
    ctx: &Ctx<'js>,
    name: &str,
    conversation: Option<&str>,
    handler: &Persistent<Function<'static>>,
    output: &Arc<Mutex<HostOutput>>,
    project: &CompiledProject,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
) -> Result<(), CodeError> {
    let result = async {
        let event = build_timer_event(ctx, name, conversation, output, device, state, ai)?;
        let function = handler.clone().restore(ctx)?;
        let pending: MaybePromise<'js> = function.call((event, name))?;
        pending.into_future::<Value<'js>>().await?;
        Ok::<(), rquickjs::Error>(())
    }
    .await;
    result.map_err(|error| describe(ctx, error, project))
}

/// The context handed to `onTimer`, plus the timer's name as the second
/// argument.
///
/// Deliberately **narrower** than a message event: `reply`, `log`, `sleep` and
/// `ai` are there, while `kv`, `history` and `device` are not. Those three are
/// per-bot-identity surfaces, and a timer carries no conversation, so exposing
/// them would either fail at call time (a confusing `HBOT_STATE_INVALID` from a
/// hook that looked declared) or, worse, silently reuse the previous event's
/// identity and let a schedule read someone else's messages. A schedule that
/// needs persistent state has to model it as a message-triggered action — that
/// is what `bot_jobs` will be for.
pub(super) fn build_timer_event<'js>(
    ctx: &Ctx<'js>,
    name: &str,
    conversation: Option<&str>,
    output: &Arc<Mutex<HostOutput>>,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
) -> rquickjs::Result<Object<'js>> {
    let timer_event = Object::new(ctx.clone())?;
    // Also on the object, so `ctx.name` works whether a project reads the second
    // argument or the event itself.
    timer_event.set("name", name)?;
    // Clear the identity anyway: nothing on this context can use it, and leaving
    // the previous event's bot parked on the slots is how a later refactor grows
    // an accidental cross-event read.
    device.set_current_bot(None);
    state.set_current_bot(None, None);
    ai.reset_event();

    let host: Object<'js> = ctx.globals().get("__hbot")?;
    // `reply` is **not** the message-event one: a timer has no inbound message,
    // so the destination can only come from the plan's declared conversation.
    //
    // With a target, this pushes onto the same `HostOutput::replies` list the
    // message path uses (the host routes it from `DueSchedule::conversation`).
    // Without one, it throws `HBOT_TIMER_NO_TARGET` rather than letting the
    // message path's reply silently pick a conversation — guessing means posting
    // into a stranger's group.
    let reply = {
        let output = Arc::clone(output);
        let has_target = conversation.is_some();
        Function::new(
            ctx.clone(),
            move |handle: Ctx<'js>, message: String| -> rquickjs::Result<()> {
                if !has_target {
                    return Err(Exception::throw_message(
                        &handle,
                        &format!(
                            "{}: 这个定时器没有声明回复目标，ctx.reply 不知道发给谁。\
                             在 hbot.json 的 capabilities.timer 里给这条计划写 `conversation`\
                             （群或私聊的 externalId），只想记日志就用 ctx.log",
                            crate::timer::NO_TARGET_CODE
                        ),
                    ));
                }
                output
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push_reply(message);
                Ok(())
            },
        )
        .and_then(|function| function.with_name("reply"))?
    };
    timer_event.set("reply", reply)?;
    timer_event.set("log", host.get::<_, Function<'js>>("log")?)?;
    timer_event.set("sleep", host.get::<_, Function<'js>>("sleep")?)?;
    timer_event.set("ai", host.get::<_, Object<'js>>("ai")?)?;
    Ok(timer_event)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn invoke_inner<'js>(
    ctx: &Ctx<'js>,
    payload: &str,
    handler: &Persistent<Function<'static>>,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
    jobs: &JobSlot,
    session: &crate::session::SessionSlot,
    sql: &crate::sql::SqlSlot,
    feature: &crate::feature::FeatureSlot,
) -> rquickjs::Result<()> {
    let event = build_event(ctx, payload, device, state, ai, jobs, session, sql, feature)?;
    let function = handler.clone().restore(ctx)?;
    // `MaybePromise` accepts both `onMessage(ctx) {}` and
    // `async onMessage(ctx) {}`; awaiting it is also what drives any
    // `await sleep(...)` the handler performs.
    let pending: MaybePromise<'js> = function.call((event,))?;
    // The handler's resolved value is irrelevant; only that it settled matters.
    pending.into_future::<Value<'js>>().await?;
    Ok(())
}

/// Turn the JSON payload into the object handed to `onMessage`, plus the host
/// functions under the names `docs/02-architecture.md` §6.1 documents
/// (`ctx.reply`, `ctx.log`, `ctx.sleep`), the device surface (`ctx.device`) and
/// the state surface (`ctx.kv`, `ctx.history`).
///
/// The payload is also where the device gate and the state slot learn *whose*
/// data to use: the isolate itself has no bot or conversation identity (a
/// [`CompiledProject`] does not carry one and the spawn signature is frozen), so
/// `botId` / `conversationId` from the event JSON are remembered on the slots for
/// the duration of the call. A payload without them **clears** the identity,
/// which makes every device call fail closed with `HBOT_DEVICE_FAILED:
/// ...没有 botId...` and every state call fail with `HBOT_STATE_INVALID`,
/// instead of inheriting the previous event's bot or reading another
/// conversation's history.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_event<'js>(
    ctx: &Ctx<'js>,
    payload: &str,
    device: &DeviceSlot,
    state: &StateSlot,
    ai: &AiSlot,
    jobs: &JobSlot,
    session: &crate::session::SessionSlot,
    sql: &crate::sql::SqlSlot,
    feature: &crate::feature::FeatureSlot,
) -> rquickjs::Result<Object<'js>> {
    let parsed: Value<'js> = ctx.json_parse(payload.to_owned())?;
    let event = match Object::from_value(parsed.clone()) {
        Ok(object) => object,
        // A non-object payload is still delivered, wrapped, so a handler never
        // has to guess what it was given.
        Err(_) => {
            let wrapper = Object::new(ctx.clone())?;
            wrapper.set("payload", parsed)?;
            wrapper
        }
    };

    device.set_current_bot(bot_id_of(payload));
    state.set_current_bot(bot_id_of(payload), conversation_id_of(payload));
    // 每事件清零调用额度：isolate 跨事件复用，不清零就等于按 isolate 计。
    ai.reset_event();
    // 缺省幂等键取本条消息的 messageId（[crate::jobs] 模块文档承诺的那条判据）：
    // 没有它就退化成「每次 enqueue 都要显式写 key」，而漏写就是重复干活。
    jobs.set_current_message(message_id_of(payload));
    // 会话等待的归属键同样取自这条事件：`prompt` 只能在消息事件里调用，而它要写
    // 「哪个会话、谁在等」。定时器 / 作业 / 恢复事件不经过这里，它们的槽位身份由
    // 各自的 build_*_event 显式清空（不写就报错，不继承上一条消息）。
    session.set_current(conversation_external_id_of(payload), sender_id_of(payload));
    // SQL 只需要 bot 身份（每 bot 一个库文件），不需要会话：`ctx.sql` 在消息、定时器、
    // 作业、恢复事件里都能用，只是**没有 bot 身份的事件**（比如 webhook 与生命周期）里
    // 会明确报 `HBOT_SQL_INVALID`。
    sql.set_current_bot(bot_id_of(payload));
    // 功能包快照是每事件的：没有 `features` 字段就清空，绝不继承上一条消息的开关。
    feature.set(feature_states_of(payload));

    let host: Object<'js> = ctx.globals().get("__hbot")?;
    event.set("reply", host.get::<_, Function<'js>>("reply")?)?;
    let reply_keyboard: Function<'js> = host.get("replyKeyboard")?;
    event.set("replyKeyboard", reply_keyboard)?;
    event.set("log", host.get::<_, Function<'js>>("log")?)?;
    event.set("sleep", host.get::<_, Function<'js>>("sleep")?)?;
    // 消息与作业共用同一份 HTTP 面；授权在调用时按项目 `permissions.http` 判。
    // 它不是事件 JSON 的字段（函数无法序列化），所以 `event_shape_dts` 的键比对
    // 仍只看入站字段。
    event.set("http", host.get::<_, Object<'js>>("http")?)?;
    event.set("device", host.get::<_, Object<'js>>("device")?)?;
    event.set("kv", host.get::<_, Object<'js>>("kv")?)?;
    event.set("history", host.get::<_, Function<'js>>("history")?)?;
    event.set("ai", host.get::<_, Object<'js>>("ai")?)?;
    event.set("jobs", host.get::<_, Object<'js>>("jobs")?)?;
    event.set("session", host.get::<_, Object<'js>>("session")?)?;
    // 出站是**平铺**在 ctx 上的两个函数（与 reply / history 同形），不是对象：
    // `dts` 的 message_ctx_functions 按「4 空格缩进且含左括号」收集它们。
    event.set("send", host.get::<_, Function<'js>>("send")?)?;
    event.set("sendAudio", host.get::<_, Function<'js>>("sendAudio")?)?;
    event.set("sendFile", host.get::<_, Function<'js>>("sendFile")?)?;
    event.set("sendImage", host.get::<_, Function<'js>>("sendImage")?)?;
    event.set("notify", host.get::<_, Function<'js>>("notify")?)?;
    event.set("sql", host.get::<_, Object<'js>>("sql")?)?;
    event.set("files", host.get::<_, Object<'js>>("files")?)?;
    // 群管是显式目标动作，不继承事件会话：调用方要自己给 conversationId。
    // 这样一条消息的 handler 不能“顺手”把动作打到当前群以外的群，除非它
    // 明确写出那个群号（而那仍然受 capabilities.group 白名单约束）。
    event.set("group", host.get::<_, Object<'js>>("group")?)?;
    // 功能包开关与配置：宿主在事件 JSON 里已经合成好快照，这里只挂对象。
    event.set("feature", host.get::<_, Object<'js>>("feature")?)?;
    Ok(event)
}

/// The `botId` the event JSON carries, if it can be read as a [`BotId`].
///
/// Deliberately lenient about *shape* and strict about *content*: a missing,
/// non-string or unparsable value yields `None`, and the gate turns `None` into a
/// refusal (`crates::device::gate::DeviceFailure::NoBotIdentity`) rather than a
/// default session.
fn bot_id_of(payload: &str) -> Option<hbot_core::BotId> {
    let parsed: serde_json::Value = serde_json::from_str(payload).ok()?;
    let raw = parsed.get("botId")?.as_str()?;
    raw.parse().ok()
}

/// The `messageId` the event JSON carries, verbatim.
///
/// No parsing: the queue's idempotency key is opaque text (1–128 bytes) and the
/// platform's message id is already unique, so re-encoding it would only invent
/// a second identity to keep in sync. Missing or non-string yields `None`,
/// which makes `ctx.jobs.enqueue` demand an explicit `idempotencyKey` instead
/// of silently reusing a previous event's.
/// 这条事件属于哪个会话（平台 `externalId`，不是本地 `ConversationId`）。
///
/// 等待的归属与回复目标都用平台 ID：会话行可能还没建（第一条消息正在处理它），
/// 而 `externalId` 在那之前就已经有了。缺失或非字符串返回 `None`，槽位据此拒绝
/// `prompt`（而不是挂到一个空会话上）。
fn conversation_external_id_of(payload: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(payload).ok()?;
    parsed
        .get("conversationExternalId")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
}

/// 这条事件的发送者（平台 `senderId`）。
///
/// 与 [`conversation_external_id_of`] 同一口径：缺失时返回 `None`，槽位拒绝 `prompt`。
/// 一个没有发送者的消息事件不可能是「有人在等回话」。
fn sender_id_of(payload: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(payload).ok()?;
    parsed
        .get("senderId")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
}
fn message_id_of(payload: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(payload).ok()?;
    parsed.get("messageId")?.as_str().map(str::to_owned)
}

/// 事件 JSON 里的功能包快照。
///
/// 宿主（`hbot-rpc`）已经按「清单默认值 + 会话开关」合成；这里只反序列化。字段
/// 缺失/类型不对时返回空列表而不是报错：功能包是附加信息，坏掉不该让一条普通
/// 消息处理失败；真正要报的“未知 id”留给 `ctx.feature.enabled`。
fn feature_states_of(payload: &str) -> Vec<crate::feature::FeatureState> {
    let parsed: serde_json::Value = match serde_json::from_str(payload) {
        Ok(parsed) => parsed,
        Err(_) => return Vec::new(),
    };
    parsed
        .get("features")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

/// The `conversationId` the event JSON carries, if it parses as a
/// [`hbot_core::ConversationId`].
///
/// Same leniency rules as [`bot_id_of`], and the same fail-closed outcome:
/// `ctx.history()` without it rejects with `HBOT_STATE_INVALID` rather than
/// reading whatever conversation the previous event used.
fn conversation_id_of(payload: &str) -> Option<hbot_core::ConversationId> {
    let parsed: serde_json::Value = serde_json::from_str(payload).ok()?;
    let raw = parsed.get("conversationId")?.as_str()?;
    raw.parse().ok()
}

/// Describe a failed JavaScript call, preferring the thrown object over the
/// generic `rquickjs::Error`, and remapping the stack back to TypeScript.
pub(super) fn describe(
    ctx: &Ctx<'_>,
    error: rquickjs::Error,
    project: &CompiledProject,
) -> CodeError {
    let fallback = error.to_string();
    if !ctx.has_exception() {
        return CodeError::JsException {
            message: fallback,
            stack: None,
        };
    }

    let thrown = ctx.catch();
    let exception = Object::from_value(thrown)
        .ok()
        .and_then(Exception::from_object);
    let message = exception
        .as_ref()
        .and_then(Exception::message)
        .unwrap_or(fallback);
    let stack = exception
        .as_ref()
        .and_then(Exception::stack)
        .map(|stack| project.remap_stack(&stack));

    CodeError::JsException { message, stack }
}

/// A finished invocation, before the heap sample is attached.
pub(super) struct RawEvent {
    pub(super) logs: Vec<String>,
    pub(super) replies: Vec<String>,
    pub(super) keyboards: Vec<Option<hbot_core::MessageKeyboard>>,
    pub(super) duration: Duration,
    pub(super) interrupted: bool,
    pub(super) result: Result<(), CodeError>,
}

/// Attach the heap sample to one invocation's result.
///
/// The error branch carries `raw.logs` too: the handler ran, so whatever it
/// logged before failing is genuine diagnostic output. Dropping it here was the
/// bug that made "my bot threw and my three `ctx.log` lines vanished" possible.
pub(super) fn finish(
    raw: RawEvent,
    memory: MemoryReport,
    limits: Limits,
) -> Result<EventOutcome, EventFailure> {
    match raw.result {
        Ok(()) => Ok(EventOutcome {
            logs: raw.logs,
            replies: raw.replies,
            keyboards: raw.keyboards,
            duration: raw.duration,
            memory,
        }),
        Err(error) => Err(EventFailure {
            logs: raw.logs,
            error: Box::new(classify(error, raw.interrupted, limits)),
        }),
    }
}

/// Map "the isolate had to be interrupted" and "QuickJS ran out of heap" to
/// their dedicated error codes.
///
/// The interrupt flag is authoritative: a script may throw a `TypeError`
/// containing the word "timeout" and this must not be mistaken for one.
pub(super) fn classify(error: CodeError, interrupted: bool, limits: Limits) -> CodeError {
    if interrupted {
        return CodeError::Timeout {
            budget_ms: limits.handler_timeout_ms(),
        };
    }

    if let CodeError::JsException { ref message, .. } = error
        && is_out_of_memory(message)
    {
        return CodeError::MemoryLimit {
            limit_bytes: u64::try_from(limits.memory_bytes).unwrap_or(u64::MAX),
        };
    }

    error
}

pub(super) fn is_out_of_memory(message: &str) -> bool {
    message.to_ascii_lowercase().contains("out of memory")
}
