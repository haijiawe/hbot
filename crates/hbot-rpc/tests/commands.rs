//! 命令契约测试：44 个 `Command` 的 `type` 值与字段名（命令一律 camelCase 字段）。

mod support;

use hbot_core::{ApprovalDecision, BotStatus};
use hbot_rpc::dto::{
    AdapterView, DeviceSettings, HostSettingsPatch, InspectionAlertAction, InspectionAlertPhase,
    InspectionBotView, InspectionNotificationView, InspectionSettingsView, InspectionSnapshot,
};
use hbot_rpc::{
    AppInfo, BotRuntimeView, BotSummary, Command, DebugBreakpoint, DirEntry, FileContent, LogLevel,
    RunLog, StepKind,
};
use serde_json::json;
use support::{
    APPROVAL_UUID, AT, BOT_UUID, CONVERSATION_UUID, EDIT_UUID, SEARCH_UUID, SESSION_UUID, approval,
    assert_camel_case_keys, assert_command, at, bot, conversation, edit, search, session,
};

/// 设置命令的样例载荷：字段全给，才能验到每个字段的 wire 名。
fn settings() -> DeviceSettings {
    DeviceSettings {
        enabled: true,
        capabilities: vec!["screen".to_string()],
        allowed_apps: vec!["notepad.exe".to_string()],
        default_minutes: 5,
        max_minutes: 30,
        max_actions_per_session: 100,
    }
}

#[test]
fn app_project_and_agent_commands_use_camel_case_fields() {
    // `type` 是变体的 snake_case；字段一律 camelCase（命令与事件统一）。
    assert_command(Command::AppInfo, json!({ "type": "app_info" }));

    assert_command(
        Command::ProjectOpen {
            path: "E:\\demo".to_string(),
        },
        json!({ "type": "project_open", "path": "E:\\demo" }),
    );

    // 新建项目：`data` 是 `ProjectSummary`（path/name/entry），不是 `AppInfo`。
    assert_command(
        Command::ProjectCreate {
            path: "E:\\demo-new".to_string(),
            name: "演示项目".to_string(),
            template: None,
            preset: None,
        },
        json!({
            "type": "project_create",
            "path": "E:\\demo-new",
            "name": "演示项目",
        }),
    );

    assert_command(
        Command::AgentSend {
            session_id: Some(session()),
            text: "你好".to_string(),
        },
        json!({
            "type": "agent_send",
            "sessionId": SESSION_UUID,
            "text": "你好",
        }),
    );

    // 新建会话：`sessionId: null`（UI 第一次发消息就是这条），核心回 `data.sessionId`。
    assert_command(
        Command::AgentSend {
            session_id: None,
            text: "你好".to_string(),
        },
        json!({
            "type": "agent_send",
            "sessionId": null,
            "text": "你好",
        }),
    );

    assert_command(
        Command::AgentCancel {
            session_id: session(),
        },
        json!({ "type": "agent_cancel", "sessionId": SESSION_UUID }),
    );

    assert_command(
        Command::AgentApprove {
            approval_id: approval(),
            decision: ApprovalDecision::Deny,
            always: false,
        },
        json!({
            "type": "agent_approve",
            "approvalId": APPROVAL_UUID,
            "decision": "deny",
            "always": false,
        }),
    );
}

