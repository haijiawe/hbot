//! `inspection_alert_states`：巡检告警的确认与静默状态。
//!
//! 状态按 `(project_id, bot_id)` 存一份；告警是否成立仍由 `hbot-rpc` 用最近日志与
//! 运行快照现算，本表不存“告警内容”。

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::ids::{BotId, ProjectId};
use crate::models::InspectionAlertState;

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
