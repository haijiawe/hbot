//! `platform_catalog` / `knowledge_search` / `evaluation_run` / `agent_run_ledger`。

use hbot_core::{BotId, HbotError};

use super::failed;
use crate::app::services::knowledge;
use crate::app::{AppState, platforms};
use crate::dto::{Command, Response};

/// 知识检索的返回上限。
pub const MAX_KNOWLEDGE_HITS: u32 = 20;

/// 分派平台目录、知识检索、评测与 Agent 账本四条只读命令。
pub async fn handle(state: &AppState, command: Command) -> Response {
    match command {
        Command::PlatformCatalog => match serde_json::to_value(platforms::catalog()) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!("序列化平台目录失败：{error}"))),
        },
        Command::KnowledgeSearch {
            bot_id,
            query,
            limit,
        } => knowledge_search(state, bot_id, query, limit).await,
        Command::EvaluationRun { bot_id, path } => evaluation(state, bot_id, path).await,
        Command::AgentRunLedger { limit } => ledger(state, limit).await,
        _ => failed(HbotError::internal("catalog 命令分派到了错误的处理器")),
    }
}

async fn knowledge_search(state: &AppState, bot_id: BotId, query: String, limit: u32) -> Response {
    if limit == 0 || limit > MAX_KNOWLEDGE_HITS {
        return failed(HbotError::invalid(format!(
            "知识检索的 limit 必须在 1..={MAX_KNOWLEDGE_HITS} 之间，收到 {limit}"
        )));
    }
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid("没有打开的项目：知识源按项目根解析路径"));
    };
    let result = state
        .blocking(move || knowledge::search(&root, &bot_id, &query, limit))
        .await;
    finish(result)
}

async fn evaluation(state: &AppState, bot_id: BotId, path: Option<String>) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：评测用例与知识源都按项目根解析路径",
        ));
    };
    let result = state
        .blocking(move || knowledge::evaluate(&root, &bot_id, path.as_deref()))
        .await;
    finish(result)
}

async fn ledger(state: &AppState, limit: u32) -> Response {
    if limit == 0 || limit > crate::app::agent::ledger::MAX_ENTRIES {
        return failed(HbotError::invalid(format!(
            "Agent 账本的 limit 必须在 1..={} 之间，收到 {limit}",
            crate::app::agent::ledger::MAX_ENTRIES
        )));
    }
    finish(crate::app::agent::ledger::ledger(state, limit).await)
}

fn finish<T: serde::Serialize>(result: Result<T, HbotError>) -> Response {
    match result {
        Ok(value) => match serde_json::to_value(value) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!("序列化响应失败：{error}"))),
        },
        Err(error) => failed(error),
    }
}
