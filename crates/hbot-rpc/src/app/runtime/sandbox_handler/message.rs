//! 入站消息路径：等待认领、恢复、执行与失败落账。
//!
//! 定时器/作业等周期路径在 `tick.rs`；这里只处理"一条消息进来之后"。

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use hbot_bot::{EventSource, HandlerExecutor, MessageCtx, OutboundRequest, event_json};
use hbot_core::HbotError;

use crate::app::debug::sink::BotDebugSink;
use crate::app::runtime::waits::declared_session;
use crate::app::store_failed;

use super::SandboxHandler;
use super::util::{is_crash_class, lock, release_isolate, remap_error, stable_index};

/// 宿主层限流命中时回给用户的一句话。
///
/// 不进入功能包：模板还在跑，但这条命令不该再消耗业务逻辑与 AI 预算。
const FEATURE_RATE_LIMIT_REPLY: &str = "操作太频繁，请稍后再试。";

/// 把清单、Bot 默认和本会话覆盖合成为一条消息的功能包快照。
///
/// 解析顺序固定为「本会话覆盖 > Bot 默认 > 清单默认」；`enabled` 与 `config` 同序。
/// 清单里已经没有的孤儿行忽略；配置不是 JSON 对象时回落到下一层，最后才是 `{}`，
/// 不让一个坏配置把整条消息变成失败。
fn merge_feature_states(
    registry: &hbot_code::FeatureRegistry,
    session_rows: Vec<hbot_store::BotFeatureRow>,
    default_rows: Vec<hbot_store::BotFeatureDefaultRow>,
) -> Vec<hbot_code::FeatureState> {
    let overrides: std::collections::HashMap<_, _> = session_rows
        .into_iter()
        .map(|row| (row.feature_id.clone(), row))
        .collect();
    let defaults: std::collections::HashMap<_, _> = default_rows
        .into_iter()
        .map(|row| (row.feature_id.clone(), row))
        .collect();
    registry
        .features()
        .iter()
        .map(|manifest| {
            let session = overrides.get(&manifest.id);
            let bot = defaults.get(&manifest.id);
            let bot_enabled = bot.map_or(manifest.default_enabled, |row| row.enabled);
            let enabled = session.map_or(bot_enabled, |row| row.enabled);
            let config = session
                .and_then(|row| config_object(&row.config_json))
                .or_else(|| bot.and_then(|row| config_object(&row.config_json)))
                .unwrap_or_else(|| serde_json::json!({}));
            manifest.state(enabled, config)
        })
        .collect()
}

fn config_object(raw: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .filter(serde_json::Value::is_object)
}

#[async_trait]
impl HandlerExecutor for SandboxHandler {
    async fn on_message(&self, ctx: MessageCtx) -> Result<(), HbotError> {
        match self.run(&ctx).await {
            Ok(()) => Ok(()),
            Err(error) => {
                // 失败必须留痕：supervisor 只会把 inbound 留在"未处理"并累计连续失败，
                // 它不写日志表。这里补一条 error 日志 + RunLog，`logs_tail` 才能回答
                // "为什么这条消息没被处理"。
                self.record_failure(&ctx, &error).await;
                Err(error)
            }
        }
    }
}

