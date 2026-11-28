use std::sync::Arc;
use std::time::Duration;

use hbot_agent::{ToolCallRequest, ToolOutput};
use hbot_core::BotId;
use hbot_core::redact::{REDACTED, is_secret_key, redact_json, redact_text};
use hbot_store::{Bot, Project, Store};
use serde_json::{Value, json};

use super::*;
use crate::app::test_support::TempDir;

fn call(name: &str, arguments: Value) -> ToolCallRequest {
    ToolCallRequest {
        id: "call-1".to_owned(),
        name: name.to_owned(),
        arguments,
    }
}

#[test]
fn bearer_tokens_are_redacted() {
    let line = redact_text("请求头 Authorization: Bearer sk-live-abcdef123456 已发送");
    assert!(!line.contains("sk-live-abcdef123456"), "实际：{line}");
    assert!(line.contains(&format!("Bearer {REDACTED}")), "实际：{line}");
    // 大小写不敏感，且不误伤普通单词。
    assert!(redact_text("BEARER   tok123456789").contains(REDACTED));
    assert_eq!(redact_text("a bearer of bad news"), "a bearer of bad news");
}

#[test]
fn secret_fields_are_redacted_by_key() {
    let value = json!({
        "token": "sk-1",
        "api_key": "sk-2",
        "client_secret": "sk-3",
        "password": "hunter2",
        "authorization": "Basic abc",
        "cookie": "sid=1",
        "path": "src/main.ts",
    });
    let redacted = redact_json(&value);
    for key in [
        "token",
        "api_key",
        "client_secret",
        "password",
        "authorization",
        "cookie",
    ] {
        assert_eq!(
            redacted[key], REDACTED,
            "`{key}` 必须整段抹掉，实际 {}",
            redacted[key]
        );
    }
    assert_eq!(redacted["path"], "src/main.ts", "普通参数不该被动");
}

/// RT-08 的写法矩阵：同一种键名写成下划线 / 连字符 / 驼峰三种风格，都必须被抹掉。
///
/// 这是 RT-08 的**回归判据**（红队用例 `f_secret_leak.rs::f06` 只覆盖下划线一族）。
/// 词内字符判据一旦把 `_` 重新算进去、或驼峰词首判定被删掉，这张表里对应的行立刻
/// 变红 —— 而它们正是「`RunLog` / `logs` 表长期可见」的那批写法。
#[test]
fn underscore_hyphen_and_camel_key_names_are_all_redacted() {
    // 值里不含任何键名片段，避免"抹掉的是值本身"这种假绿。
    let secret = "s3cr3t-9F8e7D6c";
    let lines = [
        // 下划线风格（RT-08 漏抹的那一族）
        format!("api_key={secret}"),
        format!("api_key: {secret}"),
        format!("access_token={secret}"),
        format!("OPENAI_API_KEY={secret}"),
        format!("client_secret={secret}"),
        format!("my_api_key={secret}"),
        format!("database_password={secret}"),
        format!("aws_secret_access_key={secret}"),
        format!("AWS_SECRET_ACCESS_KEY={secret}"),
        // 连字符风格
        format!("x-api-key: {secret}"),
        format!("x-auth-token={secret}"),
        format!("client-secret={secret}"),
        // 驼峰风格
        format!("apiKey={secret}"),
        format!("accessToken={secret}"),
        format!("clientSecret={secret}"),
        format!("dbPassword={secret}"),
        // 裸写法（改动前的既有效果，防止回归）
        format!("token={secret}"),
        format!("Authorization: Bearer {secret}"),
    ];
    for line in &lines {
        let redacted = redact_text(line);
        assert!(
            !redacted.contains(secret),
            "RT-08：`{line}` 的值没被抹掉 → {redacted}"
        );
        assert!(
            redacted.contains(REDACTED),
            "`{line}` 抹了但没留 `{REDACTED}` 标记 → {redacted}"
        );
    }
    // 反向：键名本身要留着（否则日志看不出是哪个字段），普通词的片段不许被误杀。
    assert_eq!(
        redact_text(&format!("api_key={secret}")),
        "api_key=<redacted>"
    );
    assert_eq!(
        redact_text(&format!("clientSecret={secret}")),
        "clientSecret=<redacted>"
    );
    for line in [
        "tokenizer=slow",
        "keywords=rust",
        "monkey=banana",
        "secret_santa",
        "passwords_are_hashed",
    ] {
        assert_eq!(redact_text(line), line, "`{line}` 不该被抹");
    }
}

#[test]
fn ordinary_keys_that_merely_contain_key_survive() {
    // `keywords` / `monkey` / `tokenizer` 都含 "key"/"token" 片段，但不是密钥。
    assert!(!is_secret_key("keywords"));
    assert!(!is_secret_key("monkey"));
    assert!(!is_secret_key("tokenizer"));
    assert!(is_secret_key("key"));
    assert!(is_secret_key("api_key"));
    assert!(is_secret_key("access-key"));
    assert!(is_secret_key("Token"));
}

#[test]
fn long_hex_runs_are_redacted_but_short_ones_survive() {
    let secret: String = "ab".repeat(32); // 64 hex 字符
    let short = "ab".repeat(10); // 20 hex 字符
    let line = redact_text(&format!("digest={secret} short={short}"));
    assert!(!line.contains(&secret), "实际：{line}");
    assert!(line.contains(REDACTED));
    assert!(line.contains(&short), "短的十六进制串（如哈希前缀）保留");
}

