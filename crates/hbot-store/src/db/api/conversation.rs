use super::super::*;

impl Store {
    /// 插入会话（`conversations`）。
    pub fn insert_conversation(&self, conversation: &Conversation) -> Result<()> {
        let conversation = conversation.clone();
        self.submit(|reply| StoreOp::InsertConversation {
            conversation,
            reply,
        })
    }

    /// 幂等插入会话：`(bot_id, external_id)`（或主键）已存在时返回 `Ok(false)`，不报错。
    ///
    /// 出站主动消息的常态是「这个会话从没被平台推过」：`outbound.conversation_id` 有外键，
    /// 缺行就在写入时撞 `FOREIGN KEY constraint failed` —— 而那时 `ctx.send` 早就返回成功
    /// 了，用户只会看到「发出去了但对方没收到」。所以发送前先把行补上（会话 ID 由
    /// `hbot_bot::conversation_id_for` 确定性派生，重复补建幂等）。
    pub fn insert_conversation_if_absent(&self, conversation: &Conversation) -> Result<bool> {
        let conversation = conversation.clone();
        self.submit(|reply| StoreOp::InsertConversationIfAbsent {
            conversation,
            reply,
        })
    }

    /// 按主键读会话；不存在返回 `Ok(None)`。
    pub fn get_conversation(&self, id: &ConversationId) -> Result<Option<Conversation>> {
        let id = *id;
        self.submit(|reply| StoreOp::GetConversation { id, reply })
    }

    /// 按幂等键 `(bot_id, external_id)` 读会话；不存在返回 `Ok(None)`。
    ///
    /// 适配器落地第一条消息时用它把平台会话换成内部 `conversation_id`（写 inbound 前
    /// 必须有会话行，见 [`Store::insert_inbound_if_new`] 的外键顺序）。
    pub fn get_conversation_by_external(
        &self,
        bot_id: &BotId,
        external_id: &str,
    ) -> Result<Option<Conversation>> {
        let bot_id = *bot_id;
        let external_id = external_id.to_owned();
        self.submit(|reply| StoreOp::GetConversationByExternal {
            bot_id,
            external_id,
            reply,
        })
    }

    /// 按 bot 列出全部会话，顺序固定为 `(kind, external_id)` 升序。
    ///
    /// ## 为什么排序必须是这个
    ///
    /// 排序必须是**确定性**的：UI 每次刷新都换一个顺序会被当成"会话在跳"，测试也会
    /// flaky。选 `(kind, external_id)` 而不是 `(created_at, rowid)` 的理由：
    ///
    /// * 两列全是业务列，重建库 / 整库重写之后取值不变；`rowid` 是 TEXT 主键表的隐式
    ///   列，物理重排可以重写它，按它排等于把顺序绑在物理布局上；
    /// * 同一 bot 内 `(kind, external_id)` 本身唯一（`UNIQUE(bot_id, external_id)`），
    ///   所以这是**全序**，不需要再补 tiebreaker；
    /// * 同 kind 的会话按平台侧 id 排，列表顺序与"发现会话的先后"无关、只与内容有关。
    ///
    /// 不在这里判断 bot 行是否存在：那是业务判断（`bot_conversations` 要报 `-32001`），
    /// 存储层对不存在的 bot 返回空表。
    pub fn list_conversations_for_bot(&self, bot_id: &BotId) -> Result<Vec<Conversation>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ListConversationsForBot { bot_id, reply })
    }
}
