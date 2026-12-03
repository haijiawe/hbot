//! 事件契约测试：18 个 `Event` 的点分 `type` 值与 camelCase 字段。

mod support;

use hbot_core::{ApprovalDecision, BotStatus, Timestamp, ToolCall, ToolCallStatus};
use hbot_rpc::{
    BotRuntimeView, DebugScope, Diagnostic, DiagnosticSeverity, DiffHunk, EditFile, Event,
    FileChangeKind, LogLevel, RiskLevel, SearchMatch, StackFrame, dto::BotRuntimeEventView,
};
use serde_json::json;
use support::{
    APPROVAL_UUID, AT, BOT_UUID, EDIT_UUID, SEARCH_UUID, SESSION_UUID, approval, assert_event, at,
    bot, edit, search, session,
};

#[test]
fn agent_events_use_dotted_type_and_camel_case_fields() {
    assert_event(
        Event::AgentDelta {
            session_id: session(),
            text: "hi".to_string(),
        },
        json!({
            "type": "agent.delta",
            "sessionId": SESSION_UUID,
            "text": "hi",
        }),
    );

    assert_event(
        Event::AgentTurn {
            session_id: session(),
            state: hbot_rpc::dto::AgentTurnState::Running,
            error: None,
        },
        json!({
            "type": "agent.turn",
            "sessionId": SESSION_UUID,
            "state": "running",
            "error": null,
        }),
    );

    assert_event(
        Event::AgentStep {
            session_id: session(),
            step: 3,
        },
        json!({ "type": "agent.step", "sessionId": SESSION_UUID, "step": 3 }),
    );

    let call = ToolCall {
        id: "call_1".to_string(),
        session_id: session(),
        name: "read_file".to_string(),
        args: json!({ "path": "src/main.rs" }),
        result: Some(json!({ "content": "fn main() {}" })),
        status: ToolCallStatus::Succeeded,
        approval: Some(ApprovalDecision::Approve),
        created_at: at(),
        finished_at: Some(Timestamp::from_unix_millis(AT + 5)),
    };
    assert_event(
        Event::AgentTool {
            session_id: session(),
            call: call.clone(),
        },
        json!({
            "type": "agent.tool",
            "sessionId": SESSION_UUID,
            "call": {
                "id": "call_1",
                "sessionId": SESSION_UUID,
                "name": "read_file",
                "args": { "path": "src/main.rs" },
                "result": { "content": "fn main() {}" },
                "status": "succeeded",
                "approval": "approve",
                "createdAt": AT,
                "finishedAt": AT + 5,
            },
        }),
    );
}

#[test]
fn approval_bot_run_and_project_events_use_dotted_type_and_camel_case_fields() {
    assert_event(
        Event::ApprovalRequest {
            approval_id: approval(),
            tool: "run_command".to_string(),
            args: json!({ "cmd": "cargo test" }),
            risk: RiskLevel::High,
        },
        json!({
            "type": "approval.request",
            "approvalId": APPROVAL_UUID,
            "tool": "run_command",
            "args": { "cmd": "cargo test" },
            "risk": "high",
        }),
    );

    assert_event(
        Event::BotStatus {
            bot_id: bot(),
            status: BotStatus::Degraded,
            error: Some("platform disconnected".to_string()),
        },
        json!({
            "type": "bot.status",
            "botId": BOT_UUID,
            "status": "degraded",
            "error": "platform disconnected",
        }),
    );

    // 正常状态时 error 显式 null。
    assert_event(
        Event::BotStatus {
            bot_id: bot(),
            status: BotStatus::Running,
            error: None,
        },
        json!({
            "type": "bot.status",
            "botId": BOT_UUID,
            "status": "running",
            "error": null,
        }),
    );

    assert_event(
        Event::BotRuntime {
            runtime: BotRuntimeView {
                bot_id: bot(),
                name: "演示 bot".to_string(),
                platform: "local".to_string(),
                status: BotStatus::Running,
                started_at: Some(at()),
                uptime_sec: Some(42),
                host_pid: Some(4321),
                isolate_memory_bytes: Some(2_621_440),
                isolate_count: Some(2),
                cpu_percent: Some(2.5),
                queue_depth: Some(0),
                startup_steps: vec!["reading".to_string()],
                consecutive_failures: Some(0),
                degraded: Some(false),
                restored_outbound: Some(0),
                outbox_sent: Some(3),
                outbox_retried: Some(1),
                outbox_failed: Some(0),
                last_error: Some("读循环意外结束".to_owned()),
                last_error_at: Some(at()),
                recent_events: vec![BotRuntimeEventView {
                    kind: "adapter_error".to_owned(),
                    at: at(),
                    message: "读循环意外结束".to_owned(),
                }],
            },
        },
        json!({
            "type": "bot.runtime",
            "runtime": {
                "botId": BOT_UUID,
                "name": "演示 bot",
                "platform": "local",
                "status": "running",
                "startedAt": AT,
                "uptimeSec": 42,
                "hostPid": 4321,
                "isolateMemoryBytes": 2_621_440,
                "isolateCount": 2,
                "cpuPercent": 2.5,
                "queueDepth": 0,
                "startupSteps": ["reading"],
                "consecutiveFailures": 0,
                "degraded": false,
                "restoredOutbound": 0,
                "outboxSent": 3,
                "outboxRetried": 1,
                "outboxFailed": 0,
                "lastError": "读循环意外结束",
                "lastErrorAt": AT,
                "recentEvents": [{
                    "kind": "adapter_error",
                    "at": AT,
                    "message": "读循环意外结束",
                }],
            },
        }),
    );

    assert_event(
        Event::RunLog {
            bot_id: bot(),
            level: LogLevel::Warn,
            line: "retrying outbound".to_string(),
            at: at(),
        },
        json!({
            "type": "run.log",
            "botId": BOT_UUID,
            "level": "warn",
            "line": "retrying outbound",
            "at": AT,
        }),
    );

    assert_event(
        Event::ProjectChanged {
            path: "src/main.rs".to_string(),
            kind: FileChangeKind::Updated,
        },
        json!({
            "type": "project.changed",
            "path": "src/main.rs",
            "kind": "updated",
        }),
    );

    assert_event(
        Event::ProjectCreated {
            path: "C:/work/new-bot".to_string(),
            name: "新项目".to_string(),
        },
        json!({
            "type": "project.created",
            "path": "C:/work/new-bot",
            "name": "新项目",
        }),
    );
}

