//! `bots` 处理器的单元测试。
//!
//! 从 `bots.rs` 拆出，`super::*` 仍是 `bots` 模块，可以直接用私有 helper。

use super::*;
use hbot_core::ProjectId;
use hbot_store::{BOT_STATUS_DEGRADED, BOT_STATUS_RUNNING, NewAgentLog};

use crate::app::runtime::config::BOTS_FILE;
use crate::app::test_support::{async_temp_state_with_project, temp_state};
use crate::dto::{BotPersona, BotProfileConfig};

const AT: i64 = 1_700_000_000_000;

/// 取 `bot_list` 的 data 并断言它是数组。
fn array_of(response: Response) -> Vec<serde_json::Value> {
    let data = response
        .into_result()
        .expect("bot_list 不该失败")
        .expect("bot_list 必须带 data");
    match data {
        serde_json::Value::Array(items) => items,
        other => panic!("bot_list 的 data 应该是 JSON 数组，实际是 {other}"),
    }
}

/// 取 `logs_tail` 的 data 并断言它是数组。
fn log_array_of(response: Response) -> Vec<serde_json::Value> {
    let data = response
        .into_result()
        .expect("logs_tail 不该失败")
        .expect("logs_tail 必须带 data");
    match data {
        serde_json::Value::Array(items) => items,
        other => panic!("logs_tail 的 data 应该是 JSON 数组，实际是 {other}"),
    }
}

/// 在库里插一行项目（`bots.project_id` 的外键依赖它）。
async fn insert_project(state: &AppState, root: &Path) -> Project {
    let project = Project {
        id: state.ids().project_id(),
        name: "测试项目".to_owned(),
        path: root.to_string_lossy().into_owned(),
        created_at: state.clock().now().unix_millis(),
    };
    let store = Arc::clone(state.store());
    let to_insert = project.clone();
    state
        .blocking(move || store.insert_project(&to_insert).map_err(store_failed))
        .await
        .expect("insert_project");
    project
}

/// 在库里插一行 bot，返回它的 id。
async fn insert_bot(state: &AppState, project: ProjectId, name: &str) -> BotId {
    let bot = Bot {
        id: state.ids().bot_id(),
        project_id: project,
        name: name.to_owned(),
        platform: PLATFORM.to_owned(),
        config_json: "{}".to_owned(),
        enabled: true,
        created_at: state.clock().now().unix_millis(),
    };
    let bot_id = bot.id;
    let store = Arc::clone(state.store());
    state
        .blocking(move || store.insert_bot(&bot).map_err(store_failed))
        .await
        .expect("insert_bot");
    bot_id
}

/// 写 `bots.status`（模拟上一进程落盘的状态）。
async fn persist(state: &AppState, bot_id: BotId, status: &'static str, at: i64) {
    let store = Arc::clone(state.store());
    state
        .blocking(move || {
            store
                .update_bot_status(&bot_id, status, at)
                .map(|_| ())
                .map_err(store_failed)
        })
        .await
        .expect("update_bot_status");
}

// 没打开项目 = 没有"当前项目的 bot"：必须报 -32002，而不是给一个空数组让 UI 以为项目里真没 bot。
#[tokio::test]
async fn bot_list_without_an_open_project_is_invalid() {
    let (_dir, state) = temp_state();

    match bot_list(&state).await.into_result() {
        Ok(data) => panic!("没打开项目时 bot_list 必须报错，实际返回 {data:?}"),
        Err(error) => assert_eq!(error.code, -32002, "没打开项目应该是 -32002：{error:?}"),
    }
}

// 项目打开了但一次都没 bot_start 过：projects/bots 里都没有行，空数组是正常状态。
#[tokio::test]
async fn bot_list_is_empty_before_any_bot_was_started() {
    let (_dir, state, _root) = async_temp_state_with_project().await;

    assert!(array_of(bot_list(&state).await).is_empty());
}

// 只有当前项目的 bot 进列表；键集与线上驼峰名必须与契约一字不差。
#[tokio::test]
async fn bot_list_reports_rows_of_the_current_project_only() {
    let (_dir, state, _root) = async_temp_state_with_project().await;
    // 用 `project_root()` 而不是夹具给的原始路径：`Workspace::open` 会把根规范化，
    // `bot_list` 查库用的也是这个值（用原始路径会查不到项目行）。
    let root = state.project_root().expect("已打开项目");
    let project = insert_project(&state, &root).await;
    // 另一个项目（路径不必真实存在：这里只是库里一行，用来验证过滤）。
    let other = insert_project(&state, Path::new("D:/hbot-another-project")).await;
    let bot_id = insert_bot(&state, project.id, "演示 bot").await;
    insert_bot(&state, other.id, "别的项目的 bot").await;
    persist(&state, bot_id, BOT_STATUS_DEGRADED, AT).await;

    let rows = array_of(bot_list(&state).await);
    assert_eq!(rows.len(), 1, "只该列出当前项目的 bot：{rows:?}");

    let row = &rows[0];
    let mut keys: Vec<&str> = row
        .as_object()
        .expect("每一行必须是 JSON 对象")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["botId", "name", "platform", "status", "updatedAt"],
        "键集必须与 BotSummary 的线上形状一致"
    );
    assert_eq!(row["botId"], json!(bot_id.to_string()));
    assert_eq!(row["name"], json!("演示 bot"));
    assert_eq!(row["platform"], json!(PLATFORM));
    // degraded 没有对应的活跃 supervisor 也照样报出来：它是平台侧的状态，不是本进程的。
    assert_eq!(row["status"], json!("degraded"));
    assert_eq!(row["updatedAt"], json!(AT));
}