#[test]
fn file_commands_use_camel_case_fields() {
    assert_command(
        Command::FileRead {
            path: "src/main.rs".to_string(),
        },
        json!({ "type": "file_read", "path": "src/main.rs" }),
    );

    assert_command(
        Command::FileWrite {
            path: "src/main.rs".to_string(),
            content: "fn main() {}".to_string(),
            base_hash: Some("sha256:abc".to_string()),
        },
        json!({
            "type": "file_write",
            "path": "src/main.rs",
            "content": "fn main() {}",
            "baseHash": "sha256:abc",
        }),
    );

    // 可选字段必须显式是 null（不省略），否则 UI 侧 union 类型会少分支。
    assert_command(
        Command::FileWrite {
            path: "src/main.rs".to_string(),
            content: String::new(),
            base_hash: None,
        },
        json!({
            "type": "file_write",
            "path": "src/main.rs",
            "content": "",
            "baseHash": null,
        }),
    );

    // 宿主级目录选择器：`path` 缺省是起点列表，所以必须显式 null。
    assert_command(
        Command::DirList { path: None },
        json!({ "type": "dir_list", "path": null }),
    );

    assert_command(
        Command::DirList {
            path: Some("C:/work/demo".to_string()),
        },
        json!({ "type": "dir_list", "path": "C:/work/demo" }),
    );

    assert_command(
        Command::FileList {
            path: "src".to_string(),
        },
        json!({ "type": "file_list", "path": "src" }),
    );

    assert_command(
        Command::FileCreate {
            path: "src/lib.rs".to_string(),
            content: "// hi\n".to_string(),
        },
        json!({
            "type": "file_create",
            "path": "src/lib.rs",
            "content": "// hi\n",
        }),
    );

    assert_command(
        Command::FileRename {
            from: "a.txt".to_string(),
            to: "b.txt".to_string(),
        },
        json!({ "type": "file_rename", "from": "a.txt", "to": "b.txt" }),
    );

    assert_command(
        Command::FileDelete {
            path: "a.txt".to_string(),
            to_trash: true,
        },
        json!({ "type": "file_delete", "path": "a.txt", "toTrash": true }),
    );
}

#[test]
fn edit_search_and_diagnostics_commands_use_camel_case_fields() {
    assert_command(
        Command::EditApply {
            edit_id: edit(),
            accept_hunks: vec![0, 2],
        },
        json!({
            "type": "edit_apply",
            "editId": EDIT_UUID,
            "acceptHunks": [0, 2],
        }),
    );

    assert_command(
        Command::EditReject { edit_id: edit() },
        json!({ "type": "edit_reject", "editId": EDIT_UUID }),
    );

    assert_command(
        Command::SearchStart {
            query: "fn main".to_string(),
            regex: false,
            globs: vec!["**/*.rs".to_string()],
        },
        json!({
            "type": "search_start",
            "query": "fn main",
            "regex": false,
            "globs": ["**/*.rs"],
        }),
    );

    assert_command(
        Command::SearchCancel {
            search_id: search(),
        },
        json!({ "type": "search_cancel", "searchId": SEARCH_UUID }),
    );

    assert_command(
        Command::Diagnostics { path: None },
        json!({ "type": "diagnostics", "path": null }),
    );
}

#[test]
fn bot_debug_and_log_commands_use_camel_case_fields() {
    assert_command(
        Command::BotStart { bot_id: bot() },
        json!({ "type": "bot_start", "botId": BOT_UUID }),
    );

    assert_command(
        Command::BotStop { bot_id: bot() },
        json!({ "type": "bot_stop", "botId": BOT_UUID }),
    );

    assert_command(
        Command::BotInject {
            bot_id: bot(),
            conversation_id: conversation(),
            text: "ping".to_string(),
        },
        json!({
            "type": "bot_inject",
            "botId": BOT_UUID,
            "conversationId": CONVERSATION_UUID,
            "text": "ping",
        }),
    );

    assert_command(
        Command::DebugSetBreakpoints {
            bot_id: bot(),
            file: "src/main.rs".to_string(),
            breakpoints: vec![
                DebugBreakpoint {
                    line: 10,
                    condition: None,
                    log: None,
                },
                DebugBreakpoint {
                    line: 20,
                    condition: Some("n % 2 === 0".to_string()),
                    log: None,
                },
            ],
        },
        json!({
            "type": "debug_set_breakpoints",
            "botId": BOT_UUID,
            "file": "src/main.rs",
            "breakpoints": [
                { "line": 10, "condition": null, "log": null },
                { "line": 20, "condition": "n % 2 === 0", "log": null },
            ],
        }),
    );

    assert_command(
        Command::DebugResume { bot_id: bot() },
        json!({ "type": "debug_resume", "botId": BOT_UUID }),
    );

    assert_command(
        Command::DebugStep {
            bot_id: bot(),
            kind: StepKind::Out,
        },
        json!({
            "type": "debug_step",
            "botId": BOT_UUID,
            "kind": "out",
        }),
    );

    assert_command(
        Command::LogsTail {
            bot_id: Some(bot()),
            limit: 200,
        },
        json!({ "type": "logs_tail", "botId": BOT_UUID, "limit": 200 }),
    );

    // `None` 是全项目视图（含 Agent 行）：wire 上必须是 null，不能省略字段。
    assert_command(
        Command::LogsTail {
            bot_id: None,
            limit: 10,
        },
        json!({ "type": "logs_tail", "botId": null, "limit": 10 }),
    );
}

