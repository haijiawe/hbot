//! 三条周期性入口：定时器、会话等待、作业；外加 webhook 派发。
//!
//! 从 `mod.rs` 拆出：这些逻辑共享同一条纪律——先取编译产物，再按稳定哈希选
//! worker，最后统一落日志/回复。消息路径（`on_message` / `run`）留在父模块。

use std::sync::Arc;

use hbot_bot::OutboundRequest;
use hbot_code::CompiledProject;
use hbot_core::HbotError;
use serde_json::Value;

use crate::app::runtime::jobs::declared_jobs;
use crate::app::runtime::waits::declared_session;
use crate::app::runtime::webhook::declared_webhook;
use crate::app::store_failed;

use super::util::{
    declared_schedules, is_crash_class, lock, release_isolate, remap_error, stable_index,
};
use super::{JOB_CLAIM_LIMIT, SandboxHandler, WAIT_EXPIRE_LIMIT};

impl SandboxHandler {
    /// 跑一轮定时器 tick：把到点的计划逐个派发，并把日志/回复接到同一条通道。
    ///
    /// `now` 由调用方（tick 任务）给，**不在这里读时钟**：这样"现在几点"只有一个来源，
    /// 测试也能用固定值复现。
    ///
    /// ## 回复发往哪里
    ///
    /// 定时器没有入站消息，`ReplyTarget` 只能来自计划自己声明的 `conversation`。所以：
    ///
    /// * 计划写了 `conversation`：按 `(bot_id, external_id)` 在库里找会话行，找到就按
    ///   它的 `kind` 组 `ConversationRef`，`reply_to` 恒为 `None`（主动消息，没有可引用
    ///   的历史事件 —— 冒用旧 ID 会被平台判参数非法）；
    /// * 会话行还不存在（这个会话从没收到过消息）：**不猜类型**，记一行 error 日志说明
    ///   原因，这条回复丢掉。猜成 `private` 发群号、或猜成 `group` 发私聊，都是发错人。
    /// * 计划没写 `conversation`：`ctx.reply` 在 sandbox 里已经抛 `HBOT_TIMER_NO_TARGET`
    ///   （见 `hbot-code` 的 `build_timer_event`），所以这里拿不到回复，只有日志。
    ///
    /// 单条计划失败不影响其它计划：一次 tick 里每条独立结算，失败的那条写 error 日志。
    pub async fn tick(&self, now: hbot_core::Timestamp) -> Result<(), HbotError> {
        // 什么都没声明就先走：定时器是"声明了才有"的能力，让它在没声明时去编译项目、
        // 起 isolate，等于给每个 bot 加一份**每秒一次**的常态开销。
        if declared_schedules(&self.project_root).is_empty() {
            return Ok(());
        }
        // 没装表就不刷指纹、不编译、不建 isolate。
        let (fingerprint, project) = match self.compiled().await {
            Ok(pair) => pair,
            Err(error) => {
                // 编译失败时 tick 不重试：下一次 tick 会再走一遍，用户改代码即恢复。
                tracing::warn!(bot = %self.bot_id, error = %error, "定时器 tick 无法取到项目");
                return Ok(());
            }
        };
        let mut schedules: Vec<(usize, hbot_core::DueSchedule)> = Vec::new();
        for index in 0..self.workers.len() {
            let mut guard = self.worker(index, &fingerprint, &project).await?;
            let Some(worker) = guard.as_mut() else {
                continue;
            };
            for due in worker.sandbox.due(now) {
                schedules.push((index, due));
            }
        }
        if schedules.is_empty() {
            return Ok(());
        }

        for (index, due) in schedules {
            let name = due.name.clone();
            let outcome = self
                .dispatch_timer_on(index, &fingerprint, &project, due.clone())
                .await;
            match outcome {
                Ok(outcome) => {
                    self.note_memory(index, outcome.memory);
                    self.record_logs(outcome.logs).await;
                    if let Err(error) = self.deliver_timer_replies(&due, outcome.replies).await {
                        // 回复没进 outbox 等于丢了：留痕，不静默吞。
                        tracing::warn!(
                            bot = %self.bot_id,
                            timer = %name,
                            error = %error,
                            "定时器回复未能进入 outbox"
                        );
                        self.record_error_line(format!(
                            "定时器 `{name}` 的回复没有发出去：{error}"
                        ))
                        .await;
                    }
                }
                Err(failure) => {
                    // 失败路径也要落日志：`ctx.log` 在抛出前写的那几行是排障的唯一线索。
                    let mapped = remap_error(&failure.error, &project);
                    self.record_logs(failure.logs).await;
                    self.record_error_line(format!("定时器 `{name}` 执行失败：{mapped}"))
                        .await;
                }
            }
        }
        Ok(())
    }

