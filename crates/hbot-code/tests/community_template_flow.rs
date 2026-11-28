//! 社群模板的端到端流程：真的脚手架、真编译、真 isolate。
//!
//! 只替换宿主端口（KV），因为那是调用方不该复现的部分：
//! ① 普通闲聊默认沉默；② `/规则`、`/帮助` 能回答；
//! ③ `/签到` 只成功一次，`/我的` 读得到积分；
//! ④ 风控词会提醒并记录，十分钟内不重复提醒；
//! ⑤ 同一会话同一发送者每分钟第 6 条触发刷屏提醒。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hbot_code::{HttpConfig, Limits, Sandbox, compile_project, scaffold_template};
use hbot_core::{
    BotId, BotState, BotStateError, ConversationId, HistoryEntry, HistoryReader, KvEntry,
    KvWriteOptions,
};
use serde_json::{Value, json};

const BOT: &str = "00000000-0000-0000-0000-000000000001";

struct Project(PathBuf);

impl Project {
    fn community() -> Self {
        let root = std::env::temp_dir().join(format!(
            "hbot-community-template-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        scaffold_template(&root, "demo", "community").expect("community 模板应能脚手架");
        Self(root)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct MemoryState {
    kv: Mutex<HashMap<String, Value>>,
}

impl BotState for MemoryState {
    fn kv_get(&self, _bot_id: &BotId, key: &str) -> Result<Option<Value>, BotStateError> {
        Ok(self.kv.lock().expect("kv").get(key).cloned())
    }

    fn kv_set(
        &self,
        _bot_id: &BotId,
        key: &str,
        value: Value,
        _options: KvWriteOptions,
    ) -> Result<(), BotStateError> {
        self.kv.lock().expect("kv").insert(key.to_owned(), value);
        Ok(())
    }

    fn kv_delete(&self, _bot_id: &BotId, key: &str) -> Result<bool, BotStateError> {
        Ok(self.kv.lock().expect("kv").remove(key).is_some())
    }

    fn kv_list(&self, _bot_id: &BotId, prefix: Option<&str>) -> Result<Vec<String>, BotStateError> {
        let kv = self.kv.lock().expect("kv");
        let mut keys: Vec<String> = kv
            .keys()
            .filter(|key| prefix.is_none_or(|prefix| key.starts_with(prefix)))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    fn kv_set_many(
        &self,
        _bot_id: &BotId,
        entries: Vec<KvEntry>,
        _options: KvWriteOptions,
    ) -> Result<(), BotStateError> {
        let mut kv = self.kv.lock().expect("kv");
        for entry in entries {
            kv.insert(entry.key, entry.value);
        }
        Ok(())
    }
}

impl HistoryReader for MemoryState {
    fn history(
        &self,
        _bot_id: &BotId,
        _conversation_id: &ConversationId,
        _limit: u32,
    ) -> Result<Vec<HistoryEntry>, BotStateError> {
        Ok(Vec::new())
    }
}

fn dispatch(sandbox: &Sandbox, conversation: &str, sender: &str, text: &str) -> Vec<String> {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let outcome = sandbox
        .dispatch(&json!({
            "botId": BOT,
            "conversationId": conversation,
            "senderId": sender,
            "messageId": format!("m-{id}"),
            "externalId": format!("e-{id}"),
            "kind": "group",
            "conversationExternalId": conversation,
            "receivedAt": 1_700_000_000_000_i64 + i64::try_from(id).unwrap_or(0),
            "text": text,
            "raw": {},
        }))
        .unwrap_or_else(|error| panic!("事件 `{text}` 应成功：{error}"));
    outcome.replies
}

#[test]
fn community_template_silence_rules_checkin_and_moderation() {
    let project = Project::community();
    let compiled = compile_project(&project.0).expect("community 模板应编译");
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");

    let state = Arc::new(MemoryState::default());
    let backend: Arc<dyn BotState> = state.clone();
    let reader: Arc<dyn HistoryReader> = state.clone();
    sandbox.set_state(backend, reader);

    let silent = dispatch(&sandbox, "conv-a", "u1", "大家好");
    assert!(silent.is_empty(), "普通闲聊应默认沉默，实际：{silent:?}");

    let rules = dispatch(&sandbox, "conv-a", "u1", "/规则");
    assert!(
        rules.iter().any(|reply| reply.contains("群规")),
        "/规则 应回群规，实际：{rules:?}"
    );

    let checkin = dispatch(&sandbox, "conv-a", "u1", "/签到");
    assert!(
        checkin.iter().any(|reply| reply.contains("签到成功")),
        "首次签到应成功，实际：{checkin:?}"
    );
    let again = dispatch(&sandbox, "conv-a", "u1", "/签到");
    assert!(
        again.iter().any(|reply| reply.contains("已经签到")),
        "同一天重复签到应被拒绝，实际：{again:?}"
    );
    let me = dispatch(&sandbox, "conv-a", "u1", "/我的");
    assert!(
        me.iter().any(|reply| reply.contains("积分：3")),
        "/我的 应读回 3 分，实际：{me:?}"
    );

    let risk = dispatch(&sandbox, "conv-b", "u1", "加微信领福利");
    assert!(
        risk.iter().any(|reply| reply.contains("风控词")),
        "命中风控词应提醒，实际：{risk:?}"
    );
    let risk_again = dispatch(&sandbox, "conv-b", "u1", "加微信领福利");
    assert!(
        risk_again.is_empty(),
        "十分钟内重复风控不应重复提醒，实际：{risk_again:?}"
    );
    let risk_count = state
        .kv
        .lock()
        .expect("kv")
        .get("risk:conv-b:u1")
        .cloned()
        .expect("风控命中应写入 risk:<conversation>:<sender>");
    assert_eq!(risk_count, json!(2), "两次命中都要计数");

    for index in 0..5 {
        let flood = dispatch(&sandbox, "conv-c", "u2", &format!("哈哈 {index}"));
        assert!(flood.is_empty(), "前 5 条应沉默，实际：{flood:?}");
    }
    let sixth = dispatch(&sandbox, "conv-c", "u2", "哈哈 5");
    assert!(
        sixth.iter().any(|reply| reply.contains("6 条")),
        "第 6 条应触发刷屏提醒，实际：{sixth:?}"
    );
}
