//! 启动期动作：SQL 迁移与生命周期引导。
//!
//! 从 `mod.rs` 拆出；这里做的事只在 supervisor 启动时跑一次。

use std::sync::Arc;

use hbot_core::HbotError;

use super::SandboxHandler;
use super::util::{lock, remap_error};

impl SandboxHandler {
    /// 执行项目的 `migrations/*.sql`（启动时调一次）。
    ///
    /// 这是 SQL 能力**唯一**允许建表结构的路径：运行时 `CREATE` 会被语句闸拒（`HBOT_SQL_DENIED`）。
    /// 没有 migrations 目录返回 0，不是错误 —— 不用 SQL 的项目本来就没有。
    ///
    /// # Errors
    ///
    /// 任一条迁移执行失败；失败时整条回滚（见 `BotSqlSchemas::apply_migrations`）。
    pub fn apply_sql_migrations(&self) -> Result<u32, hbot_core::SqlError> {
        let Some(backend) = &self.sql else {
            return Ok(0);
        };
        backend.apply_migrations()
    }
    /// 跑一次生命周期钩子（`onStart` / `onStop`）。
    ///
    /// 缺钩子时**成功返回**：清单里没有「声明生命周期钩子」这一项，所以「没写」是最常见
    /// 的情况，不该让每次启动都记一条错误。
    ///
    /// `onStart` 的失败要由调用方当成启动失败（回滚）；`onStop` 的失败只落一行 error 日志。
    pub async fn run_lifecycle(
        &self,
        phase: hbot_core::LifecyclePhase,
        reason: Option<hbot_core::StopReason>,
    ) -> Result<(), HbotError> {
        // 编译不出来就不跑：`onStart` 是「初始化一份能跑的代码」，现在没有代码可初始化。
        //
        // `compiled()` 已经分好了两种情况：有 last-good 就返回上一版（启动继续），
        // 从没编译成功过才返回 `Err`。后者发生在 `Start` 时必须原样返回 —— 否则
        // `bot_start` 会报成功、库里写 running，而第一条消息才暴露编译错误
        // （`AGENTS.md` 坑 24 的「只有从没成功过才真报错」）。`Stop` 不阻断停机，
        // 失败交给调用方落日志。
        let (fingerprint, project) = match self.compiled().await {
            Ok(pair) => pair,
            Err(error) => {
                tracing::warn!(
                    bot = %self.bot_id,
                    hook = phase.hook_name(),
                    error = %error,
                    "编译失败，跳过生命周期钩子"
                );
                if matches!(phase, hbot_core::LifecyclePhase::Start) {
                    return Err(error);
                }
                return Ok(());
            }
        };
        // 生命周期钩子不属于任何会话，用固定槽位 0：它每轮只跑一次，落在哪个 isolate
        // 上都行，但**必须在同一个**上（否则 `onStart` 初始化的东西与 `onStop` 收尾的
        // 东西会落在两个不同的 isolate 里，而它们不共享任何内存）。
        let mut guard = self.worker(0, &fingerprint, &project).await?;
        let Some(worker) = guard.as_mut() else {
            return Err(HbotError::internal(format!(
                "isolate 槽位 0 在生命周期钩子派发前被清空（bot {}）",
                self.bot_id
            )));
        };
        let sandbox = Arc::clone(&worker.sandbox);
        drop(guard);
        let dispatched = tokio::task::spawn_blocking(move || {
            sandbox.dispatch_lifecycle_collecting(phase, reason)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "生命周期钩子派发任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?;
        match dispatched {
            Ok(outcome) => {
                lock(&self.hot).record_success();
                self.note_memory(0, outcome.memory);
                self.record_logs(outcome.logs).await;
                Ok(())
            }
            Err(failure) => {
                let mapped = remap_error(&failure.error, &project);
                self.record_logs(failure.logs).await;
                self.record_error_line(format!(
                    "生命周期钩子 `{}` 执行失败：{mapped}",
                    phase.hook_name()
                ))
                .await;
                Err(mapped)
            }
        }
    }
}
