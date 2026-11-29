use std::path::{Path, PathBuf};
use std::time::Duration;

use hbot_code::Limits;
use hbot_core::BotId;

use crate::app::runtime::{local, onebot, qq};

use super::*;

/// `Debug` 里绝不能出现 token 原文：日志、错误上下文、panic 消息都会用到它。
#[test]
fn bot_config_debug_redacts_token() {
    let mut config = BotConfig::new("ws://127.0.0.1:3001");
    config.access_token = Some("sk-live-SUPERSECRET-do-not-print".to_owned());

    let printed = format!("{config:?}");

    assert!(
        !printed.contains("SUPERSECRET"),
        "Debug 输出泄漏了 token：{printed}"
    );
    assert!(
        printed.contains("<redacted>"),
        "Debug 输出应标出存在 token：{printed}"
    );
    assert!(printed.contains("ws://127.0.0.1:3001"));
}

/// 没有 token 时也不能凭空长出一个。
#[test]
fn bot_config_debug_shows_none_without_token() {
    let config = BotConfig::new("ws://127.0.0.1:3001");
    let printed = format!("{config:?}");
    assert!(printed.contains("access_token: None"), "{printed}");
}

/// QQ 官方的 AppSecret 与 OneBot 的 token 是同一档密钥：`Debug` 一起打码。
#[test]
fn bot_config_debug_redacts_client_secret() {
    let config = BotConfig::qq("10001", "QQ-SECRET-do-not-print");
    let printed = format!("{config:?}");
    assert!(!printed.contains("QQ-SECRET-do-not-print"), "{printed}");
    assert!(
        printed.contains("client_secret: Some(\"<redacted>\")"),
        "{printed}"
    );
    // appId 不是密钥，允许明文出现在 Debug 里。
    assert!(printed.contains("10001"), "{printed}");
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "hbot-bots-json-{label}-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, body: &str) {
        std::fs::write(bots_file(&self.0), body).expect("write bots.json");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bot_id() -> BotId {
    BotId::from_uuid(uuid::Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("uuid"))
}

#[test]
fn reads_the_matching_entry() {
    let dir = TempDir::new("match");
    dir.write(
        r#"{
                "bots": [
                    {"id": "11111111-1111-4111-8111-111111111111", "url": "ws://other:1"},
                    {"id": "22222222-2222-4222-8222-222222222222", "url": " ws://127.0.0.1:3001 ",
                     "token": "secret", "selfId": 10001,
                     "limits": {"memoryMb": 64, "handlerTimeoutMs": 2500}}
                ]
            }"#,
    );

    let config = read_bot_config(dir.path(), &bot_id()).expect("entry must be found");
    assert_eq!(config.ws_url.as_deref(), Some("ws://127.0.0.1:3001"));
    assert_eq!(config.access_token.as_deref(), Some("secret"));
    assert_eq!(config.self_id, Some(10001));
    assert_eq!(config.effective_platform(), onebot::PLATFORM);
    assert_eq!(config.limits.memory_bytes, 64 * 1024 * 1024);
    assert_eq!(config.limits.handler_timeout, Duration::from_millis(2500));
}

#[test]
fn missing_file_is_invalid_and_names_the_path() {
    let dir = TempDir::new("missing");
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("must fail");
    assert_eq!(error.code(), -32002);
    let message = error.to_string();
    assert!(message.contains("bots.json"), "{message}");
    assert!(
        message.contains("22222222-2222-4222-8222-222222222222"),
        "{message}"
    );
}

#[test]
fn missing_entry_is_invalid() {
    let dir = TempDir::new("no-entry");
    dir.write(r#"{"bots":[{"id":"11111111-1111-4111-8111-111111111111","url":"ws://a:1"}]}"#);
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("must fail");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("没有 id 等于"), "{error}");
}

#[test]
fn blank_url_is_invalid() {
    let dir = TempDir::new("blank-url");
    dir.write(r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222","url":"   "}]}"#);
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("must fail");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("url 为空"), "{error}");
}

#[test]
fn broken_json_is_invalid() {
    let dir = TempDir::new("broken");
    dir.write("{ not json");
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("must fail");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("无法解析"), "{error}");
}

/// `qq_official` 的条目不需要 `url`，凭据齐了就能解析。
#[test]
fn qq_entry_parses_without_url() {
    let dir = TempDir::new("qq");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"qq_official","appId":"10001",
                          "clientSecret":"QQ-SECRET"}]}"#,
    );
    let config = read_bot_config(dir.path(), &bot_id()).expect("qq entry must parse");
    assert_eq!(config.ws_url, None);
    assert_eq!(config.effective_platform(), qq::PLATFORM);
    assert_eq!(config.app_id.as_deref(), Some("10001"));
    assert_eq!(config.client_secret.as_deref(), Some("QQ-SECRET"));
    let printed = format!("{config:?}");
    assert!(!printed.contains("QQ-SECRET"), "{printed}");
}

