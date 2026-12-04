//! `bot_jobs` / `bot_waits` 的集成测试：作业面板与等待面板的**唯一读路径**。
//!
//! 这两条命令是**只读快照**：不派发作业、不结算超时、不重发提示。这里钉住四件事：
//!
//! 1. **新的在前**：面板显示「最近发生了什么」，`limit` 截断时丢掉的必须是最旧的；
//! 2. **终态行也回**：`done` / `expired` 要是被过滤掉，用户就看不到「刚才那条失败了」；
//! 3. **字段名是 camelCase**（`budgetMs` / `remindersLeft` / `lastError` …）：契约层与
//!    TS 生成物同名，写错就是 UI 侧一片 `undefined`；
//! 4. **bot 不存在 → `-32001`**：返回空数组会让「id 写错了」看起来像「这个 bot 什么都没跑过」。
//!
//! 不走 runtime：直接往 store 里插行，测的是命令读到什么、怎么排、怎么映射。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hbot_adapters::SystemClock;
use hbot_core::{BotId, ConversationId, JobId, ProjectId, WaitId};
use hbot_rpc::AppState;
use hbot_rpc::Dispatcher;
use hbot_rpc::UuidIds;
use hbot_rpc::dto::{Command, Response};
use hbot_store::{Conversation, NewJob, NewWait};
use serde_json::{Value, json};

const BOT_UUID: &str = "66666666-6666-4666-8666-666666666666";
const UNKNOWN_UUID: &str = "77777777-7777-4777-8777-777777777777";

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hbot-views-{label}-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn uuid(n: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128(n)
}

fn bot_id() -> BotId {
    BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid"))
}

struct Harness {
    _dir: TempDir,
    state: Arc<AppState>,
    dispatcher: Dispatcher,
    bot: BotId,
}