    /// 在**指定的** worker 上派发一条到点计划。
    ///
    /// `index` 来自 [`SandboxHandler::tick`] 里 `due()` 的调用位置：计划表是每个 isolate
    /// 各一份，在 A 上取到的到点条目必须在 A 上跑，否则 B 的计划表根本没推进过。
    async fn dispatch_timer_on(
        &self,
        index: usize,
        fingerprint: &str,
        project: &Arc<CompiledProject>,
        due: hbot_core::DueSchedule,
    ) -> Result<hbot_code::EventOutcome, hbot_code::EventFailure> {
        let mut guard = self
            .worker(index, fingerprint, project)
            .await
            .map_err(|error| {
                hbot_code::EventFailure::without_output(hbot_code::CodeError::SandboxDead {
                    message: error.to_string(),
                })
            })?;
        let Some(worker) = guard.as_mut() else {
            return Err(hbot_code::EventFailure::without_output(
                hbot_code::CodeError::SandboxDead {
                    message: format!(
                        "定时器 `{}` 的 isolate 槽位 {index} 在派发前被清空（bot {}）",
                        due.name, self.bot_id
                    ),
                },
            ));
        };
        // 已由 `tick` 的 `due()` 取过，这里不再判断"到没到点"：到点条目是**一次性**的，
        // 同一个 `DueSchedule` 派发两次就是两次执行。
        let sandbox = Arc::clone(&worker.sandbox);
        tokio::task::spawn_blocking(move || sandbox.dispatch_timer_collecting(&due))
            .await
            .map_err(|error| {
                hbot_code::EventFailure::without_output(hbot_code::CodeError::SandboxDead {
                    message: format!("定时器派发任务失败：{error}"),
                })
            })?
    }

