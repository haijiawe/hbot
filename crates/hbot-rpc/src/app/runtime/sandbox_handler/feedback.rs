//! 运行反馈：日志落表、崩溃预算记账、回复投递。
//!
//! 从 `mod.rs` 拆出；这些方法只写"结果"，不决定"跑不跑"。

use std::sync::Arc;

use hbot_bot::{MessageCtx, OutboundRequest};
use hbot_core::{EventSink, HbotError};
use hbot_store::NewLog;

use crate::app::store_failed;
use crate::dto::{Event, LogLevel};

use super::util::{lock, passive_reply_id};
use super::{CRASH_BUDGET_LIMIT, SandboxHandler};

impl SandboxHandler {
    /// 把 `EventOutcome.logs` 落到日志表并推 `RunLog` 事件。
    ///
    /// 日志写失败不改变 handler 结果（回复已经产出），但必须留痕——不许静默吞。
    pub(super) async fn record_logs(&self, logs: Vec<String>) {
        if logs.is_empty() {
            return;
        }
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let at = self.clock.now().unix_millis();
        // 落库用副本：`lines` 之后还要拿去推 `RunLog`，不能 move 进阻塞任务。
        let to_write = logs.clone();
        let written = tokio::task::spawn_blocking(move || {
            for line in &to_write {
                store.append_log(NewLog {
                    bot_id,
                    level: "info".to_owned(),
                    line: line.clone(),
                    at,
                })?;
            }
            Ok::<(), hbot_store::StoreError>(())
        })
        .await;
        match written {
            Err(error) => tracing::error!(bot = %bot_id, error = %error, "日志写入任务失败"),
            Ok(Err(error)) => {
                tracing::error!(bot = %bot_id, error = %store_failed(error), "日志写入失败");
            }
            Ok(Ok(())) => {}
        }
        let at = self.clock.now();
        for line in logs {
            self.events.emit(Event::RunLog {
                bot_id,
                level: LogLevel::Info,
                line,
                at,
            });
        }
    }

    /// 写一条 `error` 级日志（日志表 + `Event::RunLog`）。
    ///
    /// 平台自身的问题（编译失败、崩溃预算封顶）走这里：UI 的日志面板与
    /// `bot_logs_tail` 读的是同一份数据。写失败只 warn，但 warn 本身不会被吞。
    pub(super) async fn record_error_line(&self, line: String) {
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let at = self.clock.now().unix_millis();
        let to_write = line.clone();
        let written = tokio::task::spawn_blocking(move || {
            store.append_log(NewLog {
                bot_id,
                level: "error".to_owned(),
                line: to_write,
                at,
            })
        })
        .await;
        match written {
            Err(error) => tracing::error!(bot = %bot_id, error = %error, "错误日志写入任务失败"),
            Ok(Err(error)) => {
                tracing::error!(bot = %bot_id, error = %store_failed(error), "错误日志写入失败");
            }
            Ok(Ok(())) => {}
        }
        self.events.emit(Event::RunLog {
            bot_id,
            level: LogLevel::Error,
            line,
            at: self.clock.now(),
        });
    }

    /// 记一次 isolate 崩溃；连续崩溃达到预算时写 error 日志与事件（停止自动重启）。
    pub(super) async fn record_crash(&self, fingerprint: &str) {
        let (exhausted, consecutive) = { lock(&self.hot).record_crash(fingerprint) };
        if exhausted {
            tracing::error!(
                bot = %self.bot_id,
                consecutive,
                limit = CRASH_BUDGET_LIMIT,
                "isolate crash budget exhausted; auto-restart disabled"
            );
            self.record_error_line(format!(
                "isolate 连续崩溃 {consecutive} 次（指纹 {fingerprint}）：已停止自动重启，\
                 请查看日志定位代码问题；改动代码（新指纹）会自动重置预算"
            ))
            .await;
        } else {
            tracing::warn!(
                bot = %self.bot_id,
                consecutive,
                limit = CRASH_BUDGET_LIMIT,
                "isolate 崩溃，丢弃后重建"
            );
        }
    }

    /// 把 handler 产出的回复交给 supervisor 的 outbox 通道。
    ///
    /// 每条回复都带上触发它的**平台消息 ID**（`AGENTS.md` §4.1 被动回复语义）：
    /// 缺了它，OneBot 侧无法组 `reply` 段，也就无法计入被动回复配额。
    pub(super) async fn deliver_replies(
        &self,
        ctx: &MessageCtx,
        replies: Vec<String>,
        keyboards: Vec<Option<hbot_core::MessageKeyboard>>,
    ) -> Result<(), HbotError> {
        let reply_to = passive_reply_id(ctx);
        for (index, text) in replies.into_iter().enumerate() {
            let request = OutboundRequest {
                conversation: ctx.conversation.clone(),
                text,
                reply_to: reply_to.clone(),
                attachment: None,
                keyboard: keyboards.get(index).cloned().flatten(),
            };
            self.replies.send(request).await.map_err(|_| {
                HbotError::internal(format!(
                    "回复通道已关闭（bot {}）：supervisor 已停止，这条回复没有进入 outbox",
                    self.bot_id
                ))
            })?;
        }
        Ok(())
    }
}