impl SandboxHandler {
    /// 合成这条消息的功能包快照：本会话覆盖 > Bot 默认 > 清单默认。
    ///
    /// 没有功能包的项目不查库；有功能包时一次 db 线程任务同时读两层状态，
    /// 与写同序。清单里已经没有的孤儿行直接忽略，避免删掉功能包后 UI 还显示它。
    async fn feature_states(
        &self,
        project: &hbot_code::CompiledProject,
        ctx: &MessageCtx,
    ) -> Result<Vec<hbot_code::FeatureState>, HbotError> {
        let registry = project.features();
        if registry.is_empty() {
            return Ok(Vec::new());
        }
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let conversation_id = ctx.conversation_id();
        let (session_rows, default_rows) = tokio::task::spawn_blocking(move || {
            let session_rows = store.list_bot_features(&bot_id, &conversation_id)?;
            let default_rows = store.list_bot_feature_defaults(&bot_id)?;
            Ok::<_, hbot_store::StoreError>((session_rows, default_rows))
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "读取功能包状态的任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?
        .map_err(store_failed)?;
        Ok(merge_feature_states(registry, session_rows, default_rows))
    }

    /// 这条消息是否唤醒了一个等待；命中就返回它（`claim` 是一条 SQL，改状态与返回同一句）。
    ///
    /// 没装配等待端口、或清单没声明 `state.session` 时直接返回 `None`：那是「这个项目
    /// 不用等待」，不是错误。
    async fn claim_wait(&self, ctx: &MessageCtx) -> Result<Option<hbot_core::WaitHit>, HbotError> {
        if self.waits.is_none() && !declared_session(&self.project_root) {
            return Ok(None);
        }
        if !declared_session(&self.project_root) {
            return Ok(None);
        }
        let store = Arc::clone(&self.store);
        let bot_id = self.bot_id;
        let conversation_id = ctx.conversation_id();
        let sender_id = ctx.message.sender_id.clone();
        let message_id = ctx.message_id().to_string();
        let at = self.clock.now().unix_millis();
        let hit = tokio::task::spawn_blocking(move || {
            store.claim_wait(&bot_id, &conversation_id, &sender_id, &message_id, at)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!(
                "唤醒等待的任务失败（bot {}）：{error}",
                self.bot_id
            ))
        })?;
        let hit = hit.map_err(store_failed)?;
        Ok(hit.map(|row| hbot_core::WaitHit {
            id: row.id,
            key: row.key,
            prompt: row.prompt,
            owner: row.owner,
        }))
    }

    /// 跑一次 `onResume(ctx, message)`：等待被这条消息唤醒之后的路。
    ///
    /// 与 `on_message` 的差别只有钩子和 ctx：预算、日志落库、回复交付、崩溃预算都走
    /// 同一套（回复同样经 `replies` 通道进 outbox，`reply_to` 恒为 `None` —— 主动
    /// 消息不得冒用旧事件）。
    async fn resume(
        &self,
        ctx: &MessageCtx,
        event: &serde_json::Value,
        hit: hbot_core::WaitHit,
    ) -> Result<(), HbotError> {
        let payload = event.to_string();
        let conversation = ctx.conversation.external_id.clone();
        let (fingerprint, project) = self.compiled().await?;
        let index = stable_index(&ctx.conversation_id().to_string(), self.workers.len());
        let mut guard = self.worker(index, &fingerprint, &project).await?;
        let sandbox = guard
            .as_ref()
            .map(|worker| Arc::clone(&worker.sandbox))
            .ok_or_else(|| HbotError::internal("worker 槽位在持有期间被清空"))?;
        let wait_key = hit.key.clone();
        let dispatched = tokio::task::spawn_blocking(move || {
            sandbox.dispatch_resume_collecting(&payload, &hit.key, &hit.prompt, Some(conversation))
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!("恢复派发任务失败（bot {}）：{error}", self.bot_id))
        })?;

        match dispatched {
            Ok(outcome) => {
                lock(&self.hot).record_success();
                self.note_memory(index, outcome.memory);
                self.record_logs(outcome.logs).await;
                // 恢复事件的 `reply_to` 恒为 `None`：这条回复回答的是**之前**那次提问，
                // 冒用当前消息的 ID 会把它绑到一条错误的引用上。
                self.deliver_resume_replies(ctx, outcome.replies).await?;
                Ok(())
            }
            Err(failure) => {
                let mapped = remap_error(&failure.error, &project);
                let crash = is_crash_class(&failure.error);
                if crash {
                    self.isolate_stopped(index);
                }
                // 崩溃类的 isolate 已经不可用：清空槽位后再去阻塞线程里 drop。
                let dead = if crash { guard.take() } else { None };
                drop(guard);
                self.record_logs(failure.logs).await;
                if let Some(dead) = dead {
                    release_isolate(dead).await;
                }
                if crash {
                    self.record_crash(&fingerprint).await;
                }
                tracing::warn!(
                    bot = %self.bot_id,
                    wait = %wait_key,
                    error = %mapped,
                    "恢复钩子执行失败"
                );
                Err(mapped)
            }
        }
    }

