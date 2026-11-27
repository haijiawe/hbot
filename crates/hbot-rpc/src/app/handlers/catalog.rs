//! `platform_catalog` / `knowledge_search` / `evaluation_run` / `agent_run_ledger`。

use hbot_core::{BotId, HbotError};

use super::failed;
use crate::app::AppState;
use crate::app::services::platforms;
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
    let knowledge = state.knowledge();
    let result = state
        .blocking(move || knowledge.search(&root, &bot_id, &query, limit))
        .await;
    finish(result)
}

async fn evaluation(state: &AppState, bot_id: BotId, path: Option<String>) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：评测用例与知识源都按项目根解析路径",
        ));
    };
    let knowledge = state.knowledge();
    let result = state
        .blocking(move || knowledge.evaluate(&root, &bot_id, path.as_deref()))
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

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use hbot_core::{BotId, HbotError};

    use crate::app::services::knowledge::KnowledgeService;
    use crate::app::test_support::async_temp_state_with_project;
    use crate::dto::{EvaluationReport, KnowledgeSearchResult};

    struct FakeKnowledge {
        calls: AtomicUsize,
    }

    impl KnowledgeService for FakeKnowledge {
        fn search(
            &self,
            _root: &Path,
            bot_id: &BotId,
            query: &str,
            _limit: u32,
        ) -> Result<KnowledgeSearchResult, HbotError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(KnowledgeSearchResult {
                bot_id: *bot_id,
                query: query.to_owned(),
                sources: Vec::new(),
                hits: Vec::new(),
                scanned_chunks: 0,
            })
        }

        fn evaluate(
            &self,
            _root: &Path,
            _bot_id: &BotId,
            _path: Option<&str>,
        ) -> Result<EvaluationReport, HbotError> {
            Err(HbotError::internal("这个用例不应触发评测"))
        }
    }

    /// 命令层只做 limit 校验与端口调用；检索实现可以完全替换。
    #[tokio::test]
    async fn knowledge_search_uses_the_injected_service() {
        let (_dir, state, _project) = async_temp_state_with_project().await;
        let service = Arc::new(FakeKnowledge {
            calls: AtomicUsize::new(0),
        });
        let state = state.with_knowledge(service.clone());
        let bot_id: BotId = "00000000-0000-0000-0000-000000000000"
            .parse()
            .expect("bot id");

        let _ = super::knowledge_search(&state, bot_id, "部署".to_owned(), 3).await;
        assert_eq!(service.calls.load(Ordering::SeqCst), 1);
    }
}
