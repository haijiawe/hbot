//! bot 启动链：配置 → 适配器 → supervisor → 沙箱，全部接线在 `start_inner`。
//!
//! 从 `bots.rs` 拆出，只保留"启动"这一条路径；停止/注入/查询仍在父模块。

use std::sync::Arc;

use hbot_bot::{BotHandle, BotSpec, ConversationRef, Inbox, Supervisor, SupervisorDeps};
use hbot_core::{BotId, BotStatus, ConversationKind, EventSink, HbotError};
use hbot_store::{BOT_STATUS_RUNNING, Bot};
use serde_json::json;
use tokio::sync::mpsc;

use crate::app::AppState;
use crate::app::bot_session::PlatformSessionJournal;
use crate::app::bots::running_bot;
use crate::app::runtime::AdapterPorts;
use crate::app::runtime::config::read_bot_config;
use crate::app::runtime::files::{ProjectFiles, declared_file_quota};
use crate::app::runtime::jobs::StoreJobQueue;
use crate::app::runtime::local;
use crate::app::runtime::outbox_source::StorePendingOutbox;
use crate::app::runtime::sandbox_handler::{
    DeviceAssembly, REPLY_CAPACITY, SandboxCapabilities, SandboxHandler, SandboxHandlerConfig,
    TICK_INTERVAL,
};
use crate::app::runtime::send::StoreSendQueue;
use crate::app::runtime::sql::StoreSqlBackend;
use crate::app::runtime::waits::StoreWaitQueue;
use crate::dto::{Event, LogLevel, Response};

use super::runtime::{RuntimeFacts, runtime_view};
use super::{bootstrap_bot, load_bot, persist_status, stop_with_reason};

