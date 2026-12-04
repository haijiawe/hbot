use std::path::{Path, PathBuf};
use std::sync::Arc;

use hbot_adapters::SystemClock;
use hbot_core::{BotId, Timestamp};
use hbot_workspace::Workspace;
use serde_json::json;
use uuid::Uuid;

use crate::dto::BotRoleplayTransferKind;

use super::*;

fn project() -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("hbot-roleplay-{}", Uuid::new_v4()));
    let root = base.join("project");
    std::fs::create_dir_all(root.join(CONFIG_DIR)).unwrap();
    (base, root)
}

fn bot() -> BotId {
    BotId::from_uuid(Uuid::from_u128(7))
}

fn write_card(root: &Path) -> PathBuf {
    let path = root.join("cards").join("grey-harbor.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "阿尔",
                "description": "灰湾港口的守夜人",
                "personality": "寡言",
                "scenario": "雨夜",
                "first_mes": "灯还亮着。",
                "alternate_greetings": ["海雾还没散。"],
                "mes_example": "<START>\n{{user}}: 你好\n{{char}}: 嗯。",
                "post_history_instructions": "不要替 {{user}} 说话",
                "character_book": {"entries": [
                    {"keys": ["港口"], "content": "港口叫灰湾", "insertion_order": 10}
                ]}
            }
        }))
        .unwrap(),
    )
    .unwrap();
    path
}

fn write_sidecar(root: &Path, value: serde_json::Value) {
    let path = root.join(CONFIG_DIR).join(format!("{}.json", bot()));
    std::fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}

async fn open_card_project(base: &Path, root: &Path) -> Arc<crate::AppState> {
    write_card(root);
    write_sidecar(root, json!({"character": "cards/grey-harbor.json"}));
    std::fs::write(
        root.join("bots.json"),
        format!(
            r#"{{"bots":[{{"id":"{}","platform":"local","name":"守夜人"}}]}}"#,
            bot()
        ),
    )
    .unwrap();
    let state = crate::AppState::open(
        base.join("data"),
        Arc::new(SystemClock),
        Arc::new(crate::UuidIds),
    )
    .unwrap();
    state.open_project(root).await.unwrap();
    Arc::new(state)
}

