//! bot 运行态与会话/作业/等待视图，以及实时状态合成。
//!
//! 从 `bots.rs` 拆出；只读 `AppState` + store，不写任何状态。

use std::sync::Arc;

use hbot_bot::BotSnapshot;
use hbot_code::manifest;
use hbot_core::{BotId, BotStatus, HbotError, Timestamp};
use hbot_store::BOT_STATUS_DEGRADED;

use crate::app::AppState;
use crate::app::handlers::failed;
use crate::app::runtime::onebot::PLATFORM;
use crate::app::store_failed;
use crate::dto::{
    BotRuntimeView, BotSummary, ConversationSummary, JobView, LogLevel, Response, TicketView,
    WaitView,
};

use super::{MAX_VIEW_LIMIT, project_name};

pub(super) fn capabilities_of(manifest: &manifest::Manifest) -> Vec<String> {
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
            diagnostics: state.bots().diagnostics(&bot_id),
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
pub(super) struct RuntimeFacts {
    pub(super) started_at: Option<Timestamp>,
    pub(super) snapshot: Option<BotSnapshot>,
    pub(super) isolate_usage: Option<(u64, u32)>,
    pub(super) isolate_cpu_nanos: Option<u64>,
    pub(super) diagnostics: crate::app::bots::BotDiagnostics,
    pub(super) now: Timestamp,
}

/// 把 `BotSnapshot` + 启动时间折叠成 UI 的读模型。
///
/// `snapshot` 为 `None` 表示这个 bot 没有在跑的 supervisor：所有运行指标都留 `null`
/// （而不是 0），UI 据此显示 `—`。`status` 仍以调用方传入的活跃态为准。
pub(super) fn runtime_view(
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
        diagnostics,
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
        last_error: diagnostics.last_error,
        last_error_at: diagnostics.last_error_at,
        recent_events: diagnostics.events,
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
            diagnostics: state.bots().diagnostics(&summary.bot_id),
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

/// `bot_kv` 里 `ticket:` 前缀的一条 JSON；只用于把模板的数据转成 [`TicketView`]。
///
/// 解析失败的行直接跳过：面板不该因为一条旧格式数据整块变红；跳过也不改库。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct TicketRecord {
    id: String,
    conversation_id: Option<String>,
    sender_id: Option<String>,
    text: String,
    reason: String,
    status: String,
    created_at: Option<i64>,
}

/// 列一个 bot 的人工工单（`bot_kv` 的 `ticket:` 前缀，**新的在前**）。
///
/// 只读快照：不关闭工单、不改人工状态。工单不是核心表，模板换实现后这里仍
/// 按前缀读；因此 `limit` 截断、坏 JSON 跳过，剩余不足 `limit` 不视为错误。
pub async fn bot_tickets(state: &AppState, bot_id: BotId, limit: usize) -> Response {
    let limit = limit.min(MAX_VIEW_LIMIT);
    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let views = match state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            let keys = store
                .list_kv(&bot_id, Some("ticket:"), u32::MAX, now)
                .map_err(store_failed)?;
            let mut out = Vec::new();
            for key in keys {
                let Some(text) = store.get_kv(&bot_id, &key, now).map_err(store_failed)? else {
                    continue;
                };
                let Ok(record) = serde_json::from_str::<TicketRecord>(&text) else {
                    continue;
                };
                if record.id.trim().is_empty() {
                    continue;
                }
                out.push(TicketView {
                    id: record.id,
                    conversation_id: record.conversation_id,
                    sender_id: record.sender_id,
                    text: record.text,
                    reason: record.reason,
                    status: record.status,
                    created_at: record.created_at,
                });
            }
            out.sort_by_key(|ticket| std::cmp::Reverse(ticket.created_at));
            // `list_kv` 的 limit 是按 key 截断，不能保证留下最新工单；所以先读全量
            // 再按 createdAt 排序，最后才按面板上限截断。
            out.truncate(limit);
            Ok(out)
        })
        .await
    {
        Ok(views) => views,
        Err(error) => return failed(error),
    };

    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_tickets 序列化失败：{error}"
        ))),
    }
}

/// `bots.status` 列（TEXT）→ DTO 的 [`BotStatus`]，先看本进程活跃态。
///
/// `degraded` 有对应档；`running` / `error` / `stopped` 在没有 supervisor 时一律
/// `stopped`——DTO 的 `BotStatus` 没有 `Error`（见模块文档），失败原因走
/// `bot.status` 事件的 `error` 字段与日志，不塞进状态枚举。
pub(super) fn live_status(state: &AppState, bot_id: BotId, persisted: Option<&str>) -> BotStatus {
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
pub(super) fn log_level(raw: &str) -> LogLevel {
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