pub(super) async fn start_inner(state: &Arc<AppState>, bot_id: BotId) -> Result<(), HbotError> {
    let root = state.project_root().ok_or_else(|| {
        HbotError::invalid(
            "没有打开的项目：先发 project_open，再 bot_start（bots.json 位于项目根）",
        )
    })?;

    // 配置先读：缺配置要报 -32002，而不是"先建了一堆行再告诉你没地址"。
    let config_root = root.clone();
    let config = state
        .blocking(move || read_bot_config(&config_root, &bot_id))
        .await?;

    let bot = match load_bot(state, bot_id).await? {
        Some(bot) => {
            if !bot.enabled {
                return Err(HbotError::denied(format!(
                    "bot {bot_id} 在库里是禁用状态（enabled=0）：先在设置里启用它"
                )));
            }
            bot
        }
        None => bootstrap_bot(state, &root, &config, bot_id).await?,
    };

    // 平台适配器：OneBot 走 `connect`（内含 `wss://` 的显式拒绝）。
    // 走 `create_with` 而不是 `create`：`local` 平台要把回复写进 run log，需要
    // store / events / clock 三个端口；不关心端口的平台用 trait 的默认实现原样转发。
    let ports = AdapterPorts {
        store: Arc::clone(state.store()),
        events: Arc::clone(state.events()),
        clock: Arc::clone(state.clock()),
        project_root: root.clone(),
        custom_bot_node: state
            .agent()
            .resolve_sandbox_config()
            .ok()
            .and_then(|sandbox| sandbox.node_program().map(str::to_owned)),
    };
    let adapter = state.adapter_factory().create_with(&bot, &config, &ports)?;

    // 沙箱执行器：回复先落在有界 channel 上，再由下面的搬运任务转进 outbox。
    let (replies_tx, mut replies_rx) = mpsc::channel(REPLY_CAPACITY);

    // 出站端口要复用同一条通道：`ctx.send` 的主动消息与 handler 返回值排在同一个队列里。
    let send = Arc::new(StoreSendQueue::new(
        bot_id,
        root.clone(),
        Arc::clone(state.store()),
        replies_tx.clone(),
        Arc::clone(state.clock()),
    )) as Arc<dyn hbot_code::send::SendQueue>;

    // 群管端口：先建空壳，等 supervisor 建好后再绑定（见 `runtime::group` 的模块文档）。
    let group_sink = Arc::new(crate::app::runtime::group::LateGroupSink::default());

    // 能力装配只有这一处：九个端口必须逐个写出（`SandboxCapabilities` 没有 `Default`），
    // 少接一个就是编译错误，而不是运行时某个 `ctx.*` 静默报不可用。
    let capabilities = SandboxCapabilities {
        // 状态能力：声明闸在 `StoreBotState` 里，工厂每次起 isolate 现读清单。
        state: Some(Arc::new(crate::app::state::StoreStateSource::new(
            Arc::clone(state.store()),
            Arc::clone(state.clock()),
        ))),
        // 智能能力：声明闸在 `ProviderAiClient` 里（每次调用重读），工厂每次起
        // isolate 现读清单与 `agent.json`；没配模型时沙箱侧报 `HBOT_AI_UNAVAILABLE`。
        // 外层按 Bot 补人设：每 Bot profile 优先，旧项目回落到项目级 `persona`。
        ai: Some(Arc::new(crate::app::ai::BotScopedAiSource::new(
            Arc::new(crate::app::ai::HostAiSource::for_bot(
                state.data_dir(),
                bot_id,
            )),
            bot_id,
            Some(Arc::new(crate::app::metrics::MetricSink::new(
                Arc::clone(state.store()),
                Arc::clone(state.clock()),
            ))),
            Arc::clone(state.clock()),
        ))),
        // 作业能力：入队端口落 `bot_jobs` 表（声明闸在沙箱侧现读清单）。
        jobs: Some(Arc::new(StoreJobQueue::new(
            bot_id,
            root.clone(),
            Arc::clone(state.store()),
            Arc::clone(state.ids()),
            Arc::clone(state.clock()),
        ))),
        // 会话等待：`ctx.session.prompt` 落 `bot_waits`；声明闸在沙箱侧现读清单。
        waits: Some(Arc::new(StoreWaitQueue::new(
            bot_id,
            Arc::clone(state.store()),
            Arc::clone(state.ids()),
            Arc::clone(state.clock()),
        ))),
        // 出站能力：`ctx.send` / `ctx.notify` 走 supervisor 的回复通道
        // （`reply_to: None` = 主动消息）。
        send: Some(send),
        // SQL 能力：每 bot 一个库文件（隔离靠文件，不靠表名前缀）。
        // 迁移在 `start_bot` 的后面执行一次（见 `apply_sql_migrations`）。
        sql: Some(Arc::new(StoreSqlBackend::new(
            bot_id,
            root.clone(),
            Arc::clone(state.bot_sql()),
        ))),
        // 文件能力：路径钉在项目根里（符号链接也要落在根内），读 / 写分开声明。
        // 磁盘配额：上限从 `hbot.json` 的 `limits.quotaMb` 现读（`bots.json` 的
        // `limits` 只有内存与 handler 超时，两处不是同一份配置），账本按 bot 记在
        // `bot_file_usage` 表里。
        files: Some(Arc::new(
            ProjectFiles::new(root.clone())
                .map_err(|error| {
                    HbotError::internal(format!("项目根不可用，无法装配文件能力：{error}"))
                })?
                .with_quota(
                    bot_id,
                    Arc::clone(state.store()),
                    Arc::clone(state.clock()),
                    declared_file_quota(&root),
                ),
        )),
        // 群管能力：晚绑定到下面的 supervisor；绑定时 `onStart` 还没跑，所以
        // 生命周期钩子里也能执行群管动作。
        group: Some(Arc::clone(&group_sink) as Arc<dyn hbot_core::GroupActionSink>),
        group_requests: Some(Arc::clone(&group_sink) as Arc<dyn hbot_core::GroupQuerySink>),
        group_approval: Some(
            Arc::clone(&group_sink) as Arc<dyn hbot_core::GroupApprovalStrategySink>
        ),
        // 设备能力：闸是 `AppState` 那一份（唯一判据），后端是当前平台的那一个。
        // 生产装配只有这一处 —— 别的路径（测试/bench）不装，`ctx.device.*` 会明确报
        // `HBOT_DEVICE_UNAVAILABLE`，不会静默成功。
        device: Some(DeviceAssembly::new(
            state.device().gate(),
            Arc::new(hbot_device::platform_backend()),
        )),
    };

    let executor = Arc::new(SandboxHandler::new(SandboxHandlerConfig {
        bot_id,
        project_root: root.clone(),
        limits: config.limits,
        store: Arc::clone(state.store()),
        events: Arc::clone(state.events()),
        clock: Arc::clone(state.clock()),
        replies: replies_tx,
        capabilities,
    }));

    // 执行器要给两处：supervisor（跑 handler）和下面的定时器 tick 循环。
    // 这里显式把具体类型转成 trait object —— 直接写 `Arc::clone(&executor)` 会得到
    // `Arc<SandboxHandler>`，而 `SupervisorDeps::new` 要的是 `Arc<dyn HandlerExecutor>`。
    let handler: Arc<dyn hbot_bot::HandlerExecutor> = executor.clone();

    let mut deps = SupervisorDeps::new(
        Arc::clone(state.store()),
        Arc::clone(state.ids()),
        Arc::clone(state.clock()),
        adapter,
        handler,
    );
    // 续发来源：上次崩溃/关停留下的 pending outbound（按 bot 过滤，见 outbox_source）。
    deps.pending_outbox = Arc::new(StorePendingOutbox::new(Arc::clone(state.store())));
    // 平台消息日记：正式会话是用户能读懂的一份记录，和渠道账本分表但同源。
    // 入站在去重成功后写，出站在适配器发送成功并 mark sent 后写。
    deps.journal = Some(Arc::new(PlatformSessionJournal::new(
        state.workspace()?,
        Arc::clone(state.ids()),
        bot_id,
        bot.platform.clone(),
    )));

    let spec = BotSpec {
        bot_id,
        project_id: bot.project_id,
        name: bot.name.clone(),
        platform: bot.platform.clone(),
        // token 绝不进库：config_json 只留非敏感字段（库文件会被备份/上传）。
        config_json: json!({ "wsUrl": config.ws_url }).to_string(),
    };

    let supervisor = Arc::new(Supervisor::new(spec, deps));
    // 群管端口此刻绑定：`supervisor.start()` 之后再调会太晚 —— `onStart` 已经能执行
    // 群管动作，而 `onStart` 就要在 start 之后立刻跑。
    group_sink.bind(BotHandle::new(Arc::clone(&supervisor)));
    supervisor.start().await?;

    // `onStart`：**失败就是启动失败**。放在 supervisor.start 之后、登记之前 ——
    // 此刻还没有任何消息被消费（队列是空的），所以「初始化没成功就别让它开始接活」
    // 这句话是成立的；失败时的收尾与 ensure_local_conversation 那条路一致（先停 supervisor）。
    // 项目自带的 `migrations/*.sql` 在 `onStart` **之前**跑：`onStart` 里可能就要读表。
    // 失败**不阻断启动**（与编译失败同一纪律）：迁移是用户代码的一部分，一个写错的
    // `CREATE TABLE` 不该让 bot 永远起不来 —— 落一行 error，让它起着、改好再重启。
    match executor.apply_sql_migrations() {
        Ok(0) => {}
        Ok(applied) => {
            tracing::info!(bot = %bot_id, applied, "SQL 迁移已应用");
        }
        Err(error) => {
            tracing::warn!(bot = %bot_id, error = %error, "SQL 迁移失败（不阻断启动）");
            local::record_lines(
                state.store(),
                state.events(),
                state.clock(),
                bot_id,
                LogLevel::Error,
                vec![format!("SQL 迁移失败：{error}")],
            )
            .await;
        }
    }
    if let Err(error) = executor
        .run_lifecycle(hbot_core::LifecyclePhase::Start, None)
        .await
    {
        if let Err(stop_error) = supervisor.stop().await {
            tracing::warn!(bot = %bot_id, error = %stop_error, "onStart 失败后停止 supervisor 也失败");
        }
        return Err(error);
    }

    // `local` 平台的会话行：它不订阅任何真实事件，所以没有人会替它建 conversation 行，
    // 而 `bot_inject` 要求这一行存在（`inject_inner` 会 `get_conversation`，拿不到 -32001）。
    // 失败要收尾：supervisor 已经在跑，直接返回 Err 会留下一个没人登记的 runtime。
    if let Err(error) = ensure_local_conversation(state, &bot).await {
        if let Err(stop_error) = supervisor.stop().await {
            tracing::warn!(bot = %bot_id, error = %stop_error, "启动收尾时停止 supervisor 失败");
        }
        return Err(error);
    }

    // 回复搬运：handler 产出 → supervisor.send() → outbox 行 → 适配器发送。
    // supervisor 自己不会调 handler，这条单行道保证"回复必须经过 outbox"。
    let replies_supervisor = Arc::clone(&supervisor);
    tokio::spawn(async move {
        while let Some(request) = replies_rx.recv().await {
            if let Err(error) = replies_supervisor.send(request).await {
                // 到这个点回复已经产出，但没进 outbox：留痕，不静默吞。
                tracing::warn!(
                    bot = %replies_supervisor.bot_id(),
                    error = %error,
                    "回复未能进入 outbox：这条回复丢了"
                );
            }
        }
    });

    if let Err(error) = persist_status(state, bot_id, BOT_STATUS_RUNNING).await {
        // 状态写不进去就别假装起来了：先停掉 supervisor，再报错。
        if let Err(stop_error) = supervisor.stop().await {
            tracing::warn!(bot = %bot_id, error = %stop_error, "启动收尾时停止 supervisor 失败");
        }
        return Err(error);
    }

    // webhook 的派发入口：登记的**执行器**（不是 supervisor）—— 外部请求没有会话，
    // 不走消息那条「落库 → 入队 → 去重」的管道。
    state.webhooks().register(bot_id, Arc::clone(&executor));

    let started_at = state.clock().now();
    state.bots().record_diagnostic(
        bot_id,
        "started",
        format!(
            "Bot 已启动（平台 {}，宿主 PID {}）",
            bot.platform,
            std::process::id()
        ),
        started_at,
    );
    state.bots().insert(
        bot_id,
        running_bot(
            bot.platform.clone(),
            started_at,
            Arc::clone(&supervisor),
            Some(Arc::clone(&executor)),
        ),
    );

    // 定时器 tick：每 `TICK_INTERVAL` 问执行器一次"有没有计划到点"。
    //
    // 只有在清单里声明了计划时才会真编译、真起 isolate —— 没声明时 `tick` 第一句就返回，
    // 所以这个循环对不声明 timer 的项目只是一秒一次的空转（一次读清单 + 一个长度判断）。
    //
    // 循环必须能被 `bot_stop` 停住：句柄登记进 `BotRegistry` 的 `aux`，`stop()` 会 abort。
    // 登记失败说明这个 bot 已经不在表里（停止与登记赛跑），此时立刻 abort 自己。
    // 定时器与作业共用同一拍：两者都是"声明了才有"的能力，各自第一句都会先读清单
    // 决定要不要干活。分成两个函数而不是一个，是因为 `tick` 的早退条件是"没有计划"——
    // 复用给作业会让只声明 jobs 的项目永远派发不到。
    let ticker_handler = Arc::clone(&executor);
    let ticker_clock = Arc::clone(state.clock());
    let ticker = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(TICK_INTERVAL);
        // 丢弃错过的节拍：休眠后醒来不该补发一串 tick（补发的次数由计划表自己决定）。
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let now = ticker_clock.now();
            if let Err(error) = ticker_handler.tick(now).await {
                // 一秒一次的错误不刷屏：记一行 warn，下一拍再试。
                tracing::warn!(bot = %bot_id, error = %error, "定时器 tick 失败");
            }
            if let Err(error) = ticker_handler.tick_jobs(now).await {
                tracing::warn!(bot = %bot_id, error = %error, "作业 tick 失败");
            }
            if let Err(error) = ticker_handler.tick_waits(now).await {
                tracing::warn!(bot = %bot_id, error = %error, "等待 tick 失败");
            }
        }
    });
    if !state.bots().attach_aux(&bot_id, ticker) {
        tracing::warn!(bot = %bot_id, "bot 已不在登记表里，定时器循环立即停止");
    }
    // 崩溃收尾：读循环**意外**结束（适配器订阅被关掉 / 入队失败）时，这个 bot 已经收不到
    // 任何消息，但它在登记表里还是 Running。这里是唯一把它按 `crash` 真正停下来的地方：
    // 跑 `onStop(crash)`、注销 webhook、取消作业与等待、状态置 Stopped。
    //
    // 为什么不在 supervisor 里直接收尾：`onStop` 是用户代码，要执行器与 store，那些在应用层；
    // supervisor 只负责如实报告「读循环死了」。
    //
    // 这个任务**不登记进 `aux`**：`aux` 里的任务会被 `stop()` abort，而"自己 abort 自己"
    // 会让停机流程停在半路。它自己会在读循环结束（正常停机也算）后退出，不会泄漏。
    let crash_state = Arc::clone(state);
    let crash_supervisor = Arc::clone(&supervisor);
    tokio::spawn(async move {
        let exit = crash_supervisor.wait_read_loop_exit().await;
        if !exit.is_unexpected() {
            return;
        }
        let reason = exit.describe();
        tracing::error!(bot = %bot_id, reason = %reason, "读循环意外结束：按 crash 收尾");
        crash_state.bots().record_diagnostic_error(
            bot_id,
            "adapter_error",
            format!("读循环意外结束（{reason}）：这个 bot 已收不到任何新消息"),
            crash_state.clock().now(),
        );
        local::record_lines(
            crash_state.store(),
            crash_state.events(),
            crash_state.clock(),
            bot_id,
            LogLevel::Error,
            vec![format!(
                "读循环意外结束（{reason}）：这个 bot 已收不到任何新消息，正在按 crash 停机"
            )],
        )
        .await;
        let response = stop_with_reason(&crash_state, bot_id, hbot_core::StopReason::Crash).await;
        if let Response::Error { error } = &response {
            tracing::error!(bot = %bot_id, error = ?error, "crash 收尾失败");
        }
    });

    state.events().emit(Event::BotStatus {
        bot_id,
        status: BotStatus::Running,
        error: None,
    });
    // 快照事件让 UI 不必等第一次轮询就有真实指标；之后由 `bot_runtime` 周期刷新。
    state.events().emit(Event::BotRuntime {
        runtime: runtime_view(
            bot_id,
            bot.name.clone(),
            bot.platform.clone(),
            BotStatus::Running,
            RuntimeFacts {
                started_at: Some(started_at),
                snapshot: state.bots().supervisor_of(&bot_id).map(|s| s.snapshot()),
                isolate_usage: state.bots().isolate_usage(&bot_id),
                isolate_cpu_nanos: state.bots().isolate_cpu_nanos(&bot_id),
                diagnostics: state.bots().diagnostics(&bot_id),
                now: state.clock().now(),
            },
        ),
    });
    tracing::info!(
        bot = %bot_id,
        platform = %bot.platform,
        project = %bot.project_id,
        "bot 已启动"
    );
    Ok(())
}

