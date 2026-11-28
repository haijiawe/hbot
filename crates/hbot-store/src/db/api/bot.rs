use super::super::*;

impl Store {
    /// 插入 bot（`bots`）。
    pub fn insert_bot(&self, bot: &Bot) -> Result<()> {
        let bot = bot.clone();
        self.submit(|reply| StoreOp::InsertBot { bot, reply })
    }

    /// 读一个 bot；不存在返回 `Ok(None)`。走只读连接池。
    pub fn get_bot(&self, id: &BotId) -> Result<Option<Bot>> {
        self.read(|conn| repositories::bot::get(conn, id))
    }

    /// 列出全部 bot。走只读连接池。
    pub fn list_bots(&self) -> Result<Vec<Bot>> {
        self.read(repositories::bot::list)
    }

    /// 更新 bot 运行状态，返回是否命中一行。
    ///
    /// `status` 必须是 [`BOT_STATUSES`] 之一（`stopped`/`running`/`degraded`/`error`）；
    /// 其它值返回 [`StoreError::Invalid`]，**不**静默落库（否则 UI 会拿到一个没有语义的
    /// 状态字符串）。
    pub fn update_bot_status(&self, id: &BotId, status: &str, updated_at: i64) -> Result<bool> {
        if !is_valid_bot_status(status) {
            return Err(StoreError::Invalid {
                field: "bots.status",
                value: status.to_owned(),
                allowed: BOT_STATUSES,
            });
        }
        let id = *id;
        let status = status.to_owned();
        self.submit(|reply| StoreOp::UpdateBotStatus {
            id,
            status,
            updated_at,
            reply,
        })
    }

    /// 删除一个 bot 行（子表级联）；返回是否命中一行。
    pub fn delete_bot(&self, id: &BotId) -> Result<bool> {
        let id = *id;
        self.submit(|reply| StoreOp::DeleteBot { id, reply })
    }

    /// 读 bot 的运行状态（`status` + `updated_at`）；不存在返回 `Ok(None)`。
    pub fn get_bot_status(&self, id: &BotId) -> Result<Option<BotStatusRow>> {
        let id = *id;
        self.submit(|reply| StoreOp::GetBotStatus { id, reply })
    }
}
