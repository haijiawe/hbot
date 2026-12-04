//! `inspection_snapshot`：巡检聚合；`inspection_alert_set`：确认/静默持久化；
//! `inspection_settings_get/set`：阈值、通知与自动恢复配置。
//!
//! 数据源只有五样：`collect_summaries`（bot 列表 + 活跃状态）、本进程 registry 的
//! `BotSnapshot`（运行指标）、`Store::list_logs`（每个 bot 最近 200 行）、
//! `Store::list_inspection_alert_states`（本项目已保存的确认/静默时间点）、
//! `Store::list_inspection_recoveries`（真实自动恢复尝试）。快照本身不派发恢复；
//! 常驻 tick 由 `project_open` 启动，见本文件 `InspectionLoop`。

use std::collections::HashMap;
use std::sync::Arc;

use hbot_core::{BotId, HbotError, ProjectId, Timestamp};
use hbot_store::{InspectionAlertState, Store};

use crate::app::handlers::bots::{collect_summaries, runtime_for_summary};
use crate::app::inspection::{
    InspectionSettingsPatch, notification_views, read_settings, recovery_views, write_settings,
};
use crate::app::{AppState, store_failed};
use crate::dto::{
    Command, InspectionAlertAction, InspectionAlertPhase, InspectionBotView, InspectionSnapshot,
    Response,
};

/// 每个 Bot 参与统计的最近日志条数。与 `LOG_TAIL_LIMIT` 无关：巡检只看最近一屏。
const INSPECTION_LOG_WINDOW: u32 = 200;

/// 快照里展示的最近恢复记录条数。
const RECOVERY_HISTORY_LIMIT: u32 = 50;

/// 快照里展示的最近通知投递记录条数。
const NOTIFICATION_HISTORY_LIMIT: u32 = 50;

/// 静默分钟数的上限：一天。超过一天不该用“静默”表达，应该直接修根因。
const MAX_SILENCE_MINUTES: u32 = 1_440;

/// 分派巡检命令。
pub async fn handle(state: &AppState, command: Command) -> Response {
    match command {
        Command::InspectionSnapshot => inspection_snapshot(state).await,
        Command::InspectionAlertSet {
            bot_id,
            action,
            silence_minutes,
        } => inspection_alert_set(state, bot_id, action, silence_minutes).await,
        Command::InspectionSettingsGet => inspection_settings_get(state).await,
        Command::InspectionSettingsSet { patch, base_hash } => {
            inspection_settings_set(state, patch, base_hash).await
        }
        other => crate::app::handlers::failed(HbotError::internal(format!(
            "inspection 命令层收到不认识的命令：{other:?}"
        ))),
    }
}

async fn inspection_settings_get(state: &AppState) -> Response {
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return crate::app::handlers::failed(error),
    };
    match state.blocking(move || read_settings(&workspace)).await {
        Ok(settings) => match serde_json::to_value(settings) {
            Ok(value) => Response::with_data(value),
            Err(error) => crate::app::handlers::failed(HbotError::internal(format!(
                "inspection_settings_get 序列化失败：{error}"
            ))),
        },
        Err(error) => crate::app::handlers::failed(error),
    }
}

async fn inspection_settings_set(
    state: &AppState,
    patch: InspectionSettingsPatch,
    base_hash: Option<String>,
) -> Response {
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return crate::app::handlers::failed(error),
    };
    match state
        .blocking(move || write_settings(&workspace, &patch, base_hash.as_deref()))
        .await
    {
        Ok(settings) => match serde_json::to_value(settings) {
            Ok(value) => Response::with_data(value),
            Err(error) => crate::app::handlers::failed(HbotError::internal(format!(
                "inspection_settings_set 序列化失败：{error}"
            ))),
        },
        Err(error) => crate::app::handlers::failed(error),
    }
}