#[test]
fn device_and_settings_commands_use_camel_case_fields() {
    assert_command(
        Command::DeviceStatus { bot_id: bot() },
        json!({ "type": "device_status", "botId": BOT_UUID }),
    );

    assert_command(
        Command::DeviceGrant {
            bot_id: bot(),
            sub: vec!["screen".to_string(), "ocr".to_string()],
            allowed_apps: vec!["msedge.exe".to_string()],
            minutes: Some(10),
        },
        json!({
            "type": "device_grant",
            "botId": BOT_UUID,
            "sub": ["screen", "ocr"],
            "allowedApps": ["msedge.exe"],
            "minutes": 10,
        }),
    );

    assert_command(
        Command::DeviceRevoke { bot_id: bot() },
        json!({ "type": "device_revoke", "botId": BOT_UUID }),
    );

    assert_command(
        Command::DeviceRequest {
            bot_id: bot(),
            sub: vec!["input".to_string()],
            reason: "帮我点一下同意".to_string(),
        },
        json!({
            "type": "device_request",
            "botId": BOT_UUID,
            "sub": ["input"],
            "reason": "帮我点一下同意",
        }),
    );

    // 宿主模型/沙箱设置：读命令无字段，写命令收七个可写字段（apiKey 只写不回显）。
    assert_command(Command::SettingsGet, json!({ "type": "settings_get" }));
    assert_command(
        Command::SettingsSet {
            settings: HostSettingsPatch {
                base_url: Some("https://api.example.com".to_string()),
                model: Some("m".to_string()),
                provider: Some("anthropic".to_string()),
                max_steps: Some(9),
                prompt_price_per_million: None,
                completion_price_per_million: None,
                sandbox: Some("read_only".to_string()),
                allowed_programs: Some(vec!["git".to_string()]),
                api_key: None,
            },
        },
        json!({
            "type": "settings_set",
            "settings": {
                "baseUrl": "https://api.example.com",
                "model": "m",
                "provider": "anthropic",
                "maxSteps": 9,
                "promptPricePerMillion": null,
                "completionPricePerMillion": null,
                "sandbox": "read_only",
                "allowedPrograms": ["git"],
                "apiKey": null,
            },
        }),
    );

    // 平台适配器健康度：无输入字段，结果按 bot 聚合。
    assert_command(Command::AdapterList, json!({ "type": "adapter_list" }));
    // 巡检快照：只读聚合，无输入字段。
    assert_command(
        Command::InspectionSnapshot,
        json!({ "type": "inspection_snapshot" }),
    );
    // 告警处置：`action` 是 snake_case 枚举，`silenceMinutes` 只有 silence 才需要。
    assert_command(
        Command::InspectionAlertSet {
            bot_id: bot(),
            action: InspectionAlertAction::Silence,
            silence_minutes: Some(60),
        },
        json!({
            "type": "inspection_alert_set",
            "botId": bot(),
            "action": "silence",
            "silenceMinutes": 60,
        }),
    );

    // 设置是宿主级对象：`settings` 里的六个字段一个都不能少，且都是 camelCase。
    assert_command(
        Command::DeviceSettingsGet,
        json!({ "type": "device_settings_get" }),
    );
    assert_command(
        Command::DeviceSettingsSet {
            settings: settings(),
        },
        json!({
            "type": "device_settings_set",
            "settings": {
                "enabled": true,
                "capabilities": ["screen"],
                "allowedApps": ["notepad.exe"],
                "defaultMinutes": 5,
                "maxMinutes": 30,
                "maxActionsPerSession": 100,
            },
        }),
    );
}

