use std::sync::Arc;

use hbot_agent::{ChatMessage, SandboxMode, ToolCallRequest, ToolOutput, ToolRegistry, TurnSink};
use hbot_core::{Clock, SessionId};
use hbot_workspace::Workspace;

use crate::app::EventBus;
use crate::app::test_support::TempDir;

use super::prompt::build_system_prompt;
use super::*;

/// 测试用 `RunLog` 收集器：把 Agent 写出的每一行留在内存里供断言。
#[derive(Default)]
struct CaptureSink {
    lines: std::sync::Mutex<Vec<(String, String)>>,
}

impl RunLogSink for CaptureSink {
    fn append(&self, level: &str, line: String) {
        self.lines
            .lock()
            .expect("日志锁")
            .push((level.to_owned(), line));
    }
}

impl CaptureSink {
    fn lines(&self) -> Vec<(String, String)> {
        self.lines.lock().expect("日志锁").clone()
    }
}

fn sink_for(session_id: SessionId) -> (Arc<CaptureSink>, EventTurnSink) {
    let capture = Arc::new(CaptureSink::default());
    let sink: Arc<dyn RunLogSink> = capture.clone();
    let turn = EventTurnSink::new(
        Arc::new(EventBus::new()),
        session_id,
        Arc::new(SessionState::new()),
        Arc::new(hbot_adapters::SystemClock),
        sink,
    );
    (capture, turn)
}

fn session() -> SessionId {
    SessionId::from_uuid(uuid::Uuid::from_u128(0x44))
}

/// 一步一条：一次工具调用正好一行，带工具名 + 成功/失败 + 耗时。
///
/// "一步一条"是任务里的硬要求：写三条（开始/结束/摘要）会把 `logs_tail` 刷爆。
#[test]
fn each_tool_call_writes_exactly_one_run_log_line() {
    let (capture, mut turn) = sink_for(session());

    turn.on_tool_call(&ToolCallRequest {
        id: "call-1".to_owned(),
        name: "fs_read".to_owned(),
        arguments: serde_json::json!({ "path": "src/main.ts" }),
    });
    turn.on_tool_result("call-1", &ToolOutput::text("ok"));

    turn.on_tool_call(&ToolCallRequest {
        id: "call-2".to_owned(),
        name: "fs_write".to_owned(),
        arguments: serde_json::json!({ "path": "src/b.txt" }),
    });
    turn.on_tool_result("call-2", &ToolOutput::error("disk full"));

    let lines = capture.lines();
    assert_eq!(
        lines.len(),
        2,
        "两次工具调用只该有两行（一步一条），实际 {lines:?}"
    );
    assert_eq!(lines[0].0, "info");
    assert!(lines[0].1.contains("fs_read"), "实际 {}", lines[0].1);
    assert!(lines[0].1.contains("成功"), "实际 {}", lines[0].1);
    assert_eq!(lines[1].0, "error");
    assert!(lines[1].1.contains("fs_write"), "实际 {}", lines[1].1);
    assert!(lines[1].1.contains("失败"), "实际 {}", lines[1].1);
    assert!(lines[1].1.contains("disk full"), "失败原因要留下");
    for (_, line) in &lines {
        assert!(line.contains(" ms）"), "每行都要带耗时：{line}");
    }
}

/// 工具参数里的密钥**不许**原样进 `logs` 表。
///
/// 模型给的参数里经常夹着 `token` 字段与 `Authorization: Bearer ...`；这一层是
/// 写库前的最后一道（`logs` 表落库后会被 `logs_tail` 原样推给 UI、也会被导出）。
#[test]
fn tool_arguments_are_redacted_before_the_log_line() {
    let (capture, mut turn) = sink_for(session());
    turn.on_tool_call(&ToolCallRequest {
        id: "call-1".to_owned(),
        name: "http_fetch".to_owned(),
        arguments: serde_json::json!({
            "url": "https://example.com",
            "token": "sk-live-SECRET-123",
            "headers": { "Authorization": "Bearer abcdef123456" },
            "body": "x".repeat(500),
        }),
    });
    turn.on_tool_result("call-1", &ToolOutput::text("ok"));

    let lines = capture.lines();
    assert_eq!(lines.len(), 1);
    let line = &lines[0].1;
    assert!(!line.contains("sk-live-SECRET-123"), "密钥泄漏：{line}");
    assert!(!line.contains("abcdef123456"), "Bearer 凭据泄漏：{line}");
    assert!(
        line.contains(hbot_core::redact::REDACTED),
        "要留下脱敏标记：{line}"
    );
    assert!(line.contains("example.com"), "普通参数要保留：{line}");
}