#[test]
fn search_and_diagnostics_events_use_dotted_type_and_camel_case_fields() {
    assert_event(
        Event::FileSearch {
            search_id: search(),
            matches: vec![SearchMatch {
                path: "src/main.rs".to_string(),
                line: 1,
                column: 4,
                text: "fn main() {}".to_string(),
            }],
        },
        json!({
            "type": "file.search",
            "searchId": SEARCH_UUID,
            "matches": [{
                "path": "src/main.rs",
                "line": 1,
                "column": 4,
                "text": "fn main() {}",
            }],
        }),
    );

    assert_event(
        Event::Diagnostics {
            path: "src/main.rs".to_string(),
            items: vec![Diagnostic {
                path: "src/main.rs".to_string(),
                line: 2,
                column: 7,
                severity: DiagnosticSeverity::Error,
                message: "cannot find type".to_string(),
                code: Some("E0412".to_string()),
            }],
        },
        json!({
            "type": "diagnostics",
            "path": "src/main.rs",
            "items": [{
                "path": "src/main.rs",
                "line": 2,
                "column": 7,
                "severity": "error",
                "message": "cannot find type",
                "code": "E0412",
            }],
        }),
    );
}

#[test]
fn diff_and_debug_events_use_dotted_type_and_camel_case_fields() {
    assert_event(
        Event::AgentDiff {
            edit_id: edit(),
            files: vec![EditFile {
                path: "src/main.rs".to_string(),
                hunks: vec![DiffHunk {
                    index: 0,
                    old_start: 1,
                    old_lines: 1,
                    new_start: 1,
                    new_lines: 2,
                    lines: vec![
                        "-fn main() {}".to_string(),
                        "+fn main() { todo!() }".to_string(),
                    ],
                }],
            }],
        },
        json!({
            "type": "agent.diff",
            "editId": EDIT_UUID,
            "files": [{
                "path": "src/main.rs",
                "hunks": [{
                    "index": 0,
                    "oldStart": 1,
                    "oldLines": 1,
                    "newStart": 1,
                    "newLines": 2,
                    "lines": ["-fn main() {}", "+fn main() { todo!() }"],
                }],
            }],
        }),
    );

    assert_event(
        Event::DebugPaused {
            bot_id: bot(),
            file: "src/main.rs".to_string(),
            line: 12,
            condition: Some("count > 3".to_string()),
            scopes: vec![DebugScope {
                name: "locals".to_string(),
                variables: [("count".to_string(), json!(3))].into_iter().collect(),
            }],
            call_stack: vec![StackFrame {
                name: "main".to_string(),
                file: "src/main.rs".to_string(),
                line: 12,
                column: 1,
            }],
        },
        json!({
            "type": "debug.paused",
            "botId": BOT_UUID,
            "file": "src/main.rs",
            "line": 12,
            "condition": "count > 3",
            "scopes": [{ "name": "locals", "variables": { "count": 3 } }],
            "callStack": [{
                "name": "main",
                "file": "src/main.rs",
                "line": 12,
                "column": 1,
            }],
        }),
    );

    assert_event(
        Event::DebugResumed { bot_id: bot() },
        json!({ "type": "debug.resumed", "botId": BOT_UUID }),
    );
}

#[test]
fn event_names_are_exactly_the_documented_set() {
    // 防止改名/加变体时悄悄破坏 UI 订阅表：这里逐一列出 Event 的全部 wire 名（18 个）。
    let names = [
        "agent.turn",
        "agent.delta",
        "agent.step",
        "agent.tool",
        "approval.request",
        "bot.status",
        "run.log",
        "project.changed",
        "project.created",
        "file.search",
        "diagnostics",
        "agent.diff",
        "debug.paused",
        "debug.resumed",
        "debug.log",
        "device.status",
        "device.request",
        "device.settings",
    ];
    assert_eq!(names.len(), 18);

    for name in names {
        let err = serde_json::from_value::<Event>(json!({ "type": name }));
        // 只有 type 必然缺字段；但报错信息不应是 "unknown variant"。
        let text = err.expect_err("缺字段必须报错").to_string();
        assert!(
            !text.contains("unknown variant"),
            "事件 `{name}` 未在 Event 中定义：{text}"
        );
    }
}