fn write_png_card(root: &Path) -> PathBuf {
    use base64::Engine;

    let card = json!({
        "spec": "chara_card_v3",
        "data": {
            "name": "PNG 阿尔",
            "description": "内嵌世界书的 PNG 卡",
            "first_mes": "灯还亮着。",
            "character_book": {
                "entries": [
                    {"keys": ["港口"], "content": "港口叫灰湾", "customEntryField": true}
                ],
                "extensions": {"custom": {"keep": true}}
            }
        }
    });
    let encoded =
        base64::engine::general_purpose::STANDARD.encode(serde_json::to_vec(&card).unwrap());
    let mut payload = b"chara\0".to_vec();
    payload.extend(encoded.as_bytes());

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
        out.extend((payload.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(payload);
        out.extend([0_u8; 4]);
    }

    let mut png = hbot_roleplay::card::PNG_SIGNATURE.to_vec();
    chunk(&mut png, b"tEXt", &payload);
    chunk(&mut png, b"IEND", &[]);
    let path = root.join("cards").join("png-hero.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, png).unwrap();
    path
}

#[test]
fn view_reads_card_world_variables_memory_and_preview() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({
            "character": "cards/grey-harbor.json",
            "user_name": "旅人",
            "max_context": 4096,
            "memory_limit": 3
        }),
    );
    let vars_path = root.join(CONFIG_DIR).join(format!("{}.vars.json", bot()));
    std::fs::write(
        &vars_path,
        serde_json::to_vec(&json!({
            "chat": {"hp": 12, "mood": "警惕"},
            "global": {"day": 3}
        }))
        .unwrap(),
    )
    .unwrap();
    let workspace = Workspace::open(root.clone()).unwrap();
    let now = Timestamp::from_unix_millis(1_800_000_000_000);
    let mut store = MemoryStore::default();
    store
        .add("钟楼的钥匙在第三块砖下面。", 80, vec!["线索".into()], 1_000)
        .unwrap();
    store.add("北门日出才开。", 40, vec![], 2_000).unwrap();
    save_memory(&workspace, &root, bot(), &store).unwrap();

    let view = view(&root, bot(), now).unwrap();
    assert!(view.active);
    assert!(view.configured);
    assert_eq!(view.reason, None);
    assert_eq!(view.origin.as_deref(), Some("sidecar"));
    assert_eq!(view.config_path, format!(".hbot/roleplay/{}.json", bot()));
    let card = view.card.expect("应该返回角色卡摘要");
    assert_eq!(card.name, "阿尔");
    assert_eq!(card.first_mes, "灯还亮着。");
    assert_eq!(card.world_entries.len(), 1);
    assert_eq!(card.world_entries[0].keys, vec!["港口"]);
    assert!(card.world_entries[0].content.contains("灰湾"));
    assert_eq!(card.regex_scripts, 0);
    let settings = view.settings.expect("应该返回编译设置");
    assert_eq!(settings.user_name, "旅人");
    assert_eq!(settings.max_context, 4096);
    assert_eq!(settings.memory_limit, 3);
    assert_eq!(view.variables.chat_count, 2);
    assert_eq!(view.variables.global_count, 1);
    assert_eq!(view.variables.chat["hp"], json!(12));
    assert_eq!(view.memory_count, 2);
    assert_eq!(view.memories.len(), 2);
    assert_eq!(view.memories[0].text, "北门日出才开。");
    let preview = view.preview.expect("应该返回 system 预览");
    assert!(preview.system.contains("灰湾港口的守夜人"));
    assert!(!preview.overflow);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn view_without_config_is_an_honest_empty_state() {
    let (base, root) = project();
    let view = view(&root, bot(), Timestamp::from_unix_millis(1_800_000_000_000)).unwrap();
    assert!(!view.active);
    assert!(!view.configured);
    assert!(view.reason.is_some());
    assert!(view.card.is_none());
    assert!(view.settings.is_none());
    assert!(view.preview.is_none());
    assert_eq!(view.memory_count, 0);
    assert_eq!(view.variables.chat_count, 0);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn sidecar_character_enables_runtime() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({
            "character": "cards/grey-harbor.json",
            "user_name": "旅人",
            "max_context": 4096
        }),
    );
    let mut runtime = load(&root, bot(), Timestamp::from_unix_millis(1_800_000_000_000))
        .unwrap()
        .expect("应该加载出角色扮演运行时");
    assert_eq!(runtime.card.name, "阿尔");
    assert_eq!(runtime.settings.user_name, "旅人");
    assert_eq!(runtime.settings.max_context, 4096);
    let (system, stats) = runtime.system_for("港口下雨了");
    assert!(system.contains("灰湾港口的守夜人"));
    assert!(system.contains("港口叫灰湾"));
    assert_eq!(stats.world_entries, 1);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn memory_is_recalled_persisted_and_described() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({
            "character": "cards/grey-harbor.json",
            "memory_limit": 2
        }),
    );
    let workspace = Workspace::open(root.clone()).unwrap();
    let now = Timestamp::from_unix_millis(1_800_000_000_000);
    let mut store = MemoryStore::default();
    store
        .add("钟楼的钥匙在第三块砖下面。", 80, vec!["线索".into()], 1_000)
        .unwrap();
    store.add("北门日出才开。", 40, vec![], 2_000).unwrap();
    store.add("旅店老板怕黑。", 10, vec![], 3_000).unwrap();
    save_memory(&workspace, &root, bot(), &store).unwrap();

    let mut runtime = load(&root, bot(), now).unwrap().unwrap();
    assert_eq!(runtime.memory().records.len(), 3);
    assert_eq!(runtime.settings().memory_limit, 2);
    let compiled = runtime.compile_for(&[], "钥匙在哪块砖下面");
    assert!(compiled.system.contains("## 长期记忆"));
    assert!(
        compiled.system.contains("钟楼的钥匙在第三块砖下面。"),
        "{}",
        compiled.system
    );
    assert!(!compiled.system.contains("旅店老板怕黑。"));

    let (prefixed, _) = runtime.system_for("北门什么时候开");
    assert!(prefixed.contains("北门日出才开。"), "{prefixed}");

    let listed = list_memory(&root, bot(), Some("北门"), 10, now).unwrap();
    assert_eq!(listed["count"], 3);
    assert_eq!(listed["records"][0]["text"], "北门日出才开。");
    assert!(listed["records"][0]["score"].as_f64().is_some());

    let described = describe(&root, bot(), now).unwrap();
    assert_eq!(described["memoryCount"], 3);
    assert_eq!(
        described["memoryPath"],
        format!(".hbot/roleplay/{}/memory.json", bot())
    );
    assert_eq!(described["settings"]["memoryLimit"], 2);

    let added = write_memory(
        &workspace,
        &root,
        bot(),
        &json!({
            "action": "add",
            "text": "钟楼的钥匙在第三块砖下面。",
            "importance": 90,
            "tags": ["线索", "钟楼"]
        }),
        now,
    )
    .unwrap();
    assert_eq!(added["count"], 3, "相同正文应更新而不是新增");
    assert_eq!(added["record"]["importance"], 90);
    let id = added["record"]["id"].as_str().unwrap().to_owned();

    let deleted = write_memory(
        &workspace,
        &root,
        bot(),
        &json!({"action": "delete", "id": id}),
        now,
    )
    .unwrap();
    assert_eq!(deleted["count"], 2);
    let reloaded = load(&root, bot(), now).unwrap().unwrap();
    assert_eq!(reloaded.memory().records.len(), 2);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn runtime_tool_mutations_are_marked_and_persisted() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(&root, json!({"character": "cards/grey-harbor.json"}));
    let now = Timestamp::from_unix_millis(1_800_000_000_000);
    let mut runtime = load(&root, bot(), now).unwrap().unwrap();
    assert!(!runtime.memory_dirty());
    assert!(!runtime.variables_dirty());

    let record = runtime
        .add_memory("钟楼的钥匙在第三块砖下面。", 80, vec!["线索".into()])
        .expect("非空记忆应写入");
    assert_eq!(record.effective_importance(), 80);
    assert!(runtime.memory_dirty());
    assert_eq!(runtime.recall_memory("钥匙", 5).len(), 1);

    assert!(runtime.variable("chat", "hp").is_none());
    runtime.set_variable("chat", "hp", json!(9)).unwrap();
    assert_eq!(runtime.variable("chat", "hp"), Some(&json!(9)));
    assert!(runtime.variables_dirty());
    assert!(runtime.set_variable("other", "hp", json!(1)).is_err());
    assert!(runtime.set_variable("chat", "  ", json!(1)).is_err());

    let workspace = Workspace::open(root.clone()).unwrap();
    save_memory(&workspace, &root, bot(), runtime.memory()).unwrap();
    save_variables(&workspace, &root, bot(), runtime.variables()).unwrap();
    let reloaded = load(&root, bot(), now).unwrap().unwrap();
    assert_eq!(reloaded.memory().records.len(), 1);
    assert_eq!(reloaded.variable("chat", "hp"), Some(&json!(9)));
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn roleplay_config_variables_and_memory_stay_in_each_project() {
    let (base_a, root_a) = project();
    let (base_b, root_b) = project();
    write_card(&root_a);
    write_card(&root_b);
    write_sidecar(
        &root_a,
        json!({"character": "cards/grey-harbor.json", "user_name": "甲"}),
    );
    write_sidecar(
        &root_b,
        json!({"character": "cards/grey-harbor.json", "user_name": "乙"}),
    );
    std::fs::write(
        root_a.join(CONFIG_DIR).join(format!("{}.vars.json", bot())),
        serde_json::to_vec(&json!({"chat": {"owner": "甲"}, "global": {}})).unwrap(),
    )
    .unwrap();
    std::fs::write(
        root_b.join(CONFIG_DIR).join(format!("{}.vars.json", bot())),
        serde_json::to_vec(&json!({"chat": {"owner": "乙"}, "global": {}})).unwrap(),
    )
    .unwrap();

    let workspace_a = Workspace::open(root_a.clone()).unwrap();
    let mut memory_a = MemoryStore::default();
    memory_a.add("项目甲的记忆", 80, vec![], 1_000).unwrap();
    save_memory(&workspace_a, &root_a, bot(), &memory_a).unwrap();

    let now = Timestamp::from_unix_millis(1_800_000_000_000);
    let mut runtime_a = load(&root_a, bot(), now).unwrap().unwrap();
    let mut runtime_b = load(&root_b, bot(), now).unwrap().unwrap();
    assert_eq!(runtime_a.settings().user_name, "甲");
    assert_eq!(runtime_b.settings().user_name, "乙");
    assert_eq!(runtime_a.variables().chat["owner"], json!("甲"));
    assert_eq!(runtime_b.variables().chat["owner"], json!("乙"));
    assert_eq!(runtime_a.memory().records.len(), 1);
    assert!(runtime_b.memory().is_empty());

    let (system_a, _) = runtime_a.system_for("项目甲的记忆");
    assert!(system_a.contains("## 长期记忆"));
    assert!(system_a.contains("项目甲的记忆"));
    let (system_b, _) = runtime_b.system_for("项目甲的记忆");
    assert!(!system_b.contains("## 长期记忆"));
    assert!(!system_b.contains("项目甲的记忆"));

    std::fs::remove_dir_all(base_a).ok();
    std::fs::remove_dir_all(base_b).ok();
}