    /// 把定时器产出的回复交给 supervisor 的 outbox 通道。
    ///
    /// 目标会话从库里按 `(bot_id, external_id)` 查：**会话类型不猜**，`kind` 取那一行的
    /// 值（见 [`SandboxHandler::tick`] 的说明）。查不到就报错，由调用方写成用户能读的
    /// 一行日志 —— 静默丢弃会让用户以为"定时器发了但没人收到"。
    async fn deliver_timer_replies(
        &self,
        due: &hbot_core::DueSchedule,
        replies: Vec<String>,
    ) -> Result<(), HbotError> {
        if replies.is_empty() {
            return Ok(());
        }
        let Some(external_id) = due.conversation.clone() else {
            return Err(HbotError::invalid(format!(
                "定时器 `{}` 产出了 {} 条回复，但计划没有声明 `conversation`：\
                 没有目标会话就不发（猜一个群发出去收不回来）",
                due.name,
                replies.len()
            )));
        };
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let lookup = external_id.clone();
        let conversation = tokio::task::spawn_blocking(move || {
            store.get_conversation_by_external(&bot_id, &lookup)
        })
        .await
        .map_err(|error| HbotError::internal(format!("查定时器目标会话的任务失败：{error}")))?
        .map_err(store_failed)?;
        let Some(row) = conversation else {
            return Err(HbotError::invalid(format!(
                "定时器 `{}` 的目标会话 `{external_id}` 还不存在（这个会话从没收到过消息）：\
                 先让它收到一条消息，或在对话列表里确认 externalId 写对了",
                due.name
            )));
        };
        let target = hbot_bot::ConversationRef::new(
            row.external_id.clone(),
            crate::app::runtime::conversation_kind_from_str(&row.kind),
        );
        for text in replies {
            let request = OutboundRequest {
                conversation: target.clone(),
                text,
                // 主动消息：没有可引用的历史事件，**不得**冒用旧 ID。
                reply_to: None,
                attachment: None,
                keyboard: None,
            };
            self.replies.send(request).await.map_err(|_| {
                HbotError::internal(format!(
                    "回复通道已关闭（bot {}）：supervisor 已停止，这条定时器回复没有进入 outbox",
                    self.bot_id
                ))
            })?;
        }
        Ok(())
    }
    /// 跑一轮等待 tick：先重发到点还有额度的提示，再结算真正超时的等待。
    ///
    /// 与 `tick` / `tick_jobs` 是**第三条**独立循环，理由同坑 69：每个「声明了才有」
    /// 的能力都要自己第一句读清单，不能指望共享的循环替它判。
    ///
    /// ## 两段互斥，先重发后过期
    ///
    /// `promote_wait_reminders` 只认 `reminders_left > 0`，`expire_due_waits` 的 SQL 则带了
    /// `reminders_left = 0` 守卫 —— 同一行在同一拍里只可能落进其中一段。顺序也要紧：
    /// 反过来先过期的话，还有额度的行已经被置成终态，重发就再也发不出去了。
    ///
    /// ## 过期不派发 handler
    ///
    /// 等待过期没有「该跑什么代码」的答案（用户没回话）。所以这里只落一行 error 日志。
    /// 重发同理：只发同一句 `prompt`、不重新调用 handler，否则每重发一次就跑一遍业务逻辑。
    pub async fn tick_waits(&self, now: hbot_core::Timestamp) -> Result<(), HbotError> {
        if !declared_session(&self.project_root) {
            return Ok(());
        }
        let at = now.unix_millis();

        // 第一段：到点但还有重发额度的等待 —— 推后一轮，并把提示再发一遍。
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let promoted = tokio::task::spawn_blocking(move || {
            store.promote_wait_reminders(&bot_id, at, WAIT_EXPIRE_LIMIT)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "重发到期等待的任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?;
        for row in promoted.map_err(store_failed)? {
            self.remind_wait(&row).await;
        }

        // 第二段：额度用尽且到点的等待 —— 落终态并留一行 error。
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let expired = tokio::task::spawn_blocking(move || {
            store.expire_due_waits(&bot_id, at, WAIT_EXPIRE_LIMIT)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "结算到期等待的任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?;
        let expired = expired.map_err(store_failed)?;
        for row in expired {
            self.record_error_line(format!(
                "等待 `{}` 超时了：{} 秒内没有{}回答（提示是「{}」，目标会话 `{}`）；重发额度已用尽，要继续就再问用户一次 ctx.session.prompt",
                row.key,
                row.deadline / 1000,
                if row.scope == "conversation" {
                    "任何人"
                } else {
                    "匹配的人"
                },
                row.prompt,
                row.conversation
            ))
            .await;
        }
        Ok(())
    }

    /// 把一条等待的提示重发回它所在的会话，并留一行 info 日志。
    ///
    /// 发的是**同一句** `prompt`：用户看到的上下文没有变，所以不在这里拼「第 N 次提醒」，
    /// 次数只进日志。查不到会话时写 error 而不是静默丢弃 —— 否则面板上只会看到
    /// 「等待还在，但没人收到提示」。
    async fn remind_wait(&self, row: &hbot_store::WaitRow) {
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let lookup = row.conversation.clone();
        let found = tokio::task::spawn_blocking(move || {
            store.get_conversation_by_external(&bot_id, &lookup)
        })
        .await;
        let conversation = match found {
            Err(error) => {
                self.record_error_line(format!(
                    "等待 `{}` 要重发提示，但查会话的任务失败：{error}",
                    row.key
                ))
                .await;
                return;
            }
            Ok(Err(error)) => {
                self.record_error_line(format!(
                    "等待 `{}` 要重发提示，但读会话失败：{}",
                    row.key,
                    store_failed(error)
                ))
                .await;
                return;
            }
            Ok(Ok(None)) => {
                self.record_error_line(format!(
                    "等待 `{}` 要重发提示，但目标会话 `{}` 不存在（这条会话从没收到过消息），提示没有发出去",
                    row.key, row.conversation
                ))
                .await;
                return;
            }
            Ok(Ok(Some(row))) => row,
        };
        let target = hbot_bot::ConversationRef::new(
            conversation.external_id.clone(),
            crate::app::runtime::conversation_kind_from_str(&conversation.kind),
        );
        let request = OutboundRequest {
            conversation: target,
            text: row.prompt.clone(),
            // 主动消息：没有可引用的历史事件，不得冒用旧 ID。
            reply_to: None,
            attachment: None,
            keyboard: None,
        };
        match self.replies.send(request).await {
            Ok(()) => {
                self.record_logs(vec![format!(
                    "等待 `{}` 到点，重发了提示（还剩 {} 次额度，目标会话 `{}`）",
                    row.key, row.reminders_left, row.conversation
                )])
                .await;
            }
            Err(_) => {
                self.record_error_line(format!(
                    "回复通道已关闭（bot {}）：等待 `{}` 的重发提示没有进入 outbox",
                    self.bot_id, row.key
                ))
                .await;
            }
        }
    }

    /// 跑一轮作业 tick：认领本 bot 的到期作业，逐条派发、落日志、发回复、结算终态。
    ///
    /// 与 `tick` 是**两条独立的循环**，不能合并成一条：定时器那条第一句就是「没声明
    /// 计划就 return」，把它复用给作业会让「只声明了 jobs、没声明 timer」的项目永远
    /// 派发不到作业（而且看起来像「作业不跑」，不像配置问题）。
    ///
    /// **顺序是先编译、后认领**：反过来的话，编译失败那一刻行已经被改成 `running` 且
    /// `attempts` 已加一，下一拍又因为 `state != 'pending'` 拿不到它 —— 这条作业就卡在
    /// `running` 里，只能等下一次进程启动的 `resume_interrupted_jobs` 救回来。
    pub async fn tick_jobs(&self, now: hbot_core::Timestamp) -> Result<(), HbotError> {
        // 没声明作业类型就直接走：与定时器同一条理由（别给每个 bot 加一份每秒一次的
        // 编译 + isolate 开销）。
        if declared_jobs(&self.project_root).is_empty() {
            return Ok(());
        }
        let (fingerprint, project) = match self.compiled().await {
            Ok(pair) => pair,
            Err(error) => {
                // 编译失败不在这里重试：下一拍照样会走一遍，用户改好代码即恢复。
                tracing::warn!(bot = %self.bot_id, error = %error, "作业 tick 无法取到项目");
                return Ok(());
            }
        };
        let claimed = self.claim_jobs(now).await?;
        for row in claimed {
            self.run_claimed_job(&fingerprint, &project, row, now).await;
        }
        Ok(())
    }

    /// 认领本 bot 的到期作业（一步 SQL：挑 + 改 `running + `attempts + 1）。
    ///
    /// **只能走 `claim_due_jobs_for_bot**：全局 `claim_due_jobs 会让 A 把 B 的作业抢走
    /// 并在 A 的 isolate 里跑 —— 跨 bot 隔离当场破，而且日志里看不出任何异常（名字对、
    /// 载荷对，只有上下文错）。
    async fn claim_jobs(
        &self,
        now: hbot_core::Timestamp,
    ) -> Result<Vec<hbot_store::JobRow>, HbotError> {
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let at = now.unix_millis();
        tokio::task::spawn_blocking(move || {
            store.claim_due_jobs_for_bot(&bot_id, at, JOB_CLAIM_LIMIT)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "认领到期作业的任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?
        .map_err(store_failed)
    }

    /// 跑一条已经认领的作业，并结算它的终态（`done / 重试 / `failed）。
    async fn run_claimed_job(
        &self,
        fingerprint: &str,
        project: &Arc<CompiledProject>,
        row: hbot_store::JobRow,
        now: hbot_core::Timestamp,
    ) {
        let name = row.name.clone();
        // 两个 crate 各有一个 `JobId 新类型（同底层 Uuid，不同类型）：走 `from_uuid
        // 而不是字符串往返 —— 主键是库里读出来的，绕一圈 `to_string 只会多一处可能
        // 悄悄变形的环节。
        let job_id = hbot_core::JobId::from_uuid(*row.id.as_uuid());
        let payload = match serde_json::from_str::<Value>(&row.payload_json) {
            Ok(payload) => payload,
            Err(error) => {
                // 载荷坏了重试多少次都是坏的：直接落 failed，别让它每秒重跑一遍。
                let message = format!(
                    "作业 `{name}`（{job_id}）的载荷不是合法 JSON（payload_json 已损坏）：{error}"
                );
                self.fail_job(&row, &message, now, false).await;
                return;
            }
        };
        // 作业没有"会话"这个稳定键，用作业主键映射到 worker：同一条作业的重试落在
        // 同一个 isolate 上，跨重启也成立（主键落库了）。
        let index = stable_index(&job_id.to_string(), self.workers.len());
        let outcome = self
            .dispatch_job_on(index, fingerprint, project, &row, job_id, payload)
            .await;
        match outcome {
            Ok(outcome) => {
                self.note_memory(index, outcome.memory);
                self.record_logs(outcome.logs).await;
                if let Err(error) = self.deliver_job_replies(&row, outcome.replies).await {
                    // 回复没进 outbox 等于丢了：留痕，但不改终态 —— 作业体本身跑成功了，
                    // 把它标成 failed 会让它重跑一遍（副作用翻倍）。
                    tracing::warn!(
                        bot = %self.bot_id,
                        job = %name,
                        error = %error,
                        "作业回复未能进入 outbox"
                    );
                    self.record_error_line(format!("作业 `{name}` 的回复没有发出去：{error}"))
                        .await;
                }
                self.finish_job(&row, now).await;
            }
            Err(failure) => {
                // 失败路径也要落日志：`ctx.log` 在抛出前写的那几行是排障的唯一线索。
                let mapped = remap_error(&failure.error, project);
                self.record_logs(failure.logs).await;
                self.fail_job(&row, &mapped.to_string(), now, true).await;
            }
        }
    }

    /// 在**指定的** worker 上派发一条作业。
    ///
    /// 与 [`Self::dispatch_timer_on] 同形：预算、日志收集、失败形状都由 `hbot-code`
    /// 的 [`Sandbox::dispatch_job_collecting] 负责，这里只负责"在哪个 isolate 上跑"。
    async fn dispatch_job_on(
        &self,
        index: usize,
        fingerprint: &str,
        project: &Arc<CompiledProject>,
        row: &hbot_store::JobRow,
        job_id: hbot_core::JobId,
        payload: Value,
    ) -> Result<hbot_code::EventOutcome, hbot_code::EventFailure> {
        let mut guard = self
            .worker(index, fingerprint, project)
            .await
            .map_err(|error| {
                hbot_code::EventFailure::without_output(hbot_code::CodeError::SandboxDead {
                    message: error.to_string(),
                })
            })?;
        let Some(worker) = guard.as_mut() else {
            return Err(hbot_code::EventFailure::without_output(
                hbot_code::CodeError::SandboxDead {
                    message: format!(
                        "作业 `{}` 的 isolate 槽位 {index} 在派发前被清空（bot {}）",
                        row.name, self.bot_id
                    ),
                },
            ));
        };
        let sandbox = Arc::clone(&worker.sandbox);
        // budget_ms 取**行里冻结的那一份**，不重读清单：改清单不该让已经排队的作业
        // 换预算（换语义是排障时最费时间的一类问题）；再被这台宿主的平台上限
        // 收紧一次（手机端后台窗口只有几十秒，`docs/08-multi-host.md`）。
        // 取小的那一步只有 `hbot_core::effective_job_budget_ms` 一份实现。
        let budget_ms =
            hbot_core::effective_job_budget_ms(row.budget_ms, self.limits.job_budget_ms());
        let name = row.name.clone();
        let key = row.idempotency_key.clone();
        let conversation = row.conversation.clone();
        let bot_id = self.bot_id;
        tokio::task::spawn_blocking(move || {
            sandbox.dispatch_job_collecting(
                job_id,
                bot_id,
                budget_ms,
                &name,
                payload,
                &key,
                conversation,
            )
        })
        .await
        .map_err(|error| {
            hbot_code::EventFailure::without_output(hbot_code::CodeError::SandboxDead {
                message: format!("作业派发任务失败：{error}"),
            })
        })?
    }

    /// 标成功：落 `done 终态。
    async fn finish_job(&self, row: &hbot_store::JobRow, now: hbot_core::Timestamp) {
        let store = Arc::clone(&self.store);
        let id = row.id;
        let at = now.unix_millis();
        let written = tokio::task::spawn_blocking(move || store.mark_job_done(&id, at)).await;
        match written {
            Err(error) => {
                tracing::error!(bot = %self.bot_id, error = %error, "标记作业成功的任务失败");
            }
            Ok(Err(error)) => {
                tracing::error!(bot = %self.bot_id, error = %store_failed(error), "标记作业成功失败");
            }
            Ok(Ok(false)) => {
                // 行不在了（被并发改成终态）：留痕，不静默吞。
                tracing::warn!(
                    bot = %self.bot_id,
                    job = %row.name,
                    "作业跑完了但库里已经没有这一行（可能被并发取消）"
                );
            }
            Ok(Ok(true)) => {}
        }
    }

    /// 结算一次失败：按声明表决定"重试一次"还是"落 `failed"。
    ///
    /// `retryable = false 用于载荷损坏这类"再跑一次也是同样的坏"的失败。
    async fn fail_job(
        &self,
        row: &hbot_store::JobRow,
        message: &str,
        now: hbot_core::Timestamp,
        retryable: bool,
    ) {
        let name = row.name.clone();
        // 重试次数取**清单里现读的那一份**：retries 是"这个作业类型失败几次后放弃"，
        // 属于策略而不是这一次执行的快照（预算反过来，预算按行冻结）。
        let retries = declared_jobs(&self.project_root)
            .iter()
            .find(|spec| spec.name == name)
            .map_or(0, |spec| spec.retries);
        // attempts 在认领时已经加过了，所以它现在的值就是"这一次是第几次"。
        if retryable && row.attempts <= retries {
            let delay = hbot_core::retry_delay_ms(row.attempts);
            let next_at = now
                .unix_millis()
                .saturating_add(i64::try_from(delay).unwrap_or(i64::MAX));
            let store = Arc::clone(&self.store);
            let id = row.id;
            let at = now.unix_millis();
            let error = message.to_owned();
            let written =
                tokio::task::spawn_blocking(move || store.reschedule_job(&id, next_at, &error, at))
                    .await;
            match written {
                Err(error) => {
                    tracing::error!(bot = %self.bot_id, error = %error, "排下一次作业重试的任务失败");
                }
                Ok(Err(error)) => {
                    tracing::error!(bot = %self.bot_id, error = %store_failed(error), "排作业重试失败");
                }
                Ok(Ok(_)) => {}
            }
            self.record_error_line(format!(
                "作业 `{name}` 第 {} 次执行失败，{delay} 毫秒后重试（本类型最多重试 {retries} 次）：{message}",
                row.attempts
            ))
            .await;
            return;
        }

        let store = Arc::clone(&self.store);
        let id = row.id;
        let at = now.unix_millis();
        let error = message.to_owned();
        let written =
            tokio::task::spawn_blocking(move || store.mark_job_failed(&id, &error, at)).await;
        match written {
            Err(error) => {
                tracing::error!(bot = %self.bot_id, error = %error, "标记作业失败的任务失败");
            }
            Ok(Err(error)) => {
                tracing::error!(bot = %self.bot_id, error = %store_failed(error), "标记作业失败失败");
            }
            Ok(Ok(_)) => {}
        }
        self.record_error_line(format!(
            "作业 `{name}` 执行失败（第 {} 次，不再重试）：{message}",
            row.attempts
        ))
        .await;
    }

    /// 把作业产出的回复交给 supervisor 的 outbox 通道。
    ///
    /// 目标会话从库里按 `(bot_id, external_id) 查，与 [`Self::deliver_timer_replies]
    /// 同一口径：**会话类型不猜**，查不到就报错（由调用方写成一行 error 日志），不静默丢弃。
    async fn deliver_job_replies(
        &self,
        row: &hbot_store::JobRow,
        replies: Vec<String>,
    ) -> Result<(), HbotError> {
        if replies.is_empty() {
            return Ok(());
        }
        let Some(external_id) = row.conversation.clone() else {
            return Err(HbotError::invalid(format!(
                "作业 `{}` 产出了 {} 条回复，但入队时没有写 options.conversation：\
                 没有目标会话就不发（猜一个群发出去收不回来）",
                row.name,
                replies.len()
            )));
        };
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let lookup = external_id.clone();
        let conversation = tokio::task::spawn_blocking(move || {
            store.get_conversation_by_external(&bot_id, &lookup)
        })
        .await
        .map_err(|error| HbotError::internal(format!("查作业目标会话的任务失败：{error}")))?
        .map_err(store_failed)?;
        let Some(found) = conversation else {
            return Err(HbotError::invalid(format!(
                "作业 `{}` 的目标会话 `{external_id}` 还不存在（这个会话从没收到过消息）：\
                 先让它收到一条消息，或在入队时写对 externalId",
                row.name
            )));
        };
        let target = hbot_bot::ConversationRef::new(
            found.external_id.clone(),
            crate::app::runtime::conversation_kind_from_str(&found.kind),
        );
        for text in replies {
            let request = OutboundRequest {
                conversation: target.clone(),
                text,
                // 主动消息：作业背后没有可引用的历史事件，**不得**冒用旧 ID。
                reply_to: None,
                attachment: None,
                keyboard: None,
            };
            self.replies.send(request).await.map_err(|_| {
                HbotError::internal(format!(
                    "回复通道已关闭（bot {}）：supervisor 已停止，这条作业回复没有进入 outbox",
                    self.bot_id
                ))
            })?;
        }
        Ok(())
    }

    /// 派发一次 webhook 请求，返回 HTTP 应答。
    ///
    /// 与 `dispatch_job_on` 同形（编译 → 取 worker 槽 → `spawn_blocking`），但**没有重试、
    /// 没有落库**：调用方是一个在等 HTTP 响应的外部系统，一次请求就是一次事件。
    ///
    /// 三条错误各有各的归宿（见 `hbot_core::bot_webhook::WebhookError`）：
    ///
    /// * 路由不在清单里 → `NoRoute`（404）；
    /// * 没有 isolate（bot 没起来、槽位被清空）→ `Unavailable`（503）；
    /// * handler 抛错 / 超时 → `Failed` / `Timeout`（500 / 504）。
    ///
    /// 日志无论成败都落库：外部系统看不到 `ctx.log`，它是唯一排障线索。
    pub async fn dispatch_webhook(
        &self,
        route: &str,
        method: &str,
        content_type: Option<&str>,
        body: &str,
    ) -> Result<hbot_core::WebhookResponse, hbot_core::WebhookError> {
        // 路由声明里除了密钥还有这条路由自己的预算：一次查找同时拿到两者，避免
        // 「判存在」与「取预算」之间清单被改出一个新的中间态。
        let declared = declared_webhook(&self.project_root);
        let Some(declared_route) = declared.iter().find(|declared| declared.path == route) else {
            return Err(hbot_core::WebhookError::NoRoute {
                route: route.to_owned(),
            });
        };
        let budget_ms = declared_route.timeout_ms;
        let (fingerprint, project) =
            self.compiled()
                .await
                .map_err(|error| hbot_core::WebhookError::Unavailable {
                    reason: error.to_string(),
                })?;
        // 外部请求没有会话可做稳定哈希，用路由名映射到 worker：同一条路由总落在同一个
        // isolate 上，与 `run_claimed_job` 用作业主键是同一手法。
        let index = stable_index(route, self.workers.len());
        let mut guard = self
            .worker(index, &fingerprint, &project)
            .await
            .map_err(|error| hbot_core::WebhookError::Unavailable {
                reason: error.to_string(),
            })?;
        let Some(worker) = guard.as_mut() else {
            return Err(hbot_core::WebhookError::Unavailable {
                reason: format!("isolate 槽位 {index} 在派发前被清空（bot {}）", self.bot_id),
            });
        };
        let sandbox = Arc::clone(&worker.sandbox);
        let route_owned = route.to_owned();
        let method_owned = method.to_owned();
        let content_type_owned = content_type.map(str::to_owned);
        let body_owned = body.to_owned();
        let dispatched = tokio::task::spawn_blocking(move || {
            sandbox.dispatch_webhook_collecting(
                &route_owned,
                &method_owned,
                content_type_owned.as_deref(),
                &body_owned,
                budget_ms,
            )
        })
        .await
        .map_err(|error| hbot_core::WebhookError::Failed {
            message: format!("webhook 派发任务失败：{error}"),
        })?;

        match dispatched {
            Ok((outcome, response)) => {
                lock(&self.hot).record_success();
                self.note_memory(index, outcome.memory);
                self.record_logs(outcome.logs).await;
                // 返回值缺失 = handler 没回答（undefined/null）→ 204。契约里这是合法形状。
                match response {
                    Some(value) => hbot_core::response_from_handler(&value),
                    None => Ok(hbot_core::WebhookResponse::no_content()),
                }
            }
            Err(failure) => {
                let mapped = remap_error(&failure.error, &project);
                let crash = is_crash_class(&failure.error);
                if crash {
                    self.isolate_stopped(index);
                }
                let dead = if crash { guard.take() } else { None };
                drop(guard);
                self.record_logs(failure.logs).await;
                if let Some(dead) = dead {
                    release_isolate(dead).await;
                }
                if crash {
                    self.record_crash(&fingerprint).await;
                }
                self.record_error_line(format!("路由 `{route}` 处理失败：{mapped}"))
                    .await;
                Err(
                    if matches!(*failure.error, hbot_code::CodeError::Timeout { .. }) {
                        hbot_core::WebhookError::Timeout
                    } else {
                        hbot_core::WebhookError::Failed {
                            message: mapped.to_string(),
                        }
                    },
                )
            }
        }
    }
}