async fn inspection_snapshot(state: &AppState) -> Response {
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return crate::app::handlers::failed(error),
    };

    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return crate::app::handlers::failed(error),
    };
    let settings = match state.blocking(move || read_settings(&workspace)).await {
        Ok(settings) => settings,
        Err(error) => return crate::app::handlers::failed(error),
    };

    let store = Arc::clone(state.store());
    let project_id = match project_id_for_state(state).await {
        Ok(project_id) => project_id,
        Err(error) => return crate::app::handlers::failed(error),
    };

    let bot_ids: Vec<BotId> = summaries.iter().map(|summary| summary.bot_id).collect();
    let (log_stats, alert_states, recoveries, notifications) = match state
        .blocking(move || {
            let mut stats = HashMap::new();
            for bot_id in bot_ids {
                let rows = store
                    .list_logs(Some(&bot_id), INSPECTION_LOG_WINDOW)
                    .map_err(store_failed)?;
                let mut errors = 0_u64;
                let mut warnings = 0_u64;
                let mut total = 0_u64;
                let mut last_at: Option<i64> = None;
                let mut last_error_at: Option<i64> = None;
                for row in rows {
                    total += 1;
                    match row.level.as_str() {
                        "error" => {
                            errors += 1;
                            last_error_at = Some(last_error_at.map_or(row.at, |at| at.max(row.at)));
                        }
                        "warn" => warnings += 1,
                        _ => {}
                    }
                    last_at = Some(last_at.map_or(row.at, |at| at.max(row.at)));
                }
                stats.insert(bot_id, (errors, warnings, total, last_at, last_error_at));
            }
            let states = match project_id {
                Some(project_id) => store
                    .list_inspection_alert_states(&project_id)
                    .map_err(store_failed)?,
                None => Vec::new(),
            };
            let states: HashMap<BotId, InspectionAlertState> = states.into_iter().collect();
            let recoveries = match project_id {
                Some(project_id) => store
                    .list_inspection_recoveries(&project_id, RECOVERY_HISTORY_LIMIT)
                    .map_err(store_failed)?,
                None => Vec::new(),
            };
            let notifications = match project_id {
                Some(project_id) => store
                    .list_inspection_notifications(&project_id, NOTIFICATION_HISTORY_LIMIT)
                    .map_err(store_failed)?,
                None => Vec::new(),
            };
            Ok((stats, states, recoveries, notifications))
        })
        .await
    {
        Ok(result) => result,
        Err(error) => return crate::app::handlers::failed(error),
    };

    let now = state.clock().now();
    let now_ms = now.unix_millis();
    let names: HashMap<BotId, String> = summaries
        .iter()
        .map(|summary| (summary.bot_id, summary.name.clone()))
        .collect();
    let recovery_history = recovery_views(&recoveries, &names);
    let notification_history = notification_views(&notifications, &names);
    let mut latest_recovery: HashMap<BotId, &crate::dto::InspectionRecoveryView> = HashMap::new();
    for recovery in &recovery_history {
        latest_recovery.entry(recovery.bot_id).or_insert(recovery);
    }

    let mut bots = Vec::with_capacity(summaries.len());
    let mut running = 0_u64;
    let mut degraded = 0_u64;
    let mut failing = 0_u64;

    for summary in &summaries {
        let runtime = runtime_for_summary(state, summary, now);
        let (recent_errors, recent_warnings, recent_logs, last_log_at, last_error_at) = log_stats
            .get(&summary.bot_id)
            .copied()
            .unwrap_or((0, 0, 0, None, None));
        let is_degraded = runtime.degraded.unwrap_or(false);
        let is_failing = runtime.consecutive_failures.unwrap_or(0) > 0 || recent_errors > 0;
        let is_running = runtime.status == hbot_core::BotStatus::Running;
        if is_running {
            running += 1;
        }
        if is_degraded {
            degraded += 1;
        }
        if is_failing {
            failing += 1;
        }

        let saved = alert_states.get(&summary.bot_id);
        let phase = alert_phase(is_failing, last_error_at, saved, now_ms);
        let acknowledged_at = saved.and_then(|state| state.acked_at);
        let silenced_until = saved.and_then(|state| state.silenced_until);

        let last_activity_age_sec = last_log_at.map(|at| {
            u64::try_from(now_ms.saturating_sub(at).max(0))
                .unwrap_or(u64::MAX)
                .saturating_div(1_000)
        });
        let stale = settings
            .max_last_activity_age_sec
            .is_some_and(|max_age| last_activity_age_sec.is_some_and(|age| age > max_age));
        let latest = latest_recovery.get(&summary.bot_id).copied();
        // 运行中的 Bot 已经把上一次事件结束掉；恢复次数不沿用旧事件。
        let recovery_attempts = if is_running {
            0
        } else {
            latest.map_or(0, |recovery| recovery.attempt)
        };
        let recovery_exhausted = !is_running
            && latest.is_some_and(|recovery| {
                recovery.outcome == "failed"
                    && recovery.attempt >= settings.auto_recovery.max_attempts
            });
        let memo = crate::app::inspection::RecoveryMemo {
            attempts: recovery_attempts,
            last_attempt_at: latest.map(|recovery| recovery.attempted_at.unix_millis()),
        };
        let next_at = if is_running {
            None
        } else {
            crate::app::inspection::next_recovery_at(&settings, &summary.bot_id, &memo)
        };

        bots.push(InspectionBotView {
            bot_id: summary.bot_id,
            name: summary.name.clone(),
            platform: summary.platform.clone(),
            status: runtime.status,
            uptime_sec: runtime.uptime_sec,
            queue_depth: runtime.queue_depth,
            consecutive_failures: runtime.consecutive_failures,
            degraded: runtime.degraded,
            restored_outbound: runtime.restored_outbound,
            recent_errors,
            recent_warnings,
            recent_logs,
            last_log_at: last_log_at.map(Timestamp::from_unix_millis),
            last_error_at: last_error_at.map(Timestamp::from_unix_millis),
            alert_phase: phase,
            acknowledged_at: acknowledged_at.map(Timestamp::from_unix_millis),
            silenced_until: silenced_until.map(Timestamp::from_unix_millis),
            error_threshold_hit: recent_errors >= u64::from(settings.error_threshold),
            warning_threshold_hit: recent_warnings >= u64::from(settings.warning_threshold),
            last_activity_age_sec,
            stale,
            recovery_attempts,
            recovery_exhausted,
            last_recovery_at: latest.map(|recovery| recovery.attempted_at),
            next_recovery_at: next_at,
        });
    }

    let snapshot = InspectionSnapshot {
        generated_at: now,
        window: INSPECTION_LOG_WINDOW,
        bots,
        running,
        degraded,
        failing,
        settings,
        recoveries: recovery_history,
        notifications: notification_history,
    };

    match serde_json::to_value(snapshot) {
        Ok(value) => Response::with_data(value),
        Err(error) => crate::app::handlers::failed(HbotError::internal(format!(
            "inspection_snapshot 序列化失败：{error}"
        ))),
    }
}

