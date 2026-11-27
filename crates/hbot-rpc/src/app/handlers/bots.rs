//! `bot_start` / `bot_stop` / `bot_inject` / `bot_list` / `logs_tail` 五个命令的实现。
//!
//! ## 组合根就在这里
//!
//! 这几个函数是 daemon 里唯一把"平台适配器 + supervisor + 沙箱执行器 + outbox"接起来的
//! 地方（`crates/hbot-bot` 与 `crates/hbot-adapters` 都不知道彼此的存在）。接线形状见
//! [`crate::app::runtime`] 的模块文档：
//!
//! ```text
//! OneBotAdapter ──events──► Supervisor ──► SessionQueues ──► SandboxHandler(QuickJS)
//!        ▲                      │                                  │
//!        └────── send ────── Outbox ◄── mpsc<OutboundRequest> ◄──── replies
//! ```
//!
//! ## 配置从哪来（M0）
//!
//! 连接参数（ws 地址 / token / selfId / sandbox 限额）来自**项目根的 `bots.json`**，
//! schema 与错误信息见 [`crate::app::runtime::config`]。库里没有 bot 行时会按配置补建
//! （`projects` 行同样按项目根补建）——否则 `bots.project_id` 的外键根本没法满足，
//! M0 也就没有"真机跑通"这条路径。等 IDE 有了建 bot 的界面，这段引导就可以删掉。
//!
//! ## 状态怎么反映出去
//!
//! * 启动成功：库里 `bots.status = running`，并推 [`Event::BotStatus`]。
//! * 启动失败：库里 `bots.status = error`，推 `BotStatus::Stopped` + `error` 文本
//!   （wire DTO 的 `BotStatus` 只有 5 个状态、没有 `Error`，见
//!   `crates/hbot-rpc/src/dto/event.rs`；`error` 字段就是给这个场景留的）。
//! * 停止：幂等，总是返回 ok，库里 `stopped`，推 `BotStatus::Stopped`。

use std::path::Path;
use std::sync::Arc;

use hbot_bot::{AdapterHealth, BotSnapshot, ConversationRef, InjectOutcome, PlatformEvent};
use hbot_code::manifest::{self, MANIFEST_FILE, Persona};
use hbot_core::{BotId, BotStatus, ConversationId, EventSink, HbotError, Timestamp};
use hbot_store::{BOT_STATUS_DEGRADED, BOT_STATUS_ERROR, BOT_STATUS_STOPPED, Bot, Project};
use serde_json::json;

use crate::app::AppState;
use crate::app::handlers::{done, failed, ok_data, unimplemented};
use crate::app::runtime::bots_doc;
use crate::app::runtime::config::{BOTS_FILE, BotConfig};
use crate::app::runtime::onebot::PLATFORM;
use crate::app::runtime::{conversation_kind_from_str, conversation_kind_str};
use crate::app::store_failed;

mod start;

use start::start_inner;

use crate::dto::{
    AdapterView, BotConnectionInput, BotPersona, BotProfileConfig, BotProfileView, BotRuntimeView,
    BotSummary, Command, ConversationSummary, Event, JobView, LogLevel, Response, RunLog, WaitView,
};

/// `bot_inject` 伪造的发送者 id。
///
/// 用固定值而不是随机值：注入消息在库里要一眼能认出来（`inbound.sender_id`），
/// 与真实平台的数字 QQ 号不会撞。
pub const INJECT_SENDER: &str = "inject";

/// `logs_tail` 单次最多返回多少行（防止 UI 传个巨大的 limit 把内存打满）。
pub const MAX_LOG_LIMIT: usize = 1000;

/// `bot_jobs` / `bot_waits` 单次最多回多少条（面板只需要最近若干条，不接一万行）。
///
/// 超了按上限算而不是报错：面板轮询时传什么值都不该让整块 UI 变红。
pub const MAX_VIEW_LIMIT: usize = 200;

/// 按命令分发到各 handler（`dispatch.rs` 是本模块唯一调用方）。
pub async fn handle(state: &Arc<AppState>, command: Command) -> Response {
    match command {
        Command::BotStart { bot_id } => start(state, bot_id).await,
        Command::BotStop { bot_id } => stop(state, bot_id).await,
        Command::BotInject {
            bot_id,
            conversation_id,
            text,
        } => inject(state, bot_id, conversation_id, text).await,
        Command::LogsTail { bot_id, limit } => logs_tail(state, bot_id, limit).await,
        Command::BotList => bot_list(state).await,
        Command::BotRuntime { bot_id } => bot_runtime(state, bot_id).await,
        Command::BotProfile { bot_id } => bot_profile(state, bot_id).await,
        Command::BotCreate {
            name,
            platform,
            profile,
            connection,
            base_hash,
        } => bot_create(state, name, platform, profile, connection, base_hash).await,
        Command::BotUpdate {
            bot_id,
            name,
            platform,
            profile,
            connection,
            base_hash,
        } => {
            bot_update(
                state, bot_id, name, platform, profile, connection, base_hash,
            )
            .await
        }
        Command::BotDelete { bot_id, base_hash } => bot_delete(state, bot_id, base_hash).await,
        Command::BotProfileSet {
            bot_id,
            profile,
            base_hash,
        } => bot_profile_set(state, bot_id, profile, base_hash).await,
        Command::BotPersonaSet {
            bot_id,
            persona,
            base_hash,
        } => bot_persona_set(state, bot_id, persona, base_hash).await,
        Command::BotChat { bot_id, messages } => {
            match crate::app::bot_chat::chat(state, bot_id, messages).await {
                Ok(reply) => ok_data(&reply),
                Err(error) => failed(error),
            }
        }
        Command::BotProcessModel => bot_process_model(state).await,
        Command::BotProcessModeSet { mode, base_hash } => {
            bot_process_mode_set(state, mode, base_hash).await
        }
        Command::AdapterList => adapter_list(state).await,
        Command::BotConversations { bot_id } => bot_conversations(state, bot_id).await,
        Command::BotJobs { bot_id, limit } => bot_jobs(state, bot_id, limit).await,
        Command::BotWaits { bot_id, limit } => bot_waits(state, bot_id, limit).await,
        other => unimplemented(other.kind()),
    }
}

