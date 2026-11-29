//! 发布域与 `studio_project` 的集成测试：走真 `AppState`、真项目目录，不联网。
//!
//! 钉住四件事：
//! 1. `studio_project` 只聚合真源（清单 / 文件数 / Bot 摘要），没有项目时 `-32002`；
//! 2. `release_publish` 生成 `v1`、`v2`，制品里不含 `bots.json`（凭据不复制），但记录其指纹与条数；
//! 3. `release_rollback` 校验哈希后把源文件写回；制品被改动时拒绝；
//! 4. 没有 Bot 的项目不能发布。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hbot_adapters::SystemClock;
use hbot_rpc::AppState;
use hbot_rpc::Dispatcher;
use hbot_rpc::UuidIds;
use hbot_rpc::dto::{Command, ReleaseView, Response, StudioProjectView};
use serde_json::json;

const BOT_UUID: &str = "33333333-3333-4333-8333-333333333333";

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "hbot-release-test-{label}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Harness {
    dir: TempDir,
    project: PathBuf,
    dispatcher: Dispatcher,
}

impl Harness {
    async fn new(label: &str, with_bot: bool) -> Self {
        let dir = TempDir::new(label);
        let project = dir.path().join("project");
        std::fs::create_dir_all(&project).expect("创建项目");
        hbot_code::manifest::scaffold(&project, "发布测试").expect("scaffold");
        if with_bot {
            std::fs::write(
                project.join("bots.json"),
                format!(r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"local"}}]}}"#),
            )
            .expect("写 bots.json");
        }
        let state = AppState::open(
            dir.path().join("data"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState");
        state.open_project(&project).await.expect("打开项目");
        let state = Arc::new(state);
        let dispatcher = Dispatcher::new().with_state(state);
        Self {
            dir,
            project,
            dispatcher,
        }
    }

    fn releases(&self) -> PathBuf {
        let mut found = None;
        let root = self.dir.path().join("data").join("releases");
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                found = Some(entry.path());
            }
        }
        found.expect("发布目录应存在")
    }
}

fn assert_ok(response: &Response) -> serde_json::Value {
    match response {
        Response::Ok { data: Some(data) } => data.clone(),
        Response::Ok { data: None } => panic!("期望有 data，实际为空"),
        Response::Error { error } => panic!("期望成功，实际失败 {}：{}", error.code, error.message),
    }
}

fn assert_ok_empty(response: &Response) {
    match response {
        Response::Ok { .. } => {}
        Response::Error { error } => panic!("期望成功，实际失败 {}：{}", error.code, error.message),
    }
}

fn error_code(response: &Response) -> i32 {
    match response {
        Response::Ok { .. } => panic!("期望失败，实际成功"),
        Response::Error { error } => error.code,
    }
}

#[tokio::test]
async fn studio_project_returns_real_manifest_file_count_and_bots() {
    let harness = Harness::new("studio", true).await;
    let data = assert_ok(&harness.dispatcher.dispatch(Command::StudioProject).await).clone();
    let view: StudioProjectView = serde_json::from_value(data).expect("StudioProjectView");

    assert_eq!(view.project_name, "发布测试");
    assert!(view.file_count >= 2, "至少 hbot.json + src/main.ts");
    let manifest = view.manifest.expect("清单应可解析");
    assert_eq!(manifest.name, "发布测试");
    assert_eq!(manifest.platform, "onebot11");
    assert!(!manifest.manifest_hash.is_empty());
    assert_eq!(view.manifest_error, None);
    assert_eq!(view.bots.len(), 1);
    assert_eq!(view.bots[0].summary.bot_id.to_string(), BOT_UUID);
    assert_eq!(
        serde_json::to_value(view.bots[0].runtime.status).unwrap(),
        json!("stopped")
    );
}

