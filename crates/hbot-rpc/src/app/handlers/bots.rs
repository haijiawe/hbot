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
//!   `crates/hbot-contract/src/dto/event.rs`；`error` 字段就是给这个场景留的）。
//! * 停止：幂等，总是返回 ok，库里 `stopped`，推 `BotStatus::Stopped`。

use std::path::Path;
use std::sync::Arc;

use hbot_bot::{ConversationRef, InjectOutcome, PlatformEvent};
use hbot_core::{BotId, BotStatus, ConversationId, EventSink, HbotError, Timestamp};
use hbot_store::{BOT_STATUS_ERROR, BOT_STATUS_STOPPED, Bot, Project};
use serde_json::json;

use crate::app::AppState;
use crate::app::handlers::{done, failed, ok_data, unimplemented};
use crate::app::runtime::bots_doc;
use crate::app::runtime::config::BotConfig;
use crate::app::runtime::onebot::PLATFORM;
use crate::app::runtime::{conversation_kind_from_str, conversation_kind_str};
use crate::app::store_failed;

pub(crate) mod config;
pub(crate) mod runtime;
pub(crate) mod secret;
mod start;
mod views;

use config::{
    bot_autostart_set, bot_create, bot_delete, bot_manifest_set, bot_persona_set,
    bot_process_mode_set, bot_process_model, bot_profile_set, bot_update,
};
use runtime::{
    bot_conversations, bot_feature_default_reset, bot_feature_default_set, bot_feature_defaults,
    bot_feature_reset, bot_feature_set, bot_features, bot_history, bot_job_cancel, bot_job_retry,
    bot_jobs, bot_kv_list, bot_player_clear_sessions, bot_runtime, bot_ticket_set_status,
    bot_tickets, bot_waits, log_level, project_features,
};
use secret::{model_test, secret_set, secret_status};
use start::start_inner;
use views::{
    adapter_list, bot_list, bot_profile, bot_roleplay, bot_roleplay_backups,
    bot_roleplay_card_create, bot_roleplay_export, bot_roleplay_import, bot_roleplay_restore,
    bot_roleplay_save,
};

pub(crate) use runtime::runtime_for_summary;
pub(crate) use views::collect_summaries;

use crate::dto::{Command, Event, Response, RunLog};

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