/// 启动一个 bot：读配置 → 建适配器/执行器 → 起 supervisor → 登记到 registry。
///
/// 重复启动返回 -32003（conflict）。启动失败时释放占位、把失败落到库里并推事件，
/// 然后把真错误返回给调用方（绝不"看起来起来了"）。
pub async fn start(state: &Arc<AppState>, bot_id: BotId) -> Response {
    // 占位先于一切异步动作：两个并发 bot_start 里只有一个能走到下面，
    // 否则两条路径都会订阅同一个适配器（第二条会撞 "只能订阅一次"）并留下半个 runtime。
    if !state.bots().reserve(bot_id) {
        return failed(HbotError::conflict(format!(
            "bot {bot_id} 已在运行或正在启动：拒绝重复启动（-32003）"
        )));
    }

    match start_inner(state, bot_id).await {
        Ok(()) => done(),
        Err(error) => {
            state.bots().release(&bot_id);
            report_start_failure(state, bot_id, &error.to_string()).await;
            failed(error)
        }
    }
}

/// [`start`] 的实际接线（失败时由调用方统一收尾）。
pub async fn stop(state: &AppState, bot_id: BotId) -> Response {
    stop_with_reason(state, bot_id, hbot_core::StopReason::User).await
}

/// 停止一个 bot，并把 `reason` 交给 `onStop`。
///
/// 三个调用点各有自己的原因：用户点停止是 `user`，切项目与进程退出是 `shutdown`。
/// 原因不是装饰 —— handler 要靠它区分「存档并退出」与「用户只是重启一下」，
/// 猜错会让下游逻辑读到不可信状态（`StopReason::parse` 不认识的字符串直接报错，
/// 不默认成 `User` 也是这个理由）。
pub async fn stop_with_reason(
    state: &AppState,
    bot_id: BotId,
    reason: hbot_core::StopReason,
) -> Response {
    // `onStop`：在拆掉执行器之前跑，给它 5 秒（`hbot_core::STOP_BUDGET`）。
    // 失败只落日志 —— 停机路径上没有任何人在等它的结果。
    if let Some(executor) = state.webhooks().get(&bot_id)
        && let Err(error) = executor
            .run_lifecycle(hbot_core::LifecyclePhase::Stop, Some(reason))
            .await
    {
        tracing::warn!(bot = %bot_id, error = %error, "onStop 执行失败");
    }
    // 先注销 webhook：停下来的 bot 不该再被外部系统打到（下一步的请求立刻 404），
    // 而不是等 supervisor 排空完了才发现执行器已经不可用。
    state.webhooks().unregister(&bot_id);
    let was_running = state.bots().stop(&bot_id).await;
    if !was_running {
        tracing::debug!(bot = %bot_id, "bot_stop 作用于未运行的 bot（幂等）");
    }

    // 未完成的作业跟着停：`cancelled` 是终态，重启的 `resume_interrupted_jobs` 不会
    // 再把它们捡回来跑（那是给"进程崩在运行中间"用的，不是给"用户按了停止"用的）。
    // 已经 `done` / `failed` 的行不动 —— 把成功记录改写成"取消"会抹掉真实结果。
    let store = Arc::clone(state.store());
    let at = state.clock().now().unix_millis();
    match tokio::task::spawn_blocking(move || store.cancel_jobs_for_bot(&bot_id, at)).await {
        Err(error) => {
            tracing::error!(bot = %bot_id, error = %error, "取消作业任务失败");
        }
        Ok(Err(error)) => {
            tracing::error!(bot = %bot_id, error = %store_failed(error), "取消作业失败");
        }
        Ok(Ok(0)) => {}
        Ok(Ok(cancelled)) => {
            tracing::info!(bot = %bot_id, cancelled, "bot_stop 取消了未完成的作业");
        }
    }

    // 未结等待跟着停：`cancelled` 是终态，重启也不会再把它们捡回来。
    // 这里**不**发通知消息 —— 那需要一条 outgoing，而 bot 已经停了。
    let store = Arc::clone(state.store());
    let at = state.clock().now().unix_millis();
    match tokio::task::spawn_blocking(move || store.cancel_waits_for_bot(&bot_id, at)).await {
        Err(error) => {
            tracing::error!(bot = %bot_id, error = %error, "取消等待任务失败");
        }
        Ok(Err(error)) => {
            tracing::error!(bot = %bot_id, error = %store_failed(error), "取消等待失败");
        }
        Ok(Ok(0)) => {}
        Ok(Ok(cancelled)) => {
            tracing::info!(bot = %bot_id, cancelled, "bot_stop 取消了未结等待");
        }
    }

    let persisted = persist_status(state, bot_id, BOT_STATUS_STOPPED).await;
    state.events().emit(Event::BotStatus {
        bot_id,
        status: BotStatus::Stopped,
        error: None,
    });
    match persisted {
        Ok(()) => done(),
        Err(error) => failed(error),
    }
}

/// 停掉所有在跑的 bot，并把 `reason` 交给每个 `onStop`。
///
/// 切项目与进程退出都走这里：它们和「用户点停止」的唯一差别就是原因。
/// 没在跑的 bot 不会被叫到（`running()` 只列登记表里的），所以幂等。
pub async fn stop_all_with_reason(state: &AppState, reason: hbot_core::StopReason) {
    for bot_id in state.bots().running() {
        let response = stop_with_reason(state, bot_id, reason).await;
        if let Response::Error { error } = &response {
            tracing::warn!(bot = %bot_id, %reason, error = ?error, "退出时停止 bot 失败");
        }
    }
}

/// 注入一条入站消息。
///
/// 走的是**适配器同一条路**：`Supervisor::inject` → 幂等落库 `inbound` → 会话队列 →
/// 沙箱执行器。绝不直接调 handler —— 否则注入的消息绕过了去重、落库与串行队列，
/// 测试会绿而真机仍然坏。
pub async fn inject(
    state: &AppState,
    bot_id: BotId,
    conversation_id: ConversationId,
    text: String,
) -> Response {
    match inject_inner(state, bot_id, conversation_id, text).await {
        Ok(outcome) => {
            tracing::info!(bot = %bot_id, outcome = %outcome, "bot_inject");
            done()
        }
        Err(error) => failed(error),
    }
}