#[test]
fn command_fields_never_serialize_as_snake_case() {
    // 覆盖全部 43 个命令：任何一个字段漏改 camelCase 都会在这里红。
    // 与上面的形状断言重复构造是有意的——这里只关心"没有 `_` 字段名"。
    let commands = vec![
        Command::AppInfo,
        Command::ProjectOpen {
            path: "p".to_string(),
        },
        Command::ProjectCreate {
            path: "p".to_string(),
            name: "n".to_string(),
            template: None,
            preset: None,
        },
        Command::AgentSend {
            session_id: Some(session()),
            text: "t".to_string(),
        },
        Command::AgentCancel {
            session_id: session(),
        },
        Command::AgentApprove {
            approval_id: approval(),
            decision: ApprovalDecision::Approve,
            always: true,
        },
        Command::FileRead {
            path: "p".to_string(),
        },
        Command::FileWrite {
            path: "p".to_string(),
            content: "c".to_string(),
            base_hash: Some("h".to_string()),
        },
        Command::DirList { path: None },
        Command::FileList {
            path: "p".to_string(),
        },
        Command::FileCreate {
            path: "p".to_string(),
            content: "c".to_string(),
        },
        Command::FileRename {
            from: "a".to_string(),
            to: "b".to_string(),
        },
        Command::FileDelete {
            path: "p".to_string(),
            to_trash: false,
        },
        Command::EditApply {
            edit_id: edit(),
            accept_hunks: vec![1],
        },
        Command::EditReject { edit_id: edit() },
        Command::SearchStart {
            query: "q".to_string(),
            regex: true,
            globs: vec!["**/*.rs".to_string()],
        },
        Command::SearchCancel {
            search_id: search(),
        },
        Command::Diagnostics {
            path: Some("p".to_string()),
        },
        Command::BotStart { bot_id: bot() },
        Command::BotStop { bot_id: bot() },
        Command::BotInject {
            bot_id: bot(),
            conversation_id: conversation(),
            text: "t".to_string(),
        },
        Command::BotList,
        Command::BotRuntime { bot_id: bot() },
        Command::BotConversations { bot_id: bot() },
        Command::BotJobs {
            bot_id: bot(),
            limit: 25,
        },
        Command::BotWaits {
            bot_id: bot(),
            limit: 25,
        },
        Command::BotTickets {
            bot_id: bot(),
            limit: 25,
        },
        Command::BotKvList {
            bot_id: bot(),
            prefix: "rpg:".to_string(),
            limit: 25,
        },
        Command::AdapterList,
        Command::InspectionSnapshot,
        Command::InspectionAlertSet {
            bot_id: bot(),
            action: InspectionAlertAction::Ack,
            silence_minutes: None,
        },
        Command::DeviceStatus { bot_id: bot() },
        Command::DeviceGrant {
            bot_id: bot(),
            sub: vec!["screen".to_string()],
            allowed_apps: vec!["msedge.exe".to_string()],
            minutes: Some(10),
        },
        Command::DeviceRevoke { bot_id: bot() },
        Command::DeviceRequest {
            bot_id: bot(),
            sub: vec!["input".to_string()],
            reason: "r".to_string(),
        },
        Command::DeviceSettingsGet,
        Command::DeviceSettingsSet {
            settings: settings(),
        },
        Command::SettingsGet,
        Command::SettingsSet {
            settings: HostSettingsPatch {
                base_url: Some("https://api.example.com".to_string()),
                model: Some("m".to_string()),
                provider: Some("openai".to_string()),
                max_steps: Some(8),
                prompt_price_per_million: None,
                completion_price_per_million: None,
                sandbox: Some("danger".to_string()),
                allowed_programs: Some(vec!["git".to_string()]),
                api_key: None,
            },
        },
        Command::ReplayRun {
            bot_id: bot(),
            from: Some(AT),
            limit: Some(50),
        },
        Command::DebugSetBreakpoints {
            bot_id: bot(),
            file: "f".to_string(),
            breakpoints: vec![DebugBreakpoint {
                line: 1,
                condition: None,
                log: None,
            }],
        },
        Command::DebugResume { bot_id: bot() },
        Command::DebugStep {
            bot_id: bot(),
            kind: StepKind::Over,
        },
        Command::LogsTail {
            bot_id: Some(bot()),
            limit: 1,
        },
        Command::ReplaySaveFixture {
            bot_id: bot(),
            from: None,
            limit: Some(10),
            path: ".hbot/fixtures/a.json".to_string(),
        },
        Command::FixtureRun {
            bot_id: bot(),
            path: ".hbot/fixtures/a.json".to_string(),
        },
    ];
    assert_eq!(commands.len(), 46, "命令数量变化时同步这张表");

    for command in &commands {
        let value = serde_json::to_value(command).expect("ser");
        assert_camel_case_keys(&value, "command");
        // `type` 值必须仍是 snake_case（允许点分名，但命令里没有）。
        let ty = value["type"].as_str().expect("type 必须是字符串");
        assert_eq!(ty, ty.to_lowercase(), "type 值必须小写：{ty}");
    }
}

