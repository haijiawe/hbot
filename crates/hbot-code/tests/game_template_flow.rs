//! 游戏模板的端到端流程：真脚手架、真编译、真 isolate。
//!
//! 只替换 KV 宿主端口：
//! ① `/开始` 建立有目标的 1-100 对局；② 猜测范围会收敛；
//! ③ 同一消息重放不会重复累计尝试次数；④ 猜中/用完 5 次都会结算战绩；
//! ⑤ `/放弃` 不清战绩。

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
const CONVERSATION: &str = "conv-game";
const SENDER: &str = "u-game";

struct Project(PathBuf);

impl Project {
    fn game() -> Self {
        let root = std::env::temp_dir().join(format!(
            "hbot-game-template-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        scaffold_template(&root, "demo", "game").expect("game 模板应能脚手架");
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

fn dispatch_with_id(sandbox: &Sandbox, text: &str, message_id: &str) -> Vec<String> {
    let outcome = sandbox
        .dispatch(&json!({
            "botId": BOT,
            "conversationId": CONVERSATION,
            "senderId": SENDER,
            "messageId": message_id,
            "externalId": message_id,
            "kind": "private",
            "conversationExternalId": "private-game",
            "receivedAt": 1_700_000_000_000_i64,
            "text": text,
            "raw": {},
        }))
        .unwrap_or_else(|error| panic!("事件 `{text}` 应成功：{error}"));
    outcome.replies
}

fn dispatch(sandbox: &Sandbox, text: &str) -> Vec<String> {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    dispatch_with_id(sandbox, text, &format!("m-{id}"))
}

fn one(replies: &[String], needle: &str) {
    assert!(
        replies.iter().any(|reply| reply.contains(needle)),
        "回复中应包含 `{needle}`，实际：{replies:?}"
    );
}

fn read_number(state: &MemoryState, key: &str, field: &str) -> i64 {
    let value = state
        .kv
        .lock()
        .expect("kv")
        .get(key)
        .cloned()
        .unwrap_or_else(|| panic!("缺少键 {key}"));
    value[field]
        .as_i64()
        .unwrap_or_else(|| panic!("键 {key} 的 {field} 不是整数：{value}"))
}

#[test]
fn game_template_has_rounds_idempotent_guesses_and_stats() {
    let project = Project::game();
    let compiled = compile_project(&project.0).expect("game 模板应编译");
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");

    let state = Arc::new(MemoryState::default());
    let backend: Arc<dyn BotState> = state.clone();
    let reader: Arc<dyn HistoryReader> = state.clone();
    sandbox.set_state(backend, reader);

    let game_key = format!("game:{CONVERSATION}:{SENDER}");
    let stats_key = format!("stats:{CONVERSATION}:{SENDER}");

    one(&dispatch(&sandbox, "/开始"), "1-100");
    let target = read_number(&state, &game_key, "target");
    assert!((1..=100).contains(&target), "目标应在 1-100：{target}");

    let bad = dispatch(&sandbox, "/猜 101");
    one(&bad, "1-100");
    assert_eq!(
        read_number(&state, &game_key, "attempts"),
        0,
        "越界猜测不应消耗次数"
    );

    let wrong = if target < 100 { target + 1 } else { target - 1 };
    let wrong_text = format!("/猜 {wrong}");
    one(
        &dispatch_with_id(&sandbox, &wrong_text, "replay-guard"),
        if target < 100 {
            "太大了"
        } else {
            "太小了"
        },
    );
    assert_eq!(read_number(&state, &game_key, "attempts"), 1);

    // 同一 messageId 的 at-least-once 重放不再消耗一次机会。
    let replay = dispatch_with_id(&sandbox, &wrong_text, "replay-guard");
    one(&replay, "已经处理过");
    assert_eq!(
        read_number(&state, &game_key, "attempts"),
        1,
        "重放不能重复累计次数"
    );

    one(&dispatch(&sandbox, "/状态"), "已猜 1 次");
    let win = dispatch(&sandbox, &format!("/猜 {target}"));
    one(&win, "猜中了");
    one(&win, "得 70 分");
    assert!(
        state.kv.lock().expect("kv").get(&game_key).is_none(),
        "胜局结算后应删掉对局状态"
    );
    assert_eq!(read_number(&state, &stats_key, "games"), 1);
    assert_eq!(read_number(&state, &stats_key, "wins"), 1);
    assert_eq!(read_number(&state, &stats_key, "best"), 70);
    assert_eq!(read_number(&state, &stats_key, "total"), 70);

    // 胜局重放没有对局可结算，战绩不变。
    let replay_win = dispatch_with_id(&sandbox, &format!("/猜 {target}"), "replay-win");
    one(&replay_win, "当前没有进行中的对局");
    assert_eq!(read_number(&state, &stats_key, "total"), 70);

    one(&dispatch(&sandbox, "/战绩"), "1 局，1 胜");
    one(&dispatch(&sandbox, "/战绩"), "累计 70 分");

    one(&dispatch(&sandbox, "/开始"), "1-100");
    one(&dispatch(&sandbox, "/放弃"), "已放弃本局");
    assert!(
        state.kv.lock().expect("kv").get(&game_key).is_none(),
        "放弃后应删掉对局"
    );
    assert_eq!(
        read_number(&state, &stats_key, "games"),
        1,
        "放弃不应增加局数"
    );

    one(&dispatch(&sandbox, "/开始"), "1-100");
    let lost_target = read_number(&state, &game_key, "target");
    let lost_wrong = if lost_target < 100 {
        lost_target + 1
    } else {
        lost_target - 1
    };
    for index in 0..5 {
        let reply = dispatch(&sandbox, &format!("/猜 {lost_wrong}"));
        if index < 4 {
            assert!(
                reply.iter().any(|line| line.contains("还剩")),
                "第 {} 次猜测应提示剩余次数：{reply:?}",
                index + 1
            );
        } else {
            one(&reply, "答案是");
            one(&reply, "本局不记胜利");
        }
    }
    assert!(
        state.kv.lock().expect("kv").get(&game_key).is_none(),
        "败局结算后应删掉对局"
    );
    assert_eq!(read_number(&state, &stats_key, "games"), 2);
    assert_eq!(read_number(&state, &stats_key, "wins"), 1);
}