#[tokio::test]
async fn studio_project_set_merges_metadata_and_rejects_stale_base_hash() {
    let harness = Harness::new("studio-set", true).await;
    std::fs::create_dir_all(harness.project.join(".hbot")).expect("mkdir");
    std::fs::write(
        harness.project.join(".hbot/studio.json"),
        r#"{"surface":"workbench","unknown":{"keep":true}}"#,
    )
    .expect("write studio.json");

    let before = assert_ok(&harness.dispatcher.dispatch(Command::StudioProject).await).clone();
    let before: StudioProjectView = serde_json::from_value(before).expect("StudioProjectView");

    let response = harness
        .dispatcher
        .dispatch(Command::StudioProjectSet {
            brief: Some("  项目简述  ".to_owned()),
            success: Some("验收".to_owned()),
            version: Some("v1".to_owned()),
            channels: Some(vec!["客服群".to_owned(), "官网".to_owned()]),
            limits: Some(vec![hbot_rpc::dto::StudioLimitItem {
                key: "日 token".to_owned(),
                value: "200k".to_owned(),
            }]),
            policy: Some("先人工确认".to_owned()),
            plan: Some(vec![hbot_rpc::dto::StudioPlanItem {
                id: "p1".to_owned(),
                title: "第一步".to_owned(),
                status: "doing".to_owned(),
                note: String::new(),
            }]),
            artifacts: Some(vec![hbot_rpc::dto::StudioArtifactItem {
                id: "a1".to_owned(),
                path: "src/main.ts".to_owned(),
                kind: "source".to_owned(),
                note: String::new(),
            }]),
            checks: Some(vec![hbot_rpc::dto::StudioCheckItem {
                id: "c1".to_owned(),
                name: "启动".to_owned(),
                status: "unknown".to_owned(),
                detail: String::new(),
            }]),
            base_hash: before.studio_hash.clone(),
        })
        .await;

    let data = assert_ok(&response);
    assert_eq!(data["surface"], "workbench");
    assert!(
        data["studioHash"]
            .as_str()
            .is_some_and(|hash| !hash.is_empty())
    );

    let written: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(harness.project.join(".hbot/studio.json")).expect("read"),
    )
    .expect("json");
    assert_eq!(written["brief"], "项目简述");
    assert_eq!(written["channels"], json!(["客服群", "官网"]));
    assert_eq!(written["plan"][0]["status"], "doing");
    assert_eq!(written["unknown"]["keep"], true, "未知字段必须保留");

    let after = assert_ok(&harness.dispatcher.dispatch(Command::StudioProject).await).clone();
    let after: StudioProjectView = serde_json::from_value(after).expect("StudioProjectView");
    assert_eq!(after.brief, "项目简述");
    assert_eq!(after.success, "验收");
    assert_eq!(after.plan.len(), 1);
    assert_eq!(after.artifacts[0].path, "src/main.ts");

    let stale = harness
        .dispatcher
        .dispatch(Command::StudioProjectSet {
            brief: Some("不应写入".to_owned()),
            success: None,
            version: None,
            channels: None,
            limits: None,
            policy: None,
            plan: None,
            artifacts: None,
            checks: None,
            base_hash: Some("stale-hash".to_owned()),
        })
        .await;
    assert_eq!(error_code(&stale), -32003);
}

#[tokio::test]
async fn studio_surface_set_writes_internal_state_and_preserves_unknown_fields() {
    let harness = Harness::new("studio-surface", false).await;
    std::fs::create_dir_all(harness.project.join(".hbot")).expect("mkdir");
    std::fs::write(
        harness.project.join(".hbot/studio.json"),
        r#"{"surface":"workbench","brief":"保留","unknown":{"keep":true}}"#,
    )
    .expect("write studio.json");

    let before = assert_ok(&harness.dispatcher.dispatch(Command::StudioProject).await).clone();
    let before: StudioProjectView = serde_json::from_value(before).expect("StudioProjectView");
    let response = harness
        .dispatcher
        .dispatch(Command::StudioSurfaceSet {
            surface: "release".to_owned(),
            base_hash: before.studio_hash.clone(),
        })
        .await;
    assert_eq!(assert_ok(&response)["surface"], "release");

    let written: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(harness.project.join(".hbot/studio.json")).expect("read"),
    )
    .expect("json");
    assert_eq!(written["surface"], "release");
    assert_eq!(written["brief"], "保留");
    assert_eq!(written["unknown"]["keep"], true);

    let after = assert_ok(&harness.dispatcher.dispatch(Command::StudioProject).await).clone();
    let after: StudioProjectView = serde_json::from_value(after).expect("StudioProjectView");
    assert_eq!(after.surface, "release");
}

#[tokio::test]
async fn studio_project_without_project_is_rejected() {
    let dir = TempDir::new("studio-empty");
    let state = AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("AppState");
    let dispatcher = Dispatcher::new().with_state(Arc::new(state));
    assert_eq!(
        error_code(&dispatcher.dispatch(Command::StudioProject).await),
        -32002
    );
}

