use super::super::*;
use crate::models::{
    InspectionNotification, InspectionRecovery, NewInspectionNotification, NewInspectionRecovery,
};

impl Store {
    /// 读整个项目的巡检告警状态；只存“确认/静默”时间点，不存日志内容。
    pub fn list_inspection_alert_states(
        &self,
        project_id: &ProjectId,
    ) -> Result<Vec<(BotId, InspectionAlertState)>> {
        let project_id = *project_id;
        self.submit(|reply| StoreOp::ListInspectionAlertStates { project_id, reply })
    }

    /// 写入一个 bot 的巡检告警状态（upsert）。
    pub fn set_inspection_alert_state(
        &self,
        project_id: &ProjectId,
        bot_id: &BotId,
        state: &InspectionAlertState,
    ) -> Result<()> {
        let project_id = *project_id;
        let bot_id = *bot_id;
        let state = state.clone();
        self.submit(|reply| StoreOp::SetInspectionAlertState {
            project_id,
            bot_id,
            state,
            reply,
        })
    }

    /// 追加一条自动恢复尝试；写入失败由调用方处理，不冒充成功。
    pub fn insert_inspection_recovery(&self, recovery: &NewInspectionRecovery) -> Result<()> {
        let recovery = recovery.clone();
        self.submit(|reply| StoreOp::InsertInspectionRecovery { recovery, reply })
    }

    /// 读最近的自动恢复记录（新的在前）。
    pub fn list_inspection_recoveries(
        &self,
        project_id: &ProjectId,
        limit: u32,
    ) -> Result<Vec<InspectionRecovery>> {
        let project_id = *project_id;
        self.submit(|reply| StoreOp::ListInspectionRecoveries {
            project_id,
            limit,
            reply,
        })
    }

    /// 追加一条通知投递记录；写入失败由调用方处理。
    pub fn insert_inspection_notification(
        &self,
        notification: &NewInspectionNotification,
    ) -> Result<()> {
        let notification = notification.clone();
        self.submit(|reply| StoreOp::InsertInspectionNotification {
            notification,
            reply,
        })
    }

    /// 读最近的通知投递记录（新的在前）。
    pub fn list_inspection_notifications(
        &self,
        project_id: &ProjectId,
        limit: u32,
    ) -> Result<Vec<InspectionNotification>> {
        let project_id = *project_id;
        self.submit(|reply| StoreOp::ListInspectionNotifications {
            project_id,
            limit,
            reply,
        })
    }
}