#[test]
fn roleplay_writes_refuse_to_cross_project_boundary() {
    let (base_a, root_a) = project();
    let (base_b, root_b) = project();
    let workspace_b = Workspace::open(root_b.clone()).unwrap();
    let now = Timestamp::from_unix_millis(1_800_000_000_000);

    let error = save_variables(&workspace_b, &root_a, bot(), &VariableStore::default())
        .expect_err("不能把 A 项目的变量写进 B 项目");
    assert!(error.to_string().contains("项目已切换"), "{error}");

    let mut memory = MemoryStore::default();
    memory.add("只属于 A 的记忆", 50, vec![], 1_000).unwrap();
    let error = save_memory(&workspace_b, &root_a, bot(), &memory)
        .expect_err("不能把 A 项目的记忆写进 B 项目");
    assert!(error.to_string().contains("项目已切换"), "{error}");

    let error = save_config(
        &workspace_b,
        &root_a,
        bot(),
        &json!({"user_name": "甲"}),
        now,
    )
    .expect_err("不能把 A 项目的配置写进 B 项目");
    assert!(error.to_string().contains("项目已切换"), "{error}");

    assert!(
        !root_b
            .join(CONFIG_DIR)
            .join(format!("{}.vars.json", bot()))
            .exists()
    );
    assert!(
        !root_b
            .join(CONFIG_DIR)
            .join(bot().to_string())
            .join("memory.json")
            .exists()
    );
    assert!(
        !root_b
            .join(CONFIG_DIR)
            .join(format!("{}.json", bot()))
            .exists()
    );

    std::fs::remove_dir_all(base_a).ok();
    std::fs::remove_dir_all(base_b).ok();
}