    /// 把恢复产出的回复交给 outbox（`reply_to = None`）。
    async fn deliver_resume_replies(
        &self,
        ctx: &MessageCtx,
        replies: Vec<String>,
    ) -> Result<(), HbotError> {
        for text in replies {
            let request = OutboundRequest {
                conversation: ctx.conversation.clone(),
                text,
                reply_to: None,
                attachment: None,
                keyboard: None,
            };
            self.replies.send(request).await.map_err(|_| {
                HbotError::internal(format!(
                    "回复通道已关闭（bot {}）：supervisor 已停止，这条恢复回复没有进入 outbox",
                    self.bot_id
                ))
            })?;
        }
        Ok(())
    }
    /// 一条消息的完整处理：编译 → 取 worker → dispatch → 日志 → 回复。
    async fn run(&self, ctx: &MessageCtx) -> Result<(), HbotError> {
        let (fingerprint, project) = self.compiled().await?;
        // 事件对象的唯一拼装在 `hbot-bot::event_json`（生产与回放共用）。
        let mut event = event_json(&EventSource {
            bot_id: ctx.bot_id,
            conversation_id: ctx.conversation_id(),
            message_id: ctx.message_id(),
            external_id: ctx.external_id(),
            sender_id: &ctx.message.sender_id,
            text: ctx.text(),
            kind: ctx.conversation_kind(),
            conversation_external_id: &ctx.conversation.external_id,
            received_at: ctx.received_at(),
            payload: ctx.payload(),
        });
        let features = self.feature_states(&project, ctx).await?;
        if !features.is_empty() {
            // 命令路由只对普通消息生效：群事件的 `text` 可能是入群申请附言，不能
            // 因为附言恰好以某个命令开头就触发功能包。
            if ctx.is_message() {
                let command = hbot_code::route_command(ctx.text().unwrap_or(""), &features);
                if let Some(command) = &command
                    && let Some(manifest) = project.features().get(&command.feature_id)
                {
                    let decision = self.feature_limits.check(
                        &command.feature_id,
                        &ctx.conversation_id().to_string(),
                        &ctx.message.sender_id,
                        manifest.rate_limit,
                        self.clock.now().unix_millis(),
                    );
                    if decision == hbot_code::RateDecision::Limited {
                        let line = format!(
                            "功能 `{}` 命令 `{}` 触发宿主限流，本条消息未进入功能包",
                            command.feature_id, command.name
                        );
                        tracing::warn!(
                            bot = %self.bot_id,
                            feature = %command.feature_id,
                            sender = %ctx.message.sender_id,
                            "功能包命令触发限流"
                        );
                        self.record_logs(vec![line]).await;
                        self.deliver_replies(
                            ctx,
                            vec![FEATURE_RATE_LIMIT_REPLY.to_owned()],
                            vec![None],
                        )
                        .await?;
                        return Ok(());
                    }
                }
                if let Some(command) = command {
                    event["command"] = serde_json::json!({
                        "featureId": command.feature_id,
                        "name": command.name,
                        "args": command.args,
                        "raw": command.raw,
                    });
                }
            }
            event["features"] = serde_json::to_value(&features).map_err(|error| {
                HbotError::internal(format!(
                    "功能包快照无法序列化（bot {}）：{error}",
                    self.bot_id
                ))
            })?;
        }
        // **唤醒优先于 onMessage**：这条消息可能正是某个等待在等的那一句。
        //
        // 顺序不能反：先跑 `onMessage` 会让「用户在回答一个提问」与「用户发起新话题」
        // 走同一条路，而这两件事该做的事通常相反。命中之后就**不再**叫 `onMessage` ——
        // 一次唤醒只该唤醒一次（`claim_wait` 是一条 SQL，所以重投的消息也不会双唤醒）。
        //
        // 群事件没有可回复的文本，不能唤醒等待；它们仍走同一次 dispatch，由功能包按
        // `ctx.eventType` 分支处理。
        if ctx.is_message()
            && let Some(hit) = self.claim_wait(ctx).await?
        {
            return self.resume(ctx, &event, hit).await;
        }
        let conversation_id = ctx.conversation_id();
        let worker_index = stable_index(&conversation_id.to_string(), self.workers.len());

        let mut guard = self.worker(worker_index, &fingerprint, &project).await?;
        let sandbox = guard
            .as_ref()
            .map(|worker| Arc::clone(&worker.sandbox))
            .ok_or_else(|| HbotError::internal("worker 槽位在持有期间被清空"))?;

        let started = Instant::now();
        let bot_id = self.bot_id;
        let debug = Arc::clone(&self.debug);
        let events = Arc::clone(&self.events);
        // **没有断点就不 arm**：`dispatch_with_debug(Some(sink))` 会让隔离区里的
        // `__hbot_dbg` 为真，每条语句都走一次探针（probe-dense handler 实测 4.64×）。
        // 平时不给 sink，探针快路径退化成一次全局读（≈release），断点是"要用才付钱"。
        let has_breakpoints = !self.debug.breakpoints_of(&bot_id).is_empty();
        let dispatched = tokio::task::spawn_blocking(move || {
            // 守卫活到 dispatch 结束：调用方在 await 期间一直持有槽位锁，所以这里不会
            // 有第二个 dispatch 抢同一个 isolate（见本模块第 2 条硬约束）。
            //
            // **sink 必须在 blocking 线程里构造并使用**：`DebugSink::paused` 会同步阻塞
            // 到用户在 UI 点"继续"或 5 分钟超时。放到 reactor 线程上就绪会被钉死 5 分钟
            // （症状是整个应用没反应，而不是这个 bot 不回话）——见 `app::debug::sink`
            // 的模块文档「线程约束」。
            if !has_breakpoints {
                // `*_collecting`：失败路径也要拿回 handler 已经写出的 `ctx.log` 行，
                // 否则用户看到的是"我的 bot 出错了，但出错前那三行 log 一条都没有"。
                return sandbox.dispatch_collecting(&event);
            }
            let sink = BotDebugSink::new(bot_id, debug, events);
            let sink: Option<&dyn hbot_core::debug::DebugSink> = Some(&sink);
            sandbox.dispatch_with_debug_collecting(&event, sink)
        })
        .await
        .map_err(|error| {
            HbotError::internal(format!("dispatch 任务失败（bot {}）：{error}", self.bot_id))
        })?;
        let outcome = match dispatched {
            Ok(outcome) => {
                self.note_memory(worker_index, outcome.memory);
                drop(guard);
                lock(&self.hot).record_success();
                outcome
            }
            Err(failure) => {
                let mapped = remap_error(&failure.error, &project);
                let crash = is_crash_class(&failure.error);
                if crash {
                    self.isolate_stopped(worker_index);
                }
                // 崩溃类的 isolate 已经不可用：必须丢掉，否则下一条消息继续撞同一个死运行时。
                // 先把槽位清空、放开槽位锁，再去阻塞线程里 drop（isolate 的 Drop 会 join
                // 它的 OS 线程，不能在 reactor 线程上做，也不能持锁做）。
                let dead = if crash { guard.take() } else { None };
                drop(guard);
                // **失败路径也要落日志**，而且必须排在错误行之前：`on_message` 在
                // `run` 返回 Err 之后才写 "消息 … 处理失败" 那行，这里先 await 完
                // `record_logs`，日志表与 `RunLog` 流里"出错前打的那几行"就天然在前，
                // 用户读到的因果顺序才是对的。
                self.record_logs(failure.logs).await;
                if let Some(dead) = dead {
                    release_isolate(dead).await;
                }
                if crash {
                    self.record_crash(&fingerprint).await;
                }
                tracing::warn!(
                    bot = %self.bot_id,
                    conversation = %conversation_id,
                    elapsed_ms = started.elapsed().as_millis(),
                    error = %mapped,
                    "handler 执行失败"
                );
                return Err(mapped);
            }
        };

        let reply_count = outcome.replies.len();
        let keyboards = outcome.keyboards;
        // 先落日志（诊据），再交付回复：回复进 outbox 后 RecordingHandler 才会标记
        // inbound 已处理，所以这两步的顺序是 "证据先于结果"。
        self.record_logs(outcome.logs).await;
        self.deliver_replies(ctx, outcome.replies, keyboards)
            .await?;

        tracing::debug!(
            bot = %self.bot_id,
            conversation = %conversation_id,
            replies = reply_count,
            elapsed_ms = started.elapsed().as_millis(),
            "handler 执行完成"
        );
        Ok(())
    }

