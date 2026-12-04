//! 客服模板的端到端流程：真的脚手架、真编译、真 isolate。
//!
//! 只替换宿主端口（状态/模型），因为那是调用方不该复现的部分：
//! ① FAQ 命中时不调模型；② 投诉命中时写 KV 工单并进入人工状态；
//! ③ 人工状态下普通消息不自动回复；④ `/结束人工` 清掉人工态并把工单标成 closed；
//! ⑤ 状态清掉后回到模型兜底。

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hbot_code::send::{SendFailure, SendQueue};
use hbot_code::{HttpConfig, Limits, Sandbox, compile_project, scaffold_template};
use hbot_core::{
    AiClient, AiError, AiRequest, AiText, AiUsage, AttachmentRequest, BotId, BotState,
    BotStateError, ConversationId, ConversationKind, HistoryEntry, HistoryReader, KvEntry,
    KvWriteOptions, NotifyTarget, SendRequest,
};
use serde_json::{Value, json};

const BOT: &str = "00000000-0000-0000-0000-000000000001";
const CONVERSATION: &str = "00000000-0000-0000-0000-000000000002";

struct Project(PathBuf);

impl Project {
    fn chat() -> Self {
        let root = std::env::temp_dir().join(format!(
            "hbot-chat-template-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        scaffold_template(&root, "demo", "chat").expect("chat 模板应能脚手架");
        Self(root)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 只实现模板用到的 KV 与空历史；不引入真实数据库。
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

struct FakeAi {
    calls: Arc<AtomicUsize>,
    reply: String,
}

impl FakeAi {
    fn answering(reply: &str) -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            reply: reply.to_owned(),
        }
    }
}

impl AiClient for FakeAi {
    fn complete<'a>(
        &'a self,
        _request: &'a AiRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiText, AiError>> + Send + 'a>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let text = self.reply.clone();
        Box::pin(async move {
            Ok(AiText {
                text,
                usage: AiUsage {
                    prompt_tokens: 1,
                    completion_tokens: 1,
                },
                model: "fake-model".to_owned(),
            })
        })
    }
}

#[derive(Default)]
struct RecordingQueue {
    notifications: Mutex<Vec<String>>,
}

impl SendQueue for RecordingQueue {
    fn send(&self, request: &SendRequest) -> Result<(), SendFailure> {
        self.notifications
            .lock()
            .expect("notifications")
            .push(request.text.clone());
        Ok(())
    }