async fn inject_inner(
    state: &AppState,
    bot_id: BotId,
    conversation_id: ConversationId,
    text: String,
) -> Result<String, HbotError> {
    if text.trim().is_empty() {
        return Err(HbotError::invalid("bot_inject: text 不能为空"));
    }

    let supervisor = state.bots().supervisor_of(&bot_id).ok_or_else(|| {
        HbotError::conflict(format!(
            "bot {bot_id} 未运行：先 bot_start 再 bot_inject（注入和真实流量走同一条队列）"
        ))
    })?;

    let conversation = {
        let store = Arc::clone(state.store());
        state
            .blocking(move || {
                store
                    .get_conversation(&conversation_id)
                    .map_err(store_failed)
            })
            .await?
    }
    .ok_or_else(|| HbotError::not_found("conversation", conversation_id.to_string()))?;

    // external_id 必须每次不同：`inbound` 表的唯一键是 (bot_id, external_id)，
    // 复用同一个 id 会让第二次注入被当成重复投递直接丢掉。
    let external_id = format!("{INJECT_SENDER}-{}", state.ids().message_id());
    let kind = conversation_kind_from_str(&conversation.kind);
    let payload = json!({
        "text": text,
        "senderId": INJECT_SENDER,
        "conversationExternalId": conversation.external_id,
        "kind": conversation_kind_str(kind),
        "injected": true,
    });
    let event = PlatformEvent::new(
        external_id,
        ConversationRef::new(conversation.external_id.clone(), kind),
        INJECT_SENDER,
        payload,
    )
    .with_received_at(state.clock().now());

    match supervisor.inject(event).await? {
        InjectOutcome::Queued { message_id } => Ok(format!("queued {}", message_id)),
        InjectOutcome::Duplicate { external_id } => {
            // 走到这里说明 external_id 撞了（不该发生）；不吞：告诉调用方这条没执行。
            Err(HbotError::conflict(format!(
                "注入被去重丢弃：external_id `{external_id}` 已存在"
            )))
        }
    }
}

/// 读取最近 `limit` 条日志行，数组内**最旧在前**（UI 直接往下追加）。
///
/// `bot_id = None` 是全项目视图：包含所有 bot 行与 Agent 行（`source = 'agent'`）。
pub async fn logs_tail(state: &AppState, bot_id: Option<BotId>, limit: usize) -> Response {
    let capped = u32::try_from(limit.min(MAX_LOG_LIMIT)).unwrap_or(u32::MAX);
    let store = Arc::clone(state.store());
    let rows = match state
        .blocking(move || {
            store
                .list_logs(bot_id.as_ref(), capped)
                .map_err(store_failed)
        })
        .await
    {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let mut logs: Vec<RunLog> = rows
        .into_iter()
        .map(|row| RunLog {
            at: Timestamp::from_unix_millis(row.at),
            level: log_level(&row.level),
            line: row.line,
            source: row.source,
        })
        .collect();
    // 仓储按 `ORDER BY id DESC` 返回（新→旧），DTO 要旧→新。
    logs.reverse();

    match serde_json::to_value(logs) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "logs_tail 序列化失败：{error}"
        ))),
    }
}

/// 列出当前项目下的 bot 及其状态（UI 启动时用它播种运行态，之后只吃 `bot.status`）。
///
/// 语义三条：
///
/// * **没有打开项目** → `-32002`：没有"当前项目"就没有"当前项目的 bot"，返回空数组
///   会让 UI 以为项目里真的没有 bot。
/// * **项目还没登记 / 没有 bot 行** → 空数组：还没 `bot_start` 过是正常状态。
/// * **`status` 以本进程活跃态优先**：registry 里有 supervisor 就是 `running`、占位中就是
///   `starting`；否则回落到库里最后一次落盘的值。上一进程崩溃留下的 `running` / `error`
///   行按 `stopped` 报——本进程没有它的 supervisor，报"在跑"就是骗 UI。
pub async fn bot_list(state: &AppState) -> Response {
    match collect_summaries(state).await {
        Ok(summaries) => match serde_json::to_value(summaries) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!("bot_list 序列化失败：{error}"))),
        },
        Err(error) => failed(error),
    }
}

/// 平台适配器健康度（`adapter_list`）。
///
/// 每个 bot 一条：运行中的 bot 问 supervisor 拿适配器自报的 `health()`；没运行的
/// bot 没有活的适配器实例，回报“未启动”，不编造连接状态。端点由适配器负责脱敏
/// （丢掉 userinfo / query / token），凭据内容永远不进这个读模型。
pub async fn adapter_list(state: &AppState) -> Response {
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return failed(error),
    };
    let views: Vec<AdapterView> = summaries
        .into_iter()
        .map(|summary| {
            let health = state.bots().supervisor_of(&summary.bot_id).map_or_else(
                || AdapterHealth::disconnected("未启动：本进程没有活的适配器实例"),
                |supervisor| supervisor.adapter_health(),
            );
            AdapterView {
                bot_id: summary.bot_id,
                name: summary.name,
                platform: summary.platform,
                connected: health.connected,
                detail: health.detail,
                endpoint: health.endpoint,
                connections: health.connections,
                last_activity_age_sec: health.last_activity_age_sec,
                connect_latency_ms: health.connect_latency_ms,
                heartbeat_rtt_ms: health.heartbeat_rtt_ms,
            }
        })
        .collect();
    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "adapter_list 序列化失败：{error}"
        ))),
    }
}

