use super::super::*;

impl Store {
    /// 会话历史：把 `inbound` 与 `outbound` 合成一张表，返回最近的 `limit` 条，
    /// **时间升序、最老的在前**（聊天记录的自然阅读顺序）。`limit == 0` 返回空表。
    ///
    /// 同一毫秒的多条用 `message_id` 作次级键，所以两次调用顺序一致。
    ///
    /// ## 为什么走只读连接池（不是 db 线程）
    ///
    /// 历史是**只追加**的账本：调用方读的是"已经发生过的对话"，不回读自己刚写的那一行
    /// （写历史的是 supervisor，读的是生成代码，两者不在同一个先后依赖里）。WAL 下只读
    /// 连接不会挡住正在写新消息的 db 线程，所以这条读不该排进写队列。
    /// 与之相反的是 KV 读（[`Store::get_kv`]）：那边"写完立刻读"是合法且常见的用法。
    pub fn list_history(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
        limit: u32,
    ) -> Result<Vec<HistoryRow>> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        self.read(|connection| {
            repositories::history::history(connection, &bot_id, &conversation_id, limit)
        })
    }

    /// [`Store::list_history`] 的 db 线程孪生路径（仅测试）。
    ///
    /// 存在的唯一目的是让 `crate::tests::history_reads_agree_on_both_paths` 对拍两条路径：
    /// 生产读走只读池，但如果将来有人把 `list_history` 改成走 db 线程（"读写同序"那条路），
    /// 结果必须一模一样。如果这里和只读池的结果出现差异，说明两条路径中间有人写了第二份 SQL。
    #[cfg(test)]
    pub(crate) fn list_history_via_writer(
        &self,
        bot_id: &BotId,
        conversation_id: &ConversationId,
        limit: u32,
    ) -> Result<Vec<HistoryRow>> {
        let bot_id = *bot_id;
        let conversation_id = *conversation_id;
        self.submit(|reply| StoreOp::ListHistory {
            bot_id,
            conversation_id,
            limit,
            reply,
        })
    }
}