    fn send_attachment(&self, _request: &AttachmentRequest) -> Result<(), SendFailure> {
        Ok(())
    }
}

fn dispatch(sandbox: &Sandbox, text: &str) -> Vec<String> {
    let outcome = sandbox
        .dispatch(&json!({
            "botId": BOT,
            "conversationId": CONVERSATION,
            "senderId": "u1",
            "kind": "private",
            "messageId": "m-1",
            "text": text,
        }))
        .unwrap_or_else(|error| panic!("事件 `{text}` 应成功：{error}"));
    outcome.replies
}

#[test]
fn chat_template_faq_handoff_and_fallback_flow() {
    let project = Project::chat();
    let compiled = compile_project(&project.0).expect("chat 模板应编译");
    let sandbox = Sandbox::spawn_with_http(compiled, Limits::default(), HttpConfig::deny_all())
        .expect("启动 isolate");

    let state = Arc::new(MemoryState::default());
    let backend: Arc<dyn BotState> = state.clone();
    let reader: Arc<dyn HistoryReader> = state.clone();
    sandbox.set_state(backend, reader);

    let ai = Arc::new(FakeAi::answering("模型兜底回复"));
    let erased: Arc<dyn AiClient> = ai.clone();
    sandbox.set_ai(erased);

    let queue = Arc::new(RecordingQueue::default());
    let notifications = Arc::clone(&queue);
    sandbox.set_egress(
        false,
        Some(NotifyTarget {
            conversation: "admin-group".to_owned(),
            kind: ConversationKind::Group,
        }),
        queue,
    );

    let ping = dispatch(&sandbox, "/ping");
    assert!(
        ping.iter().any(|reply| reply.starts_with("pong")),
        "模板应带 /ping，实际：{ping:?}"
    );
    let about = dispatch(&sandbox, "/关于");
    assert!(
        about
            .iter()
            .any(|reply| reply.contains("基础 Bot 运行正常")),
        "模板应带 /关于，实际：{about:?}"
    );
    let ids = dispatch(&sandbox, "/我的ID");
    assert!(
        ids.iter()
            .any(|reply| reply.contains("senderId：u1") && reply.contains("conversationId：")),
        "私聊 /我的ID 应返回平台 ID，实际：{ids:?}"
    );
    assert_eq!(ai.calls.load(Ordering::SeqCst), 0, "基础命令不应调模型");

    let faq = dispatch(&sandbox, "退款多久到账");
    assert!(
        faq.iter().any(|reply| reply.contains("到账时间")),
        "FAQ 应命中退款到账，实际：{faq:?}"
    );
    assert_eq!(ai.calls.load(Ordering::SeqCst), 0, "FAQ 命中不应调模型");

    let handoff = dispatch(&sandbox, "我要投诉");
    assert!(
        handoff.iter().any(|reply| reply.contains("工单")),
        "投诉应创建工单，实际：{handoff:?}"
    );
    let ticket = state
        .kv
        .lock()
        .expect("kv")
        .get(&format!("ticket:{CONVERSATION}"))
        .cloned()
        .expect("应写入 ticket:<conversationId>");
    assert_eq!(ticket["status"], "open", "工单应为 open：{ticket}");
    assert!(
        state
            .kv
            .lock()
            .expect("kv")
            .contains_key(&format!("handoff:{CONVERSATION}")),
        "应写入 handoff 状态"
    );
    let sent = notifications.notifications.lock().expect("notifications");
    assert_eq!(sent.len(), 1, "转人工应发一条管理员通知");
    assert!(
        sent[0].contains("新工单"),
        "通知正文应带工单信息，实际：{:?}",
        sent[0]
    );
    drop(sent);

    let silent = dispatch(&sandbox, "你好");
    assert!(silent.is_empty(), "人工状态不应自动回复，实际：{silent:?}");

    let ended = dispatch(&sandbox, "/结束人工");
    assert!(
        ended.iter().any(|reply| reply.contains("恢复自动回复")),
        "结束人工应有确认，实际：{ended:?}"
    );
    assert!(
        !state
            .kv
            .lock()
            .expect("kv")
            .contains_key(&format!("handoff:{CONVERSATION}")),
        "结束人工应清掉 handoff 状态"
    );
    let closed = state
        .kv
        .lock()
        .expect("kv")
        .get(&format!("ticket:{CONVERSATION}"))
        .cloned()
        .expect("结束人工应保留工单供工坊查看");
    assert_eq!(closed["status"], "closed", "工单应标记为结束：{closed}");
    assert!(
        closed["closedAt"].is_number(),
        "结束工单应记录 closedAt：{closed}"
    );

    let fallback = dispatch(&sandbox, "你好");
    assert!(
        fallback.iter().any(|reply| reply == "模型兜底回复"),
        "无 FAQ/人工时应走模型，实际：{fallback:?}"
    );
    assert_eq!(ai.calls.load(Ordering::SeqCst), 1, "模型应只被调用一次");

    // 模板里的 `/认领工单` 会把工单写成 claimed；结束人工也要能收口。
    let handoff_again = dispatch(&sandbox, "我要投诉");
    assert!(
        handoff_again.iter().any(|reply| reply.contains("工单")),
        "第二次投诉应重新建单，实际：{handoff_again:?}"
    );
    let key = format!("ticket:{CONVERSATION}");
    let mut claimed = state
        .kv
        .lock()
        .expect("kv")
        .get(&key)
        .cloned()
        .expect("第二张工单应存在");
    claimed["status"] = json!("claimed");
    state.kv.lock().expect("kv").insert(key.clone(), claimed);

    let ended_claimed = dispatch(&sandbox, "/结束人工");
    assert!(
        ended_claimed
            .iter()
            .any(|reply| reply.contains("恢复自动回复")),
        "处理中的工单也应能结束人工，实际：{ended_claimed:?}"
    );
    let closed = state
        .kv
        .lock()
        .expect("kv")
        .get(&key)
        .cloned()
        .expect("处理中的工单结束后应保留");
    assert_eq!(closed["status"], "closed", "claimed 也要收口成 closed");
}
