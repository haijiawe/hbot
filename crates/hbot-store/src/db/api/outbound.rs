use super::super::*;

impl Store {
    /// 入队一条出站消息（初始 `pending`），不携带发送目标/回复引用。
    ///
    /// 目标未知时落库为 `target_json = '{}'`、`reply_to = NULL`。被动回复必须用
    /// [`Store::enqueue_outbound_with_target`] 带上 `reply_to`（`AGENTS.md` §4.1：被动回复
    /// 必须绑定 `reply_to`，主动消息不得冒用旧事件）。
    pub fn enqueue_outbound(&self, message: NewOutbound) -> Result<OutboundId> {
        self.enqueue_outbound_with_target(message, OutboundTarget::unknown())
    }

    /// 入队一条出站消息，并落库发送目标与被动回复引用。
    pub fn enqueue_outbound_with_target(
        &self,
        message: NewOutbound,
        target: OutboundTarget,
    ) -> Result<OutboundId> {
        let id = message.id;
        self.submit(|reply| StoreOp::EnqueueOutbound {
            message,
            target,
            reply,
        })?;
        Ok(id)
    }

    /// 标记出站消息已发送；返回是否命中一行。
    pub fn mark_outbound_sent(&self, id: &OutboundId, sent_at: i64) -> Result<bool> {
        let id = *id;
        self.submit(|reply| StoreOp::MarkOutboundSent { id, sent_at, reply })
    }

    /// 记一次发送尝试，返回累加后的 attempts；行不存在返回 `None`。
    pub fn mark_outbound_attempt(&self, id: &OutboundId) -> Result<Option<u32>> {
        let id = *id;
        self.submit(|reply| StoreOp::MarkOutboundAttempt { id, reply })
    }

    /// 把出站消息转为死信（`state='failed'`），超过重试上限时调用。
    ///
    /// `attempts` 是最终尝试次数，一起落库，便于 UI 显示“重试 3 次后放弃”。
    /// 返回 `false` = ID 不存在。行保留不删：排障需要原始 target/text。
    pub fn mark_outbound_failed(&self, id: &OutboundId, attempts: u32) -> Result<bool> {
        let id = *id;
        self.submit(|reply| StoreOp::MarkOutboundFailed {
            id,
            attempts,
            reply,
        })
    }

    /// 列出待发送的出站消息（`state='pending'`），按**产生顺序**取前 `limit` 条。
    ///
    /// 排序是 `(created_at, rowid)`：先产生时间，再插入顺序。进程重启后用它续发
    /// （`docs/02-architecture.md` §4.1 `outbound row → sender retry`），同一会话的回复
    /// 必须按产生顺序发出，所以不能按 `id`（UUID 字典序无时间含义）。
    /// 与写同序执行：本方法返回时，调用方此前 `enqueue_*` 的行一定已在结果里。
    pub fn list_pending_outbound(&self, limit: u32) -> Result<Vec<OutboundRow>> {
        self.submit(|reply| StoreOp::ListPendingOutbound { limit, reply })
    }

    /// 列出某个 bot 的待发送出站消息（`state='pending'`），按 `(created_at, rowid)` 取前
    /// `limit` 条。
    ///
    /// 与 [`Store::list_pending_outbound`] 只差 `bot_id` 过滤：`bot_start` 恢复未发消息时
    /// 只知道自己的 `BotId`，不能先取全局窗口再过滤（别的 bot 的积压会把本 bot 的行挤出去，
    /// 等于静默丢消息）。
    pub fn list_pending_outbound_for_bot(
        &self,
        bot_id: &BotId,
        limit: u32,
    ) -> Result<Vec<OutboundRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ListPendingOutboundForBot {
            bot_id,
            limit,
            reply,
        })
    }

    /// 待发送条数（指标与背压用）。条件与 [`Store::list_pending_outbound`] 完全相同。
    pub fn count_pending_outbound(&self) -> Result<u32> {
        self.submit(|reply| StoreOp::CountPendingOutbound { reply })
    }

    /// 按主键读一条出站消息；不存在返回 `Ok(None)`。
    pub fn get_outbound(&self, id: &OutboundId) -> Result<Option<OutboundRow>> {
        let id = *id;
        self.submit(|reply| StoreOp::GetOutbound { id, reply })
    }

    /// 回放（FR-27）：取某个 bot 里 `reply_to` 落在给定集合中的历史出站，按
    /// `(created_at, rowid)` 升序。
    ///
    /// **为什么按 `reply_to` 而不是时间窗口**：一条出站行只靠时间无法可靠归属到某条入站 ——
    /// 同一毫秒可能有多条入站、handler 也可能跨事件延迟回复（`ctx.sleep`）。而被动回复的
    /// `outbound.reply_to` 就是入站行的 `external_id`（见
    /// `crates/hbot-rpc/src/app/runtime/sandbox_handler/` 的 `passive_reply_id`），这是库里唯一可靠的
    /// "这条回复来自哪条消息"的外键。
    ///
    /// `reply_to` 为空时直接返回空表（`IN ()` 是 SQL 语法错）。
    pub fn list_outbound_by_reply_to(
        &self,
        bot_id: &BotId,
        reply_to: &[String],
    ) -> Result<Vec<OutboundRow>> {
        if reply_to.is_empty() {
            return Ok(Vec::new());
        }
        self.read(|connection| {
            repositories::outbound::list_by_reply_to(connection, bot_id, reply_to)
        })
    }
}
