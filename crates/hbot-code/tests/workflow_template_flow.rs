//! 流程模板的端到端办理流程：真脚手架、真编译、真 isolate。
//!
//! 只替换 KV 宿主端口：
//! ① `/办理` 进入槽位收集；② 类型分支决定事项提示；
//! ③ 称呼/手机号/事项的校验会拒绝坏输入；
//! ④ `/确认` 同时写人工工单与 `request:` 审计记录；
//! ⑤ `/状态` 能读回，`/撤销` 能撤回待处理提交。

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
const CONVERSATION: &str = "conv-workflow";
const SENDER: &str = "u-flow";

struct Project(PathBuf);

impl Project {
    fn workflow() -> Self {
        let root = std::env::temp_dir().join(format!(
            "hbot-workflow-template-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        scaffold_template(&root, "demo", "workflow").expect("workflow 模板应能脚手架");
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

fn dispatch(sandbox: &Sandbox, text: &str) -> Vec<String> {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let outcome = sandbox
        .dispatch(&json!({
            "botId": BOT,
            "conversationId": CONVERSATION,
            "senderId": SENDER,
            "messageId": format!("m-{id}"),
            "externalId": format!("e-{id}"),
            "kind": "private",
            "conversationExternalId": "private-flow",
            "receivedAt": 1_700_000_000_000_i64 + i64::try_from(id).unwrap_or(0),
            "text": text,
            "raw": {},
        }))
        .unwrap_or_else(|error| panic!("事件 `{text}` 应成功：{error}"));
    outcome.replies
}

fn one(replies: &[String], needle: &str) {
    assert!(
        replies.iter().any(|reply| reply.contains(needle)),
        "回复中应包含 `{needle}`，实际：{replies:?}"
    );
}

#[test]
fn workflow_template_collects_validates_submits_and_undoes() {
    let project = Project::workflow();
    let compiled = compile_project(&project.0).expect("workflow 模板应编译");
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");

    let state = Arc::new(MemoryState::default());
    let backend: Arc<dyn BotState> = state.clone();
    let reader: Arc<dyn HistoryReader> = state.clone();
    sandbox.set_state(backend, reader);

    let start = dispatch(&sandbox, "/办理");
    one(&start, "请选择办理类型");

    let bad_kind = dispatch(&sandbox, "9");
    one(&bad_kind, "回复数字 1-4");

    let kind = dispatch(&sandbox, "1");
    one(&kind, "请发称呼");

    let bad_name = dispatch(&sandbox, "名".repeat(21).as_str());
    one(&bad_name, "1-20 字");

    let name = dispatch(&sandbox, "张三");
    one(&name, "11 位手机号");

    let bad_contact = dispatch(&sandbox, "123");
    one(&bad_contact, "手机号格式不对");

    let contact = dispatch(&sandbox, "138-0013-8000");
    one(&contact, "订单号和退款原因");

    let detail = dispatch(&sandbox, "订单 A123，申请退款");
    one(&detail, "请确认");
    one(&detail, "类型：退款");

    let submitted = dispatch(&sandbox, "/确认");
    one(&submitted, "已提交，编号 R");
    one(&submitted, "人工工单");

    let flow_gone = state
        .kv
        .lock()
        .expect("kv")
        .get(&format!("flow:{CONVERSATION}:{SENDER}"))
        .cloned();
    assert!(flow_gone.is_none(), "提交后应清掉 flow 状态");

    let ticket = state
        .kv
        .lock()
        .expect("kv")
        .get(&format!("ticket:{CONVERSATION}"))
        .cloned()
        .expect("提交应写人工工单");
    assert_eq!(ticket["status"].as_str(), Some("open"));
    assert_eq!(ticket["reason"].as_str(), Some("流程：退款"));
    assert!(
        ticket["text"]
            .as_str()
            .is_some_and(|text| text.contains("订单 A123")),
        "工单正文应带事项：{ticket}"
    );
    let id = ticket["id"].as_str().expect("工单应有 id").to_owned();
    assert!(id.starts_with('R'), "工单 id 应为 R 前缀：{id}");

    let request = state
        .kv
        .lock()
        .expect("kv")
        .get(&format!("request:{id}"))
        .cloned()
        .expect("提交应写 request 审计记录");
    assert_eq!(request["status"].as_str(), Some("pending"));
    assert_eq!(
        request["contact"].as_str(),
        Some("13800138000"),
        "手机号应去分隔符"
    );
    assert!(
        request["summary"]
            .as_str()
            .is_some_and(|text| text.contains("张三")),
        "request 应保留完整摘要：{request}"
    );

    let status = dispatch(&sandbox, "/状态");
    one(&status, "最近提交：R");
    one(&status, "状态：pending");

    let undo = dispatch(&sandbox, "/撤销");
    one(&undo, "已撤销 R");
    let cancelled = state
        .kv
        .lock()
        .expect("kv")
        .get(&format!("request:{id}"))
        .cloned()
        .expect("撤销后 request 仍应保留供审计");
    assert_eq!(cancelled["status"].as_str(), Some("cancelled"));
    assert!(cancelled["cancelledAt"].is_number());
    let closed_ticket = state
        .kv
        .lock()
        .expect("kv")
        .get(&format!("ticket:{CONVERSATION}"))
        .cloned()
        .expect("撤销后工单仍应保留");
    assert_eq!(closed_ticket["status"].as_str(), Some("cancelled"));

    let status_after = dispatch(&sandbox, "/状态");
    one(&status_after, "状态：cancelled");

    let restart = dispatch(&sandbox, "/办理");
    one(&restart, "请选择办理类型");
    let cancel = dispatch(&sandbox, "/取消");
    one(&cancel, "已取消本次办理");
    let after_cancel = dispatch(&sandbox, "/状态");
    one(&after_cancel, "最近提交：R");
}