#[test]
fn command_step_kind_values() {
    for (kind, wire) in [
        (StepKind::Over, "over"),
        (StepKind::Into, "into"),
        (StepKind::Out, "out"),
    ] {
        assert_eq!(serde_json::to_value(kind).expect("ser"), json!(wire));
    }
}

#[test]
fn optional_command_fields_may_be_omitted_by_old_ui() {
    // 兼容旧 UI：不传 baseHash / path 等同 None（serde default）。
    let write: Command = serde_json::from_value(json!({
        "type": "file_write",
        "path": "a.txt",
        "content": "x",
    }))
    .expect("de");
    assert!(matches!(
        write,
        Command::FileWrite {
            base_hash: None,
            ..
        }
    ));

    let diagnostics: Command =
        serde_json::from_value(json!({ "type": "diagnostics" })).expect("de");
    assert!(matches!(diagnostics, Command::Diagnostics { path: None }));

    // `agentSend` 的 `sessionId` 也是可缺省的：不传 = 新建会话。
    let created: Command = serde_json::from_value(json!({
        "type": "agent_send",
        "text": "hi",
    }))
    .expect("de");
    assert!(matches!(
        created,
        Command::AgentSend {
            session_id: None,
            ..
        }
    ));
}

#[test]
fn commands_reject_unknown_type() {
    let err = serde_json::from_value::<Command>(json!({ "type": "does_not_exist" }));
    assert!(err.is_err(), "未知 Command 必须被拒绝");

    // 缺少必填字段也要报错，不能静默补默认值。
    let missing = serde_json::from_value::<Command>(json!({ "type": "file_read" }));
    assert!(missing.is_err(), "缺少 path 必须报错");
}

#[test]
fn command_result_types_use_camel_case() {
    // 「命令 → data 形状」表里的四个类型：字段名必须与表一致。
    let info = AppInfo {
        name: "hbot".to_string(),
        version: "0.1.0".to_string(),
        build: "build-1".to_string(),
        license: "Apache-2.0".to_string(),
        platform: "windows".to_string(),
        data_dir: "C:\\data\\hbot".to_string(),
    };
    assert_eq!(
        serde_json::to_value(&info).expect("ser"),
        json!({
            "name": "hbot",
            "version": "0.1.0",
            "build": "build-1",
            "license": "Apache-2.0",
            "platform": "windows",
            "dataDir": "C:\\data\\hbot",
        })
    );

    let content = FileContent {
        content: "fn main() {}".to_string(),
        hash: "sha256:abc".to_string(),
    };
    assert_eq!(
        serde_json::to_value(&content).expect("ser"),
        json!({ "content": "fn main() {}", "hash": "sha256:abc" })
    );

    let entry = DirEntry {
        name: "main.rs".to_string(),
        path: "src/main.rs".to_string(),
        is_dir: false,
    };
    assert_eq!(
        serde_json::to_value(&entry).expect("ser"),
        json!({ "name": "main.rs", "path": "src/main.rs", "isDir": false })
    );

    let log = RunLog {
        at: at(),
        level: LogLevel::Info,
        line: "started".to_string(),
        source: "bot".to_string(),
    };
    assert_eq!(
        serde_json::to_value(&log).expect("ser"),
        json!({ "at": AT, "level": "info", "line": "started", "source": "bot" })
    );

    // 往返，并确认没漏改的 snake_case 键。
    for value in [
        serde_json::to_value(&info).expect("ser"),
        serde_json::to_value(&content).expect("ser"),
        serde_json::to_value(&entry).expect("ser"),
        serde_json::to_value(&log).expect("ser"),
    ] {
        assert_camel_case_keys(&value, "result");
    }
    let parsed: DirEntry =
        serde_json::from_value(json!({ "name": "a", "path": "b", "isDir": true })).expect("de");
    assert!(parsed.is_dir);
}