/// 整轮失败写一行 `error`；取消写一行 `info`（取消不是故障）。
#[test]
fn failed_and_cancelled_turns_leave_a_line() {
    let (capture, turn) = sink_for(session());
    turn.log_failure("provider 401: key=sk-live-999");
    turn.log_cancel();

    let lines = capture.lines();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].0, "error");
    // `logs` 没有 session 列：会话 ID 必须体现在行前缀里。
    assert!(lines[0].1.starts_with("[session "), "{}", lines[0].1);
    assert!(lines[0].1.contains("agent 本轮失败："), "{}", lines[0].1);
    assert!(!lines[0].1.contains("sk-live-999"), "{}", lines[0].1);
    assert_eq!(lines[1].0, "info");
    assert!(lines[1].1.contains("已取消"));
    assert!(lines[1].1.starts_with("[session "), "{}", lines[1].1);
}

/// 没有对应调用的结果（乱序/重复回调）不写日志，也不能 panic。
#[test]
fn orphan_tool_results_are_ignored() {
    let (capture, mut turn) = sink_for(session());
    turn.on_tool_result("unknown", &ToolOutput::text("ok"));
    assert!(capture.lines().is_empty());
}

/// 构造时注入的落点就是 `start_turn` 读的那个字段。
#[test]
fn run_log_sink_is_injected_by_constructor() {
    let capture: Arc<dyn RunLogSink> = Arc::new(CaptureSink::default());
    let manager = AgentManager::new(
        std::env::temp_dir(),
        Arc::new(EventBus::new()),
        Arc::new(crate::app::ids::UuidIds),
        Arc::new(hbot_adapters::SystemClock),
        Arc::clone(&capture),
        None,
    );
    assert!(Arc::ptr_eq(manager.run_log_sink(), &capture));
}

#[test]
fn custom_bot_tools_appear_only_after_explicit_wiring() {
    let dir = TempDir::new("agent-custom-bot-tools");
    let workspace = Arc::new(Workspace::open(dir.path().to_path_buf()).expect("workspace"));
    let manager = AgentManager::new(
        dir.path().to_path_buf(),
        Arc::new(EventBus::new()),
        Arc::new(crate::app::ids::UuidIds),
        Arc::new(hbot_adapters::SystemClock),
        Arc::new(NullRunLogSink),
        None,
    );
    let before = manager.tool_registry(&workspace, &SandboxConfig::default());
    for name in super::custom_bots::TOOL_NAMES {
        assert!(!before.contains(name), "未接线时不该出现 {name}");
    }

    manager.set_custom_bots(Arc::new(NoopCustomBots));
    let after = manager.tool_registry(&workspace, &SandboxConfig::default());
    for name in super::custom_bots::TOOL_NAMES {
        assert!(after.contains(name), "接线后应出现 {name}");
    }
}

#[test]
fn bot_dev_tools_appear_only_after_explicit_wiring() {
    let dir = TempDir::new("agent-bot-dev-tools");
    let workspace = Arc::new(Workspace::open(dir.path().to_path_buf()).expect("workspace"));
    let manager = AgentManager::new(
        dir.path().to_path_buf(),
        Arc::new(EventBus::new()),
        Arc::new(crate::app::ids::UuidIds),
        Arc::new(hbot_adapters::SystemClock),
        Arc::new(NullRunLogSink),
        None,
    );
    let before = manager.tool_registry(&workspace, &SandboxConfig::default());
    for name in super::bot_dev::TOOL_NAMES {
        assert!(!before.contains(name), "未接线时不该出现 {name}");
    }

    manager.set_bot_dev(Arc::new(NoopBotDev));
    let after = manager.tool_registry(&workspace, &SandboxConfig::default());
    for name in super::bot_dev::TOOL_NAMES {
        assert!(after.contains(name), "接线后应出现 {name}");
    }
}