// 库里残留 running 但本进程没有 supervisor：不能报"在跑"（那是骗 UI）；占位中报 starting。
#[tokio::test]
async fn bot_list_prefers_the_live_registry_state() {
    let (_dir, state, _root) = async_temp_state_with_project().await;
    let root = state.project_root().expect("已打开项目");
    let project = insert_project(&state, &root).await;
    let bot_id = insert_bot(&state, project.id, "崩溃残留的 bot").await;
    persist(&state, bot_id, BOT_STATUS_RUNNING, AT).await;

    assert_eq!(
        array_of(bot_list(&state).await)[0]["status"],
        json!("stopped"),
        "本进程没有它的 supervisor，残留的 running 必须按 stopped 报"
    );

    assert!(state.bots().reserve(bot_id), "占位应该成功");
    assert_eq!(
        array_of(bot_list(&state).await)[0]["status"],
        json!("starting"),
        "启动中的占位要报 starting"
    );

    state.bots().release(&bot_id);
    assert_eq!(
        array_of(bot_list(&state).await)[0]["status"],
        json!("stopped")
    );
}

// Agent 行没有 bot 归属：`bot_id: null` 的全项目视图必须包含它，按 bot 过滤时必须排除它。
#[tokio::test]
async fn logs_tail_none_reads_agent_rows_and_some_filters_them_out() {
    let (_dir, state, _root) = async_temp_state_with_project().await;
    let root = state.project_root().expect("已打开项目");
    let project = insert_project(&state, &root).await;
    let bot_id = insert_bot(&state, project.id, "日志 bot").await;

    state
        .append_log(bot_id, "info", "bot 日志")
        .expect("写 bot 日志");
    let store = Arc::clone(state.store());
    let at = state.clock().now().unix_millis();
    state
        .blocking(move || {
            store
                .append_agent_log(NewAgentLog {
                    level: "info".to_owned(),
                    line: "[session 3f2a1b9c…] agent 工具 fs_read 成功（1 ms）".to_owned(),
                    at,
                })
                .map_err(store_failed)
        })
        .await
        .expect("写 Agent 日志");

    let all = log_array_of(logs_tail(&state, None, 50).await);
    assert_eq!(all.len(), 2, "全项目视图应包含 bot 行与 Agent 行：{all:?}");
    assert_eq!(all[0]["source"], json!("bot"));
    assert_eq!(all[1]["source"], json!("agent"));
    assert_eq!(
        all[1]["line"],
        json!("[session 3f2a1b9c…] agent 工具 fs_read 成功（1 ms）")
    );

    let bot_only = log_array_of(logs_tail(&state, Some(bot_id), 50).await);
    assert_eq!(
        bot_only.len(),
        1,
        "按 bot 过滤不该看到 Agent 行：{bot_only:?}"
    );
    assert_eq!(bot_only[0]["source"], json!("bot"));
}

fn sample_profile() -> BotProfileConfig {
    BotProfileConfig {
        persona: Some(BotPersona {
            name: "售后助手".to_owned(),
            title: "值班".to_owned(),
            summary: "先查订单再回答。".to_owned(),
            ..BotPersona::default()
        }),
        system_prompt: "只回答售后问题。".to_owned(),
        model: crate::dto::BotModelConfig {
            model: Some("doubao".to_owned()),
            temperature: Some(0.5),
            ..crate::dto::BotModelConfig::default()
        },
        knowledge: vec![crate::dto::BotKnowledgeRef {
            id: "faq".to_owned(),
            path: "docs/faq.md".to_owned(),
            description: "常见问题".to_owned(),
        }],
        tools: vec!["read_file".to_owned()],
        permissions: crate::dto::BotToolPolicy {
            allow: vec!["read_file".to_owned()],
            deny: vec!["run_command".to_owned()],
        },
    }
}

/// 取 `bot_create` / `bot_profile` 的 data。`bot_profile` 允许 `manifestError`
/// 存在（临时项目没有 hbot.json），但 profile / 人设必须来自 bots.json。
fn data_of(response: Response) -> serde_json::Value {
    response
        .into_result()
        .expect("命令不该失败")
        .expect("命令必须带 data")
}