#[test]
fn request_ids_must_be_uuid_strings() {
    // 审批/编辑/搜索的关联键都是 UUID newtype：旧的手写短 ID 必须被拒，
    // 不能在传输层默默接受字符串（否则 dispatch 拿到的类型不可靠）。
    for bad in ["appr_1", "edit_1", "search_1", "not-a-uuid", ""] {
        let edit_apply = serde_json::from_value::<Command>(json!({
            "type": "edit_apply",
            "editId": bad,
            "acceptHunks": [],
        }));
        assert!(edit_apply.is_err(), "EditApply 应拒绝 editId={bad:?}");

        let search_cancel = serde_json::from_value::<Command>(json!({
            "type": "search_cancel",
            "searchId": bad,
        }));
        assert!(
            search_cancel.is_err(),
            "SearchCancel 应拒绝 searchId={bad:?}"
        );
    }

    // 合法 UUID 仍然往返：类型 + 字段名不变。
    assert_command(
        Command::AgentApprove {
            approval_id: approval(),
            decision: ApprovalDecision::Approve,
            always: false,
        },
        json!({
            "type": "agent_approve",
            "approvalId": APPROVAL_UUID,
            "decision": "approve",
            "always": false,
        }),
    );
}

#[test]
fn bot_list_command_has_no_fields() {
    // 无字段命令：线格式里只有 `type`，多一个键都算契约漂移。
    assert_command(Command::BotList, json!({ "type": "bot_list" }));
}

#[test]
fn bot_runtime_command_and_view_wire_shape_are_exact() {
    assert_command(
        Command::BotRuntime { bot_id: bot() },
        json!({ "type": "bot_runtime", "botId": BOT_UUID }),
    );

    let view = BotRuntimeView {
        bot_id: bot(),
        name: "演示 bot".to_string(),
        platform: "local".to_string(),
        status: BotStatus::Running,
        started_at: Some(at()),
        uptime_sec: Some(42),
        host_pid: Some(4321),
        isolate_memory_bytes: Some(2_621_440),
        isolate_count: Some(1),
        cpu_percent: Some(2.5),
        queue_depth: Some(3),
        startup_steps: vec!["reading".to_string()],
        consecutive_failures: Some(0),
        degraded: Some(false),
        restored_outbound: Some(1),
        outbox_sent: Some(7),
        outbox_retried: Some(2),
        outbox_failed: Some(0),
        last_error: Some("启动失败".to_owned()),
        last_error_at: Some(at()),
        recent_events: vec![hbot_rpc::dto::BotRuntimeEventView {
            kind: "start_failed".to_owned(),
            at: at(),
            message: "启动失败".to_owned(),
        }],
    };

    let value = serde_json::to_value(&view).expect("ser");
    let object = value.as_object().expect("BotRuntimeView 必须是对象");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "botId",
            "consecutiveFailures",
            "cpuPercent",
            "degraded",
            "hostPid",
            "isolateCount",
            "isolateMemoryBytes",
            "lastError",
            "lastErrorAt",
            "name",
            "outboxFailed",
            "outboxRetried",
            "outboxSent",
            "platform",
            "queueDepth",
            "recentEvents",
            "restoredOutbound",
            "startedAt",
            "startupSteps",
            "status",
            "uptimeSec",
        ],
        "BotRuntimeView 的键集是契约"
    );
    assert_eq!(
        value,
        json!({
            "botId": BOT_UUID,
            "name": "演示 bot",
            "platform": "local",
            "status": "running",
            "startedAt": AT,
            "uptimeSec": 42,
            "hostPid": 4321,
            "isolateMemoryBytes": 2_621_440,
            "isolateCount": 1,
            "cpuPercent": 2.5,
            "queueDepth": 3,
            "startupSteps": ["reading"],
            "consecutiveFailures": 0,
            "degraded": false,
            "restoredOutbound": 1,
            "outboxSent": 7,
            "outboxRetried": 2,
            "outboxFailed": 0,
            "lastError": "启动失败",
            "lastErrorAt": AT,
            "recentEvents": [{
                "kind": "start_failed",
                "at": AT,
                "message": "启动失败",
            }],
        })
    );
    assert_camel_case_keys(&value, "botRuntimeView");
    let parsed: BotRuntimeView = serde_json::from_value(value).expect("de");
    assert_eq!(parsed, view);

    // 未运行：指标不是 0，而是 null（UI 据此显示 `—`）。
    let stopped = BotRuntimeView {
        status: BotStatus::Stopped,
        started_at: None,
        uptime_sec: None,
        isolate_memory_bytes: None,
        isolate_count: None,
        cpu_percent: None,
        queue_depth: None,
        consecutive_failures: None,
        degraded: None,
        restored_outbound: None,
        outbox_sent: None,
        outbox_retried: None,
        outbox_failed: None,
        startup_steps: vec![],
        ..view
    };
    let value = serde_json::to_value(&stopped).expect("ser");
    assert_eq!(value["uptimeSec"], json!(null));
    assert_eq!(value["isolateMemoryBytes"], json!(null));
    assert_eq!(value["isolateCount"], json!(null));
    assert_eq!(value["cpuPercent"], json!(null));
    assert_eq!(value["queueDepth"], json!(null));
    assert_eq!(value["outboxSent"], json!(null));
}