/// `bot_kv_list` 单次最多回多少行。玩家档案 + 过期对局通常远低于这个量；
/// 上限只防止 UI 一次把整个 KV 拖进内存。
pub const MAX_BOT_KV_LIMIT: usize = 20_000;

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
        Command::BotRoleplay { bot_id } => bot_roleplay(state, bot_id).await,
        Command::BotRoleplaySave {
            bot_id,
            section,
            patch,
            base_hash,
        } => bot_roleplay_save(state, bot_id, section, patch, base_hash).await,
        Command::BotRoleplayBackups { bot_id } => bot_roleplay_backups(state, bot_id).await,
        Command::BotRoleplayRestore { bot_id, backup_id } => {
            bot_roleplay_restore(state, bot_id, backup_id).await
        }
        Command::BotRoleplayCardCreate {
            bot_id,
            draft,
            base_hash,
        } => bot_roleplay_card_create(state, bot_id, draft, base_hash).await,
        Command::BotRoleplayImport {
            bot_id,
            kind,
            path,
            base_hash,
        } => bot_roleplay_import(state, bot_id, kind, path, base_hash).await,
        Command::BotRoleplayExport {
            bot_id,
            kind,
            path,
            overwrite,
        } => bot_roleplay_export(state, bot_id, kind, path, overwrite).await,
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
        Command::BotAutostartSet {
            bot_id,
            autostart,
            base_hash,
        } => bot_autostart_set(state, bot_id, autostart, base_hash).await,
        Command::BotProfileSet {
            bot_id,
            profile,
            base_hash,
        } => bot_profile_set(state, bot_id, profile, base_hash).await,
        Command::BotSecretSet { bot_id, api_key } => secret_set(state, bot_id, api_key).await,
        Command::BotSecretStatus { bot_id } => secret_status(state, bot_id).await,
        Command::BotModelTest { bot_id } => model_test(state, bot_id).await,
        Command::BotPersonaSet {
            bot_id,
            persona,
            base_hash,
        } => bot_persona_set(state, bot_id, persona, base_hash).await,
        Command::BotManifestSet {
            bot_id,
            capabilities,
            permissions,
            base_hash,
        } => bot_manifest_set(state, bot_id, capabilities, permissions, base_hash).await,
        Command::BotChat { bot_id, messages } => {
            match crate::app::bot_chat::chat(state, bot_id, messages).await {
                Ok(reply) => ok_data(&reply),
                Err(error) => failed(error),
            }
        }
        Command::BotSessionList { bot_id } => {
            match crate::app::bot_session::command_list(state, bot_id).await {
                Ok(sessions) => ok_data(&sessions),
                Err(error) => failed(error),
            }
        }
        Command::BotSessionCreate {
            bot_id,
            title,
            greeting,
        } => match crate::app::bot_session::command_create(state, bot_id, title, greeting).await {
            Ok(session) => ok_data(&session),
            Err(error) => failed(error),
        },
        Command::BotSessionGet { bot_id, session_id } => {
            match crate::app::bot_session::command_get(state, bot_id, session_id).await {
                Ok(session) => ok_data(&session),
                Err(error) => failed(error),
            }
        }
        Command::BotSessionChat {
            bot_id,
            session_id,
            text,
        } => match crate::app::bot_session::command_chat(state, bot_id, session_id, text).await {
            Ok(reply) => ok_data(&reply),
            Err(error) => failed(error),
        },
        Command::BotSessionRegenerate { bot_id, session_id } => {
            match crate::app::bot_session::command_regenerate(state, bot_id, session_id).await {
                Ok(reply) => ok_data(&reply),
                Err(error) => failed(error),
            }
        }
        Command::BotSessionRename {
            bot_id,
            session_id,
            title,
        } => {
            match crate::app::bot_session::command_rename(state, bot_id, session_id, title).await {
                Ok(summary) => ok_data(&summary),
                Err(error) => failed(error),
            }
        }
        Command::BotSessionDelete { bot_id, session_id } => {
            match crate::app::bot_session::command_delete(state, bot_id, session_id).await {
                Ok(result) => ok_data(&result),
                Err(error) => failed(error),
            }
        }
        Command::BotProcessModel => bot_process_model(state).await,
        Command::BotProcessModeSet { mode, base_hash } => {
            bot_process_mode_set(state, mode, base_hash).await
        }
        Command::AdapterList => adapter_list(state).await,
        Command::BotConversations { bot_id } => bot_conversations(state, bot_id).await,
        Command::ProjectFeatures => project_features(state).await,
        Command::BotFeatures {
            bot_id,
            conversation_id,
        } => bot_features(state, bot_id, conversation_id).await,
        Command::BotFeatureSet {
            bot_id,
            conversation_id,
            feature_id,
            enabled,
            config,
        } => bot_feature_set(state, bot_id, conversation_id, feature_id, enabled, config).await,
        Command::BotFeatureReset {
            bot_id,
            conversation_id,
            feature_id,
        } => bot_feature_reset(state, bot_id, conversation_id, feature_id).await,
        Command::BotFeatureDefaults { bot_id } => bot_feature_defaults(state, bot_id).await,
        Command::BotFeatureDefaultSet {
            bot_id,
            feature_id,
            enabled,
            config,
        } => bot_feature_default_set(state, bot_id, feature_id, enabled, config).await,
        Command::BotFeatureDefaultReset { bot_id, feature_id } => {
            bot_feature_default_reset(state, bot_id, feature_id).await
        }
        Command::BotHistory {
            bot_id,
            conversation_id,
            limit,
        } => bot_history(state, bot_id, conversation_id, limit).await,
        Command::BotJobs { bot_id, limit } => bot_jobs(state, bot_id, limit).await,
        Command::BotJobRetry { bot_id, job_id } => bot_job_retry(state, bot_id, job_id).await,
        Command::BotJobCancel { bot_id, job_id } => bot_job_cancel(state, bot_id, job_id).await,
        Command::BotWaits { bot_id, limit } => bot_waits(state, bot_id, limit).await,
        Command::BotTickets { bot_id, limit } => bot_tickets(state, bot_id, limit).await,
        Command::BotTicketSetStatus {
            bot_id,
            ticket_id,
            status,
            expected_status,
        } => bot_ticket_set_status(state, bot_id, ticket_id, status, expected_status).await,
        Command::BotPlayerClearSessions {
            bot_id,
            sender_id,
            keys,
        } => bot_player_clear_sessions(state, bot_id, sender_id, keys).await,
        Command::BotKvList {
            bot_id,
            prefix,
            limit,
        } => bot_kv_list(state, bot_id, prefix, limit).await,
        other => unimplemented(other.kind()),
    }
}