/// 未知平台值必须报错并列出允许值，不许静默当 OneBot。
#[test]
fn unknown_platform_lists_the_allowed_values() {
    let dir = TempDir::new("unknown-platform");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"slack","url":"ws://a:1"}]}"#,
    );
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("must fail");
    assert_eq!(error.code(), -32002);
    let message = error.to_string();
    assert!(message.contains("onebot11"), "{message}");
    assert!(message.contains("qq_official"), "{message}");
    // `local` 也是允许值：错误消息必须把它列出来，否则用户看不出"本地试跑"这条路存在。
    assert!(message.contains("local"), "{message}");
    assert!(message.contains("webhook"), "{message}");
    assert!(message.contains("telegram"), "{message}");
    assert!(message.contains("feishu"), "{message}");
    assert!(message.contains("wecom"), "{message}");
    assert!(message.contains("dingtalk"), "{message}");
    assert!(message.contains("discord"), "{message}");
    assert!(message.contains("custom"), "{message}");
}

/// `custom` 条目必须带 `customBot`，且 platform 保留为 custom。
#[test]
fn custom_entry_requires_a_manifest_id() {
    let dir = TempDir::new("custom");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"custom","customBot":"demo"}]}"#,
    );
    let config = read_bot_config(dir.path(), &bot_id()).expect("custom entry must parse");
    assert_eq!(config.effective_platform(), "custom");
    assert_eq!(config.custom_bot.as_deref(), Some("demo"));
    assert_eq!(config.ws_url, None);
}

#[test]
fn custom_entry_without_manifest_id_is_invalid() {
    let dir = TempDir::new("custom-missing");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"custom"}]}"#,
    );
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("must fail");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("customBot"), "{error}");
}

/// `webhook` 的顶层 `url` 是出站 callback 地址，必须在读取时保留，不能当成“非 WS 平台”丢掉。
#[test]
fn webhook_entry_keeps_the_callback_url() {
    let dir = TempDir::new("webhook");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"webhook","url":"https://example.test/hbot",
                          "token":"WH-SECRET","port":18765}]}"#,
    );
    let config = read_bot_config(dir.path(), &bot_id()).expect("webhook entry must parse");
    assert_eq!(config.effective_platform(), "webhook");
    assert_eq!(config.ws_url.as_deref(), Some("https://example.test/hbot"));
    assert_eq!(config.port, Some(18765));
    assert_eq!(config.access_token.as_deref(), Some("WH-SECRET"));
}

/// `local` 是**唯一**不需要任何连接参数的平台：四个字段全缺也能解析（这就是它存在的理由）。
#[test]
fn local_entry_parses_without_any_credentials() {
    let dir = TempDir::new("local");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"local","name":"本地试跑"}]}"#,
    );

    let config = read_bot_config(dir.path(), &bot_id()).expect("local entry must parse");
    assert_eq!(config.effective_platform(), local::PLATFORM);
    assert_eq!(config.name.as_deref(), Some("本地试跑"));
    // 不联网：没有地址可用，也不该凭空造一个。
    assert_eq!(config.ws_url, None);
    assert_eq!(config.access_token, None);
    assert_eq!(config.app_id, None);
    assert_eq!(config.client_secret, None);
    // 限额照旧生效（缺省即 `Limits::default`）。
    assert_eq!(config.limits, Limits::default());
}

/// `local` 时即使把 `url` / `token` / 凭据都填了，它们也**不参与**：
/// `ws_url` 保持 `None`（没有"连一个闲置地址"这种事），token 记下来也不发。
///
/// 这条钉的是"填了也不参与"这个承诺：如果哪天有人给 local 分支塞回
/// `Some(require_onebot_url(...))`，这里会立刻红。
#[test]
fn local_entry_ignores_url_and_credentials() {
    let dir = TempDir::new("local-ignores");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"local","url":"ws://127.0.0.1:3001",
                          "token":"sk-live-TOKEN-do-not-print","appId":"10001",
                          "clientSecret":"QQ-SECRET-do-not-print"}]}"#,
    );

    let config = read_bot_config(dir.path(), &bot_id()).expect("local entry must parse");
    assert_eq!(config.effective_platform(), local::PLATFORM);
    assert_eq!(
        config.ws_url, None,
        "local 不该保留 url：它不连任何端点，留着会让人以为真去连"
    );
    // 解析仍然照收（同一个 schema，不按平台分叉字段表），只是不用于连接。
    assert_eq!(
        config.access_token.as_deref(),
        Some("sk-live-TOKEN-do-not-print")
    );
    // 密钥照样打码：local 也不例外（注意别拿 `secret` 当断言词 —— 字段名
    // `client_secret` 本身就含它，断言会永远成立）。
    let printed = format!("{config:?}");
    assert!(!printed.contains("TOKEN-do-not-print"), "{printed}");
    assert!(!printed.contains("QQ-SECRET-do-not-print"), "{printed}");
}

