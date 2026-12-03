use super::super::*;

impl Store {
    /// 读一个 KV 键；不存在或**已过期**（`expires_at IS NOT NULL AND expires_at <= now`）
    /// 都返回 `Ok(None)`。
    ///
    /// ## 为什么走 db 线程而不是只读连接池
    ///
    /// 与 [`Store::latest_device_session`] 同一条理由：**顺序可见性**。`set_kv` 返回后，
    /// 调用方紧接着的 `get_kv` 必须能看到刚写的值——生成代码里"写标记 → 立刻检查标记"
    /// 是最常见的形状，走只读池会读到还没追上 WAL 的快照，表现为"刚写的丢了"。
    /// 这条路排在本线程已入队的写之后，代价是一次排队，换来的是**读写同序**。
    ///
    /// 已过期的行**不删**（本方法只有一条 SELECT）：清理是另一件事，读不许变成写。
    pub fn get_kv(&self, bot_id: &BotId, key: &str, now: i64) -> Result<Option<String>> {
        let bot_id = *bot_id;
        let key = key.to_owned();
        self.submit(|reply| StoreOp::GetKv {
            bot_id,
            key,
            now,
            reply,
        })
    }

    /// 写一个 KV 键（存在则覆盖）。`expires_at = None` 表示永不过期，并且会**把旧的到期时间
    /// 清成 NULL**（不是"保留旧值"）。
    ///
    /// `now` 只用于写 `updated_at`，由调用方注入（存储层不读时钟）。
    pub fn set_kv(
        &self,
        bot_id: &BotId,
        key: &str,
        value_json: &str,
        expires_at: Option<i64>,
        now: i64,
    ) -> Result<()> {
        let bot_id = *bot_id;
        let key = key.to_owned();
        let value_json = value_json.to_owned();
        self.submit(|reply| StoreOp::SetKv {
            bot_id,
            key,
            value_json,
            expires_at,
            now,
            reply,
        })
    }

    /// 删一个 KV 键；返回是否真的删到行（`false` = 本来就不存在）。
    ///
    /// 已过期的行也算删到（`true`）：本方法按主键删，不看 `expires_at`。
    pub fn delete_kv(&self, bot_id: &BotId, key: &str) -> Result<bool> {
        let bot_id = *bot_id;
        let key = key.to_owned();
        self.submit(|reply| StoreOp::DeleteKv { bot_id, key, reply })
    }

    /// 按 `key` 升序列出未过期的键名，最多 `limit` 条；`prefix` 是字面量前缀
    /// （LIKE 通配符 `%` / `_` / `\` 会被转义，不会被当成通配符）。
    ///
    /// 与写同序（走 db 线程）：`set_kv_many` 返回后紧接着的 `list_kv` 必须看得到那批键。
    pub fn list_kv(
        &self,
        bot_id: &BotId,
        prefix: Option<&str>,
        limit: u32,
        now: i64,
    ) -> Result<Vec<String>> {
        let bot_id = *bot_id;
        let prefix = prefix.map(str::to_owned);
        self.submit(|reply| StoreOp::ListKv {
            bot_id,
            prefix,
            limit,
            now,
            reply,
        })
    }

    /// 按 `key` 升序列出未过期的完整 KV 行，最多 `limit` 条；`prefix` 是字面量前缀。
    ///
    /// 与 [`Store::list_kv`] 同一套前缀转义和过期语义，只是把值一起带回来。给只读
    /// 读模型（运营面板、玩家数据）用；不要拿它轮询高频热路径。
    pub fn list_kv_rows(
        &self,
        bot_id: &BotId,
        prefix: Option<&str>,
        limit: u32,
        now: i64,
    ) -> Result<Vec<KvRow>> {
        let bot_id = *bot_id;
        let prefix = prefix.map(str::to_owned);
        self.submit(|reply| StoreOp::ListKvRows {
            bot_id,
            prefix,
            limit,
            now,
            reply,
        })
    }

    /// 一次事务里批量 upsert；任何一条失败整批回滚（**不会**留下写了一半的状态）。
    ///
    /// 同批出现重复键时后者覆盖前者。空切片是合法的（不写、不报错）。`now` 是整批的
    /// `updated_at`（同一批共享一个写入时刻，便于排障时看出"这是一次批量写"）。
    pub fn set_kv_many(&self, bot_id: &BotId, entries: &[NewKvEntry], now: i64) -> Result<()> {
        let bot_id = *bot_id;
        let entries = entries.to_vec();
        self.submit(|reply| StoreOp::SetKvMany {
            bot_id,
            entries,
            now,
            reply,
        })
    }
}
