use super::super::*;

impl Store {
    /// 注册一条会话等待（`ctx.session.prompt` 的落库动作）。
    ///
    /// 同一个 `(bot_id, conversation_id)` 已有 `pending` 行时返回
    /// [`StoreError::WaitPending`]（带挡路那条的键）—— 判据是 `0007` 的部分唯一索引，
    /// 不是这里先查一遍（先查后插在并发下两次都会查到「没有」）。
    pub fn register_wait(&self, bot_id: &BotId, wait: &NewWait) -> Result<WaitId> {
        let bot_id = *bot_id;
        let wait = wait.clone();
        self.submit(|reply| StoreOp::RegisterWait {
            bot_id,
            wait,
            reply,
        })
    }

    /// 一条消息唤醒唯一那个等待：挑 + 改 `fulfilled` + 返回，一条 SQL。
    ///
    /// `Ok(None)` = 这条消息不回答任何等待（正常路径）。已过期的等待不会被唤醒
    /// （`deadline > now` 条件在 SQL 里）。
    pub fn claim_wait(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
        sender_id: &str,
        message_id: &str,
        now: i64,
    ) -> Result<Option<WaitRow>> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        let sender_id = sender_id.to_owned();
        let message_id = message_id.to_owned();
        self.submit(|reply| StoreOp::ClaimWait {
            bot_id,
            conversation_id,
            sender_id,
            message_id,
            now,
            reply,
        })
    }

    /// 超时结算：把 `deadline <= now` 的 `pending` 行改成 `expired` 并返回它们。
    pub fn expire_due_waits(&self, bot_id: &BotId, now: i64, limit: u32) -> Result<Vec<WaitRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ExpireDueWaits {
            bot_id,
            now,
            limit,
            reply,
        })
    }

    /// 把到点但还有重发额度的等待推后一轮，返回推后之后的那些行。
    pub fn promote_wait_reminders(
        &self,
        bot_id: &BotId,
        now: i64,
        limit: u32,
    ) -> Result<Vec<WaitRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::PromoteWaitReminders {
            bot_id,
            now,
            limit,
            reply,
        })
    }

    /// 读这个会话当前未结的那条等待；没有返回 `Ok(None)`。
    pub fn current_wait(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
    ) -> Result<Option<WaitRow>> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        self.submit(|reply| StoreOp::CurrentWait {
            bot_id,
            conversation_id,
            reply,
        })
    }

    /// 取消这个会话未结的那条等待；返回是否命中一行（终态时 `false`，不报错）。
    pub fn cancel_wait(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
        now: i64,
    ) -> Result<bool> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        self.submit(|reply| StoreOp::CancelWait {
            bot_id,
            conversation_id,
            now,
            reply,
        })
    }

    /// 数一个 bot 的未结等待（`ctx.session.prompt` 的容量闸判据）。
    pub fn count_active_waits_for_bot(&self, bot_id: &BotId) -> Result<u32> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::CountPendingWaitsForBot { bot_id, reply })
    }

    /// `bot_stop`：取消这个 bot 的全部未结等待，返回取消了几条。
    pub fn cancel_waits_for_bot(&self, bot_id: &BotId, now: i64) -> Result<u32> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::CancelWaitsForBot { bot_id, now, reply })
    }

    /// 列一个 bot 最近的等待行，**新的在前**，最多 `limit` 条（等待面板用）。
    ///
    /// 带状态一起回：终态行也是证据（「刚才那条已超时」），要不要过滤由调用方定。
    pub fn list_recent_waits_for_bot(&self, bot_id: &BotId, limit: u32) -> Result<Vec<WaitRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ListRecentWaitsForBot {
            bot_id,
            limit,
            reply,
        })
    }
}