#[test]
fn arguments_are_redacted_then_truncated() {
    let arguments = json!({
        "path": "src/main.ts",
        "token": "sk-live-123456",
        "content": "x".repeat(2000),
    });
    let described = describe_arguments(&arguments);
    assert!(!described.contains("sk-live-123456"), "实际：{described}");
    assert!(
        described.contains(REDACTED),
        "密钥字段要留下脱敏标记（不是被整行截断吃掉）：{described}"
    );
    assert!(
        described.chars().count() <= MAX_ARG_CHARS + 1,
        "参数必须截断，实际 {}",
        described.chars().count()
    );
    // 单个值先截断：长 content 不能把 path/token 挤出同一行（否则日志只剩半截正文）。
    assert!(described.contains("src/main.ts"), "实际：{described}");
    assert!(
        described.matches('…').count() >= 1,
        "被截断的值要留省略标记：{described}"
    );
}

#[test]
fn tool_lines_carry_name_outcome_and_duration() {
    let ok = ToolOutput::text("done");
    let (level, line) = tool_result_line(
        &call("fs_read", json!({"path": "a.txt"})),
        &ok,
        Duration::from_millis(12),
    );
    assert_eq!(level, "info");
    assert!(line.contains("fs_read"), "实际：{line}");
    assert!(line.contains("成功"), "实际：{line}");
    assert!(line.contains("12 ms"), "耗时要在行里：{line}");

    let failed = ToolOutput::error("permission denied");
    let (level, line) = tool_result_line(
        &call("shell_run", json!({"command": "ls"})),
        &failed,
        Duration::from_millis(3),
    );
    assert_eq!(level, "error");
    assert!(line.contains("shell_run"));
    assert!(line.contains("失败"));
    assert!(line.contains("3 ms"));
    assert!(line.contains("permission denied"), "失败原因要留下：{line}");
}

#[test]
fn output_secrets_never_reach_the_line() {
    let secret = "f".repeat(64);
    let output = ToolOutput::text(format!("read file: token=supersecret {secret}"));
    let (_, line) = tool_result_line(
        &call("fs_read", json!({})),
        &output,
        Duration::from_millis(1),
    );
    assert!(!line.contains(&secret), "实际：{line}");
    assert!(!line.contains("supersecret"), "实际：{line}");
}

#[test]
fn turn_failure_line_is_redacted() {
    let line = turn_failure_line("provider 拒绝了请求：key=sk-live-9");
    assert!(line.starts_with("agent 本轮失败："), "实际：{line}");
    assert!(!line.contains("sk-live-9"), "实际：{line}");
}

/// 端到端：真 `Store` → Agent 行真的进了 `logs` 表，`logs_tail { bot_id: null }` 读得到，
/// 且 `logs_tail { bot_id: Some(x) }` 看不到（Agent 行不属于任何 bot）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn store_backed_sink_writes_rows_that_logs_tail_can_read() {
    let dir = TempDir::new("agent-run-log");
    let store = Arc::new(Store::open(dir.path().join("hbot.db")).expect("建库"));
    let project_id = hbot_core::ProjectId::from_uuid(uuid::Uuid::new_v4());
    let bot_id = BotId::from_uuid(uuid::Uuid::new_v4());
    store
        .insert_project(&Project {
            id: project_id,
            name: "p".to_owned(),
            path: dir.path().join("project").display().to_string(),
            created_at: 1,
        })
        .expect("插项目");
    store
        .insert_bot(&Bot {
            id: bot_id,
            project_id,
            name: "b".to_owned(),
            platform: "onebot11".to_owned(),
            config_json: "{}".to_owned(),
            enabled: true,
            created_at: 1,
        })
        .expect("插 bot");

    let sink = StoreRunLogSink::new(Arc::clone(&store), Arc::new(hbot_adapters::SystemClock));
    sink.append("info", "agent 工具 fs_read 成功（1 ms）".to_owned());
    sink.append("error", "agent 本轮失败：boom".to_owned());

    // 落库是异步的（spawn_blocking）：给它一点时间，再按 `logs_tail` 的读法读。
    let mut rows = Vec::new();
    for _ in 0..200 {
        rows = store.list_logs(None, 16).expect("读日志");
        if rows.len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(rows.len(), 2, "两条都应该落库，实际 {rows:?}");
    // `list_logs` 是 id DESC（新→旧）。
    assert_eq!(rows[0].level, "error");
    assert!(rows[0].line.contains("boom"));
    assert_eq!(rows[1].level, "info");
    assert!(rows[1].line.contains("fs_read"));
    assert!(rows.iter().all(|row| row.bot_id.is_none()));
    assert!(rows.iter().all(|row| row.source == "agent"));

    // 按 bot 过滤时 Agent 行必须被排除（不能挂到任意 bot 的日志流上）。
    let bot_rows = store.list_logs(Some(&bot_id), 16).expect("读 bot 日志");
    assert!(
        bot_rows.is_empty(),
        "Agent 行不该出现在 bot 日志里：{bot_rows:?}"
    );
}
