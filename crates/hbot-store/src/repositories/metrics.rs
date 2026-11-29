//! `metrics` 表：本地最小指标集的写入与窗口聚合（H-01）。
//!
//! 这里只做统计，不做产品判断：指标种别与含义在 `crate::models` 的 `METRIC_*`
//! 常量里，窗口由调用方给定。查询走 db 线程（与写同序），所以刚记下的指标在下一次
//! 读里可见；数据量是每 Bot 启动一条、每次修复一条、每次 `ctx.ai` 调用三条，
//! 30 天窗口不会把 UI 拖慢。

use rusqlite::params;

use crate::error::Result;
use crate::models::{
    METRIC_AGENT_REPAIR_ATTEMPT, METRIC_AGENT_REPAIR_SUCCESS, METRIC_AI_CALLS,
    METRIC_AI_COMPLETION_TOKENS, METRIC_AI_PROMPT_TOKENS, METRIC_FIRST_MESSAGE_LATENCY_MS,
    METRIC_SESSION_CRASH, MessageBucket, MetricsAggregate, NewMetric,
};

/// 追加一条指标。
pub(crate) fn append(conn: &rusqlite::Connection, entry: &NewMetric) -> Result<()> {
    conn.execute(
        "INSERT INTO metrics (bot_id, kind, value, at) VALUES (?1, ?2, ?3, ?4)",
        params![
            entry.bot_id.map(|id| id.to_string()),
            entry.kind,
            i64::try_from(entry.value).unwrap_or(i64::MAX),
            entry.at
        ],
    )?;
    Ok(())
}

/// 读窗口内指标并聚合。
pub(crate) fn aggregate(conn: &rusqlite::Connection, since: i64) -> Result<MetricsAggregate> {
    let mut statement = conn.prepare("SELECT kind, value FROM metrics WHERE at >= ?1")?;
    let rows = statement.query_map(params![since], |row| {
        let kind: String = row.get(0)?;
        let value: i64 = row.get(1)?;
        Ok((kind, value))
    })?;
    let mut summary = MetricsAggregate {
        since,
        ..MetricsAggregate::default()
    };
    for row in rows {
        let (kind, value) = row?;
        let value = u64::try_from(value).unwrap_or(0);
        match kind.as_str() {
            METRIC_FIRST_MESSAGE_LATENCY_MS => summary.first_message_latency_ms.push(value),
            METRIC_SESSION_CRASH => {
                summary.session_crashes = summary.session_crashes.saturating_add(value.max(1))
            }
            METRIC_AGENT_REPAIR_ATTEMPT => {
                summary.agent_repair_attempts =
                    summary.agent_repair_attempts.saturating_add(value.max(1));
            }
            METRIC_AGENT_REPAIR_SUCCESS => {
                summary.agent_repair_successes =
                    summary.agent_repair_successes.saturating_add(value.max(1));
            }
            METRIC_AI_PROMPT_TOKENS => {
                summary.ai_prompt_tokens = summary.ai_prompt_tokens.saturating_add(value);
            }
            METRIC_AI_COMPLETION_TOKENS => {
                summary.ai_completion_tokens = summary.ai_completion_tokens.saturating_add(value);
            }
            METRIC_AI_CALLS => summary.ai_calls = summary.ai_calls.saturating_add(value),
            // 未知种别：不猜语义，也不悄悄当 0；留在表里供后续版本读。
            _ => {}
        }
    }
    Ok(summary)
}

