//! `platform_catalog` / `knowledge_search` / `evaluation_cases_*` / `evaluation_run` /
//! `agent_run_ledger`。

use std::path::Path;

use hbot_agent::ToolRegistry;
use hbot_core::{BotId, HbotError};

use super::failed;
use crate::app::AppState;
use crate::app::services::{knowledge, platforms};
use crate::dto::common::{EvaluationCaseView, EvaluationCasesView};
use crate::dto::{AgentToolList, AgentToolView, Command, Response};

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
        Command::EvaluationCasesRead => evaluation_cases_read(state).await,
        Command::EvaluationCasesSave { cases, base_hash } => {
            evaluation_cases_save(state, cases, base_hash).await
        }
        Command::EvaluationRun { bot_id, path } => evaluation(state, bot_id, path).await,
        Command::AgentRunLedger { limit } => ledger(state, limit).await,
        Command::AgentToolList => agent_tools(state).await,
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

async fn evaluation_cases_read(state: &AppState) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：评测用例按项目根解析路径",
        ));
    };
    let result = state.blocking(move || knowledge::read_cases(&root)).await;
    finish(result)
}
async fn evaluation_cases_save(
    state: &AppState,
    cases: Vec<EvaluationCaseView>,
    base_hash: Option<String>,
) -> Response {
    if state.project_root().is_none() {
        return failed(HbotError::invalid(
            "没有打开的项目：评测用例按项目根解析路径",
        ));
    }
    let text = match knowledge::cases_json(&cases) {
        Ok(text) => text,
        Err(error) => return failed(error),
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let base_hash = base_hash.filter(|hash| !hash.is_empty());
    let path = knowledge::DEFAULT_CASES_FILE;
    let result = state
        .blocking(move || {
            let written =
                workspace.write_internal_file(Path::new(path), &text, base_hash.as_deref())?;
            Ok::<_, HbotError>(EvaluationCasesView {
                path: path.to_owned(),
                cases,
                hash: written.hash,
            })
        })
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
    let eval_root = root.clone();
    let result = state
        .blocking(move || knowledge.evaluate(&eval_root, &bot_id, path.as_deref()))
        .await;
    let report = match result {
        Ok(report) => report,
        Err(error) => return failed(error),
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let saved_report = report.clone();
    let saved_root = root.clone();
    let at = state.clock().now();
    match state
        .blocking(move || {
            crate::app::services::evaluations::record(&saved_root, &workspace, &saved_report, at)
        })
        .await
    {
        Ok(_) => finish(Ok::<_, HbotError>(report)),
        Err(error) => failed(HbotError::internal(format!(
            "评测已完成，但摘要写入 {} 失败：{error}",
            crate::app::services::evaluations::EVALUATIONS_FILE
        ))),
    }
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

/// 按 Agent 回合的真实装配顺序列工具：内置工具 + 已启用的插件工具。
///
/// 读的是同一份 `SandboxConfig` 与同一张 `ToolRegistry`，所以命令白名单/插件过滤
/// 与回合一致；区别只是这里不执行、不审批。
async fn agent_tools(state: &AppState) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid("没有打开的项目：插件目录按项目根解析"));
    };
    let manager = std::sync::Arc::clone(state.agent());
    let result = state
        .blocking(move || -> Result<AgentToolList, HbotError> {
            let sandbox = manager.resolve_sandbox_config()?;
            let mut registry = ToolRegistry::default_tools_with_allowed_programs(
                sandbox.allowed_programs().iter().cloned(),
            );
            for tool in hbot_agent::plugins::agent_tools(
                &root,
                sandbox.allowed_programs(),
                sandbox.node_program(),
            ) {
                registry.register(tool);
            }
            let tools = registry
                .names()
                .into_iter()
                .filter_map(|name| {
                    let tool = registry.get(&name)?;
                    let source = if name.starts_with(hbot_agent::plugins::PLUGIN_ID_PREFIX) {
                        "plugin"
                    } else {
                        "builtin"
                    };
                    Some(AgentToolView {
                        name,
                        source: source.to_owned(),
                        description: tool.description().to_owned(),
                        risk: tool.risk().as_str().to_owned(),
                    })
                })
                .collect();
            Ok(AgentToolList {
                tools,
                note: Some(
                    "只列本轮会装配的工具；停用或清单坏的插件不进表，运行时仍要过沙箱、审批与能力声明。"
                        .to_owned(),
                ),
            })
        })
        .await;
    finish(result)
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
        evaluations: AtomicUsize,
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
            bot_id: &BotId,
            _path: Option<&str>,
        ) -> Result<EvaluationReport, HbotError> {
            self.evaluations.fetch_add(1, Ordering::SeqCst);
            Ok(EvaluationReport {
                bot_id: *bot_id,
                total: 2,
                passed: 1,
                failed: 1,
                cases: Vec::new(),
            })
        }
    }

    /// 工具表读取必须真的装配内置工具，而不是返回一张空表。
    #[tokio::test]
    async fn agent_tool_list_reports_builtin_tools() {
        let (_dir, state, _project) = async_temp_state_with_project().await;
        let response = super::agent_tools(&state).await;
        let data = response.into_result().expect("tool list").expect("data");
        let list: crate::dto::AgentToolList = serde_json::from_value(data).expect("shape");
        assert!(
            list.tools
                .iter()
                .any(|tool| tool.name == "read_file" && tool.source == "builtin"),
            "内置 read_file 必须在表里：{:?}",
            list.tools
        );
        assert!(
            list.tools
                .iter()
                .any(|tool| tool.name == "run_command" && tool.risk == "command"),
            "run_command 必须以 command 风险出现：{:?}",
            list.tools
        );
    }

    /// 命令层只做 limit 校验与端口调用；检索实现可以完全替换。
    #[tokio::test]
    async fn knowledge_search_uses_the_injected_service() {
        let (_dir, state, _project) = async_temp_state_with_project().await;
        let service = Arc::new(FakeKnowledge {
            calls: AtomicUsize::new(0),
            evaluations: AtomicUsize::new(0),
        });
        let state = state.with_knowledge(service.clone());
        let bot_id: BotId = "00000000-0000-0000-0000-000000000000"
            .parse()
            .expect("bot id");

        let _ = super::knowledge_search(&state, bot_id, "部署".to_owned(), 3).await;
        assert_eq!(service.calls.load(Ordering::SeqCst), 1);
    }

    /// 评测命令必须把结果摘真实写进 `.hbot/evaluations.json`，而不是只回一份易失报告。
    #[tokio::test]
    async fn evaluation_run_records_summary_file() {
        let (_dir, state, project) = async_temp_state_with_project().await;
        let service = Arc::new(FakeKnowledge {
            calls: AtomicUsize::new(0),
            evaluations: AtomicUsize::new(0),
        });
        let state = state.with_knowledge(service.clone());
        let bot_id: BotId = "00000000-0000-0000-0000-000000000000"
            .parse()
            .expect("bot id");

        let response = super::evaluation(&state, bot_id, None).await;
        response
            .into_result()
            .expect("evaluation ok")
            .expect("data");
        assert_eq!(service.evaluations.load(Ordering::SeqCst), 1);

        let raw =
            std::fs::read_to_string(project.join(".hbot/evaluations.json")).expect("摘要落盘");
        let value: serde_json::Value = serde_json::from_str(&raw).expect("json");
        let items = value["entries"].as_array().expect("entries 数组");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["botId"], bot_id.to_string());
        assert_eq!(items[0]["total"], 2);
        assert_eq!(items[0]["passed"], 1);
        assert_eq!(items[0]["failed"], 1);
    }
}