#[test]
fn compile_for_keeps_examples_out_of_system() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(&root, json!({"character": "cards/grey-harbor.json"}));
    let mut runtime = load(&root, bot(), Timestamp::from_unix_millis(1_800_000_000_000))
        .unwrap()
        .unwrap();
    let compiled = runtime.compile_for(
        &[Turn {
            role: hbot_roleplay::TurnRole::User,
            text: "昨晚的雨".to_owned(),
        }],
        "今天呢",
    );
    assert!(!compiled.system.contains("阿尔：嗯。"));
    assert_eq!(compiled.examples.len(), 2);
    assert_eq!(compiled.history.len(), 1);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn context_template_wraps_history_and_input() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({
            "character": "cards/grey-harbor.json",
            "context_template": "[{{role}}|{{name}}] {{message}}"
        }),
    );
    let mut runtime = load(&root, bot(), Timestamp::from_unix_millis(1_800_000_000_000))
        .unwrap()
        .unwrap();
    let compiled = runtime.compile_for(
        &[Turn {
            role: hbot_roleplay::TurnRole::User,
            text: "昨晚的雨".to_owned(),
        }],
        "今天呢",
    );
    assert_eq!(compiled.history[0].text, "[user|用户] 昨晚的雨");
    assert_eq!(compiled.input, "[user|用户] 今天呢");
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn variables_round_trip_through_the_bot_file() {
    let (base, root) = project();
    let card = root.join("cards").join("vars.json");
    std::fs::create_dir_all(card.parent().unwrap()).unwrap();
    std::fs::write(
        &card,
        serde_json::to_vec(&json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "阿尔",
                "description": "心情：{{getvar::mood}}",
                "system_prompt": "{{setvar::mood::紧张}}",
                "first_mes": "灯还亮着。"
            }
        }))
        .unwrap(),
    )
    .unwrap();
    write_sidecar(&root, json!({"character": "cards/vars.json"}));

    let mut runtime = load(&root, bot(), Timestamp::from_unix_millis(0))
        .unwrap()
        .unwrap();
    let (preview, _) = runtime.preview_system("");
    assert!(preview.contains("心情："), "{preview}");
    assert!(!runtime.variables_dirty());
    assert!(runtime.variables().chat.is_empty());
    let compiled = runtime.compile_for(&[], "你好");
    assert!(
        compiled.system.contains("心情：紧张"),
        "{}",
        compiled.system
    );
    assert!(runtime.variables_dirty());
    let workspace = Workspace::open(root.clone()).unwrap();
    save_variables(&workspace, &root, bot(), runtime.variables()).unwrap();

    let mut reloaded = load(&root, bot(), Timestamp::from_unix_millis(0))
        .unwrap()
        .unwrap();
    assert_eq!(reloaded.variables().chat["mood"], json!("紧张"));
    let (system, _) = reloaded.system_for("");
    assert!(system.contains("心情：紧张"), "{system}");
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn missing_explicit_character_is_an_error() {
    let (base, root) = project();
    write_sidecar(&root, json!({"character": "cards/nope.json"}));
    let error = load(&root, bot(), Timestamp::from_unix_millis(0)).unwrap_err();
    assert!(error.to_string().contains("nope.json"), "错误要带上路径");
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn path_escape_is_rejected() {
    let (base, root) = project();
    let outside = base.join("outside.json");
    std::fs::write(
        &outside,
        serde_json::to_vec(&json!({"name": "外面的卡"})).unwrap(),
    )
    .unwrap();
    write_sidecar(&root, json!({"character": "../outside.json"}));
    let error = load(&root, bot(), Timestamp::from_unix_millis(0)).unwrap_err();
    assert!(error.to_string().contains("逃出"), "错误要说明逃逸");
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn disabled_config_returns_none() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({"character": "cards/grey-harbor.json", "enabled": false}),
    );
    assert!(
        load(&root, bot(), Timestamp::from_unix_millis(0))
            .unwrap()
            .is_none()
    );
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn extra_world_file_is_merged() {
    let (base, root) = project();
    write_card(&root);
    std::fs::write(
        root.join("world.json"),
        serde_json::to_vec(&json!([
            {"keys": ["灯塔"], "content": "灯塔已经熄了三年", "insertion_order": 20}
        ]))
        .unwrap(),
    )
    .unwrap();
    write_sidecar(
        &root,
        json!({"character": "cards/grey-harbor.json", "world": "world.json"}),
    );
    let mut runtime = load(&root, bot(), Timestamp::from_unix_millis(0))
        .unwrap()
        .unwrap();
    let (system, _) = runtime.system_for("灯塔还亮吗");
    assert!(system.contains("灯塔已经熄了三年"));
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn persona_source_can_point_at_a_card() {
    let (base, root) = project();
    write_card(&root);
    std::fs::write(
        root.join("bots.json"),
        serde_json::to_vec(&json!({
            "bots": [{
                "id": bot().to_string(),
                "profile": {"persona": {"name": "阿尔", "source": "cards/grey-harbor.json"}}
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let runtime = load(&root, bot(), Timestamp::from_unix_millis(0))
        .unwrap()
        .expect("persona.source 指向卡片时应该启用");
    assert_eq!(runtime.card.name, "阿尔");
    assert_eq!(runtime.origin, Origin::Persona);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn non_file_persona_source_is_ignored() {
    let (base, root) = project();
    std::fs::write(
        root.join("bots.json"),
        serde_json::to_vec(&json!({
            "bots": [{
                "id": bot().to_string(),
                "profile": {"persona": {"name": "外部角色", "source": "chub:some-id"}}
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(
        load(&root, bot(), Timestamp::from_unix_millis(0))
            .unwrap()
            .is_none()
    );
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn invalid_sidecar_json_reports_the_file() {
    let (base, root) = project();
    std::fs::write(
        root.join(CONFIG_DIR).join(format!("{}.json", bot())),
        b"{ not json",
    )
    .unwrap();
    let error = load(&root, bot(), Timestamp::from_unix_millis(0)).unwrap_err();
    assert!(error.to_string().contains("角色扮演配置 JSON 不合法"));
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_writes_and_describes_the_card() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({
            "character": "cards/grey-harbor.json",
            "user_name": "旅人",
            "max_context": 4096,
            "scan_depth": 6,
            "temperature": 0.7
        }),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    assert_eq!(described["active"], true);
    assert_eq!(described["origin"], "sidecar");
    assert_eq!(described["card"]["name"], "阿尔");
    assert_eq!(described["card"]["firstMes"], "灯还亮着。");
    assert_eq!(described["settings"]["userName"], "旅人");
    assert_eq!(described["settings"]["maxContext"], 4096);
    assert_eq!(described["settings"]["scanDepth"], 6);

    let path = root.join(CONFIG_DIR).join(format!("{}.json", bot()));
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(raw["character"], "cards/grey-harbor.json");
    assert_eq!(raw["user_name"], "旅人");
    assert_eq!(raw["max_context"], 4096);
    assert_eq!(raw["scan_depth"], 6);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_armor_defaults_on_and_can_turn_off() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({
            "character": "cards/grey-harbor.json",
            "user_name": "旅人"
        }),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    assert_eq!(described["settings"]["armor"], true);
    assert!(
        described["preview"]["system"]
            .as_str()
            .unwrap()
            .contains("## 角色卡护甲")
    );

    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({ "armor": false }),
        Timestamp::from_unix_millis(1_800_000_000_001),
    )
    .unwrap();
    assert_eq!(described["settings"]["armor"], false);
    assert!(
        !described["preview"]["system"]
            .as_str()
            .unwrap()
            .contains("## 角色卡护甲")
    );
    let path = root.join(CONFIG_DIR).join(format!("{}.json", bot()));
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(raw["armor"], false);

    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({ "armor": true }),
        Timestamp::from_unix_millis(1_800_000_000_002),
    )
    .unwrap();
    assert_eq!(described["settings"]["armor"], true);
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(raw["armor"], true);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_writes_advanced_world_and_author_note() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({
            "character": "cards/grey-harbor.json",
            "recursive_world_info": true,
            "max_recursion_steps": 5,
            "min_activations": 3,
            "min_activations_depth_max": 12,
            "author_note": "保持短句，不要替 {{user}} 说话。",
            "author_note_depth": 3,
            "author_note_interval": 2,
            "author_note_role": "assistant"
        }),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    let settings = &described["settings"];
    assert_eq!(settings["recursiveWorldInfo"], true);
    assert_eq!(settings["maxRecursionSteps"], 5);
    assert_eq!(settings["minActivations"], 3);
    assert_eq!(settings["minActivationsDepthMax"], 12);
    assert_eq!(settings["authorNoteChars"], 21);
    assert_eq!(settings["authorNoteDepth"], 3);
    assert_eq!(settings["authorNoteInterval"], 2);
    assert_eq!(settings["authorNoteRole"], "assistant");

    let path = root.join(CONFIG_DIR).join(format!("{}.json", bot()));
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(raw["recursive_world_info"], true);
    assert_eq!(raw["author_note_role"], "assistant");
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_reorders_system_blocks_and_can_reset() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({
            "character": "cards/grey-harbor.json",
            "prompt_order": ["system", "scenario", "character_description"]
        }),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    assert_eq!(
        described["settings"]["promptOrder"],
        json!(["system", "scenario", "character_description"])
    );
    let system = described["preview"]["system"].as_str().unwrap();
    let scenario = system.find("## 场景").expect("场景块");
    let description = system.find("## 角色：").expect("角色块");
    assert!(scenario < description);
    assert!(!system.contains("## 性格"));

    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({"prompt_order": []}),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    assert_eq!(
        described["settings"]["promptOrder"],
        json!([
            "system",
            "persona",
            "world_before",
            "character_description",
            "character_personality",
            "scenario",
            "world_after",
            "memory",
            "author_note",
            "depth_prompt",
            "examples",
            "post_history"
        ])
    );
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_story_string_replaces_system_and_can_clear() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({
            "character": "cards/grey-harbor.json",
            "story_string": "{{scenario}}"
        }),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    assert_eq!(described["settings"]["storyStringChars"], 12);
    let system = described["preview"]["system"].as_str().unwrap();
    assert!(system.starts_with("雨夜"));
    assert!(system.contains("## 角色卡护甲"));

    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({"story_string": "   "}),
        Timestamp::from_unix_millis(1_800_000_000_001),
    )
    .unwrap();
    assert_eq!(described["settings"]["storyStringChars"], 0);
    assert!(
        described["preview"]["system"]
            .as_str()
            .unwrap()
            .contains("## 角色：阿尔")
    );
    let raw = read_config(&root, bot()).unwrap().unwrap();
    assert!(raw.get("story_string").is_none());
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn runtime_applies_card_regex_to_input_and_output() {
    let (base, root) = project();
    let path = root.join("cards").join("regex.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "name": "阿尔",
            "description": "守夜人",
            "extensions": {
                "regex_scripts": [
                    {"findRegex": "/蓝月/g", "replaceString": "red moon", "placement": [1]},
                    {
                        "findRegex": "/（[^）]*）/g",
                        "replaceString": "",
                        "placement": [2]
                    }
                ]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    write_sidecar(&root, json!({"character": "cards/regex.json"}));
    let runtime = load(&root, bot(), Timestamp::from_unix_millis(1_800_000_000_000))
        .unwrap()
        .unwrap();
    assert_eq!(
        runtime.rewrite("蓝月升起来了", RegexTarget::UserInput),
        "red moon升起来了"
    );
    assert_eq!(
        runtime.rewrite("他笑了（OOC：别当真）", RegexTarget::Assistant),
        "他笑了"
    );
    assert_eq!(
        runtime.rewrite("蓝月（旁白）", RegexTarget::Assistant),
        "蓝月",
        "输出位置不跑用户输入脚本"
    );
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_sets_and_describes_the_tokenizer() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({
            "character": "cards/grey-harbor.json",
            "tokenizer": "o200k_base"
        }),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    assert_eq!(described["settings"]["tokenizer"], "o200k_base");
    let runtime = load(&root, bot(), Timestamp::from_unix_millis(1_800_000_000_001))
        .unwrap()
        .unwrap();
    assert_eq!(runtime.settings().tokenizer, Tokenizer::O200kBase);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn author_note_role_accepts_numbers_and_unknown_values_fall_back_to_system() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({"character": "cards/grey-harbor.json", "author_note": "测试", "author_note_role": "2"}),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    assert_eq!(described["settings"]["authorNoteRole"], "assistant");
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({"author_note_role": "旁白"}),
        Timestamp::from_unix_millis(1_800_000_000_001),
    )
    .unwrap();
    assert_eq!(described["settings"]["authorNoteRole"], "system");
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_can_clear_the_author_note() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    save_config(
        &workspace,
        &root,
        bot(),
        &json!({"character": "cards/grey-harbor.json", "author_note": "先写一条"}),
        Timestamp::from_unix_millis(1_800_000_000_000),
    )
    .unwrap();
    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({"author_note": "   "}),
        Timestamp::from_unix_millis(1_800_000_000_001),
    )
    .unwrap();
    assert_eq!(described["settings"]["authorNoteChars"], 0);
    let raw = read_config(&root, bot()).unwrap().unwrap();
    assert!(raw.get("author_note").is_none());
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_rejects_a_bad_card_without_touching_the_file() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    write_sidecar(&root, json!({"character": "cards/grey-harbor.json"}));
    let path = root.join(CONFIG_DIR).join(format!("{}.json", bot()));
    let before = std::fs::read_to_string(&path).unwrap();

    let error = save_config(
        &workspace,
        &root,
        bot(),
        &json!({"character": "cards/nope.json"}),
        Timestamp::from_unix_millis(0),
    )
    .unwrap_err();
    assert!(error.to_string().contains("找不到"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn save_config_can_clear_the_character() {
    let (base, root) = project();
    write_card(&root);
    let workspace = Workspace::open(root.clone()).unwrap();
    write_sidecar(&root, json!({"character": "cards/grey-harbor.json"}));

    let described = save_config(
        &workspace,
        &root,
        bot(),
        &json!({"character": ""}),
        Timestamp::from_unix_millis(0),
    )
    .unwrap();
    assert_eq!(described["active"], false);
    let raw = read_config(&root, bot()).unwrap().unwrap();
    assert!(raw.get("character").is_none());
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn import_card_writes_a_unique_copy_and_updates_the_sidecar() {
    let (base, root) = project();
    write_sidecar(&root, json!({ "enabled": true }));
    std::fs::create_dir_all(root.join("imports")).unwrap();
    std::fs::write(
        root.join("imports").join("hero.json"),
        serde_json::to_vec(&json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "Imported Hero",
                "description": "从别的项目搬来的卡",
                "first_mes": "我来了。"
            }
        }))
        .unwrap(),
    )
    .unwrap();
    let workspace = Workspace::open(root.clone()).unwrap();

    let result = edit::import_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::Card,
        "imports/hero.json",
        None,
        Timestamp::from_unix_millis(1),
    )
    .expect("import card");

    assert!(result.path.starts_with("cards/"));
    assert_eq!(
        result.view.card.as_ref().expect("imported card").name,
        "Imported Hero"
    );
    let config = read_config(&root, bot()).unwrap().expect("sidecar");
    assert_eq!(config["character"], result.path);
    let copied = std::fs::read(root.join(&result.path)).unwrap();
    assert_eq!(
        copied,
        std::fs::read(root.join("imports/hero.json")).unwrap()
    );
    assert!(result.backup_path.is_some());
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn import_world_writes_entries_and_points_the_sidecar_at_them() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({ "enabled": true, "character": "cards/grey-harbor.json" }),
    );
    std::fs::create_dir_all(root.join("imports")).unwrap();
    std::fs::write(
        root.join("imports").join("lore.json"),
        serde_json::to_vec(&json!({
            "entries": [
                {"keys": ["港口"], "content": "港口叫灰湾"},
                {"keys": ["灯塔"], "content": "灯塔每晚亮着"}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let workspace = Workspace::open(root.clone()).unwrap();

    let result = edit::import_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::World,
        "imports/lore.json",
        None,
        Timestamp::from_unix_millis(1),
    )
    .expect("import world");

    assert!(result.path.starts_with("worldbooks/"));
    let config = read_config(&root, bot()).unwrap().expect("sidecar");
    assert_eq!(config["world"], result.path);
    assert!(root.join(&result.path).is_file());
    let external = result
        .view
        .world_book
        .as_ref()
        .expect("world view")
        .sources
        .iter()
        .find(|source| source.kind == "external")
        .expect("external source");
    assert_eq!(external.entries.len(), 2);
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn export_then_import_reuses_a_card_across_bots() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({ "enabled": true, "character": "cards/grey-harbor.json" }),
    );
    let workspace = Workspace::open(root.clone()).unwrap();
    let now = Timestamp::from_unix_millis(1);

    let exported = edit::export_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::Card,
        "exports/grey-harbor.json",
        false,
        now,
    )
    .expect("export card");
    assert_eq!(exported.path, "exports/grey-harbor.json");
    assert!(exported.backup_path.is_none());

    let second = BotId::from_uuid(Uuid::from_u128(8));
    write_sidecar(&root, json!({ "enabled": true }));
    let imported = edit::import_transfer(
        &workspace,
        &root,
        second,
        BotRoleplayTransferKind::Card,
        "exports/grey-harbor.json",
        None,
        now,
    )
    .expect("reuse card");
    assert_eq!(
        imported.view.card.as_ref().expect("reused card").name,
        "阿尔"
    );
    assert_ne!(imported.path, "cards/grey-harbor.json");
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn exports_a_png_embedded_worldbook_to_json_without_losing_unknown_fields() {
    let (base, root) = project();
    write_png_card(&root);
    write_sidecar(
        &root,
        json!({ "enabled": true, "character": "cards/png-hero.png" }),
    );
    let workspace = Workspace::open(root.clone()).unwrap();

    let result = edit::export_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::World,
        "exports/png-lore.json",
        false,
        Timestamp::from_unix_millis(1),
    )
    .expect("export png embedded worldbook");

    assert_eq!(result.path, "exports/png-lore.json");
    let exported: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join(&result.path)).unwrap()).unwrap();
    assert_eq!(exported["entries"][0]["content"], "港口叫灰湾");
    assert_eq!(exported["entries"][0]["customEntryField"], json!(true));
    assert_eq!(exported["extensions"]["custom"]["keep"], json!(true));
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn export_refuses_to_overwrite_without_the_flag_and_reports_the_written_hash() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(
        &root,
        json!({ "enabled": true, "character": "cards/grey-harbor.json" }),
    );
    let workspace = Workspace::open(root.clone()).unwrap();
    let now = Timestamp::from_unix_millis(1);

    edit::export_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::Card,
        "exports/card.json",
        false,
        now,
    )
    .expect("first export");
    let conflict = edit::export_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::Card,
        "exports/card.json",
        false,
        now,
    )
    .expect_err("second export must conflict");
    assert!(matches!(conflict, HbotError::Conflict { .. }));
    let replaced = edit::export_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::Card,
        "exports/card.json",
        true,
        now,
    )
    .expect("forced export");
    assert_eq!(
        replaced.hash,
        hbot_workspace::hash_bytes(&std::fs::read(root.join("exports/card.json")).unwrap())
    );
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn failed_import_config_write_removes_the_copied_asset() {
    let (base, root) = project();
    write_sidecar(
        &root,
        json!({ "enabled": true, "character": "cards/kEEP.json" }),
    );
    std::fs::create_dir_all(root.join("imports")).unwrap();
    std::fs::write(
        root.join("imports").join("hero.json"),
        serde_json::to_vec(&json!({
            "spec": "chara_card_v2",
            "data": { "name": "不会留下", "first_mes": "hi" }
        }))
        .unwrap(),
    )
    .unwrap();
    let workspace = Workspace::open(root.clone()).unwrap();

    let error = edit::import_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::Card,
        "imports/hero.json",
        Some("wrong-hash"),
        Timestamp::from_unix_millis(1),
    )
    .expect_err("hash conflict must fail");
    assert!(matches!(error, HbotError::Conflict { .. }));
    let cards = root.join("cards");
    assert!(
        !cards.exists() || std::fs::read_dir(&cards).unwrap().next().is_none(),
        "配置失败后导入素材必须清掉"
    );
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn import_rejects_an_empty_worldbook() {
    let (base, root) = project();
    write_sidecar(&root, json!({ "enabled": true }));
    std::fs::create_dir_all(root.join("imports")).unwrap();
    std::fs::write(
        root.join("imports").join("empty.json"),
        br#"{"entries":[]}"#,
    )
    .unwrap();
    let workspace = Workspace::open(root.clone()).unwrap();
    let error = edit::import_transfer(
        &workspace,
        &root,
        bot(),
        BotRoleplayTransferKind::World,
        "imports/empty.json",
        None,
        Timestamp::from_unix_millis(1),
    )
    .expect_err("empty world must fail");
    assert!(matches!(error, HbotError::Invalid { .. }));
    assert!(!root.join("worldbooks").exists());
    let _ = std::fs::remove_dir_all(base);
}

#[tokio::test]
async fn empty_chat_without_a_card_is_a_none_probe_not_an_error() {
    let (base, root) = project();
    std::fs::write(
        root.join("bots.json"),
        format!(
            r#"{{"bots":[{{"id":"{}","platform":"local","name":"守夜人"}}]}}"#,
            bot()
        ),
    )
    .unwrap();
    let state = crate::AppState::open(
        base.join("data"),
        Arc::new(SystemClock),
        Arc::new(crate::UuidIds),
    )
    .unwrap();
    state.open_project(&root).await.unwrap();
    let state = Arc::new(state);

    let reply = crate::app::bot_chat::chat(&state, bot(), Vec::new())
        .await
        .expect("没有角色卡的空历史不应报错，UI 要能安全探测");
    assert!(reply.text.is_empty());
    assert!(reply.model.is_empty());
    assert_eq!(reply.source, "none");
    assert_eq!(reply.prompt_tokens, 0);
    assert_eq!(reply.completion_tokens, 0);
    assert!(reply.context.is_none());
    std::fs::remove_dir_all(base).ok();
}

#[tokio::test]
async fn empty_chat_returns_the_card_greeting_without_a_model() {
    let (base, root) = project();
    write_card(&root);
    write_sidecar(&root, json!({"character": "cards/grey-harbor.json"}));
    std::fs::write(
        root.join("bots.json"),
        format!(
            r#"{{"bots":[{{"id":"{}","platform":"local","name":"守夜人"}}]}}"#,
            bot()
        ),
    )
    .unwrap();
    let state = crate::AppState::open(
        base.join("data"),
        Arc::new(SystemClock),
        Arc::new(crate::UuidIds),
    )
    .unwrap();
    state.open_project(&root).await.unwrap();
    let state = Arc::new(state);

    let reply = crate::app::bot_chat::chat(&state, bot(), Vec::new())
        .await
        .expect("空历史应该返回开场白");
    assert_eq!(reply.text, "灯还亮着。");
    assert_eq!(reply.source, "first_mes");
    assert_eq!(reply.prompt_tokens, 0);
    assert_eq!(reply.completion_tokens, 0);
    assert!(reply.context.is_none());
    std::fs::remove_dir_all(base).ok();
}

#[tokio::test]
async fn session_create_can_pick_an_alternate_greeting() {
    let (base, root) = project();
    let state = open_card_project(&base, &root).await;

    let created = crate::app::bot_session::command_create(
        &state,
        bot(),
        None,
        Some("海雾还没散。".to_owned()),
    )
    .await
    .expect("备选开场白应能建会话");
    assert_eq!(created.turns.len(), 1);
    assert_eq!(created.turns[0].content, "海雾还没散。");
    assert_eq!(
        created.turns[0].source.as_deref(),
        Some("alternate_greeting")
    );
    assert_eq!(
        created.turns[0].model.as_deref(),
        Some("roleplay:alternate_greeting")
    );
    std::fs::remove_dir_all(base).ok();
}

#[tokio::test]
async fn session_create_rejects_a_greeting_not_on_the_card() {
    let (base, root) = project();
    let state = open_card_project(&base, &root).await;

    let error = crate::app::bot_session::command_create(
        &state,
        bot(),
        None,
        Some("这句不在卡里。".to_owned()),
    )
    .await
    .expect_err("任意文本不能被伪装成角色卡开场白");
    assert!(
        error.to_string().contains("开场白不在当前角色卡里"),
        "错误应指出开场白不在卡里，实际：{error}"
    );
    assert!(
        crate::app::bot_session::command_list(&state, bot())
            .await
            .expect("list")
            .is_empty(),
        "拒绝后不能留下半份会话"
    );
    std::fs::remove_dir_all(base).ok();
}

#[tokio::test]
async fn session_create_empty_greeting_starts_blank() {
    let (base, root) = project();
    let state = open_card_project(&base, &root).await;

    let created = crate::app::bot_session::command_create(&state, bot(), None, Some(String::new()))
        .await
        .expect("空串应建空白会话");
    assert!(created.turns.is_empty(), "空白会话不能偷偷写 first_mes");
    std::fs::remove_dir_all(base).ok();
}

#[test]
fn turn_snapshot_keeps_pre_turn_memory_and_variables() {
    let (base, root) = project();
    let memory = memory_path(&root, bot());
    let variables = variables_path(&root, bot());
    std::fs::create_dir_all(memory.parent().expect("memory parent")).unwrap();
    std::fs::create_dir_all(variables.parent().expect("variables parent")).unwrap();
    std::fs::write(&memory, r#"{"records":[{"text":"旧记忆"}]}"#).unwrap();
    std::fs::write(&variables, r#"{"chat":{"hp":7},"global":{}}"#).unwrap();

    let workspace = Workspace::open(root.clone()).unwrap();
    let path = edit::snapshot_turn(&workspace, &root, bot(), Timestamp::from_unix_millis(1234))
        .unwrap()
        .expect("有记忆/变量时必须产生快照");
    assert!(!path.is_empty(), "快照路径不能是空串");

    let backups = edit::list_backups(&root, bot()).unwrap();
    assert_eq!(backups.backups[0].section, "turn");
    let mut files = backups.backups[0].files.clone();
    files.sort();
    assert_eq!(
        files,
        vec![
            format!(".hbot/roleplay/{bot}.vars.json", bot = bot()),
            format!(".hbot/roleplay/{bot}/memory.json", bot = bot()),
        ]
    );
    let _ = std::fs::remove_dir_all(base);
}