/// 消息曲线：只读 `inbound` / `outbound`，按整数毫秒桶聚合。
///
/// `bucket_ms` 必须大于 0；调用方负责范围（命令层校验 1..=168 小时）。
pub(crate) fn message_timeline(
    conn: &rusqlite::Connection,
    since: i64,
    until: i64,
    bucket_ms: u64,
) -> Result<Vec<MessageBucket>> {
    let bucket = i64::try_from(bucket_ms).unwrap_or(i64::MAX).max(1);
    let mut statement = conn.prepare(
        "SELECT bucket, SUM(inbound), SUM(outbound) FROM (
            SELECT (received_at / ?1) * ?1 AS bucket, 1 AS inbound, 0 AS outbound
              FROM inbound WHERE received_at >= ?2 AND received_at < ?3
            UNION ALL
            SELECT (created_at / ?1) * ?1 AS bucket, 0 AS inbound, 1 AS outbound
              FROM outbound WHERE created_at >= ?2 AND created_at < ?3
         ) GROUP BY bucket ORDER BY bucket",
    )?;
    let rows = statement.query_map(params![bucket, since, until], |row| {
        let at: i64 = row.get(0)?;
        let inbound: i64 = row.get(1)?;
        let outbound: i64 = row.get(2)?;
        Ok(MessageBucket {
            at,
            inbound: u64::try_from(inbound).unwrap_or(0),
            outbound: u64::try_from(outbound).unwrap_or(0),
        })
    })?;
    let mut points = Vec::new();
    for row in rows {
        points.push(row?);
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metric(kind: &str, value: u64, at: i64) -> NewMetric {
        NewMetric {
            bot_id: None,
            kind: kind.to_owned(),
            value,
            at,
        }
    }

    #[test]
    fn message_timeline_counts_inbound_and_outbound_per_bucket() {
        let connection = rusqlite::Connection::open_in_memory().expect("open");
        connection
            .execute_batch(
                "CREATE TABLE inbound (received_at INTEGER NOT NULL);
                 CREATE TABLE outbound (created_at INTEGER NOT NULL);",
            )
            .expect("schema");
        for at in [1000_i64, 1100, 2000, 9000] {
            connection
                .execute("INSERT INTO inbound (received_at) VALUES (?1)", params![at])
                .expect("inbound");
        }
        for at in [1500_i64, 2500, 2600, 10000] {
            connection
                .execute("INSERT INTO outbound (created_at) VALUES (?1)", params![at])
                .expect("outbound");
        }

        let points = message_timeline(&connection, 0, 9000, 1000).expect("timeline");
        // 9000 是窗口上界（不含），10000 在窗口外；没有消息的桶不补 0。
        assert_eq!(points.len(), 2);
        assert_eq!(
            points[0],
            MessageBucket {
                at: 1000,
                inbound: 2,
                outbound: 1
            }
        );
        assert_eq!(
            points[1],
            MessageBucket {
                at: 2000,
                inbound: 1,
                outbound: 2
            }
        );
    }

    #[test]
    fn aggregate_only_reads_the_window_and_sums_known_kinds() {
        let connection = rusqlite::Connection::open_in_memory().expect("open");
        connection
            .execute_batch(
                "CREATE TABLE metrics (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    bot_id TEXT,
                    kind TEXT NOT NULL,
                    value INTEGER NOT NULL,
                    at INTEGER NOT NULL
                );",
            )
            .expect("schema");
        append(
            &connection,
            &metric(METRIC_FIRST_MESSAGE_LATENCY_MS, 12, 100),
        )
        .expect("append");
        append(
            &connection,
            &metric(METRIC_FIRST_MESSAGE_LATENCY_MS, 40, 300),
        )
        .expect("append");
        append(&connection, &metric(METRIC_SESSION_CRASH, 1, 300)).expect("append");
        append(&connection, &metric(METRIC_AGENT_REPAIR_ATTEMPT, 1, 300)).expect("append");
        append(&connection, &metric(METRIC_AGENT_REPAIR_SUCCESS, 1, 300)).expect("append");
        append(&connection, &metric(METRIC_AI_PROMPT_TOKENS, 7, 300)).expect("append");
        append(&connection, &metric(METRIC_AI_COMPLETION_TOKENS, 3, 300)).expect("append");
        append(&connection, &metric(METRIC_AI_CALLS, 1, 300)).expect("append");
        append(&connection, &metric("unknown", 99, 300)).expect("append");
        // 窗口外的那条不参与统计。
        append(&connection, &metric(METRIC_SESSION_CRASH, 1, 10)).expect("append");

        let summary = aggregate(&connection, 100).expect("aggregate");
        assert_eq!(summary.first_message_latency_ms, vec![12, 40]);
        assert_eq!(summary.session_crashes, 1);
        assert_eq!(summary.agent_repair_attempts, 1);
        assert_eq!(summary.agent_repair_successes, 1);
        assert_eq!(summary.ai_prompt_tokens, 7);
        assert_eq!(summary.ai_completion_tokens, 3);
        assert_eq!(summary.ai_calls, 1);
    }
}
