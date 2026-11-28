use super::super::*;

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
}
