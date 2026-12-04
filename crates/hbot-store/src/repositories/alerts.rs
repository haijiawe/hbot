//! `inspection_alert_states`：巡检告警的确认与静默状态。
//!
//! 状态按 `(project_id, bot_id)` 存一份；告警是否成立仍由 `hbot-rpc` 用最近日志与
//! 运行快照现算，本表不存“告警内容”。

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::ids::{BotId, ProjectId};
use crate::models::{
    InspectionAlertState, InspectionNotification, InspectionRecovery, NewInspectionNotification,
    NewInspectionRecovery,
};

pub(crate) fn upsert(
    conn: &Connection,
    project_id: &ProjectId,
    bot_id: &BotId,
    state: &InspectionAlertState,
) -> Result<()> {
    conn.execute(
        "INSERT INTO inspection_alert_states
             (project_id, bot_id, acked_at, silenced_until, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(project_id, bot_id) DO UPDATE SET
             acked_at = excluded.acked_at,
             silenced_until = excluded.silenced_until,
             updated_at = excluded.updated_at",
        params![
            project_id.to_string(),
            bot_id.to_string(),
            state.acked_at,
            state.silenced_until,
            state.updated_at
        ],
    )?;
    Ok(())
}

/// 读整个项目的告警状态，供快照一次取完。
pub(crate) fn list_for_project(
    conn: &Connection,
    project_id: &ProjectId,
) -> Result<Vec<(BotId, InspectionAlertState)>> {
    let mut statement = conn.prepare(
        "SELECT bot_id, acked_at, silenced_until, updated_at
           FROM inspection_alert_states
          WHERE project_id = ?1",
    )?;
    let rows = statement.query_map(params![project_id.to_string()], |row| {
        let bot_id: String = row.get(0)?;
        Ok((
            bot_id,
            InspectionAlertState {
                acked_at: row.get(1)?,
                silenced_until: row.get(2)?,
                updated_at: row.get(3)?,
            },
        ))
    })?;
    let mut states = Vec::new();
    for row in rows {
        let (bot_id, state) = row?;
        let bot_id = bot_id
            .parse()
            .map_err(|_| crate::error::StoreError::Invalid {
                field: "inspection_alert_states.bot_id",
                value: bot_id.clone(),
                allowed: &["UUID"],
            })?;
        states.push((bot_id, state));
    }
    Ok(states)
}

/// 追加一条恢复尝试；`(id)` 冲突按调用方错误处理，不静默覆盖。
pub(crate) fn insert_recovery(conn: &Connection, recovery: &NewInspectionRecovery) -> Result<()> {
    conn.execute(
        "INSERT INTO inspection_recoveries
             (id, project_id, bot_id, attempted_at, attempt, outcome, error, notified)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            recovery.id,
            recovery.project_id.to_string(),
            recovery.bot_id.to_string(),
            recovery.attempted_at,
            recovery.attempt,
            recovery.outcome,
            recovery.error,
            recovery.notified as i64
        ],
    )?;
    Ok(())
}

/// 追加一条通知投递记录；`(id)` 冲突按调用方错误处理。
pub(crate) fn insert_notification(
    conn: &Connection,
    notification: &NewInspectionNotification,
) -> Result<()> {
    conn.execute(
        "INSERT INTO inspection_notifications
             (id, project_id, bot_id, recovery_id, attempted_at, attempt, outcome, channel, state, error)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            notification.id,
            notification.project_id.to_string(),
            notification.bot_id.to_string(),
            notification.recovery_id,
            notification.attempted_at,
            notification.attempt,
            notification.outcome,
            notification.channel,
            notification.state,
            notification.error,
        ],
    )?;
    Ok(())
}

/// 读项目最近的通知投递记录；新的在前。`limit` 由 SQL 夹在 1..=500。
pub(crate) fn list_notifications(
    conn: &Connection,
    project_id: &ProjectId,
    limit: u32,
) -> Result<Vec<InspectionNotification>> {
    let limit = i64::from(limit.clamp(1, 500));
    let mut statement = conn.prepare(
        "SELECT id, bot_id, recovery_id, attempted_at, attempt, outcome, channel, state, error
           FROM inspection_notifications
          WHERE project_id = ?1
          ORDER BY attempted_at DESC
          LIMIT ?2",
    )?;
    let rows = statement.query_map(params![project_id.to_string(), limit], |row| {
        let bot_id: String = row.get(1)?;
        Ok((
            row.get::<_, String>(0)?,
            bot_id,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, u32>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
            row.get::<_, String>(7)?,
            row.get::<_, Option<String>>(8)?,
        ))
    })?;
    let mut notifications = Vec::new();
    for row in rows {
        let (id, bot_id, recovery_id, attempted_at, attempt, outcome, channel, state, error) = row?;
        let bot_id = bot_id
            .parse()
            .map_err(|_| crate::error::StoreError::Invalid {
                field: "inspection_notifications.bot_id",
                value: bot_id.clone(),
                allowed: &["UUID"],
            })?;
        notifications.push(InspectionNotification {
            id,
            project_id: *project_id,
            bot_id,
            recovery_id,
            attempted_at,
            attempt,
            outcome,
            channel,
            state,
            error,
        });
    }
    Ok(notifications)
}

/// 读项目最近的恢复尝试；新的在前。`limit` 由 SQL 夹在 1..=500。
pub(crate) fn list_recoveries(
    conn: &Connection,
    project_id: &ProjectId,
    limit: u32,
) -> Result<Vec<InspectionRecovery>> {
    let limit = i64::from(limit.clamp(1, 500));
    let mut statement = conn.prepare(
        "SELECT id, bot_id, attempted_at, attempt, outcome, error, notified
           FROM inspection_recoveries
          WHERE project_id = ?1
          ORDER BY attempted_at DESC
          LIMIT ?2",
    )?;
    let rows = statement.query_map(params![project_id.to_string(), limit], |row| {
        let bot_id: String = row.get(1)?;
        Ok((
            row.get::<_, String>(0)?,
            bot_id,
            row.get::<_, i64>(2)?,
            row.get::<_, u32>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, i64>(6)? > 0,
        ))
    })?;
    let mut recoveries = Vec::new();
    for row in rows {
        let (id, bot_id, attempted_at, attempt, outcome, error, notified) = row?;
        let bot_id = bot_id
            .parse()
            .map_err(|_| crate::error::StoreError::Invalid {
                field: "inspection_recoveries.bot_id",
                value: bot_id.clone(),
                allowed: &["UUID"],
            })?;
        recoveries.push(InspectionRecovery {
            id,
            project_id: *project_id,
            bot_id,
            attempted_at,
            attempt,
            outcome,
            error,
            notified,
        });
    }
    Ok(recoveries)
}