async fn inspection_alert_set(
    state: &AppState,
    bot_id: BotId,
    action: InspectionAlertAction,
    silence_minutes: Option<u32>,
) -> Response {
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return crate::app::handlers::failed(error),
    };
    if !summaries.iter().any(|summary| summary.bot_id == bot_id) {
        return crate::app::handlers::failed(HbotError::not_found(
            "当前项目里的 bot",
            bot_id.to_string(),
        ));
    }
    let project_id = match project_id_for_state(state).await {
        Ok(Some(project_id)) => project_id,
        Ok(None) => {
            return crate::app::handlers::failed(HbotError::invalid(
                "当前项目还没有登记行：先启动一次 Bot，再处置告警",
            ));
        }
        Err(error) => return crate::app::handlers::failed(error),
    };

    let now = state.clock().now().unix_millis();
    let store = Arc::clone(state.store());
    let current = match state
        .blocking(move || {
            store
                .list_inspection_alert_states(&project_id)
                .map_err(store_failed)
        })
        .await
    {
        Ok(states) => states
            .into_iter()
            .find(|(id, _)| *id == bot_id)
            .map(|(_, state)| state)
            .unwrap_or(InspectionAlertState {
                acked_at: None,
                silenced_until: None,
                updated_at: now,
            }),
        Err(error) => return crate::app::handlers::failed(error),
    };

    let state_row = match action {
        InspectionAlertAction::Ack => InspectionAlertState {
            acked_at: Some(now),
            silenced_until: None,
            updated_at: now,
        },
        InspectionAlertAction::Silence => {
            let minutes = match silence_minutes {
                Some(minutes) if (1..=MAX_SILENCE_MINUTES).contains(&minutes) => minutes,
                Some(minutes) => {
                    return crate::app::handlers::failed(HbotError::invalid(format!(
                        "silenceMinutes={minutes} 超出范围（1–{MAX_SILENCE_MINUTES}）"
                    )));
                }
                None => {
                    return crate::app::handlers::failed(HbotError::invalid(
                        "action=silence 时必须给 silenceMinutes（1–1440）",
                    ));
                }
            };
            let until = now.saturating_add(i64::from(minutes) * 60_000);
            InspectionAlertState {
                acked_at: current.acked_at,
                silenced_until: Some(until),
                updated_at: now,
            }
        }
        InspectionAlertAction::Clear => InspectionAlertState {
            acked_at: None,
            silenced_until: None,
            updated_at: now,
        },
    };

    let store = Arc::clone(state.store());
    match state
        .blocking(move || {
            store
                .set_inspection_alert_state(&project_id, &bot_id, &state_row)
                .map_err(store_failed)
        })
        .await
    {
        Ok(()) => crate::app::handlers::done(),
        Err(error) => crate::app::handlers::failed(error),
    }
}