#[test]
fn bot_admin_tools_appear_only_after_explicit_wiring() {
    let dir = TempDir::new("agent-bot-admin-tools");
    let workspace = Arc::new(Workspace::open(dir.path().to_path_buf()).expect("workspace"));
    let manager = AgentManager::new(
        dir.path().to_path_buf(),
        Arc::new(EventBus::new()),
        Arc::new(crate::app::ids::UuidIds),
        Arc::new(hbot_adapters::SystemClock),
        Arc::new(NullRunLogSink),
        None,
    );
    let before = manager.tool_registry(&workspace, &SandboxConfig::default());
    for name in super::bot_admin::TOOL_NAMES {
        assert!(!before.contains(name), "未接线时不该出现 {name}");
    }

    manager.set_bot_admin(Arc::new(NoopBotAdmin));
    let after = manager.tool_registry(&workspace, &SandboxConfig::default());
    for name in super::bot_admin::TOOL_NAMES {
        assert!(after.contains(name), "接线后应出现 {name}");
    }
}

struct NoopBotAdmin;

#[async_trait::async_trait]
impl super::bot_admin::BotAdminControl for NoopBotAdmin {
    async fn list(&self) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn create(
        &self,
        _request: super::bot_admin::CreateRequest,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn update(
        &self,
        _request: super::bot_admin::UpdateRequest,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn start(
        &self,
        _bot_id: hbot_core::BotId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn stop(
        &self,
        _bot_id: hbot_core::BotId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn delete(
        &self,
        _bot_id: hbot_core::BotId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }
}

struct NoopBotDev;

#[async_trait::async_trait]
impl super::bot_dev::BotDevControl for NoopBotDev {
    async fn diagnostics(
        &self,
        _path: Option<String>,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn conversations(
        &self,
        _bot_id: hbot_core::BotId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn features(
        &self,
        _bot_id: hbot_core::BotId,
        _conversation_id: hbot_core::ConversationId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn feature_set(
        &self,
        _bot_id: hbot_core::BotId,
        _conversation_id: hbot_core::ConversationId,
        _feature_id: String,
        _enabled: bool,
        _config: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn inject(
        &self,
        _bot_id: hbot_core::BotId,
        _conversation_id: hbot_core::ConversationId,
        _text: String,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn runtime(
        &self,
        _bot_id: hbot_core::BotId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn logs(
        &self,
        _bot_id: hbot_core::BotId,
        _limit: usize,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn chat(
        &self,
        _bot_id: hbot_core::BotId,
        _messages: Vec<crate::dto::BotChatMessage>,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn model_test(
        &self,
        _bot_id: hbot_core::BotId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn roleplay_get(
        &self,
        _bot_id: hbot_core::BotId,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn roleplay_set(
        &self,
        _bot_id: hbot_core::BotId,
        _patch: serde_json::Value,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn memory_list(
        &self,
        _bot_id: hbot_core::BotId,
        _query: Option<String>,
        _limit: usize,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn memory_write(
        &self,
        _bot_id: hbot_core::BotId,
        _patch: serde_json::Value,
    ) -> Result<serde_json::Value, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }
}

struct NoopCustomBots;

#[async_trait::async_trait]
impl super::custom_bots::CustomBotControl for NoopCustomBots {
    async fn create(
        &self,
        _request: super::custom_bots::CreateRequest,
    ) -> Result<super::custom_bots::CreateResult, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn update(
        &self,
        _request: super::custom_bots::UpdateRequest,
    ) -> Result<super::custom_bots::UpdateResult, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn start(
        &self,
        _reference: &str,
    ) -> Result<super::custom_bots::StartResult, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn stop(
        &self,
        _reference: &str,
    ) -> Result<super::custom_bots::StopResult, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn validate(
        &self,
        _reference: &str,
    ) -> Result<super::custom_bots::ValidateResult, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn delete(
        &self,
        _reference: &str,
    ) -> Result<super::custom_bots::DeleteResult, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }

    async fn probe(
        &self,
        _reference: &str,
        _text: String,
    ) -> Result<super::custom_bots::ProbeResult, hbot_core::HbotError> {
        Err(hbot_core::HbotError::internal("测试端口不执行"))
    }
}

#[test]
fn startup_prunes_only_when_agent_json_asks_for_it() {
    let dir = TempDir::new("agent-retention-startup");
    let clock: Arc<dyn Clock> = Arc::new(hbot_adapters::SystemClock);
    let seed = SessionRegistry::load(dir.path().to_path_buf(), Arc::clone(&clock));
    for index in 0u128..3 {
        let id = SessionId::from_uuid(uuid::Uuid::from_u128(index));
        let session = seed.get_or_create(id);
        let _ = session.begin_turn("保留清理").expect("第一轮");
        session.end_turn(
            Some(vec![
                ChatMessage::user("保留清理"),
                ChatMessage::assistant_text("好的"),
            ]),
            false,
        );
    }
    drop(seed);
    let sessions_dir = dir.path().join("agent_sessions");
    assert_eq!(
        std::fs::read_dir(&sessions_dir).expect("会话目录").count(),
        3
    );

    // 没写保留字段：启动不能删任何文件。
    let manager = AgentManager::new(
        dir.path().to_path_buf(),
        Arc::new(EventBus::new()),
        Arc::new(crate::app::ids::UuidIds),
        Arc::clone(&clock),
        Arc::new(NullRunLogSink),
        None,
    );
    assert_eq!(manager.session_summaries(10).len(), 3);
    drop(manager);

    std::fs::write(dir.path().join("agent.json"), r#"{"maxSessions": 1}"#).expect("写保留配置");
    let manager = AgentManager::new(
        dir.path().to_path_buf(),
        Arc::new(EventBus::new()),
        Arc::new(crate::app::ids::UuidIds),
        clock,
        Arc::new(NullRunLogSink),
        None,
    );
    assert_eq!(manager.session_summaries(10).len(), 1);
    assert_eq!(
        std::fs::read_dir(&sessions_dir).expect("会话目录").count(),
        1,
        "启动清理后只保留最近一条"
    );
}

fn project_with_rules(label: &str, rules: &str) -> (TempDir, Workspace) {
    let dir = TempDir::new(label);
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).expect("创建测试项目目录");
    std::fs::write(project.join(PROJECT_RULES_FILE), rules).expect("写 AGENTS.md");
    let workspace = Workspace::open(project).expect("打开测试项目");
    (dir, workspace)
}

#[test]
fn project_rules_are_injected_into_the_system_prompt() {
    let (_dir, workspace) = project_with_rules("rules", "项目规则：只改 src/。");

    let rules = read_project_rules(&workspace);
    assert_eq!(rules.as_deref(), Some("项目规则：只改 src/。"));

    let registry = ToolRegistry::default_tools();
    let prompt = build_system_prompt(
        &registry,
        &workspace,
        SandboxMode::WorkspaceWrite,
        12,
        rules,
    );
    assert!(
        prompt.contains("项目规则：只改 src/"),
        "系统提示里应带上项目规则"
    );
    assert!(
        prompt.contains(&workspace.root().display().to_string()),
        "系统提示里应带上项目根目录"
    );
    assert!(prompt.contains("write_file"), "系统提示里应列出可用工具");
}

#[test]
fn without_project_rules_nothing_is_injected() {
    let dir = TempDir::new("no-rules");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).expect("创建测试项目目录");
    let workspace = Workspace::open(project).expect("打开测试项目");

    assert!(read_project_rules(&workspace).is_none());
    let registry = ToolRegistry::default_tools();
    let prompt = build_system_prompt(&registry, &workspace, SandboxMode::WorkspaceWrite, 12, None);
    assert!(!prompt.is_empty());
}

#[test]
fn overlong_project_rules_are_truncated() {
    let rules: String = "规".repeat(MAX_PROJECT_RULES_CHARS + 100);
    let (_dir, workspace) = project_with_rules("long-rules", &rules);

    let read = read_project_rules(&workspace).expect("应当读到项目规则");
    assert!(read.ends_with("…（项目规则过长已截断）"));
    assert!(
        read.chars().count() <= MAX_PROJECT_RULES_CHARS + 32,
        "截断后长度应回到上限附近，实际 {}",
        read.chars().count()
    );
}

#[test]
fn empty_project_rules_are_ignored() {
    let (_dir, workspace) = project_with_rules("empty-rules", "   \n\t\n");
    assert!(read_project_rules(&workspace).is_none());
}
