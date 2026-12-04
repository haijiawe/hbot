use super::*;

/// db 线程主体：串行执行写与有序读，直到收到 [`StoreOp::Shutdown`] 或通道关闭。
pub(super) fn store_loop(connection: Connection, receiver: Receiver<StoreOp>) {
    while let Ok(op) = receiver.recv() {
        match op {
            StoreOp::Shutdown => break,
            StoreOp::InsertProject { project, reply } => {
                reply_send(reply, repositories::project::insert(&connection, &project));
            }
            StoreOp::GetProjectByPath { path, reply } => {
                reply_send(
                    reply,
                    repositories::project::get_by_path(&connection, &path),
                );
            }
            StoreOp::InsertBot { bot, reply } => {
                reply_send(reply, repositories::bot::insert(&connection, &bot));
            }
            StoreOp::InsertConversation {
                conversation,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::conversation::insert(&connection, &conversation),
                );
            }
            StoreOp::InsertConversationIfAbsent {
                conversation,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::conversation::insert_if_absent(&connection, &conversation),
                );
            }
            StoreOp::InsertInbound {
                message,
                sender_id,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::inbound::insert_if_new(&connection, &message, &sender_id),
                );
            }
            StoreOp::MarkInboundProcessed {
                id,
                processed_at,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::inbound::mark_processed(&connection, &id, processed_at),
                );
            }
            StoreOp::EnqueueOutbound {
                message,
                target,
                reply,
            } => {
                let outcome = repositories::outbound::enqueue(&connection, &message, &target)
                    .map(|()| message.id);
                reply_send(reply, outcome);
            }
            StoreOp::MarkOutboundSent { id, sent_at, reply } => {
                reply_send(
                    reply,
                    repositories::outbound::mark_sent(&connection, &id, sent_at),
                );
            }
            StoreOp::MarkOutboundAttempt { id, reply } => {
                reply_send(
                    reply,
                    repositories::outbound::bump_attempt(&connection, &id),
                );
            }
            StoreOp::MarkOutboundFailed {
                id,
                attempts,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::outbound::mark_failed(&connection, &id, attempts),
                );
            }
            StoreOp::AppendLog { entry, reply } => {
                reply_send(reply, repositories::log::append(&connection, &entry));
            }
            StoreOp::AppendAgentLog { entry, reply } => {
                reply_send(reply, repositories::log::append_agent(&connection, &entry));
            }
            StoreOp::RecordMetric { entry, reply } => {
                reply_send(reply, repositories::metrics::append(&connection, &entry));
            }
            StoreOp::MetricsSummary { since, reply } => {
                reply_send(reply, repositories::metrics::aggregate(&connection, since));
            }
            StoreOp::MessageTimeline {
                since,
                until,
                bucket_ms,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::metrics::message_timeline(&connection, since, until, bucket_ms),
                );
            }
            StoreOp::UpdateBotStatus {
                id,
                status,
                updated_at,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::bot::update_status(&connection, &id, &status, updated_at),
                );
            }
            StoreOp::DeleteBot { id, reply } => {
                reply_send(reply, repositories::bot::delete(&connection, &id));
            }
            StoreOp::ListPendingOutbound { limit, reply } => {
                reply_send(
                    reply,
                    repositories::outbound::list_pending(&connection, limit),
                );
            }
            StoreOp::ListPendingOutboundForBot {
                bot_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::outbound::list_pending_for_bot(&connection, &bot_id, limit),
                );
            }
            StoreOp::CountPendingOutbound { reply } => {
                reply_send(reply, repositories::outbound::count_pending(&connection));
            }
            StoreOp::GetOutbound { id, reply } => {
                reply_send(reply, repositories::outbound::get(&connection, &id));
            }
            StoreOp::ListUnprocessedInbound { limit, reply } => {
                reply_send(
                    reply,
                    repositories::inbound::list_unprocessed(&connection, limit),
                );
            }
            StoreOp::ListInboundReplay {
                bot_id,
                after,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::inbound::list_replay_for_bot(&connection, &bot_id, after, limit),
                );
            }
            StoreOp::GetConversation { id, reply } => {
                reply_send(reply, repositories::conversation::get(&connection, &id));
            }
            StoreOp::GetConversationByExternal {
                bot_id,
                external_id,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::conversation::get_by_external(&connection, &bot_id, &external_id),
                );
            }
            StoreOp::ListConversationsForBot { bot_id, reply } => {
                reply_send(
                    reply,
                    repositories::conversation::list_for_bot(&connection, &bot_id),
                );
            }
            StoreOp::GetBotStatus { id, reply } => {
                reply_send(reply, repositories::bot::get_status(&connection, &id));
            }
            StoreOp::ListLogs {
                bot_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::log::list(&connection, bot_id.as_ref(), limit),
                );
            }
            StoreOp::ListInspectionAlertStates { project_id, reply } => {
                reply_send(
                    reply,
                    repositories::alerts::list_for_project(&connection, &project_id),
                );
            }
            StoreOp::SetInspectionAlertState {
                project_id,
                bot_id,
                state,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::alerts::upsert(&connection, &project_id, &bot_id, &state),
                );
            }
            StoreOp::InsertInspectionRecovery { recovery, reply } => {
                reply_send(
                    reply,
                    repositories::alerts::insert_recovery(&connection, &recovery),
                );
            }
            StoreOp::ListInspectionRecoveries {
                project_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::alerts::list_recoveries(&connection, &project_id, limit),
                );
            }
            StoreOp::InsertInspectionNotification {
                notification,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::alerts::insert_notification(&connection, &notification),
                );
            }
            StoreOp::ListInspectionNotifications {
                project_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::alerts::list_notifications(&connection, &project_id, limit),
                );
            }
            StoreOp::InsertDeviceSession { session, reply } => {
                reply_send(
                    reply,
                    repositories::device::insert_session(&connection, &session),
                );
            }
            StoreOp::LatestDeviceSession { bot_id, reply } => {
                reply_send(
                    reply,
                    repositories::device::latest_session(&connection, &bot_id),
                );
            }
            StoreOp::UpdateDeviceSessionState {
                id,
                state,
                ended_at,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::device::update_state(&connection, &id, &state, ended_at),
                );
            }
            StoreOp::EndLiveDeviceSessions {
                bot_id,
                state,
                ended_at,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::device::end_live_sessions(&connection, &bot_id, &state, ended_at),
                );
            }
            StoreOp::AppendDeviceAudit { entry, reply } => {
                reply_send(
                    reply,
                    repositories::device::append_audit(&connection, &entry),
                );
            }
            StoreOp::ListDeviceAudit {
                bot_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::device::list_audit(&connection, &bot_id, limit),
                );
            }
            StoreOp::GetKv {
                bot_id,
                key,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::kv::get(&connection, &bot_id, &key, now),
                );
            }
            StoreOp::SetKv {
                bot_id,
                key,
                value_json,
                expires_at,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::kv::set(&connection, &bot_id, &key, &value_json, expires_at, now),
                );
            }
            StoreOp::DeleteKv { bot_id, key, reply } => {
                reply_send(reply, repositories::kv::delete(&connection, &bot_id, &key));
            }
            StoreOp::ListKv {
                bot_id,
                prefix,
                limit,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::kv::list(&connection, &bot_id, prefix.as_deref(), limit, now),
                );
            }
            StoreOp::ListKvRows {
                bot_id,
                prefix,
                limit,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::kv::list_rows(
                        &connection,
                        &bot_id,
                        prefix.as_deref(),
                        limit,
                        now,
                    ),
                );
            }
            StoreOp::SetKvMany {
                bot_id,
                entries,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::kv::set_many(&connection, &bot_id, &entries, now),
                );
            }
            StoreOp::ListBotFeatures {
                bot_id,
                conversation_id,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::feature::list(&connection, &bot_id, &conversation_id),
                );
            }
            StoreOp::SetBotFeature {
                bot_id,
                conversation_id,
                feature_id,
                enabled,
                config_json,
                updated_at,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::feature::set(
                        &connection,
                        &bot_id,
                        &conversation_id,
                        &feature_id,
                        enabled,
                        &config_json,
                        updated_at,
                    ),
                );
            }
            StoreOp::DeleteBotFeature {
                bot_id,
                conversation_id,
                feature_id,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::feature::delete(
                        &connection,
                        &bot_id,
                        &conversation_id,
                        &feature_id,
                    ),
                );
            }
            StoreOp::ListBotFeatureDefaults { bot_id, reply } => {
                reply_send(
                    reply,
                    repositories::feature::list_defaults(&connection, &bot_id),
                );
            }
            StoreOp::SetBotFeatureDefault {
                bot_id,
                feature_id,
                enabled,
                config_json,
                updated_at,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::feature::set_default(
                        &connection,
                        &bot_id,
                        &feature_id,
                        enabled,
                        &config_json,
                        updated_at,
                    ),
                );
            }
            StoreOp::DeleteBotFeatureDefault {
                bot_id,
                feature_id,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::feature::delete_default(&connection, &bot_id, &feature_id),
                );
            }
            StoreOp::FileUsage { bot_id, reply } => {
                reply_send(reply, repositories::files_usage::used(&connection, &bot_id));
            }
            StoreOp::ReserveFileUsage {
                bot_id,
                delta,
                limit,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::files_usage::reserve(&connection, &bot_id, delta, limit, now),
                );
            }
            StoreOp::ReleaseFileUsage {
                bot_id,
                delta,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::files_usage::release(&connection, &bot_id, delta, now),
                );
            }
            StoreOp::SetFileUsage {
                bot_id,
                bytes,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::files_usage::set(&connection, &bot_id, bytes, now),
                );
            }
            StoreOp::EnqueueJob { bot_id, job, reply } => {
                reply_send(
                    reply,
                    repositories::jobs::enqueue(&connection, &bot_id, &job),
                );
            }
            StoreOp::ClaimDueJobs { now, limit, reply } => {
                reply_send(
                    reply,
                    repositories::jobs::claim_due(&connection, now, limit),
                );
            }
            StoreOp::ClaimDueJobsForBot {
                bot_id,
                now,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::jobs::claim_due_for_bot(&connection, &bot_id, now, limit),
                );
            }
            StoreOp::GetJob { id, reply } => {
                reply_send(reply, repositories::jobs::get(&connection, &id));
            }
            StoreOp::MarkJobDone { id, now, reply } => {
                reply_send(reply, repositories::jobs::mark_done(&connection, &id, now));
            }
            StoreOp::RescheduleJob {
                id,
                next_at,
                error,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::jobs::reschedule(&connection, &id, next_at, &error, now),
                );
            }
            StoreOp::MarkJobFailed {
                id,
                error,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::jobs::mark_failed(&connection, &id, &error, now),
                );
            }
            StoreOp::RetryJob {
                bot_id,
                id,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::jobs::retry_one(&connection, &bot_id, &id, now),
                );
            }
            StoreOp::CancelJob {
                bot_id,
                id,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::jobs::cancel_one(&connection, &bot_id, &id, now),
                );
            }
            StoreOp::CancelJobsForBot { bot_id, now, reply } => {
                reply_send(
                    reply,
                    repositories::jobs::cancel_pending_for_bot(&connection, &bot_id, now),
                );
            }
            StoreOp::ResumeInterruptedJobs { now, reply } => {
                reply_send(
                    reply,
                    repositories::jobs::resume_interrupted(&connection, now),
                );
            }
            StoreOp::RegisterWait {
                bot_id,
                wait,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::waits::register(&connection, &bot_id, &wait),
                );
            }
            StoreOp::ClaimWait {
                bot_id,
                conversation_id,
                sender_id,
                message_id,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::waits::claim(
                        &connection,
                        &bot_id,
                        &conversation_id,
                        &sender_id,
                        &message_id,
                        now,
                    ),
                );
            }
            StoreOp::ExpireDueWaits {
                bot_id,
                now,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::waits::expire_due(&connection, &bot_id, now, limit),
                );
            }
            StoreOp::PromoteWaitReminders {
                bot_id,
                now,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::waits::promote_reminders(&connection, &bot_id, now, limit),
                );
            }
            StoreOp::CurrentWait {
                bot_id,
                conversation_id,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::waits::current(&connection, &bot_id, &conversation_id),
                );
            }
            StoreOp::CancelWait {
                bot_id,
                conversation_id,
                now,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::waits::cancel(&connection, &bot_id, &conversation_id, now),
                );
            }
            StoreOp::CountPendingWaitsForBot { bot_id, reply } => {
                reply_send(
                    reply,
                    repositories::waits::count_pending_for_bot(&connection, &bot_id),
                );
            }
            StoreOp::CancelWaitsForBot { bot_id, now, reply } => {
                reply_send(
                    reply,
                    repositories::waits::cancel_for_bot(&connection, &bot_id, now),
                );
            }
            StoreOp::CountActiveJobsForBot { bot_id, reply } => {
                reply_send(
                    reply,
                    repositories::jobs::count_active_for_bot(&connection, &bot_id),
                );
            }
            StoreOp::ListJobsForBot {
                bot_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::jobs::list_for_bot(&connection, &bot_id, limit),
                );
            }
            StoreOp::ListRecentJobsForBot {
                bot_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::jobs::list_recent_for_bot(&connection, &bot_id, limit),
                );
            }
            StoreOp::ListRecentWaitsForBot {
                bot_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::waits::list_recent_for_bot(&connection, &bot_id, limit),
                );
            }
            StoreOp::ListHistory {
                bot_id,
                conversation_id,
                limit,
                reply,
            } => {
                reply_send(
                    reply,
                    repositories::history::history(&connection, &bot_id, &conversation_id, limit),
                );
            }
        }
    }
    tracing::debug!("store db thread stopped");
}

/// 把结果发回调用方。接收端已消失（调用方被取消）不是错误，记 debug 即可。
fn reply_send<T>(reply: Reply<T>, result: Result<T>) {
    if reply.send(result).is_err() {
        tracing::debug!("store caller dropped the reply channel");
    }
}
