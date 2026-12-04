use super::super::*;

impl Store {
    /// 入队一条后台作业；命中 `(bot_id, idempotency_key)` 时返回 `Ok(None)`。
    ///
    /// 返回 `None` **不是错误**：它表示"这个幂等键已经排过队了"。至少一次语义靠这条
    /// 唯一约束落地，调用方据此记一条 debug 即可，不该把它当成失败。
    ///
    /// 走 db 线程而不是只读池：入队必须与"紧接着的 `claim_due_jobs`"同序，否则 tick
    /// 会在下一次轮到它之前看不到刚排进来的作业（表现为"入队了但一分钟没动").
    pub fn enqueue_job(&self, bot_id: &BotId, job: &NewJob) -> Result<Option<JobId>> {
        let bot_id = *bot_id;
        let job = job.clone();
        self.submit(|reply| StoreOp::EnqueueJob { bot_id, job, reply })
    }

    /// 取到期作业（`state = 'pending' AND next_at <= now`），就地改成 `running` 并把
    /// `attempts` 加一，返回改完的行；一次最多 `limit` 条。
    ///
    /// 一次 SQL 完成"挑 + 改"（理由见 `repositories::jobs` 模块文档）。`limit == 0`
    /// 返回空表。
    pub fn claim_due_jobs(&self, now: i64, limit: u32) -> Result<Vec<JobRow>> {
        self.submit(|reply| StoreOp::ClaimDueJobs { now, limit, reply })
    }

    /// 取**这个 bot** 的到期作业（`state = 'pending' AND next_at <= now`），就地改成
    /// `running` 并把 `attempts` 加一，返回改完的行；一次最多 `limit` 条。
    ///
    /// 与 [`Self::claim_due_jobs`] 同一份 SQL 判据，唯一区别是多一个 `bot_id` 条件。
    /// 作业派发**只能**走这一个：每个 bot 有自己的 tick 循环，全局 claim 会让 A 把 B 的
    /// 作业抢走并在 A 的 isolate 里跑（跨 bot 隔离当场破，而且日志里看不出来）。
    pub fn claim_due_jobs_for_bot(
        &self,
        bot_id: &BotId,
        now: i64,
        limit: u32,
    ) -> Result<Vec<JobRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ClaimDueJobsForBot {
            bot_id,
            now,
            limit,
            reply,
        })
    }

    /// 按主键读一条作业；不存在返回 `Ok(None)`。
    pub fn get_job(&self, id: &JobId) -> Result<Option<JobRow>> {
        let id = *id;
        self.submit(|reply| StoreOp::GetJob { id, reply })
    }

    /// 标成功：落 `done` 终态并清掉 `last_error`；返回是否命中一行。
    pub fn mark_job_done(&self, id: &JobId, now: i64) -> Result<bool> {
        let id = *id;
        self.submit(|reply| StoreOp::MarkJobDone { id, now, reply })
    }

    /// 排下一次重试：回 `pending`、把 `next_at` 换成调用方算好的时刻、记下本次错误。
    ///
    /// `attempts` 不动：它在 `claim_due_jobs` 里已经加过了（"这一次跑过了"）。
    /// 退避节奏不在这里算 —— 它是 `hbot_core::bot_jobs::retry_delay_ms` 的事。
    pub fn reschedule_job(&self, id: &JobId, next_at: i64, error: &str, now: i64) -> Result<bool> {
        let id = *id;
        let error = error.to_owned();
        self.submit(|reply| StoreOp::RescheduleJob {
            id,
            next_at,
            error,
            now,
            reply,
        })
    }

    /// 落 `failed` 终态并写错误正文；返回是否命中一行。
    ///
    /// 行保留不删：面板要看得到"哪条作业放弃了、为什么"，排障也需要原始载荷。
    pub fn mark_job_failed(&self, id: &JobId, error: &str, now: i64) -> Result<bool> {
        let id = *id;
        let error = error.to_owned();
        self.submit(|reply| StoreOp::MarkJobFailed {
            id,
            error,
            now,
            reply,
        })
    }

    /// 人工重试一条 `failed` / `cancelled` 作业：回 `pending`、`attempts` 归零、
    /// 清掉旧错误，下一次 tick 即可重新派发；返回是否命中一行。
    ///
    /// `done` 不可重试：成功作业可能已经产生外部副作用，重放必须由业务另建一条作业。
    pub fn retry_job(&self, bot_id: &BotId, id: &JobId, now: i64) -> Result<bool> {
        let bot_id = *bot_id;
        let id = *id;
        self.submit(|reply| StoreOp::RetryJob {
            bot_id,
            id,
            now,
            reply,
        })
    }

    /// 人工取消一条**排队中**（`pending`）的作业；运行中的不在这里取消，
    /// 避免数据库显示已取消而 isolate 还在跑。
    pub fn cancel_job(&self, bot_id: &BotId, id: &JobId, now: i64) -> Result<bool> {
        let bot_id = *bot_id;
        let id = *id;
        self.submit(|reply| StoreOp::CancelJob {
            bot_id,
            id,
            now,
            reply,
        })
    }

    /// `bot_stop`：把这个 bot 的未完成作业（`pending` / `running`）全改成 `cancelled`，
    /// 返回取消了几条。终态不动 —— 已经成功的不该被改写成"取消"。
    pub fn cancel_jobs_for_bot(&self, bot_id: &BotId, now: i64) -> Result<u32> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::CancelJobsForBot { bot_id, now, reply })
    }

    /// 进程启动时调用：把库里残留的 `running` 行退回 `pending`（`next_at = now`），
    /// 返回恢复了几条。
    ///
    /// 这是"至少一次"里 `running` 那一半：崩在一次执行中间时，没有任何东西能证明那次
    /// 跑完了，所以退回待跑、由作业体自己的幂等兜住重复执行。跨 bot 生效（进程刚起，
    /// 谁都没在跑）。
    pub fn resume_interrupted_jobs(&self, now: i64) -> Result<u32> {
        self.submit(|reply| StoreOp::ResumeInterruptedJobs { now, reply })
    }

    /// 数一个 bot 还有多少条未完成作业（`pending` / `running`）—— 作业池上限的判据。
    pub fn count_active_jobs_for_bot(&self, bot_id: &BotId) -> Result<u32> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::CountActiveJobsForBot { bot_id, reply })
    }

    /// 列一个 bot 的作业行，按入队时刻升序，最多 `limit` 条（面板与排障用）。
    pub fn list_jobs_for_bot(&self, bot_id: &BotId, limit: u32) -> Result<Vec<JobRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ListJobsForBot {
            bot_id,
            limit,
            reply,
        })
    }

    /// 列一个 bot 最近的作业行，**新的在前**，最多 `limit` 条（作业面板用）。
    ///
    /// 与 [`Self::list_jobs_for_bot`] 只差排序方向：面板截断时丢掉的是最旧的。
    pub fn list_recent_jobs_for_bot(&self, bot_id: &BotId, limit: u32) -> Result<Vec<JobRow>> {
        let bot_id = *bot_id;
        self.submit(|reply| StoreOp::ListRecentJobsForBot {
            bot_id,
            limit,
            reply,
        })
    }
}