/// `bot_list` 的 typed 版本，供巡检快照复用：不序列化，只回领域摘要。
pub(crate) async fn collect_summaries(state: &AppState) -> Result<Vec<BotSummary>, HbotError> {
    let Some(root) = state.project_root() else {
        return Err(HbotError::invalid(
            "没有打开的项目：bot_list 只能列出当前项目的 bot，先发 project_open",
        ));
    };
    let path = root.to_string_lossy().into_owned();
    // 项目行可能还不存在（从没 `bot_start` 过）：那就没有库里的行可列，但 `bots.json`
    // 里声明的 bot 仍要出现在列表里（见本函数末尾的合并），所以这里只记成 `None`，
    // 不再提前返回空数组。
    let project_id = lookup_project(state, &path)
        .await?
        .map(|project| project.id);

    let store = Arc::clone(state.store());
    // 一次 spawn_blocking 里把"该项目的 bot + 各自状态"读完：两次 await 之间
    // 状态可能变，读成一个快照更不容易自相矛盾。
    let rows = state
        .blocking(move || {
            let bots = store.list_bots().map_err(store_failed)?;
            let mut rows = Vec::new();
            for bot in bots {
                if Some(bot.project_id) != project_id {
                    continue;
                }
                let status = store.get_bot_status(&bot.id).map_err(store_failed)?;
                rows.push((bot, status));
            }
            Ok(rows)
        })
        .await?;

    let mut summaries: Vec<BotSummary> = rows
        .into_iter()
        .map(|(bot, status)| BotSummary {
            bot_id: bot.id,
            name: bot.name,
            platform: bot.platform,
            status: live_status(
                state,
                bot.id,
                status.as_ref().map(|row| row.status.as_str()),
            ),
            updated_at: Timestamp::from_unix_millis(
                status.as_ref().map(|row| row.updated_at).unwrap_or(0),
            ),
        })
        .collect();

    // 补上 `bots.json` 里声明、但库里还没有行的 bot。
    //
    // 为什么必须有这一段：`project_open` 只登记项目，不在 `bots` 表里建行（真正的补建
    // 发生在 `bot_start` 的 `bootstrap_bot`）。而试跑面板的数据源就是 `bot_list`，
    // 于是全新项目打开后列表是空的——用户装好软件、建好项目，却没有任何可点启动的
    // 对象。把声明补进来，列表与 `bots.json` 就一致了；启动时 `bootstrap_bot` 再把
    // 行落库，两边不会打架（同一个 id）。
    let declared = crate::app::runtime::config::declared_bots(&root);
    let known: std::collections::HashSet<BotId> = summaries.iter().map(|row| row.bot_id).collect();
    for entry in declared {
        if known.contains(&entry.id) {
            continue;
        }
        summaries.push(BotSummary {
            bot_id: entry.id,
            name: entry
                .name
                .unwrap_or_else(|| crate::app::handlers::bots::project_name(&root)),
            platform: entry.platform.unwrap_or_else(|| PLATFORM.to_owned()),
            // 库里没有这行 = 从没启动过，落盘状态就是"停着"。
            status: hbot_core::BotStatus::Stopped,
            updated_at: Timestamp::from_unix_millis(0),
        });
    }

    Ok(summaries)
}

/// `bot_profile`：身份来自摘要，人设/能力来自当前项目 `hbot.json`。
///
/// 清单存在但读不了时返回 `manifestError`，`persona` / `capabilities` 为空；
/// 不伪造空人设，也不把宿主级模型配置混成单 Bot 配置。
pub async fn bot_profile(state: &AppState, bot_id: BotId) -> Response {
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return failed(error),
    };
    let Some(summary) = summaries.into_iter().find(|item| item.bot_id == bot_id) else {
        return failed(HbotError::not_found("bot", bot_id.to_string()));
    };
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：bot_profile 需要当前项目的 hbot.json",
        ));
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };

    let root_for_load = root.clone();
    let loaded = state
        .blocking(move || {
            let manifest = manifest::load(&root_for_load);
            let manifest_hash = workspace
                .read_file(Path::new(MANIFEST_FILE), 1_048_576)
                .ok()
                .map(|file| file.hash);
            let bots_hash = workspace
                .read_file(Path::new(BOTS_FILE), 1_048_576)
                .ok()
                .map(|file| file.hash);
            let bots = bots_doc::read_doc(&root_for_load);
            Ok((manifest, manifest_hash, bots_hash, bots))
        })
        .await;

    let (manifest, manifest_hash, bots_hash, bots) = match loaded {
        Ok(value) => value,
        Err(error) => return failed(error),
    };
    let (profile, profile_error) = match bots {
        Ok(doc) => match bots_doc::profile_of(&doc, bot_id) {
            Ok(profile) => (profile, None),
            Err(error) => (None, Some(error.to_string())),
        },
        Err(error) => (None, Some(error.to_string())),
    };
    let (project_name, entry, project_persona, capabilities, manifest_error) = match manifest {
        Ok(manifest) => (
            Some(manifest.name.clone()),
            Some(manifest.entry_name()),
            manifest
                .persona
                .as_ref()
                .map(bots_doc::persona_from_manifest),
            capabilities_of(&manifest),
            None,
        ),
        Err(error) => (None, None, None, Vec::new(), Some(error.to_string())),
    };
    let bot_persona = profile.as_ref().and_then(|profile| profile.persona.clone());
    // 生效人设：每 Bot profile 优先；没有才回落到项目级 persona。
    let (persona, persona_source) = match (bot_persona, project_persona) {
        (Some(persona), _) => (Some(persona), Some("bots".to_owned())),
        (None, Some(persona)) => (Some(persona), Some("project".to_owned())),
        (None, None) => (None, None),
    };

    let view = BotProfileView {
        bot_id: summary.bot_id,
        name: summary.name,
        platform: summary.platform,
        status: summary.status,
        project_root: Some(root.display().to_string()),
        project_name,
        entry,
        persona,
        persona_source,
        profile,
        profile_error,
        capabilities,
        manifest_error,
        manifest_hash,
        bots_hash,
    };
    match serde_json::to_value(view) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "序列化 BotProfileView 失败：{error}"
        ))),
    }
}

/// 对 `bots.json` 做一次“读 → 改 → 原子写”；`baseHash` 非空时拒绝覆盖外部改动。
async fn write_bots<F>(
    state: &AppState,
    base_hash: Option<String>,
    mutate: F,
) -> Result<(), HbotError>
where
    F: FnOnce(&mut serde_json::Value) -> Result<(), HbotError> + Send + 'static,
{
    let Some(root) = state.project_root() else {
        return Err(HbotError::invalid(
            "没有打开的项目：Bot 配置要写进当前项目的 bots.json",
        ));
    };
    let workspace = state.workspace()?;
    state
        .blocking(move || {
            let mut doc = bots_doc::read_doc(&root)?;
            mutate(&mut doc)?;
            let text = bots_doc::serialize_doc(&doc)?;
            workspace.write_file(Path::new(BOTS_FILE), &text, base_hash.as_deref())?;
            Ok(())
        })
        .await
}