impl Harness {
    fn new(label: &str) -> Self {
        let dir = TempDir::new(label);
        let state = AppState::open(
            dir.path().join("data"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState");
        let bot = seed_bot(&state);
        let state = Arc::new(state);
        let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
        Self {
            _dir: dir,
            state,
            dispatcher,
            bot,
        }
    }

    fn store(&self) -> &Arc<hbot_store::Store> {
        self.state.store()
    }

    async fn jobs(&self, bot: BotId, limit: usize) -> Response {
        self.dispatcher
            .dispatch(Command::BotJobs { bot_id: bot, limit })
            .await
    }

    async fn retry_job(&self, bot: BotId, job: JobId) -> Response {
        self.dispatcher
            .dispatch(Command::BotJobRetry {
                bot_id: bot,
                job_id: job,
            })
            .await
    }

    async fn cancel_job(&self, bot: BotId, job: JobId) -> Response {
        self.dispatcher
            .dispatch(Command::BotJobCancel {
                bot_id: bot,
                job_id: job,
            })
            .await
    }

    async fn waits(&self, bot: BotId, limit: usize) -> Response {
        self.dispatcher
            .dispatch(Command::BotWaits { bot_id: bot, limit })
            .await
    }

    async fn tickets(&self, bot: BotId, limit: usize) -> Response {
        self.dispatcher
            .dispatch(Command::BotTickets { bot_id: bot, limit })
            .await
    }

    async fn kv_list(&self, bot: BotId, prefix: &str, limit: usize) -> Response {
        self.dispatcher
            .dispatch(Command::BotKvList {
                bot_id: bot,
                prefix: prefix.to_owned(),
                limit,
            })
            .await
    }

    async fn set_ticket_status(
        &self,
        bot: BotId,
        ticket_id: &str,
        status: &str,
        expected: &str,
    ) -> Response {
        self.dispatcher
            .dispatch(Command::BotTicketSetStatus {
                bot_id: bot,
                ticket_id: ticket_id.to_owned(),
                status: status.to_owned(),
                expected_status: expected.to_owned(),
            })
            .await
    }

    async fn clear_sessions(&self, bot: BotId, sender_id: &str, keys: Vec<String>) -> Response {
        self.dispatcher
            .dispatch(Command::BotPlayerClearSessions {
                bot_id: bot,
                sender_id: sender_id.to_owned(),
                keys,
            })
            .await
    }

    /// 写一条 chat 模板约定的 `ticket:<conversationId>`，不经过运行时。
    fn put_ticket(
        &self,
        conversation: &str,
        id: &str,
        text: &str,
        created_at: i64,
        expires_at: Option<i64>,
    ) {
        let value = json!({
            "id": id,
            "conversationId": conversation,
            "senderId": "u1",
            "text": text,
            "reason": "命中高风险关键词",
            "status": "open",
            "createdAt": created_at,
        });
        self.store()
            .set_kv(
                &self.bot,
                &format!("ticket:{conversation}"),
                &value.to_string(),
                expires_at,
                created_at,
            )
            .expect("写工单");
    }

    /// 插一行项目 + 一行 bot（不启动 runtime：这两条命令只读库）。
    fn seed_conversation(&self, seed: u128, external_id: &str, created_at: i64) -> ConversationId {
        let conversation = Conversation {
            id: ConversationId::from_uuid(uuid(seed)),
            bot_id: self.bot,
            external_id: external_id.to_owned(),
            kind: "private".to_owned(),
            created_at,
        };
        self.store()
            .insert_conversation(&conversation)
            .expect("插会话行");
        conversation.id
    }

    fn enqueue(&self, seed: u128, key: &str, created_at: i64) -> JobId {
        let job = NewJob {
            id: JobId::from_uuid(uuid(seed)),
            name: "digest".to_owned(),
            payload_json: json!({ "seed": seed }).to_string(),
            idempotency_key: key.to_owned(),
            budget_ms: 60_000,
            conversation: None,
            next_at: created_at,
            created_at,
        };
        self.store().enqueue_job(&self.bot, &job).expect("入队");
        job.id
    }

    fn register_wait(
        &self,
        seed: u128,
        conversation: ConversationId,
        external_id: &str,
        key: &str,
        at: i64,
        reminders_left: u8,
    ) -> WaitId {
        let wait = NewWait {
            id: WaitId::from_uuid(uuid(seed)),
            conversation_id: conversation,
            conversation_external_id: external_id.to_owned(),
            owner: "u1".to_owned(),
            key: key.to_owned(),
            prompt: "请把订单号发给我".to_owned(),
            scope: "sender".to_owned(),
            deadline: at + 60_000,
            created_at: at,
            reminders_left,
            timeout_ms: 60_000,
        };
        self.store()
            .register_wait(&self.bot, &wait)
            .expect("登记等待");
        wait.id
    }
}

/// 一行项目 + 一行 bot：`bot_jobs` / `bot_waits` 都要求 bot 行存在（外键 + 存在性检查）。
fn seed_bot(state: &AppState) -> BotId {
    let root = state.data_dir().to_path_buf();
    let project = hbot_store::Project {
        id: ProjectId::from_uuid(uuid(1)),
        name: "views".to_owned(),
        path: root.join("project").to_string_lossy().into_owned(),
        created_at: 1_000,
    };
    state.store().insert_project(&project).expect("插项目行");
    let bot = hbot_store::Bot {
        id: bot_id(),
        project_id: project.id,
        name: "面板 bot".to_owned(),
        platform: "local".to_owned(),
        config_json: "{}".to_owned(),
        enabled: true,
        created_at: 1_000,
    };
    state.store().insert_bot(&bot).expect("插 bot 行");
    bot.id
}

fn assert_ok(response: &Response) {
    match response {
        Response::Ok { .. } => {}
        Response::Error { error } => panic!("期望成功，实际失败 {}：{}", error.code, error.message),
    }
}

fn data_of(response: Response) -> Value {
    match response {
        Response::Ok { data } => data.expect("成功响应必须带 data"),
        Response::Error { error } => panic!("期望成功，实际失败 {}：{}", error.code, error.message),
    }
}

fn rows(data: &Value) -> &Vec<Value> {
    data.as_array().expect("data 必须是数组")
}

#[tokio::test]
async fn bot_jobs_lists_the_newest_first_and_caps_the_limit() {
    let harness = Harness::new("jobs");
    let bottom = harness.enqueue(7, "a", 1_000);
    let middle = harness.enqueue(8, "b", 2_000);
    let top = harness.enqueue(9, "c", 3_000);

    let data = data_of(harness.jobs(harness.bot, 10).await);
    let ids: Vec<&str> = rows(&data)
        .iter()
        .map(|row| row["id"].as_str().expect("每行都有 id"))
        .collect();
    assert_eq!(
        ids,
        vec![top.to_string(), middle.to_string(), bottom.to_string()],
        "面板新的在前（截断时丢最旧的）"
    );

    let first = &rows(&data)[0];
    assert_eq!(first["name"], json!("digest"));
    assert_eq!(first["state"], json!("pending"));
    assert_eq!(first["attempts"], json!(0));
    assert_eq!(first["budgetMs"], json!(60_000), "契约字段是 camelCase");
    assert_eq!(first["createdAt"], json!(3_000));
    assert_eq!(first["conversation"], Value::Null);
    assert_eq!(first["lastError"], Value::Null);

    let capped = data_of(harness.jobs(harness.bot, 2).await);
    assert_eq!(rows(&capped).len(), 2, "limit 就是上限");
    assert_eq!(rows(&capped)[1]["id"], json!(middle.to_string()));

    let oversized = data_of(harness.jobs(harness.bot, usize::MAX).await);
    assert_eq!(rows(&oversized).len(), 3, "超上限按上限算，不报错");
}

#[tokio::test]
async fn bot_job_cancel_and_retry_change_only_the_selected_row() {
    let harness = Harness::new("job-actions");
    let job = harness.enqueue(31, "manual", 1_000);

    let cancelled = data_of(harness.cancel_job(harness.bot, job).await);
    assert_eq!(cancelled["id"], json!(job.to_string()));
    assert_eq!(cancelled["state"], json!("cancelled"));

    let retried = data_of(harness.retry_job(harness.bot, job).await);
    assert_eq!(retried["state"], json!("pending"));
    assert_eq!(retried["attempts"], json!(0), "人工重试必须从零计次");
    assert_eq!(retried["lastError"], Value::Null);

    let row = harness
        .store()
        .get_job(&job)
        .expect("读作业")
        .expect("行存在");
    assert_eq!(row.state, "pending");
    assert_eq!(row.attempts, 0);
}

#[tokio::test]
async fn bot_job_actions_refuse_wrong_state_and_unknown_rows() {
    let harness = Harness::new("job-actions-refuse");
    let job = harness.enqueue(32, "manual", 1_000);
    harness.store().mark_job_done(&job, 2_000).expect("标成功");

    let retry = harness.retry_job(harness.bot, job).await;
    let Response::Error { error } = retry else {
        panic!("done 作业不允许重试");
    };
    assert!(
        error.message.contains("不允许重放"),
        "错误必须说清 done 不能重放，实际：{}",
        error.message
    );

    let cancel = harness.cancel_job(harness.bot, job).await;
    let Response::Error { error } = cancel else {
        panic!("done 作业不需要取消");
    };
    assert!(
        error.message.contains("已经结束"),
        "错误必须说清作业已经结束，实际：{}",
        error.message
    );

    let unknown = JobId::from_uuid(uuid(999));
    let missing = harness.cancel_job(harness.bot, unknown).await;
    let Response::Error { error } = missing else {
        panic!("未知作业必须报错");
    };
    assert_eq!(error.code, -32001, "未知作业是 not_found");
}

#[tokio::test]
async fn bot_waits_shows_terminal_rows_with_the_reminder_fields() {
    let harness = Harness::new("waits");
    let older = harness.seed_conversation(11, "local:a", 1_000);
    let newer = harness.seed_conversation(12, "local:b", 2_000);
    // 最早那条**没有**重发额度：到点就直接落 expired（有额度的会先被推后一轮）。
    let expired = harness.register_wait(21, older, "local:a", "order-no", 1_000, 0);
    let pending = harness.register_wait(22, newer, "local:b", "phone", 2_000, 1);

    // 让最早那条到点落终态：面板必须照样能看到它。
    let settled = harness
        .store()
        .expire_due_waits(&harness.bot, 61_000, 8)
        .expect("结算超时");
    assert_eq!(settled.len(), 1, "只有最早那条到点");
    assert_eq!(settled[0].id, expired);

    let data = data_of(harness.waits(harness.bot, 10).await);
    let list = rows(&data);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["id"], json!(pending.to_string()), "新的在前");
    assert_eq!(list[0]["state"], json!("pending"));
    assert_eq!(list[0]["key"], json!("phone"));
    assert_eq!(list[0]["conversation"], json!("local:b"));
    assert_eq!(list[0]["scope"], json!("sender"));
    assert_eq!(list[0]["remindersLeft"], json!(1), "额度要透传给面板");
    assert_eq!(list[0]["timeoutMs"], json!(60_000));

    assert_eq!(list[1]["id"], json!(expired.to_string()));
    assert_eq!(list[1]["state"], json!("expired"), "终态行不许被过滤掉");
    assert_eq!(list[1]["prompt"], json!("请把订单号发给我"));

    assert!(
        harness
            .store()
            .current_wait(&harness.bot, &older)
            .expect("读等待")
            .is_none(),
        "只读快照不许改状态（这条已由 expire 落终态，再读一次仍是空）"
    );
}

#[tokio::test]
async fn bot_tickets_reads_the_kv_prefix_newest_first_and_caps_the_limit() {
    let harness = Harness::new("tickets");
    harness.put_ticket("local:a", "TOLD", "我要退款", 1_000, None);
    harness.put_ticket("local:b", "TNEW", "账号被盗", 2_000, None);
    // 非 ticket: 前缀的键不能被当成工单；坏 JSON 也不能让整块面板变红。
    harness
        .store()
        .set_kv(&harness.bot, "other:key", r#"{"id":"X"}"#, None, 3_000)
        .expect("写无关 KV");
    harness
        .store()
        .set_kv(&harness.bot, "ticket:local:c", "{not-json", None, 3_000)
        .expect("写坏工单");

    let data = data_of(harness.tickets(harness.bot, 10).await);
    let list = rows(&data);
    assert_eq!(list.len(), 2, "只读 ticket: 前缀，坏 JSON 跳过");
    assert_eq!(list[0]["id"], json!("TNEW"), "新的在前");
    assert_eq!(
        list[0]["conversationId"],
        json!("local:b"),
        "字段是 camelCase"
    );
    assert_eq!(list[0]["senderId"], json!("u1"));
    assert_eq!(list[0]["status"], json!("open"));
    assert_eq!(list[0]["createdAt"], json!(2_000));
    assert_eq!(list[1]["id"], json!("TOLD"));

    let capped = data_of(harness.tickets(harness.bot, 1).await);
    assert_eq!(rows(&capped).len(), 1);
    assert_eq!(rows(&capped)[0]["id"], json!("TNEW"));
}

#[tokio::test]
async fn bot_tickets_accepts_support_shape_and_falls_back_to_key_conversation() {
    let harness = Harness::new("tickets-support");
    // support / voice 的短字段：没有 text / conversationId / senderId / createdAt。
    let value = json!({
        "id": "S1",
        "reason": "转人工",
        "sender": "u9",
        "status": "claimed",
        "at": 3_000,
    });
    harness
        .store()
        .set_kv(
            &harness.bot,
            "ticket:local:support",
            &value.to_string(),
            None,
            3_000,
        )
        .expect("写短字段工单");

    let data = data_of(harness.tickets(harness.bot, 10).await);
    let list = rows(&data);
    assert_eq!(list.len(), 1, "support 形态不能再被整条跳过");
    assert_eq!(list[0]["id"], json!("S1"));
    assert_eq!(list[0]["conversationId"], json!("local:support"));
    assert_eq!(list[0]["senderId"], json!("u9"));
    assert_eq!(list[0]["text"], json!("转人工"), "缺 text 时用 reason 兜底");
    assert_eq!(list[0]["status"], json!("claimed"));
    assert_eq!(list[0]["createdAt"], json!(3_000));
}

#[tokio::test]
async fn ticket_status_write_syncs_handoff_request_and_ledger() {
    let harness = Harness::new("ticket-links");
    let expires_at = Some(10_000_000_000_000_i64);
    let ticket = json!({
        "id": "T1",
        "conversationId": "local:a",
        "senderId": "u1",
        "text": "我要退款",
        "reason": "命中高风险关键词",
        "status": "open",
        "createdAt": 1_000,
    });
    harness
        .store()
        .set_kv(
            &harness.bot,
            "ticket:local:a",
            &ticket.to_string(),
            expires_at,
            1_000,
        )
        .expect("写工单");
    harness
        .store()
        .set_kv(
            &harness.bot,
            "handoff:local:a",
            r#"{"ticketId":"T1","at":1000}"#,
            None,
            1_000,
        )
        .expect("写人工接管标记");
    harness
        .store()
        .set_kv(
            &harness.bot,
            "tickets:local:a",
            &json!([
                { "id": "T0", "reason": "旧单", "sender": "u0", "status": "closed", "at": 500 },
                { "id": "T1", "reason": "退款", "sender": "u1", "status": "open", "at": 1_000, "owner": "agent-1", "closedAt": 900 },
            ])
            .to_string(),
            None,
            1_000,
        )
        .expect("写会话台账");
    harness
        .store()
        .set_kv(
            &harness.bot,
            "request:T1",
            &json!({ "id": "T1", "status": "pending", "summary": "订单 A123" }).to_string(),
            None,
            1_000,
        )
        .expect("写办理单");

    data_of(
        harness
            .set_ticket_status(harness.bot, "T1", "closed", "open")
            .await,
    );
    assert_eq!(
        harness
            .store()
            .get_kv(&harness.bot, "handoff:local:a", 2_000)
            .expect("读人工标记"),
        None,
        "结束工单要恢复自动回复"
    );
    let ledger = harness
        .store()
        .get_kv(&harness.bot, "tickets:local:a", 2_000)
        .expect("读台账")
        .expect("台账还在");
    let ledger: Value = serde_json::from_str(&ledger).expect("台账 JSON");
    assert_eq!(ledger[0]["status"], json!("closed"));
    assert_eq!(ledger[1]["status"], json!("closed"));
    let request = harness
        .store()
        .get_kv(&harness.bot, "request:T1", 2_000)
        .expect("读办理单")
        .expect("办理单还在");
    let request: Value = serde_json::from_str(&request).expect("办理单 JSON");
    assert_eq!(request["status"], json!("closed"));
    assert!(
        request["closedAt"].as_i64().is_some_and(|at| at > 1_000),
        "结单要写 closedAt"
    );
    assert_eq!(request["summary"], json!("订单 A123"), "未知字段要保留");

    // 重新打开：handoff 补回、台账回 open、办理单回 pending 且清掉结束时刻。
    data_of(
        harness
            .set_ticket_status(harness.bot, "T1", "open", "closed")
            .await,
    );
    let handoff = harness
        .store()
        .get_kv(&harness.bot, "handoff:local:a", 3_000)
        .expect("读人工标记")
        .expect("重新打开要暂停自动回复");
    let handoff: Value = serde_json::from_str(&handoff).expect("人工标记 JSON");
    assert_eq!(handoff["ticketId"], json!("T1"), "chat 模板读 ticketId");
    assert_eq!(handoff["id"], json!("T1"), "support 模板读 id");
    let ledger = harness
        .store()
        .get_kv(&harness.bot, "tickets:local:a", 3_000)
        .expect("读台账")
        .expect("台账还在");
    let ledger: Value = serde_json::from_str(&ledger).expect("台账 JSON");
    assert_eq!(ledger[1]["status"], json!("open"));
    assert!(ledger[1].get("owner").is_none(), "重开要清掉旧认领人");
    assert!(ledger[1].get("closedAt").is_none(), "重开要清掉结单时刻");
    let request = harness
        .store()
        .get_kv(&harness.bot, "request:T1", 3_000)
        .expect("读办理单")
        .expect("办理单还在");
    let request: Value = serde_json::from_str(&request).expect("办理单 JSON");
    assert_eq!(request["status"], json!("pending"));
    assert!(request.get("closedAt").is_none(), "重开要清掉 closedAt");

    // 撤销：模板台账没有 cancelled，映射成 closed；办理单保留 cancelled。
    data_of(
        harness
            .set_ticket_status(harness.bot, "T1", "cancelled", "open")
            .await,
    );
    assert_eq!(
        harness
            .store()
            .get_kv(&harness.bot, "handoff:local:a", 4_000)
            .expect("读人工标记"),
        None
    );
    let ledger = harness
        .store()
        .get_kv(&harness.bot, "tickets:local:a", 4_000)
        .expect("读台账")
        .expect("台账还在");
    let ledger: Value = serde_json::from_str(&ledger).expect("台账 JSON");
    assert_eq!(ledger[1]["status"], json!("closed"));
    let request = harness
        .store()
        .get_kv(&harness.bot, "request:T1", 4_000)
        .expect("读办理单")
        .expect("办理单还在");
    let request: Value = serde_json::from_str(&request).expect("办理单 JSON");
    assert_eq!(request["status"], json!("cancelled"));
    assert!(
        request["cancelledAt"].as_i64().is_some_and(|at| at > 1_000),
        "撤销要写 cancelledAt"
    );
}

#[tokio::test]
async fn claimed_ticket_can_be_reopened_by_an_operator() {
    let harness = Harness::new("ticket-claimed");
    let value = json!({
        "id": "C1",
        "conversationId": "local:c",
        "senderId": "u1",
        "text": "转人工",
        "reason": "转人工",
        "status": "claimed",
        "createdAt": 1_000,
    });
    harness
        .store()
        .set_kv(
            &harness.bot,
            "ticket:local:c",
            &value.to_string(),
            None,
            1_000,
        )
        .expect("写处理中工单");

    let data = data_of(
        harness
            .set_ticket_status(harness.bot, "C1", "open", "claimed")
            .await,
    );
    assert_eq!(data["status"], json!("open"));
}

#[tokio::test]
async fn ticket_status_write_keeps_unknown_fields_ttl_and_rejects_stale_writes() {
    let harness = Harness::new("ticket-status");
    // 模板可能往工单里塞运营不认识的字段；写状态不能把它们洗掉。
    let value = json!({
        "id": "T1",
        "conversationId": "local:a",
        "senderId": "u1",
        "text": "我要退款",
        "reason": "命中高风险关键词",
        "status": "open",
        "createdAt": 1_000,
        "risk": { "level": "p1", "tags": ["refund", "angry"] },
    });
    let expires_at = Some(10_000_000_000_000_i64);
    harness
        .store()
        .set_kv(
            &harness.bot,
            "ticket:local:a",
            &value.to_string(),
            expires_at,
            1_000,
        )
        .expect("写工单");

    let data = data_of(
        harness
            .set_ticket_status(harness.bot, "T1", "closed", "open")
            .await,
    );
    assert_eq!(data["status"], json!("closed"));

    let stored = harness
        .store()
        .get_kv(&harness.bot, "ticket:local:a", 2_000)
        .expect("读工单")
        .expect("工单还在");
    let stored: Value = serde_json::from_str(&stored).expect("工单 JSON");
    assert_eq!(stored["status"], json!("closed"));
    assert_eq!(
        stored["risk"],
        json!({ "level": "p1", "tags": ["refund", "angry"] }),
        "未知字段必须原样保留"
    );
    let row = harness
        .store()
        .list_kv_rows(&harness.bot, Some("ticket:"), 10, 2_000)
        .expect("读 KV 行")
        .remove(0);
    assert_eq!(row.expires_at, expires_at, "TTL 不能被写状态洗掉");

    // 先手已经改成 closed，后手仍拿着 open 来写：必须冲突，而不是把 closed 覆盖掉。
    match harness
        .set_ticket_status(harness.bot, "T1", "cancelled", "open")
        .await
    {
        Response::Ok { data } => panic!("过期状态必须失败，实际：{data:?}"),
        Response::Error { error } => {
            assert_eq!(error.code, -32003);
            assert!(error.message.contains("closed"), "错误里要说当前状态");
        }
    }

    for (label, response) in [
        (
            "unknown ticket",
            harness
                .set_ticket_status(harness.bot, "NOPE", "closed", "open")
                .await,
        ),
        (
            "bad status",
            harness
                .set_ticket_status(harness.bot, "T1", "done", "closed")
                .await,
        ),
        (
            "same status",
            harness
                .set_ticket_status(harness.bot, "T1", "closed", "closed")
                .await,
        ),
    ] {
        match response {
            Response::Ok { data } => panic!("{label} 必须失败，实际：{data:?}"),
            Response::Error { error } => {
                let expected = if label == "unknown ticket" {
                    -32001
                } else {
                    -32002
                };
                assert_eq!(error.code, expected, "{label} 的 code");
            }
        }
    }
}

#[tokio::test]
async fn player_clear_sessions_only_deletes_the_named_sender_sessions() {
    let harness = Harness::new("player-clear");
    harness
        .store()
        .set_kv(
            &harness.bot,
            "rpg:profile:u1",
            r#"{"name":"雾林游侠","level":4}"#,
            None,
            1_000,
        )
        .expect("写玩家档案");
    for (key, scene) in [
        ("rpg:session:local:default:u1", "forest"),
        ("rpg:session:group:42:u1", "cave"),
        ("rpg:session:local:default:u2", "forest"),
    ] {
        harness
            .store()
            .set_kv(
                &harness.bot,
                key,
                &json!({ "scene": scene }).to_string(),
                None,
                1_000,
            )
            .expect("写对局");
    }

    let data = data_of(
        harness
            .clear_sessions(
                harness.bot,
                "u1",
                vec![
                    "rpg:session:local:default:u1".to_owned(),
                    "rpg:session:group:42:u1".to_owned(),
                    // 重复键按一次算。
                    "rpg:session:local:default:u1".to_owned(),
                ],
            )
            .await,
    );
    assert_eq!(data["cleared"], json!(2));
    assert!(
        harness
            .store()
            .get_kv(&harness.bot, "rpg:session:local:default:u1", 2_000)
            .expect("读 u1 对局")
            .is_none()
    );
    assert!(
        harness
            .store()
            .get_kv(&harness.bot, "rpg:session:group:42:u1", 2_000)
            .expect("读 u1 群对局")
            .is_none()
    );
    assert!(
        harness
            .store()
            .get_kv(&harness.bot, "rpg:profile:u1", 2_000)
            .expect("读档案")
            .is_some(),
        "清对局不能删玩家档案"
    );
    assert!(
        harness
            .store()
            .get_kv(&harness.bot, "rpg:session:local:default:u2", 2_000)
            .expect("读 u2 对局")
            .is_some(),
        "不能顺手删别的玩家"
    );

    // 幂等：同样的键再来一次是 0，不是错误。
    let again = data_of(
        harness
            .clear_sessions(
                harness.bot,
                "u1",
                vec!["rpg:session:local:default:u1".to_owned()],
            )
            .await,
    );
    assert_eq!(again["cleared"], json!(0));

    for (label, response) in [
        (
            "profile key",
            harness
                .clear_sessions(harness.bot, "u1", vec!["rpg:profile:u1".to_owned()])
                .await,
        ),
        (
            "other player",
            harness
                .clear_sessions(
                    harness.bot,
                    "u1",
                    vec!["rpg:session:local:default:u2".to_owned()],
                )
                .await,
        ),
        (
            "empty keys",
            harness.clear_sessions(harness.bot, "u1", vec![]).await,
        ),
    ] {
        match response {
            Response::Ok { data } => panic!("{label} 必须失败，实际：{data:?}"),
            Response::Error { error } => assert_eq!(error.code, -32002, "{label} 的 code"),
        }
    }
}

#[tokio::test]
async fn ticket_and_player_writes_reject_an_unknown_bot() {
    let harness = Harness::new("writes-unknown");
    let unknown = BotId::from_uuid(uuid::Uuid::parse_str(UNKNOWN_UUID).expect("uuid"));

    match harness
        .set_ticket_status(unknown, "T1", "closed", "open")
        .await
    {
        Response::Ok { data } => panic!("未知 bot 必须失败，实际：{data:?}"),
        Response::Error { error } => assert_eq!(error.code, -32001),
    }
    match harness
        .clear_sessions(
            unknown,
            "u1",
            vec!["rpg:session:local:default:u1".to_owned()],
        )
        .await
    {
        Response::Ok { data } => panic!("未知 bot 必须失败，实际：{data:?}"),
        Response::Error { error } => assert_eq!(error.code, -32001),
    }
}

#[tokio::test]
async fn bot_kv_list_returns_raw_rows_by_prefix_and_reports_truncation() {
    let harness = Harness::new("kv-list");
    harness
        .store()
        .set_kv(
            &harness.bot,
            "rpg:profile:a",
            r#"{"name":"A","level":2}"#,
            None,
            1_000,
        )
        .expect("写 A");
    harness
        .store()
        .set_kv(
            &harness.bot,
            "rpg:profile:b",
            r#"{"name":"B","level":3}"#,
            None,
            2_000,
        )
        .expect("写 B");
    harness
        .store()
        .set_kv(&harness.bot, "other:key", "{}", None, 3_000)
        .expect("写无关 KV");
    harness
        .store()
        .set_kv(
            &harness.bot,
            "rpg:session:local:a",
            r#"{"scene":"forest"}"#,
            Some(10_000),
            4_000,
        )
        .expect("写过期对局");

    let data = data_of(harness.kv_list(harness.bot, "rpg:", 10).await);
    let entries = data["entries"].as_array().expect("entries 是数组");
    assert_eq!(entries.len(), 2, "过期行与非前缀行都不出现");
    assert_eq!(data["truncated"], json!(false), "没有超过上限");
    assert_eq!(entries[0]["key"], json!("rpg:profile:a"), "按 key 升序");
    assert_eq!(
        entries[0]["valueJson"],
        json!(r#"{"name":"A","level":2}"#),
        "值必须原样返回，核心不解析"
    );
    assert_eq!(entries[0]["updatedAt"], json!(1_000), "字段是 camelCase");
    assert_eq!(entries[0]["expiresAt"], Value::Null);

    let capped = data_of(harness.kv_list(harness.bot, "rpg:", 1).await);
    assert_eq!(
        capped["entries"].as_array().expect("entries").len(),
        1,
        "limit 截断"
    );
    assert_eq!(capped["truncated"], json!(true), "后面还有行时必须标记截断");
}

#[tokio::test]
async fn bot_kv_list_rejects_an_empty_prefix() {
    let harness = Harness::new("kv-empty-prefix");
    match harness.kv_list(harness.bot, "   ", 10).await {
        Response::Ok { data } => panic!("空前缀必须失败，实际：{data:?}"),
        Response::Error { error } => assert_eq!(error.code, -32002, "空前缀是参数错误"),
    }
}

#[tokio::test]
async fn expired_tickets_are_not_in_the_panel() {
    let harness = Harness::new("tickets-expired");
    harness.put_ticket("local:a", "TOLD", "已过期", 1_000, Some(10_000));

    // 模板的 TTL 是 7 天；到点后 KV 查询应把它过滤掉，面板不能显示已失效的工单。
    let data = data_of(harness.tickets(harness.bot, 10).await);
    assert_eq!(rows(&data), &Vec::<Value>::new(), "过期工单不出现");
}

#[tokio::test]
async fn an_unknown_bot_is_not_found_rather_than_an_empty_list() {
    let harness = Harness::new("unknown");
    let unknown = BotId::from_uuid(uuid::Uuid::parse_str(UNKNOWN_UUID).expect("uuid"));

    for (label, response) in [
        ("bot_jobs", harness.jobs(unknown, 10).await),
        ("bot_waits", harness.waits(unknown, 10).await),
        ("bot_tickets", harness.tickets(unknown, 10).await),
        ("bot_kv_list", harness.kv_list(unknown, "rpg:", 10).await),
    ] {
        match response {
            Response::Ok { data } => panic!("{label} 对不存在的 bot 必须失败，实际：{data:?}"),
            Response::Error { error } => {
                assert_eq!(error.code, -32001, "{label} 的 code");
                let entity = error
                    .data
                    .as_ref()
                    .and_then(|data| data["entity"].as_str().map(str::to_owned));
                assert_eq!(entity.as_deref(), Some("bot"), "{label} 的 entity");
            }
        }
    }
}

#[tokio::test]
async fn an_empty_history_is_a_strict_empty_array() {
    let harness = Harness::new("empty");
    assert_ok(&harness.jobs(harness.bot, 10).await);
    let jobs = data_of(harness.jobs(harness.bot, 10).await);
    assert_eq!(jobs, json!([]), "没有作业时必须是 []，不是 null");
    let waits = data_of(harness.waits(harness.bot, 10).await);
    assert_eq!(waits, json!([]));
    let tickets = data_of(harness.tickets(harness.bot, 10).await);
    assert_eq!(tickets, json!([]), "没有工单时必须是 []，不是 null");
    let kv = data_of(harness.kv_list(harness.bot, "rpg:", 10).await);
    assert_eq!(kv["entries"], json!([]), "没有 KV 时 entries 必须是 []");
    assert_eq!(kv["truncated"], json!(false));
}