#[test]
fn inspection_snapshot_wire_shape_is_exact() {
    let snapshot = InspectionSnapshot {
        generated_at: at(),
        window: 200,
        bots: vec![InspectionBotView {
            bot_id: bot(),
            name: "演示 bot".to_string(),
            platform: "local".to_string(),
            status: BotStatus::Degraded,
            uptime_sec: Some(90),
            queue_depth: Some(2),
            consecutive_failures: Some(1),
            degraded: Some(true),
            restored_outbound: Some(3),
            recent_errors: 2,
            recent_warnings: 1,
            recent_logs: 40,
            last_log_at: Some(at()),
            last_error_at: Some(at()),
            alert_phase: InspectionAlertPhase::Acknowledged,
            acknowledged_at: Some(at()),
            silenced_until: None,
            error_threshold_hit: true,
            warning_threshold_hit: false,
            last_activity_age_sec: Some(12),
            stale: false,
            recovery_attempts: 2,
            recovery_exhausted: false,
            last_recovery_at: Some(at()),
            next_recovery_at: None,
        }],
        running: 0,
        degraded: 1,
        failing: 1,
        settings: InspectionSettingsView::default(),
        recoveries: Vec::new(),
        notifications: vec![InspectionNotificationView {
            bot_id: bot(),
            name: "演示 bot".to_string(),
            recovery_id: "recovery-1".to_string(),
            attempted_at: at(),
            attempt: 2,
            outcome: "started".to_string(),
            channel: "in_app".to_string(),
            state: "delivered".to_string(),
            error: None,
        }],
    };

    let value = serde_json::to_value(&snapshot).expect("ser");
    let mut keys: Vec<&str> = value
        .as_object()
        .expect("InspectionSnapshot 必须是对象")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "bots",
            "degraded",
            "failing",
            "generatedAt",
            "notifications",
            "recoveries",
            "running",
            "settings",
            "window"
        ],
        "InspectionSnapshot 的键集是契约"
    );

    let bot = &value["bots"][0];
    let mut bot_keys: Vec<&str> = bot
        .as_object()
        .expect("InspectionBotView 必须是对象")
        .keys()
        .map(String::as_str)
        .collect();
    bot_keys.sort_unstable();
    assert_eq!(
        bot_keys,
        [
            "acknowledgedAt",
            "alertPhase",
            "botId",
            "consecutiveFailures",
            "degraded",
            "errorThresholdHit",
            "lastActivityAgeSec",
            "lastErrorAt",
            "lastLogAt",
            "lastRecoveryAt",
            "name",
            "nextRecoveryAt",
            "platform",
            "queueDepth",
            "recentErrors",
            "recentLogs",
            "recentWarnings",
            "recoveryAttempts",
            "recoveryExhausted",
            "restoredOutbound",
            "silencedUntil",
            "stale",
            "status",
            "uptimeSec",
            "warningThresholdHit",
        ],
        "InspectionBotView 的键集是契约"
    );
    assert_eq!(bot["status"], json!("degraded"));
    assert_eq!(bot["alertPhase"], json!("acknowledged"));
    assert_eq!(bot["recentErrors"], json!(2));
    let notification = &value["notifications"][0];
    let mut notification_keys: Vec<&str> = notification
        .as_object()
        .expect("InspectionNotificationView 必须是对象")
        .keys()
        .map(String::as_str)
        .collect();
    notification_keys.sort_unstable();
    assert_eq!(
        notification_keys,
        [
            "attempt",
            "attemptedAt",
            "botId",
            "channel",
            "error",
            "name",
            "outcome",
            "recoveryId",
            "state",
        ],
        "InspectionNotificationView 的键集是契约"
    );
    assert_eq!(notification["channel"], json!("in_app"));
    assert_eq!(notification["state"], json!("delivered"));
    assert_eq!(value["window"], json!(200));

    assert_camel_case_keys(&value, "inspectionSnapshot");
    let parsed: InspectionSnapshot = serde_json::from_value(value).expect("de");
    assert_eq!(parsed, snapshot);
}