/// `bot_process_model`：读项目进程策略与当前承载范围。
pub async fn bot_process_model(state: &AppState) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：进程模式写在当前项目的 bots.json",
        ));
    };
    let doc = match state.blocking(move || bots_doc::read_doc(&root)).await {
        Ok(doc) => doc,
        Err(error) => return failed(error),
    };
    process_view(state, &doc).map_or_else(failed, |view| super::ok_data(&view))
}

/// `bot_process_mode_set`：写 `processMode`，再回读同一份视图。
pub async fn bot_process_mode_set(
    state: &AppState,
    mode: String,
    base_hash: Option<String>,
) -> Response {
    if !state.bots().running().is_empty() {
        return failed(HbotError::conflict(
            "先停止所有 Bot 再切进程模式：模式决定 runtime 进程形状，不做在线迁移",
        ));
    }
    let write_mode = mode.clone();
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::set_process_mode(doc, &write_mode)
    })
    .await;
    match result {
        Ok(()) => bot_process_model(state).await,
        Err(error) => failed(error),
    }
}

fn process_view(
    state: &AppState,
    doc: &serde_json::Value,
) -> Result<crate::dto::BotProcessView, HbotError> {
    let mode = bots_doc::process_mode(doc)?.to_owned();
    let count = bots_doc::bot_count(doc);
    let running = !state.bots().running().is_empty();
    let runtime_scope = if mode == bots_doc::PROCESS_MODE_BOT {
        "bot"
    } else {
        "project"
    };
    let note = if runtime_scope == "bot" {
        "项目只允许一个 Bot：这个 runtime 进程就是该 Bot 的独占进程；多个 Bot 项目请切回 project。"
            .to_owned()
    } else {
        "一个项目根一个 runtime 进程；同一进程内多个 Bot 各用独立 isolate。".to_owned()
    };
    Ok(crate::dto::BotProcessView {
        mode,
        runtime_scope: runtime_scope.to_owned(),
        bot_count: u32::try_from(count).unwrap_or(u32::MAX),
        host_pid: if running {
            Some(std::process::id())
        } else {
            None
        },
        note,
    })
}

/// `bot_create`：在 `bots.json` 新建条目，然后返回同一套资料读模型。
pub async fn bot_create(
    state: &AppState,
    name: String,
    platform: Option<String>,
    profile: Option<BotProfileConfig>,
    connection: Option<BotConnectionInput>,
    base_hash: Option<String>,
) -> Response {
    let bot_id = state.ids().bot_id();
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::create(
            doc,
            bot_id,
            &name,
            platform.as_deref(),
            profile.as_ref(),
            connection.as_ref(),
        )
    })
    .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_update`：改名称 / 平台 / 配置档 / 连接参数；返回新的资料读模型。
pub async fn bot_update(
    state: &AppState,
    bot_id: BotId,
    name: Option<String>,
    platform: Option<String>,
    profile: Option<BotProfileConfig>,
    connection: Option<BotConnectionInput>,
    base_hash: Option<String>,
) -> Response {
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::update(
            doc,
            bot_id,
            name.as_deref(),
            platform.as_deref(),
            profile.as_ref(),
            connection.as_ref(),
        )
    })
    .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_delete`：运行中拒绝；先删 `bots.json` 条目，再删库里的登记。
pub async fn bot_delete(state: &AppState, bot_id: BotId, base_hash: Option<String>) -> Response {
    if state.bots().is_running(&bot_id) || state.bots().is_reserved(&bot_id) {
        return failed(HbotError::conflict(format!(
            "bot {bot_id} 正在运行或正在启动：先 bot_stop 再删（-32003）"
        )));
    }
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::delete(doc, bot_id).map(|_| ())
    })
    .await;
    if let Err(error) = result {
        return failed(error);
    }
    let store = Arc::clone(state.store());
    match state
        .blocking(move || store.delete_bot(&bot_id).map_err(store_failed))
        .await
    {
        Ok(_) => done(),
        Err(error) => failed(error),
    }
}