#[tokio::test]
async fn publish_list_and_rollback_restore_source_without_copying_bots_json() {
    let harness = Harness::new("release", true).await;
    let original = std::fs::read_to_string(harness.project.join("src/main.ts")).expect("读 main");

    let first = assert_ok(&harness.dispatcher.dispatch(Command::ReleasePublish).await).clone();
    let first: ReleaseView = serde_json::from_value(first).expect("ReleaseView");
    assert_eq!(first.version, "v1");
    assert!(!first.artifact_hash.is_empty());
    assert!(first.file_count >= 2);
    assert!(first.size_bytes > 0);
    assert_eq!(first.bots_count, 1, "发布记录要带 Bot 登记条数");
    assert!(!first.bots_hash.is_empty(), "发布记录要带 bots.json 指纹");

    let release_dir = harness.releases().join("v1").join("files");
    assert!(release_dir.join("src/main.ts").is_file());
    assert!(release_dir.join("hbot.json").is_file());
    assert!(
        !release_dir.join("bots.json").exists(),
        "凭据配置不能进入发布制品"
    );

    // 只改 bots.json 的展示名，不改凭据：v2 的 Bot 配置指纹必须跟着变；
    // 源码也改一行，制品哈希才变（两者是独立维度）。
    let bots_path = harness.project.join("bots.json");
    let bots = std::fs::read_to_string(&bots_path).expect("读 bots.json");
    std::fs::write(
        &bots_path,
        bots.replace(
            r#""platform":"local""#,
            r#""platform":"local","name":"发布后改名""#,
        ),
    )
    .expect("改 bots.json");

    std::fs::write(harness.project.join("src/main.ts"), "// changed\n").expect("改 main");
    let second = assert_ok(&harness.dispatcher.dispatch(Command::ReleasePublish).await).clone();
    let second: ReleaseView = serde_json::from_value(second).expect("ReleaseView");
    assert_eq!(second.version, "v2");
    assert_ne!(first.artifact_hash, second.artifact_hash);
    assert_ne!(
        first.bots_hash, second.bots_hash,
        "bots.json 改了名，指纹必须变"
    );
    assert_eq!(second.bots_count, 1);

    let listed = assert_ok(&harness.dispatcher.dispatch(Command::ReleaseList).await).clone();
    let listed: Vec<ReleaseView> = serde_json::from_value(listed).expect("ReleaseList");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].version, "v2", "新的在前");
    assert_eq!(listed[1].version, "v1");

    let rolled = assert_ok(
        &harness
            .dispatcher
            .dispatch(Command::ReleaseRollback {
                version: "v1".to_owned(),
            })
            .await,
    )
    .clone();
    let rolled: ReleaseView = serde_json::from_value(rolled).expect("ReleaseView");
    assert_eq!(rolled.version, "v1");
    assert_eq!(
        std::fs::read_to_string(harness.project.join("src/main.ts")).expect("读回滚后的 main"),
        original
    );
    assert!(
        harness.project.join("bots.json").is_file(),
        "回滚不能删掉项目现有 bots.json"
    );
    assert!(
        std::fs::read_to_string(harness.project.join("bots.json"))
            .expect("读回滚后的 bots.json")
            .contains("发布后改名"),
        "回滚不能把项目现有 bots.json 覆盖成制品里的版本"
    );

    assert_eq!(
        error_code(
            &harness
                .dispatcher
                .dispatch(Command::ReleaseRollback {
                    version: "v99".to_owned(),
                })
                .await
        ),
        -32001
    );
}

#[tokio::test]
async fn rollback_refuses_a_tampered_artifact() {
    let harness = Harness::new("tamper", true).await;
    assert_ok(&harness.dispatcher.dispatch(Command::ReleasePublish).await);
    std::fs::write(
        harness
            .releases()
            .join("v1")
            .join("files")
            .join("src/main.ts"),
        "// tampered\n",
    )
    .expect("改制品");
    let response = harness
        .dispatcher
        .dispatch(Command::ReleaseRollback {
            version: "v1".to_owned(),
        })
        .await;
    assert_eq!(error_code(&response), -32003);
}

#[tokio::test]
async fn publish_requires_a_declared_bot() {
    let harness = Harness::new("no-bot", false).await;
    let response = harness.dispatcher.dispatch(Command::ReleasePublish).await;
    assert_eq!(error_code(&response), -32002);
    let text = match response {
        Response::Error { error } => error.message,
        Response::Ok { .. } => unreachable!(),
    };
    assert!(text.contains("没有登记 Bot"), "{text}");
}

#[tokio::test]
async fn release_list_without_project_is_rejected() {
    let dir = TempDir::new("list-empty");
    let state = AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("AppState");
    let dispatcher = Dispatcher::new().with_state(Arc::new(state));
    assert_eq!(
        error_code(&dispatcher.dispatch(Command::ReleaseList).await),
        -32002
    );
}

#[tokio::test]
async fn publish_and_rollback_refuse_while_a_bot_is_running() {
    let harness = Harness::new("running", true).await;
    assert_ok(&harness.dispatcher.dispatch(Command::ReleasePublish).await);
    let start = harness
        .dispatcher
        .dispatch(Command::BotStart {
            bot_id: hbot_core::BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid")),
        })
        .await;
    assert_ok_empty(&start);

    let publish = harness.dispatcher.dispatch(Command::ReleasePublish).await;
    assert_eq!(error_code(&publish), -32003);
    let text = match publish {
        Response::Error { error } => error.message,
        Response::Ok { .. } => unreachable!(),
    };
    assert!(text.contains("先停止"), "{text}");

    let rollback = harness
        .dispatcher
        .dispatch(Command::ReleaseRollback {
            version: "v1".to_owned(),
        })
        .await;
    assert_eq!(error_code(&rollback), -32003);

    let _ = harness
        .dispatcher
        .dispatch(Command::BotStop {
            bot_id: hbot_core::BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid")),
        })
        .await;
}

#[test]
fn release_command_wire_shape_is_exact() {
    assert_eq!(
        serde_json::to_value(Command::StudioProject).unwrap(),
        json!({"type":"studio_project"})
    );
    assert_eq!(
        serde_json::to_value(Command::ReleasePublish).unwrap(),
        json!({"type":"release_publish"})
    );
    assert_eq!(
        serde_json::to_value(Command::ReleaseList).unwrap(),
        json!({"type":"release_list"})
    );
    assert_eq!(
        serde_json::to_value(Command::ReleaseRollback {
            version: "v1".to_owned()
        })
        .unwrap(),
        json!({"type":"release_rollback","version":"v1"})
    );
}
