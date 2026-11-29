//! `metrics_summary` 的命令层（H-01）。
//!
//! 只读本地 `metrics` 表，把窗口聚合转成设置页能直接导出的
//! [`MetricsSummary`]；不联网、不上传、不读 prompt/回复正文。

use std::sync::Arc;

use hbot_core::{HbotError, Timestamp};

use crate::app::AppState;
use crate::dto::{Command, MetricPoint, MetricsSummary, MetricsTimeline, Response};

use super::failed;

/// 固定 30 天窗口：审计要求“上线 30 天口径”，不做可调窗口以免 UI 与导出对不上。
const WINDOW_DAYS: u32 = 30;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const HOUR_MS: u64 = 60 * 60 * 1000;

/// 分派 `metrics_summary` / `metrics_timeline`。
pub async fn handle(state: &AppState, command: Command) -> Response {
    match command {
        Command::MetricsSummary => metrics_summary(state).await,
        Command::MetricsTimeline { hours } => metrics_timeline(state, hours).await,
        other => failed(HbotError::internal(format!(
            "metrics 命令层收到不认识的命令：{other:?}"
        ))),
    }
}

async fn metrics_summary(state: &AppState) -> Response {
    let store = Arc::clone(state.store());
    let now = Timestamp::from_unix_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or_default(),
    );
    let since = now
        .unix_millis()
        .saturating_sub(i64::from(WINDOW_DAYS) * DAY_MS);
    match state
        .blocking(move || {
            store
                .metrics_summary(since)
                .map_err(|error| HbotError::internal(format!("读本地指标失败：{error}")))
        })
        .await
    {
        Ok(aggregate) => {
            let mut samples = aggregate.first_message_latency_ms;
            samples.sort_unstable();
            let view = MetricsSummary {
                generated_at: now,
                window_start: Timestamp::from_unix_millis(aggregate.since),
                window_days: WINDOW_DAYS,
                first_message_samples: u64::try_from(samples.len()).unwrap_or(u64::MAX),
                first_message_p50_ms: percentile(&samples, 50),
                first_message_p95_ms: percentile(&samples, 95),
                session_crashes: aggregate.session_crashes,
                agent_repair_attempts: aggregate.agent_repair_attempts,
                agent_repair_successes: aggregate.agent_repair_successes,
                ai_prompt_tokens: aggregate.ai_prompt_tokens,
                ai_completion_tokens: aggregate.ai_completion_tokens,
                ai_calls: aggregate.ai_calls,
            };
            match serde_json::to_value(&view) {
                Ok(value) => Response::with_data(value),
                Err(error) => failed(HbotError::internal(format!("metrics 序列化失败：{error}"))),
            }
        }
        Err(error) => failed(error),
    }
}

/// 读启动台消息曲线：按小时真实分桶，范围 1..=168 小时。
async fn metrics_timeline(state: &AppState, hours: u32) -> Response {
    if !(1..=168).contains(&hours) {
        return failed(HbotError::invalid("hours 必须在 1..=168 之间"));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default();
    let since = now.saturating_sub(i64::from(hours) * i64::try_from(HOUR_MS).unwrap_or(i64::MAX));
    let store = Arc::clone(state.store());
    match state
        .blocking(move || {
            store
                .message_timeline(since, now, HOUR_MS)
                .map_err(|error| HbotError::internal(format!("读消息曲线失败：{error}")))
        })
        .await
    {
        Ok(buckets) => {
            let points: Vec<MetricPoint> = buckets
                .into_iter()
                .map(|bucket| MetricPoint {
                    at: Timestamp::from_unix_millis(bucket.at),
                    inbound: bucket.inbound,
                    outbound: bucket.outbound,
                })
                .collect();
            let view = MetricsTimeline {
                generated_at: Timestamp::from_unix_millis(now),
                since: Timestamp::from_unix_millis(since),
                bucket_ms: HOUR_MS,
                points,
            };
            match serde_json::to_value(view) {
                Ok(value) => Response::with_data(value),
                Err(error) => failed(HbotError::internal(format!("消息曲线序列化失败：{error}"))),
            }
        }
        Err(error) => failed(error),
    }
}

/// 最近秩百分位：`ceil(p/100 * n) - 1`，小样本也给真实样本而不是插值。
fn percentile(sorted: &[u64], p: u32) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (u64::from(p) * sorted.len() as u64).div_ceil(100).max(1);
    let index = usize::try_from(rank - 1).unwrap_or(sorted.len() - 1);
    sorted.get(index.min(sorted.len() - 1)).copied()
}

#[cfg(test)]
mod tests {
    use super::percentile;

    #[test]
    fn percentile_uses_nearest_rank() {
        assert_eq!(percentile(&[], 50), None);
        assert_eq!(percentile(&[10], 50), Some(10));
        assert_eq!(percentile(&[10], 95), Some(10));
        assert_eq!(percentile(&[10, 20, 30, 40], 50), Some(20));
        assert_eq!(percentile(&[10, 20, 30, 40], 95), Some(40));
    }
}
