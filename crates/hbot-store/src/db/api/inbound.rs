use super::super::*;

impl Store {
    /// 幂等插入入站消息：`(bot_id, external_id)` 已存在时返回 `None`。
    ///
    /// 返回 `None` 表示“这条外部消息已经落库过”，调用方应直接丢弃，不再入队。
    ///
    /// **落地顺序硬约束**：`bots` 行与 `conversations` 行必须先存在，否则本方法返回
    /// `FOREIGN KEY constraint failed`（`foreign_keys=ON` 且不外键降级）。适配器顺序：
    /// 写 bot →（首次见到会话时）写 conversation → 写 inbound → 入队处理。
    ///
    /// 本方法落库的 `sender_id` 是空串（未知发送者）。知道发送者时请用
    /// [`Store::insert_inbound_with_sender`]，否则 UI 侧会显示“未知发送者”。
    pub fn insert_inbound_if_new(&self, message: NewInbound) -> Result<Option<InboundId>> {
        self.insert_inbound_with_sender(message, String::new())
    }

    /// 同 [`Store::insert_inbound_if_new`]，但把平台发送者 ID 一起落库。
    ///
    /// `sender_id` 是平台侧的原样字符串（OneBot 的 `user_id`、Telegram 的 `from.id`…），
    /// 不是 UUID；平台未提供时传空串，不要伪造占位值。
    pub fn insert_inbound_with_sender(
        &self,
        message: NewInbound,
        sender_id: String,
    ) -> Result<Option<InboundId>> {
        self.submit(|reply| StoreOp::InsertInbound {
            message,
            sender_id,
            reply,
        })
    }

    /// 标记入站消息已处理；返回是否命中一行。
    pub fn mark_inbound_processed(&self, id: &InboundId, processed_at: i64) -> Result<bool> {
        let id = *id;
        self.submit(|reply| StoreOp::MarkInboundProcessed {
            id,
            processed_at,
            reply,
        })
    }

    /// 列出未处理的入站消息（`processed_at IS NULL`），按 `(received_at, id)` 升序取前
    /// `limit` 条。
    ///
    /// 用于“先落库再处理”的补偿：进程在处理前崩溃时，行仍是未处理态，重启后由这里捞回
    /// 重新入队（不丢消息，`docs/02-architecture.md` §4.1）。
    pub fn list_unprocessed_inbound(&self, limit: u32) -> Result<Vec<InboundRow>> {
        self.submit(|reply| StoreOp::ListUnprocessedInbound { limit, reply })
    }

    /// 启动补偿：分批取某个 bot 的未处理入站消息，按 `(received_at, rowid)` 升序。
    ///
    /// `after` 是上一批最后一行的 `(received_at, rowid)`；`None` 表示从最早一条开始。
    /// **这是 `bot_start` 唯一合法的补偿入口**：`list_unprocessed_inbound` 没有 bot 过滤，
    /// 拿它补偿会把别的 bot 的消息塞进本 bot 的队列（`conversation_id` 对不上，等于串号）。
    ///
    /// 语义是 at-least-once（`docs/02-architecture.md` §5.1）：调用方处理成功后必须
    /// `mark_inbound_processed`，否则下次启动还会再补偿一次。
    pub fn list_inbound_replay_for_bot(
        &self,
        bot_id: &BotId,
        after: Option<(i64, i64)>,
        limit: u32,
    ) -> Result<Vec<InboundReplayRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ListInboundReplay {
            bot_id,
            after,
            limit,
            reply,
        })
    }

    /// 回放（FR-27）：取某个 bot 的**全部历史入站**，按 `(received_at, rowid)` 升序。
    ///
    /// 与 [`Store::list_inbound_replay_for_bot`] 只差一处：那个方法带 `processed_at IS NULL`，
    /// 是**启动补偿**用的；回放要的是"当时真的被处理过的那批"，已处理的行才是历史证据，
    /// 所以这里刻意不过滤 `processed_at`。
    ///
    /// `from_received_at` 是 `--from` 的下界（毫秒，含）；`None` 表示不限。`limit` 是条数上限。
    /// 走只读连接池：回放不该参与写序，WAL 下读也不会挡住正在写新消息的 db 线程。
    pub fn list_inbound_history_for_bot(
        &self,
        bot_id: &BotId,
        from_received_at: Option<i64>,
        limit: u32,
    ) -> Result<Vec<InboundReplayRow>> {
        self.read(|connection| {
            repositories::inbound::list_history_for_bot(connection, bot_id, from_received_at, limit)
        })
    }
}