/// `local` 平台在启动时幂等建好试跑用的会话行（其它平台什么都不做）。
///
/// ## 为什么必须在这里建
///
/// `local` 适配器不产生任何入站事件（那是它的定义），而真实平台的 conversation 行是由
/// supervisor 的 [`Inbox`] 在处理第一条事件时补建的 —— `local` 没有"第一条事件"，
/// 于是也就没人建。`bot_inject` 要求这一行存在（`inject_inner` 先 `get_conversation`），
/// 所以不给它一行，本地试跑根本用不了（注入直接 -32001）。
///
/// ## 为什么用 `local:default` 这个固定值
///
/// 会话 ID 由 `(bot_id, external_id)` 确定性派生（[`hbot_bot::conversation_id_for`]），
/// 外部 ID 固定 → 本地 ID 也固定：重复 `bot_start`、进程重启之后仍然是同一个会话，
/// 不会每启动一次就在 `conversations` 表里多一行孤儿。
///
/// 这里复用 [`Inbox::ensure_conversation`] 而不是自己"先查再插"：它已经把
/// "唯一约束撞了 = 已经存在"这条判据写好了（见 `crates/hbot-bot/src/dedupe.rs`），
/// 两条路径各写一份就会有一份漏掉冲突处理。
///
/// 返回的会话 ID 会落一行 run log —— 不是装饰：wire DTO 目前**没有**把会话 id 交给 UI
/// 的通道（`BotStart` 返回 `null`、`BotSummary` 没有这个字段），日志是眼下唯一能让
/// 人/脚本拿到它的地方（`logs_tail` 可读）。
async fn ensure_local_conversation(state: &AppState, bot: &Bot) -> Result<(), HbotError> {
    if bot.platform != local::PLATFORM {
        return Ok(());
    }
    let conversation = ConversationRef::new(
        local::DEFAULT_CONVERSATION_EXTERNAL_ID.to_owned(),
        ConversationKind::Private,
    );
    let inbox = Inbox::new(
        Arc::clone(state.store()),
        Arc::clone(state.ids()),
        Arc::clone(state.clock()),
    );
    let conversation_id = inbox.ensure_conversation(&bot.id, &conversation).await?;
    // 落一行可读日志：UI 侧要靠它拿到试跑要用的 conversationId（见上面的说明）。
    local::record_lines(
        state.store(),
        state.events(),
        state.clock(),
        bot.id,
        LogLevel::Info,
        vec![format!(
            "local 试跑会话已就绪：conversationId = {conversation_id}，externalId = \
             {}（bot_inject 用这个 conversationId）",
            local::DEFAULT_CONVERSATION_EXTERNAL_ID
        )],
    )
    .await;
    tracing::info!(
        bot = %bot.id,
        conversation = %conversation_id,
        external_id = local::DEFAULT_CONVERSATION_EXTERNAL_ID,
        "local 试跑会话已就绪"
    );
    Ok(())
}