/// 计算当前告警阶段：没有告警就是 `Clear`；有告警才看确认/静默，且新的 error 会让
/// 旧的确认自动过期（不能一次确认永久静音）。
fn alert_phase(
    failing: bool,
    last_error_at: Option<i64>,
    saved: Option<&InspectionAlertState>,
    now: i64,
) -> InspectionAlertPhase {
    if !failing {
        return InspectionAlertPhase::Clear;
    }
    let Some(saved) = saved else {
        return InspectionAlertPhase::Open;
    };
    // 静默是“此刻之后别再吵”：静默之后又出现新 error 就重新打开；
    // 静默期间没有新 error 时优先显示 Silenced。
    let error_after_state = last_error_at.is_some_and(|last_error| last_error > saved.updated_at);
    if saved.silenced_until.is_some_and(|until| until > now) && !error_after_state {
        return InspectionAlertPhase::Silenced;
    }
    let error_after_ack = match (last_error_at, saved.acked_at) {
        (Some(last_error), Some(acked_at)) => last_error > acked_at,
        _ => false,
    };
    if error_after_ack {
        return InspectionAlertPhase::Open;
    }
    if saved.acked_at.is_some() {
        return InspectionAlertPhase::Acknowledged;
    }
    InspectionAlertPhase::Open
}

/// 当前项目的登记行；从没 `bot_start` 过时返回 `Ok(None)`，不是错误。
pub(crate) async fn project_id_for_state(state: &AppState) -> Result<Option<ProjectId>, HbotError> {
    let Some(root) = state.project_root() else {
        return Ok(None);
    };
    let path = root.to_string_lossy().into_owned();
    let store: Arc<Store> = Arc::clone(state.store());
    let project = state
        .blocking(move || store.get_project_by_path(&path).map_err(store_failed))
        .await?;
    Ok(project.map(|project| project.id))
}
