use super::super::*;

impl Store {
    /// 读一个 bot 当前的文件占用；没有行 = 0。
    ///
    /// 走 db 线程（不是只读池）的理由与 [`Store::get_kv`] 相同：**顺序可见性**。
    /// 「写文件 → 记账 → 再写一个文件时查额度」这条链上，查必须看到刚记上的账。
    pub fn file_usage(&self, bot_id: &BotId) -> Result<u64> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::FileUsage { bot_id, reply })
    }

    /// 原子预留 `delta` 字节的文件额度；成功返回预留之后的总占用。
    ///
    /// `limit == 0` 表示不限。超出上限返回 `Ok(None)` 且一行都不改 —— 调用方据此报
    /// `HBOT_FILE_QUOTA`。**判据在一条 SQL 里**（见 `repositories/files_usage.rs` 的模块文档）：
    /// 「先读再判再加」在跨会话并行下会让两个写都通过。
    pub fn reserve_file_usage(
        &self,
        bot_id: &BotId,
        delta: u64,
        limit: u64,
        now: i64,
    ) -> Result<Option<u64>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ReserveFileUsage {
            bot_id,
            delta,
            limit,
            now,
            reply,
        })
    }

    /// 释放 `delta` 字节的文件额度；返回释放之后的总占用（减到 0 时行被删掉）。
    pub fn release_file_usage(&self, bot_id: &BotId, delta: u64, now: i64) -> Result<u64> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ReleaseFileUsage {
            bot_id,
            delta,
            now,
            reply,
        })
    }

    /// 把占用直接设成 `bytes`（对账用：用户在 IDE 里手工删了文件之后重算）。
    ///
    /// 生产热路径**不调用**它：配额账本只按写/删增减，扫树对账是显式动作。
    pub fn set_file_usage(&self, bot_id: &BotId, bytes: u64, now: i64) -> Result<()> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::SetFileUsage {
            bot_id,
            bytes,
            now,
            reply,
        })
    }
}