/// 项目打开后启动 `bots.json` 顶层 `autostart` 清单里的 Bot。
///
/// 失败只写日志、不阻塞项目打开；已经在跑/正在启动的 Bot 直接跳过。
pub(crate) async fn autostart_project(state: &Arc<AppState>) {
    let Some(root) = state.project_root() else {
        return;
    };
    let ids = state
        .blocking(move || Ok::<_, HbotError>(bots_doc::autostart_bots(&bots_doc::read_doc(&root)?)))
        .await
        .unwrap_or_default();
    if ids.is_empty() {
        return;
    }
    let enabled: Vec<BotId> = {
        let store = Arc::clone(state.store());
        let ids_for_store = ids.clone();
        state
            .blocking(move || {
                let bots = store.list_bots().map_err(store_failed)?;
                Ok::<_, HbotError>(
                    bots.into_iter()
                        .filter(|bot| bot.enabled && ids_for_store.contains(&bot.id))
                        .map(|bot| bot.id)
                        .collect(),
                )
            })
            .await
            .unwrap_or_default()
    };
    for bot_id in enabled {
        if let Err(error) = start_bot(state, bot_id).await {
            tracing::warn!(%error, %bot_id, "自动启动 Bot 失败（不影响项目打开）");
        }
    }
}

/// 启动一个 bot：读配置 → 建适配器/执行器 → 起 supervisor → 登记到 registry。
///
/// 重复启动返回 -32003（conflict）。启动失败时释放占位、把失败落到库里并推事件，
/// 然后把真错误返回给调用方（绝不"看起来起来了"）。
pub async fn start(state: &Arc<AppState>, bot_id: BotId) -> Response {
    match start_bot(state, bot_id).await {
        Ok(()) => done(),
        Err(error) => failed(error),
    }
}

/// 启动一个 Bot，错误原样返回；供命令层和巡检 tick 共用，避免两条启动路径分叉。
pub(crate) async fn start_bot(state: &Arc<AppState>, bot_id: BotId) -> Result<(), HbotError> {
    // 占位先于一切异步动作：两个并发 bot_start 里只有一个能走到下面，
    // 否则两条路径都会订阅同一个适配器（第二条会撞 "只能订阅一次"）并留下半个 runtime。
    if !state.bots().reserve(bot_id) {
        return Err(HbotError::conflict(format!(
            "bot {bot_id} 已在运行或正在启动：拒绝重复启动（-32003）"
        )));
    }

    match start_inner(state, bot_id).await {
        Ok(()) => Ok(()),
        Err(error) => {
            state.bots().release(&bot_id);
            report_start_failure(state, bot_id, &error.to_string()).await;
            Err(error)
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
    let stopped_at = state.clock().now();
    state.bots().record_diagnostic(
        bot_id,
        if reason == hbot_core::StopReason::Crash {
            "crash"
        } else {
            "stopped"
        },
        match reason {
            hbot_core::StopReason::User => "用户停止了这个 Bot".to_owned(),
            hbot_core::StopReason::Shutdown => "项目 runtime 关闭，Bot 已停机".to_owned(),
            hbot_core::StopReason::Crash => {
                "读循环意外结束：Bot 已按 crash 停机，查看上一条错误定位原因".to_owned()
            }
        },
        stopped_at,
    );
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

pub(crate) async fn load_bot(state: &AppState, bot_id: BotId) -> Result<Option<Bot>, HbotError> {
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
    state.bots().record_diagnostic_error(
        bot_id,
        "start_failed",
        message.to_owned(),
        state.clock().now(),
    );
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