#[test]
fn bot_summary_wire_shape_is_exact() {
    // `bot_list` 的行：键集固定（少一个 UI 就漏字段，多一个说明造了库里没有的列）。
    let summary = BotSummary {
        bot_id: bot(),
        name: "演示 bot".to_string(),
        platform: "onebot11".to_string(),
        status: BotStatus::Running,
        updated_at: at(),
    };

    let value = serde_json::to_value(&summary).expect("ser");
    let object = value.as_object().expect("BotSummary 必须是对象");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["botId", "name", "platform", "status", "updatedAt"],
        "BotSummary 的键集是契约"
    );
    assert_eq!(
        value,
        json!({
            "botId": BOT_UUID,
            "name": "演示 bot",
            "platform": "onebot11",
            "status": "running",
            "updatedAt": AT,
        })
    );

    // 状态枚举与 `bot.status` 事件共用同一个 `BotStatus`：值必须是 snake_case。
    for (status, wire) in [
        (BotStatus::Stopped, "stopped"),
        (BotStatus::Starting, "starting"),
        (BotStatus::Running, "running"),
        (BotStatus::Stopping, "stopping"),
        (BotStatus::Degraded, "degraded"),
    ] {
        let mut row = summary.clone();
        row.status = status;
        let value = serde_json::to_value(&row).expect("ser");
        assert_eq!(value["status"], json!(wire));
    }

    // 往返 + 无 snake_case 键。
    assert_camel_case_keys(&value, "botSummary");
    let parsed: BotSummary = serde_json::from_value(value).expect("de");
    assert_eq!(parsed, summary);
}

#[test]
fn adapter_view_wire_shape_is_exact() {
    let view = AdapterView {
        bot_id: bot(),
        name: "演示 bot".to_string(),
        platform: "onebot11".to_string(),
        connected: Some(true),
        detail: Some("动作句柄就绪".to_string()),
        endpoint: Some("ws://127.0.0.1:3001/".to_string()),
        connections: Some(1),
        last_activity_age_sec: None,
        connect_latency_ms: Some(12),
        heartbeat_rtt_ms: Some(28),
    };
    let value = serde_json::to_value(&view).expect("ser");
    assert_eq!(
        value,
        json!({
            "botId": BOT_UUID,
            "name": "演示 bot",
            "platform": "onebot11",
            "connected": true,
            "detail": "动作句柄就绪",
            "endpoint": "ws://127.0.0.1:3001/",
            "connections": 1,
            "lastActivityAgeSec": null,
            "connectLatencyMs": 12,
            "heartbeatRttMs": 28,
        }),
        "AdapterView 的键集是契约"
    );
    assert_camel_case_keys(&value, "adapterView");
    let parsed: AdapterView = serde_json::from_value(value).expect("de");
    assert_eq!(parsed, view);
}