    /// 把一次失败写成一行 `error` 日志，并推 `RunLog`（供 `logs_tail` 与 UI 查看）。
    async fn record_failure(&self, ctx: &MessageCtx, error: &HbotError) {
        self.record_error_line(format!("消息 {} 处理失败：{error}", ctx.message_id()))
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_feature(root: &std::path::Path, id: &str, default_enabled: bool, commands: &str) {
        let dir = root.join("src/features").join(id);
        std::fs::create_dir_all(&dir).expect("建功能包目录");
        std::fs::write(
            dir.join("feature.json"),
            format!(
                r#"{{"id":"{id}","defaultEnabled":{default_enabled},"commands":[{commands}]}}"#
            ),
        )
        .expect("写清单");
    }

    fn row(feature_id: &str, enabled: bool, config_json: &str) -> hbot_store::BotFeatureRow {
        hbot_store::BotFeatureRow {
            bot_id: "00000000-0000-0000-0000-000000000001"
                .parse()
                .expect("bot id"),
            conversation_id: "00000000-0000-0000-0000-000000000002"
                .parse()
                .expect("conversation id"),
            feature_id: feature_id.to_owned(),
            enabled,
            config_json: config_json.to_owned(),
            updated_at: 1_700_000_000_000,
        }
    }

    fn default_row(
        feature_id: &str,
        enabled: bool,
        config_json: &str,
    ) -> hbot_store::BotFeatureDefaultRow {
        hbot_store::BotFeatureDefaultRow {
            bot_id: "00000000-0000-0000-0000-000000000001"
                .parse()
                .expect("bot id"),
            feature_id: feature_id.to_owned(),
            enabled,
            config_json: config_json.to_owned(),
            updated_at: 1_700_000_000_000,
        }
    }

    #[test]
    fn merge_feature_states_prefers_session_then_bot_then_manifest() {
        let root = std::env::temp_dir().join(format!(
            "hbot-merge-features-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        write_feature(&root, "checkin", true, r#""签到""#);
        write_feature(&root, "rules", false, r#""规则""#);
        write_feature(&root, "weather", false, r#""天气""#);
        let registry = hbot_code::FeatureRegistry::load(&root).expect("加载清单");

        let states = merge_feature_states(
            &registry,
            vec![
                // 本会话覆盖压过 Bot 默认。
                row("checkin", false, r#"{"pointsPerDay":5}"#),
                // 不是对象 → 回落到 Bot 默认配置。
                row("rules", true, r#"["not","an","object"]"#),
                // 清单里已经删掉的包 → 忽略。
                row("gone", true, r#"{"x":1}"#),
            ],
            vec![
                // 被会话覆盖压住，但配置仍应作为回退层存在。
                default_row("checkin", true, r#"{"coins":2}"#),
                // 没有会话行时生效；坏配置回落到 `{}`。
                default_row("rules", true, r#"["not","an","object"]"#),
                // 没有会话行时用 Bot 默认配置。
                default_row("weather", false, r#"{"city":"宿州"}"#),
                // 孤儿默认也不能进快照。
                default_row("gone", true, r#"{"x":2}"#),
            ],
        );
        std::fs::remove_dir_all(&root).ok();

        assert_eq!(states.len(), 3, "孤儿行不能出现在快照里");
        assert_eq!(states[0].id, "checkin");
        assert!(!states[0].enabled);
        assert_eq!(states[0].config, serde_json::json!({ "pointsPerDay": 5 }));
        assert_eq!(states[1].id, "rules");
        assert!(states[1].enabled);
        assert_eq!(states[1].config, serde_json::json!({}));
        assert_eq!(states[2].id, "weather");
        assert!(!states[2].enabled);
        assert_eq!(states[2].config, serde_json::json!({ "city": "宿州" }));
    }
}