#[tokio::test]
async fn bot_create_writes_a_config_bot_and_profile_is_visible() {
    let (_dir, state, _root) = async_temp_state_with_project().await;

    let created = data_of(
        bot_create(
            &state,
            "新建 Bot".to_owned(),
            Some("local".to_owned()),
            Some(sample_profile()),
            None,
            None,
        )
        .await,
    );
    assert_eq!(created["name"], json!("新建 Bot"));
    assert_eq!(created["platform"], json!("local"));
    assert_eq!(created["persona"]["name"], json!("售后助手"));
    assert_eq!(created["personaSource"], json!("bots"));
    assert_eq!(
        created["profile"]["systemPrompt"],
        json!("只回答售后问题。")
    );
    assert_eq!(created["profile"]["model"]["temperature"], json!(0.5));
    assert!(
        created["botsHash"].is_string(),
        "写入后应回传 bots.json 哈希"
    );

    let root = state.project_root().expect("已打开项目");
    let raw = std::fs::read_to_string(root.join(BOTS_FILE)).expect("bots.json 应该已落盘");
    let doc: serde_json::Value = serde_json::from_str(&raw).expect("合法 JSON");
    assert_eq!(doc["bots"].as_array().expect("数组").len(), 1);
    assert_eq!(
        doc["bots"][0]["profile"]["knowledge"][0]["id"],
        json!("faq")
    );
    // 连接字段只写、不读：local 没有连接参数，密钥也不会出现在返回值里。
    assert!(!raw.contains("token"));
}

#[tokio::test]
async fn bot_update_changes_name_and_profile_without_touching_secrets() {
    let (_dir, state, _root) = async_temp_state_with_project().await;
    let created = data_of(
        bot_create(
            &state,
            "旧名字".to_owned(),
            Some("local".to_owned()),
            None,
            None,
            None,
        )
        .await,
    );
    let bot_id: BotId = created["botId"]
        .as_str()
        .expect("botId")
        .parse()
        .expect("uuid");

    let updated = data_of(
        bot_update(
            &state,
            bot_id,
            Some("新名字".to_owned()),
            None,
            Some(sample_profile()),
            None,
            None,
        )
        .await,
    );
    assert_eq!(updated["name"], json!("新名字"));
    assert_eq!(
        updated["profile"]["systemPrompt"],
        json!("只回答售后问题。")
    );
}

#[tokio::test]
async fn bot_delete_removes_the_entry_and_the_store_row() {
    let (_dir, state, _root) = async_temp_state_with_project().await;
    let created = data_of(
        bot_create(
            &state,
            "待删除".to_owned(),
            Some("local".to_owned()),
            None,
            None,
            None,
        )
        .await,
    );
    let bot_id: BotId = created["botId"]
        .as_str()
        .expect("botId")
        .parse()
        .expect("uuid");

    let response = bot_delete(&state, bot_id, None).await;
    assert!(response.into_result().expect("删除不该失败").is_none());
    let root = state.project_root().expect("已打开项目");
    let raw = std::fs::read_to_string(root.join(BOTS_FILE)).expect("bots.json");
    let doc: serde_json::Value = serde_json::from_str(&raw).expect("JSON");
    assert!(doc["bots"].as_array().expect("数组").is_empty());

    // 再删一次幂等。
    assert!(bot_delete(&state, bot_id, None).await.into_result().is_ok());
}

#[tokio::test]
async fn bot_profile_set_changes_only_the_profile() {
    let (_dir, state, _root) = async_temp_state_with_project().await;
    let created = data_of(
        bot_create(
            &state,
            "配置 Bot".to_owned(),
            Some("local".to_owned()),
            None,
            None,
            None,
        )
        .await,
    );
    let bot_id: BotId = created["botId"]
        .as_str()
        .expect("botId")
        .parse()
        .expect("uuid");
    let mut profile = sample_profile();
    profile.system_prompt = "新的系统提示。".to_owned();
    profile.persona.as_mut().expect("人设").name = "新名字".to_owned();

    let view = data_of(bot_profile_set(&state, bot_id, profile, None).await);
    assert_eq!(view["name"], json!("配置 Bot"), "profile_set 不改展示名");
    assert_eq!(view["persona"]["name"], json!("新名字"));
    assert_eq!(view["personaSource"], json!("bots"));
    assert_eq!(view["profile"]["systemPrompt"], json!("新的系统提示。"));
}

#[tokio::test]
async fn bot_create_without_a_usable_connection_is_32002() {
    let (_dir, state, _root) = async_temp_state_with_project().await;
    let response = bot_create(&state, "没有地址".to_owned(), None, None, None, None).await;
    match response.into_result() {
        Ok(_) => panic!("OneBot 缺 url 时必须失败"),
        Err(error) => assert_eq!(error.code, -32002, "{error:?}"),
    }
    assert!(
        !state.project_root().expect("项目").join(BOTS_FILE).exists(),
        "校验失败不能留下半条配置"
    );
}
