use super::super::*;

impl Store {
    /// 追加一条运行日志（`logs`）。
    pub fn append_log(&self, entry: NewLog) -> Result<()> {
        self.submit(|reply| StoreOp::AppendLog { entry, reply })
    }

    /// 追加一条 Agent 日志（`bot_id = NULL`、`source = 'agent'`）。
    pub fn append_agent_log(&self, entry: NewAgentLog) -> Result<()> {
        self.submit(|reply| StoreOp::AppendAgentLog { entry, reply })
    }

    /// 读最近的日志，最新在前；`bot_id = None` 表示跨 bot 汇总。
    ///
    /// 按 `logs.id`（AUTOINCREMENT，写入序）降序取前 `limit` 条——不按 `at` 排序，避免调用方
    /// 时钟回拨或同一毫秒多条时顺序不稳定。
    pub fn list_logs(&self, bot_id: Option<&BotId>, limit: u32) -> Result<Vec<LogRow>> {
        let bot_id = bot_id.copied();
        self.submit(|reply| StoreOp::ListLogs {
            bot_id,
            limit,
            reply,
        })
    }
}