/// `bot_profile_set`：写整份 per-Bot 配置档（不进项目级 `hbot.json`）。
pub async fn bot_profile_set(
    state: &AppState,
    bot_id: BotId,
    profile: BotProfileConfig,
    base_hash: Option<String>,
) -> Response {
    if let Err(error) = bots_doc::validate_profile(&profile) {
        return failed(error);
    }
    let result = write_bots(state, base_hash, move |doc| {
        if !bots_doc::contains(doc, bot_id) {
            return Err(HbotError::not_found("bot", bot_id.to_string()));
        }
        bots_doc::update(doc, bot_id, None, None, Some(&profile), None)
    })
    .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_persona_set`：校验人设后写回 `hbot.json`，再返回新的资料视图。
pub async fn bot_persona_set(
    state: &AppState,
    bot_id: BotId,
    persona: BotPersona,
    base_hash: Option<String>,
) -> Response {
    let persona = Persona {
        name: persona.name.trim().to_owned(),
        title: persona.title.trim().to_owned(),
        summary: persona.summary.trim().to_owned(),
        boundaries: persona
            .boundaries
            .into_iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        channels: persona
            .channels
            .into_iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        tags: persona
            .tags
            .into_iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        source: persona.source.map(|value| value.trim().to_owned()),
    };
    if let Err(message) = hbot_code::validate_persona(&persona) {
        return failed(HbotError::invalid(message));
    }

    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：人设要写回当前项目的 hbot.json",
        ));
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let root_for_write = root.clone();
    let result = state
        .blocking(move || -> Result<(), HbotError> {
            let mut manifest = manifest::load(&root_for_write)
                .map_err(|error| HbotError::invalid(error.to_string()))?;
            manifest.persona = Some(persona);
            let text = serde_json::to_string_pretty(&manifest)
                .map_err(|error| HbotError::internal(format!("序列化 hbot.json 失败：{error}")))?;
            workspace.write_file(
                Path::new(MANIFEST_FILE),
                &(text + "\n"),
                base_hash.as_deref(),
            )?;
            Ok(())
        })
        .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

fn capabilities_of(manifest: &manifest::Manifest) -> Vec<String> {
    let capabilities = &manifest.capabilities;
    let mut out = Vec::new();
    if capabilities.ai {
        out.push("ai".to_owned());
    }
    if capabilities.kv() {
        out.push("kv".to_owned());
    }
    if capabilities.history() {
        out.push("history".to_owned());
    }
    if capabilities.sql() {
        out.push("sql".to_owned());
    }
    if capabilities.session() {
        out.push("session".to_owned());
    }
    let files = capabilities.files();
    if files.read {
        out.push("files.read".to_owned());
    }
    if files.write {
        out.push("files.write".to_owned());
    }
    if capabilities.send {
        out.push("send".to_owned());
    }
    if capabilities.notify.is_some() {
        out.push("notify".to_owned());
    }
    for spec in &capabilities.timer {
        out.push(format!("timer:{}", spec.name));
    }
    for spec in &capabilities.jobs {
        out.push(format!("job:{}", spec.name));
    }
    for route in &capabilities.webhook {
        out.push(format!("webhook:{}", route.path));
    }
    out
}

/// 读一个 bot 的运行态读模型（`bot_runtime`）。
///
/// 与 `bot_list` 一样，**不补建**任何行：`bots.json` 里声明但没启动过的 bot 仍返回
/// 一个"停着"的对象（这样启动台能先画出卡片）；只有既不在库里、也不在声明里时才
/// `-32001`。指标字段全部按"有没有 supervisor 快照"决定，不用 0 顶替未知。
pub async fn bot_runtime(state: &AppState, bot_id: BotId) -> Response {
    let store = Arc::clone(state.store());
    let row = match state
        .blocking(move || {
            let bot = store.get_bot(&bot_id).map_err(store_failed)?;
            let status = store.get_bot_status(&bot_id).map_err(store_failed)?;
            Ok((bot, status))
        })
        .await
    {
        Ok(row) => row,
        Err(error) => return failed(error),
    };

    let declared = state.project_root().and_then(|root| {
        crate::app::runtime::config::declared_bots(&root)
            .into_iter()
            .find(|entry| entry.id == bot_id)
    });
    let (name, platform) = match row.0 {
        Some(bot) => (bot.name, bot.platform),
        None => match declared {
            Some(entry) => (
                entry.name.unwrap_or_else(|| {
                    state
                        .project_root()
                        .map(|root| project_name(&root))
                        .unwrap_or_else(|| "未命名 bot".to_owned())
                }),
                entry.platform.unwrap_or_else(|| PLATFORM.to_owned()),
            ),
            None => {
                return failed(HbotError::not_found("bot", bot_id.to_string()));
            }
        },
    };

    let status = live_status(state, bot_id, row.1.as_ref().map(|row| row.status.as_str()));
    let started_at = state.bots().started_at(&bot_id);
    let snapshot = state.bots().supervisor_of(&bot_id).map(|s| s.snapshot());
    let runtime = runtime_view(
        bot_id,
        name,
        platform,
        status,
        RuntimeFacts {
            started_at,
            snapshot,
            isolate_usage: state.bots().isolate_usage(&bot_id),
            isolate_cpu_nanos: state.bots().isolate_cpu_nanos(&bot_id),
            now: state.clock().now(),
        },
    );
    match serde_json::to_value(runtime) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_runtime 序列化失败：{error}"
        ))),
    }
}

/// 运行态视图的四个时间 / 快照输入。收在一组，避免 `runtime_view` 参数越界。
struct RuntimeFacts {
    started_at: Option<Timestamp>,
    snapshot: Option<BotSnapshot>,
    isolate_usage: Option<(u64, u32)>,
    isolate_cpu_nanos: Option<u64>,
    now: Timestamp,
}

/// 把 `BotSnapshot` + 启动时间折叠成 UI 的读模型。
///
/// `snapshot` 为 `None` 表示这个 bot 没有在跑的 supervisor：所有运行指标都留 `null`
/// （而不是 0），UI 据此显示 `—`。`status` 仍以调用方传入的活跃态为准。
fn runtime_view(
    bot_id: BotId,
    name: String,
    platform: String,
    status: BotStatus,
    facts: RuntimeFacts,
) -> BotRuntimeView {
    let RuntimeFacts {
        started_at,
        snapshot,
        isolate_usage,
        isolate_cpu_nanos,
        now,
    } = facts;
    let (uptime_ms, uptime_sec) = match (snapshot.as_ref(), started_at) {
        (Some(_), Some(start)) => {
            let elapsed = now.unix_millis().saturating_sub(start.unix_millis());
            (
                Some(elapsed),
                Some(u64::try_from(elapsed / 1000).unwrap_or(u64::MAX)),
            )
        }
        _ => (None, None),
    };
    let queue_depth = snapshot
        .as_ref()
        .map(|s| u64::try_from(s.queue_depth).unwrap_or(u64::MAX));
    let startup_steps = snapshot
        .as_ref()
        .map(|s| {
            s.startup_steps
                .iter()
                .map(|step| step.as_str().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let consecutive_failures = snapshot.as_ref().map(|s| s.consecutive_failures);
    let degraded = snapshot
        .as_ref()
        .map(|s| s.degraded)
        .or_else(|| (status == BotStatus::Degraded).then_some(true));
    let restored_outbound = snapshot
        .as_ref()
        .map(|s| u64::try_from(s.restored_outbound).unwrap_or(u64::MAX));
    let outbox = snapshot.as_ref().and_then(|s| s.outbox);
    // 平均 CPU：各 isolate 线程从启动到当前（含模块求值 / onStart / 命令）
    // 累计的 CPU / 本轮运行时长。不是瞬时占用，但它是按 Bot 拆出来的真实线程
    // CPU，不是“宿主总量除以 Bot 数”的假值。
    // 不 clamp：单个 isolate 最多 100%，两个并发 isolate 可以到 200%，钳到
    // 100 会把“两个会话同时跑”的真实负载抹掉。
    let cpu_percent = match (snapshot.as_ref(), uptime_ms, isolate_cpu_nanos) {
        (Some(_), Some(ms), Some(nanos)) if ms > 0 => {
            let percent = (nanos as f64) / (ms as f64 * 1_000_000.0) * 100.0;
            Some(percent as f32)
        }
        _ => None,
    };

    BotRuntimeView {
        bot_id,
        name,
        platform,
        status,
        started_at: snapshot.as_ref().and(started_at),
        uptime_sec,
        host_pid: snapshot.as_ref().map(|_| std::process::id()),
        isolate_memory_bytes: snapshot
            .as_ref()
            .and_then(|_| isolate_usage.map(|(bytes, _)| bytes)),
        isolate_count: snapshot
            .as_ref()
            .and_then(|_| isolate_usage.map(|(_, count)| count)),
        cpu_percent,
        queue_depth,
        startup_steps,
        consecutive_failures,
        degraded,
        restored_outbound,
        outbox_sent: outbox.map(|stats| stats.sent),
        outbox_retried: outbox.map(|stats| stats.retried),
        outbox_failed: outbox.map(|stats| stats.failed),
    }
}

/// 用 `BotSummary` + 本进程 registry 折叠出一份运行态视图。
///
/// 巡检快照要逐 bot 取运行指标，但不该为每个 bot 再查一次数据库：状态已在
/// `collect_summaries` 里读过，这里只补 supervisor 的启动时刻与快照。
pub(crate) fn runtime_for_summary(
    state: &AppState,
    summary: &BotSummary,
    now: Timestamp,
) -> BotRuntimeView {
    let started_at = state.bots().started_at(&summary.bot_id);
    let snapshot = state
        .bots()
        .supervisor_of(&summary.bot_id)
        .map(|s| s.snapshot());
    runtime_view(
        summary.bot_id,
        summary.name.clone(),
        summary.platform.clone(),
        summary.status,
        RuntimeFacts {
            started_at,
            snapshot,
            isolate_usage: state.bots().isolate_usage(&summary.bot_id),
            isolate_cpu_nanos: state.bots().isolate_cpu_nanos(&summary.bot_id),
            now,
        },
    )
}

/// 列出某个 bot 已登记的会话（`bot_conversations`）。
///
/// 这是 UI 拿 `conversationId` 的正路：`bot_inject` 必须给它，而 `bot_start` 的
/// 返回是 `null`。此前 UI 只能正则匹配 `bot_start` 落的那行 info 日志。
///
/// 语义（与 `dto/mod.rs` 的形状表一致）：
///
/// * **bot 行不存在** → `-32001`，`data = {entity:"bot", id:"<bot_id>"}`。这条命令的
///   输入只有 `bot_id`，bot 行在不在就是它能判断的全部；不额外引入"项目未打开"分支
///   （那是 `bot_list` 的语义，它的输入是"当前项目"）。
/// * **bot 存在但一个会话都没有** → 成功 + **空数组**。空数组是"还没人跟它说过话"
///   这个正常状态：不是错误，也不是 `null`（`null` 会让 UI 的 `for … of` 直接炸）。
/// * **`kind` 原样透传**库里的字符串。契约里它是开放字符串（`private`/`group`/`channel`），
///   在这里发明枚举或归一化，等于平台每多一种会话形态就要先改这条命令。
/// * 顺序由存储层固定为 `(kind, external_id)`（见 `Store::list_conversations_for_bot`），
///   这里不再排序——否则两处排序规则迟早分叉。
pub async fn bot_conversations(state: &AppState, bot_id: BotId) -> Response {
    let store = Arc::clone(state.store());
    // 一次 spawn_blocking 里查两件事：bot 行 + 会话表。拆成两次 await 会落在不同的
    // 快照上（bot 刚被删、会话还在），而这里没有并发收益可言。
    let rows = state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            store
                .list_conversations_for_bot(&bot_id)
                .map_err(store_failed)
        })
        .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let summaries: Vec<ConversationSummary> = rows
        .into_iter()
        .map(|row| ConversationSummary {
            conversation_id: row.id,
            external_id: row.external_id,
            kind: row.kind,
        })
        .collect();

    match serde_json::to_value(summaries) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_conversations 序列化失败：{error}"
        ))),
    }
}

/// 列一个 bot 最近的作业行（**新的在前**），给作业面板用。
///
/// 只读：不派发、不改状态、不跑 handler。`bot` 必须存在 —— 对一个不存在的 bot
/// 返回空数组会让面板显示「这个 bot 什么都没跑过」，而真相是这个 id 写错了（`-32001`）。
pub async fn bot_jobs(state: &AppState, bot_id: BotId, limit: usize) -> Response {
    let capped = u32::try_from(limit.min(MAX_VIEW_LIMIT)).unwrap_or(u32::MAX);
    let store = Arc::clone(state.store());
    let rows = match state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            store
                .list_recent_jobs_for_bot(&bot_id, capped)
                .map_err(store_failed)
        })
        .await
    {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let views: Vec<JobView> = rows
        .into_iter()
        .map(|row| JobView {
            id: row.id,
            name: row.name,
            state: row.state,
            attempts: row.attempts,
            budget_ms: row.budget_ms,
            conversation: row.conversation,
            next_at: row.next_at,
            last_error: row.last_error,
            created_at: row.created_at,
        })
        .collect();

    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!("bot_jobs 序列化失败：{error}"))),
    }
}

/// 列一个 bot 最近的等待行（**新的在前**），等待面板用。
///
/// 与 [`bot_jobs`] 同口径：只读快照、终态行也回、bot 不存在时 `-32001`。
/// 这里**不**重发提示、也不结算超时 —— 那是 tick 的活，面板读一眼不该改任何状态。
pub async fn bot_waits(state: &AppState, bot_id: BotId, limit: usize) -> Response {
    let capped = u32::try_from(limit.min(MAX_VIEW_LIMIT)).unwrap_or(u32::MAX);
    let store = Arc::clone(state.store());
    let rows = match state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            store
                .list_recent_waits_for_bot(&bot_id, capped)
                .map_err(store_failed)
        })
        .await
    {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let views: Vec<WaitView> = rows
        .into_iter()
        .map(|row| WaitView {
            id: row.id,
            key: row.key,
            prompt: row.prompt,
            scope: row.scope,
            state: row.state,
            conversation: row.conversation,
            deadline: row.deadline,
            reminders_left: row.reminders_left,
            timeout_ms: row.timeout_ms,
            created_at: row.created_at,
        })
        .collect();

    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_waits 序列化失败：{error}"
        ))),
    }
}

/// `bots.status` 列（TEXT）→ DTO 的 [`BotStatus`]，先看本进程活跃态。
///
/// `degraded` 有对应档；`running` / `error` / `stopped` 在没有 supervisor 时一律
/// `stopped`——DTO 的 `BotStatus` 没有 `Error`（见模块文档），失败原因走
/// `bot.status` 事件的 `error` 字段与日志，不塞进状态枚举。
fn live_status(state: &AppState, bot_id: BotId, persisted: Option<&str>) -> BotStatus {
    if state.bots().is_running(&bot_id) {
        return BotStatus::Running;
    }
    if state.bots().is_reserved(&bot_id) {
        return BotStatus::Starting;
    }
    match persisted {
        Some(BOT_STATUS_DEGRADED) => BotStatus::Degraded,
        Some("stopped") | None => BotStatus::Stopped,
        Some(other) => {
            tracing::debug!(
                bot = %bot_id,
                status = other,
                "库里这份状态没有对应的活跃 supervisor，按 stopped 返回"
            );
            BotStatus::Stopped
        }
    }
}

/// `logs.level` 列（TEXT）→ DTO 的 [`LogLevel`]；未知值按 info 处理并留痕。
fn log_level(raw: &str) -> LogLevel {
    match raw {
        "trace" => LogLevel::Trace,
        "debug" => LogLevel::Debug,
        "warn" => LogLevel::Warn,
        "error" => LogLevel::Error,
        "info" => LogLevel::Info,
        other => {
            tracing::debug!(level = other, "日志行的 level 不在枚举内，按 info 返回");
            LogLevel::Info
        }
    }
}

/// 读库里的 bot 行（阻塞调用包进 `state.blocking`）。
async fn load_bot(state: &AppState, bot_id: BotId) -> Result<Option<Bot>, HbotError> {
    let store = Arc::clone(state.store());
    state
        .blocking(move || store.get_bot(&bot_id).map_err(store_failed))
        .await
}

/// 库里没有 bot 行时按 `bots.json` + 项目根补建（不落库，交给 supervisor 的 `ensure_bot_row`）。
async fn bootstrap_bot(
    state: &AppState,
    root: &Path,
    config: &BotConfig,
    bot_id: BotId,
) -> Result<Bot, HbotError> {
    let project = ensure_project(state, root).await?;
    let name = config.name.clone().unwrap_or_else(|| project_name(root));
    let platform = config
        .platform
        .clone()
        .unwrap_or_else(|| PLATFORM.to_owned());
    tracing::info!(
        bot = %bot_id,
        project = %project.id,
        platform = %platform,
        "库里还没有这个 bot：按 bots.json 补建 bots 行（M0 引导路径）"
    );
    Ok(Bot {
        id: bot_id,
        project_id: project.id,
        name,
        platform,
        // 真值在 bots.json；库里这份只是占位（token 永不入库）。
        config_json: "{}".to_owned(),
        enabled: true,
        created_at: state.clock().now().unix_millis(),
    })
}

/// 确保项目根在 `projects` 里有一行（`bots.project_id` 的外键依赖它）。
async fn ensure_project(state: &AppState, root: &Path) -> Result<Project, HbotError> {
    let path = root.to_string_lossy().into_owned();
    if let Some(project) = lookup_project(state, &path).await? {
        return Ok(project);
    }

    let project = Project {
        id: state.ids().project_id(),
        name: project_name(root),
        path: path.clone(),
        created_at: state.clock().now().unix_millis(),
    };
    let inserted = {
        let store = Arc::clone(state.store());
        let to_insert = project.clone();
        state
            .blocking(move || store.insert_project(&to_insert).map_err(store_failed))
            .await
    };
    match inserted {
        Ok(()) => {
            tracing::info!(project = %project.id, path = %path, "项目根已登记到 projects 表");
            Ok(project)
        }
        Err(error) => {
            // 并发启动两个 bot 时两边都会走到这里，后到的那次撞 UNIQUE(path)：
            // 重查一次，拿到先到者写的行；还是没有就把原错误抛出去。
            match lookup_project(state, &path).await? {
                Some(project) => Ok(project),
                None => Err(error),
            }
        }
    }
}

async fn lookup_project(state: &AppState, path: &str) -> Result<Option<Project>, HbotError> {
    let store = Arc::clone(state.store());
    let path = path.to_owned();
    state
        .blocking(move || store.get_project_by_path(&path).map_err(store_failed))
        .await
}

/// 项目根的目录名（用作 `projects.name` / `bots.name` 的缺省值）。
fn project_name(root: &Path) -> String {
    root.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .map(|name| name.to_owned())
        .unwrap_or_else(|| root.display().to_string())
}

/// 写 `bots.status`（失败映射成 `store_failed`）。
async fn persist_status(
    state: &AppState,
    bot_id: BotId,
    status: &'static str,
) -> Result<(), HbotError> {
    let now = state.clock().now().unix_millis();
    let store = Arc::clone(state.store());
    state
        .blocking(move || {
            store
                .update_bot_status(&bot_id, status, now)
                .map_err(store_failed)
        })
        .await?;
    Ok(())
}

/// 启动失败的收尾：库记 `error`、推 `BotStatus`（带原因），自己不再返回错误。
async fn report_start_failure(state: &AppState, bot_id: BotId, message: &str) {
    tracing::error!(bot = %bot_id, error = message, "bot 启动失败");
    if let Err(error) = persist_status(state, bot_id, BOT_STATUS_ERROR).await {
        tracing::warn!(bot = %bot_id, error = %error, "启动失败后写 bots.status 也失败了");
    }
    state.events().emit(Event::BotStatus {
        bot_id,
        status: BotStatus::Stopped,
        error: Some(message.to_owned()),
    });
}

#[cfg(test)]
mod tests;
