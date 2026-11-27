//! Agent 运行账本（`agent_run_ledger`）。
//!
//! 数据源就是 `logs` 表里 `source = 'agent'` 的行，不新建一张运行表：工具成功/失败、
//! 整轮失败/取消、每次请求的 token 用量都已经由 [`super::log`] 写成一行，这里只按
//! 会话短前缀做聚合。
//!
//! 已知边界（必须让 UI 知道）：日志行只有 `[session 3f2a1b9c…]` 前缀，没有完整
//! `session_id`，所以账本不能直接“恢复会话”，也不能把短前缀当成 `agent_send` 的入参。

use std::collections::BTreeMap;

use hbot_core::HbotError;
use hbot_store::LogRow;

use crate::app::AppState;
use crate::dto::{AgentRunLedger, AgentRunLedgerEntry};

/// 账本最多扫描多少条 Agent 日志；再老的行不进这一次聚合。
pub const MAX_SCAN_LINES: u32 = 5000;

/// 单次最多返回多少个会话。
pub const MAX_ENTRIES: u32 = 100;

/// 从日志行聚合；`limit` 由调用方校验（1..=100）。
pub async fn ledger(state: &AppState, limit: u32) -> Result<AgentRunLedger, HbotError> {
    let rows = state
        .store()
        .list_logs(None, MAX_SCAN_LINES)
        .map_err(crate::app::store_failed)?;
    Ok(aggregate(rows, limit))
}

/// 纯函数：便于测试，不碰库。
#[must_use]
pub fn aggregate(rows: Vec<LogRow>, limit: u32) -> AgentRunLedger {
    let mut entries: BTreeMap<String, AgentRunLedgerEntry> = BTreeMap::new();
    let mut scanned = 0u32;
    for row in rows {
        if row.source != "agent" {
            continue;
        }
        let Some(session) = session_of(&row.line) else {
            continue;
        };
        scanned = scanned.saturating_add(1);
        let entry = entries
            .entry(session.clone())
            .or_insert_with(|| AgentRunLedgerEntry {
                session,
                last_at: hbot_core::Timestamp::from_unix_millis(row.at),
                lines: 0,
                tool_ok: 0,
                tool_failed: 0,
                turn_failures: 0,
                cancellations: 0,
                prompt_tokens: 0,
                completion_tokens: 0,
                total_tokens: 0,
                last_error: None,
            });
        entry.lines = entry.lines.saturating_add(1);
        if row.at > entry.last_at.unix_millis() {
            entry.last_at = hbot_core::Timestamp::from_unix_millis(row.at);
        }
        let body = strip_session(&row.line);
        if body.starts_with("agent 工具 ") {
            if body.contains("失败") {
                entry.tool_failed = entry.tool_failed.saturating_add(1);
            } else if body.contains("成功") {
                entry.tool_ok = entry.tool_ok.saturating_add(1);
            }
        } else if let Some(reason) = body.strip_prefix("agent 本轮失败：") {
            entry.turn_failures = entry.turn_failures.saturating_add(1);
            entry.last_error = Some(reason.to_owned());
        } else if body.starts_with("agent 本轮已取消") {
            entry.cancellations = entry.cancellations.saturating_add(1);
        } else if let Some(rest) = body.strip_prefix("agent usage ") {
            let (prompt, completion, total) = usage_of(rest);
            entry.prompt_tokens = entry.prompt_tokens.saturating_add(prompt);
            entry.completion_tokens = entry.completion_tokens.saturating_add(completion);
            entry.total_tokens = entry.total_tokens.saturating_add(total);
        }
    }
    let mut entries: Vec<AgentRunLedgerEntry> = entries.into_values().collect();
    entries.sort_by(|left, right| {
        right
            .last_at
            .cmp(&left.last_at)
            .then(left.session.cmp(&right.session))
    });
    entries.truncate(limit as usize);
    AgentRunLedger { entries, scanned }
}

/// 取 `[session abcdef12…] ` 里的短前缀；不是 Agent 前缀的行返回 `None`。
fn session_of(line: &str) -> Option<String> {
    let rest = line.strip_prefix("[session ")?;
    let end = rest.find(']')?;
    let session = rest[..end].trim_end_matches('…').trim();
    if session.is_empty() {
        None
    } else {
        Some(session.to_owned())
    }
}

fn strip_session(line: &str) -> &str {
    match line.find("] ") {
        Some(index) => &line[index + 2..],
        None => line,
    }
}

fn usage_of(rest: &str) -> (u64, u64, u64) {
    let mut prompt = 0;
    let mut completion = 0;
    let mut total = 0;
    for part in rest.split_whitespace() {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let parsed = value.parse::<u64>().unwrap_or(0);
        match key {
            "prompt" => prompt = parsed,
            "completion" => completion = parsed,
            "total" => total = parsed,
            _ => {}
        }
    }
    if total == 0 {
        total = prompt.saturating_add(completion);
    }
    (prompt, completion, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(at: i64, line: &str) -> LogRow {
        LogRow {
            id: at,
            bot_id: None,
            level: "info".to_owned(),
            line: line.to_owned(),
            at,
            source: "agent".to_owned(),
        }
    }

    #[test]
    fn aggregates_tools_failures_and_tokens_by_session_prefix() {
        let rows = vec![
            row(
                10,
                "[session abcdef12…] agent 工具 read_file 成功（3 ms）参数 {}",
            ),
            row(
                11,
                "[session abcdef12…] agent 工具 write_file 失败（5 ms）参数 {} 输出 x",
            ),
            row(
                12,
                "[session abcdef12…] agent usage prompt=10 completion=5 total=15",
            ),
            row(
                13,
                "[session abcdef12…] agent usage prompt=2 completion=3 total=5",
            ),
            row(14, "[session abcdef12…] agent 本轮失败：provider 超时"),
            row(15, "[session 99999999…] agent 本轮已取消"),
            row(16, "bot 日志不是 agent 行"),
        ];
        let ledger = aggregate(rows, 10);
        assert_eq!(ledger.entries.len(), 2);
        assert_eq!(ledger.entries[0].session, "99999999");
        assert_eq!(ledger.entries[0].cancellations, 1);
        assert_eq!(ledger.entries[1].session, "abcdef12");
        assert_eq!(ledger.entries[1].tool_ok, 1);
        assert_eq!(ledger.entries[1].tool_failed, 1);
        assert_eq!(ledger.entries[1].turn_failures, 1);
        assert_eq!(ledger.entries[1].prompt_tokens, 12);
        assert_eq!(ledger.entries[1].completion_tokens, 8);
        assert_eq!(ledger.entries[1].total_tokens, 20);
        assert_eq!(
            ledger.entries[1].last_error.as_deref(),
            Some("provider 超时")
        );
    }

    #[test]
    fn lines_without_a_session_prefix_are_ignored() {
        let rows = vec![row(1, "agent 工具 read_file 成功（1 ms）")];
        let ledger = aggregate(rows, 10);
        assert!(ledger.entries.is_empty());
        assert_eq!(ledger.scanned, 0);
    }
}