/// `local` 的 `limits` 照旧生效（含夹取），否则"本地试跑"复现不了真机的超时/内存问题。
#[test]
fn local_entry_applies_limits() {
    let dir = TempDir::new("local-limits");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"local",
                          "limits":{"memoryMb":0,"handlerTimeoutMs":0}}]}"#,
    );

    let config = read_bot_config(dir.path(), &bot_id()).expect("local entry must parse");
    assert_eq!(
        config.limits.memory_bytes,
        1024 * 1024,
        "memoryMb=0 夹到 1 MiB（0 不是「无限制」）"
    );
    assert_eq!(config.limits.handler_timeout, Duration::from_millis(1));
}

/// 显式写 `platform: "onebot11"` 但缺 `url`：仍然 -32002（加了 local 之后不许把
/// onebot11 的必填项放松成"反正有别的平台"）。
#[test]
fn onebot_entry_without_url_is_still_invalid_after_adding_local() {
    let dir = TempDir::new("onebot-no-url");
    dir.write(
        r#"{"bots":[{"id":"22222222-2222-4222-8222-222222222222",
                          "platform":"onebot11"}]}"#,
    );

    let error = read_bot_config(dir.path(), &bot_id()).expect_err("must fail");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("url"), "{error}");
}

// -----------------------------------------------------------------------
// `declared_bots`：只回答「文件里声明了哪几个 bot」
// -----------------------------------------------------------------------

/// 文件不存在 = 没有声明（不是错误）。项目刚建好、用户还没写 `bots.json` 就是这一态。
#[test]
fn declared_bots_of_a_missing_file_is_empty() {
    let dir = TempDir::new("declared-missing");
    assert!(declared_bots(dir.path()).is_empty());
}

/// 正常文件按**文件顺序**返回 id / name / platform，且可选项真的留成 `None`。
#[test]
fn declared_bots_keeps_file_order_and_optional_fields() {
    let dir = TempDir::new("declared-ok");
    dir.write(
        r#"{"bots":[
                 {"id":"11111111-1111-4111-8111-111111111111","platform":"local","name":"一"},
                 {"id":"22222222-2222-4222-8222-222222222222"}
               ]}"#,
    );

    let declared = declared_bots(dir.path());
    assert_eq!(declared.len(), 2);
    assert_eq!(
        declared[0].id,
        BotId::from_uuid(
            uuid::Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("uuid")
        )
    );
    assert_eq!(declared[0].name.as_deref(), Some("一"));
    assert_eq!(declared[0].platform.as_deref(), Some("local"));
    assert_eq!(
        declared[1].id,
        BotId::from_uuid(
            uuid::Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("uuid")
        )
    );
    // 两个可选字段都没写：调用方负责补默认值（名字取项目目录名、平台取 onebot11）。
    assert!(declared[1].name.is_none());
    assert!(declared[1].platform.is_none());
}

/// 坏 JSON 只让列表变空，不 panic —— 展示路径不该把整个面板变成错误页。
#[test]
fn declared_bots_of_broken_json_is_empty() {
    let dir = TempDir::new("declared-broken");
    dir.write("{ 这不是 JSON");
    assert!(declared_bots(dir.path()).is_empty());
}

/// 一条 id 不是 UUID：跳过那一条，其余照常返回（而不是整份丢弃）。
#[test]
fn declared_bots_skips_one_bad_id_and_keeps_the_rest() {
    let dir = TempDir::new("declared-bad-id");
    dir.write(
        r#"{"bots":[
                 {"id":"not-a-uuid","platform":"local"},
                 {"id":"11111111-1111-4111-8111-111111111111","platform":"local"}
               ]}"#,
    );

    let declared = declared_bots(dir.path());
    assert_eq!(declared.len(), 1, "只有合法的那条应当留下");
    assert_eq!(
        declared[0].id,
        BotId::from_uuid(
            uuid::Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("uuid")
        )
    );
}
