//! 沙箱执行器的单元测试：编译/热重载/崩溃预算/回复目标/日志顺序。
//!
//! 从 `mod.rs` 拆出，避免实现文件被测试夹具淹没；`super` 仍是 `sandbox_handler`，
//! 因此可以直接用私有的 handler 与常量。

use std::path::{Path, PathBuf};

use hbot_bot::{ConversationRef, HandlerExecutor, MessageCtx};
use hbot_code::CodeError;
use hbot_core::{ConversationId, MessageId, Timestamp};
use hbot_store::{Bot as StoreBot, Project, ProjectId};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::util::{is_synthetic_external_id, passive_reply_id, timeout_error};
use super::*;
use crate::app::test_support::TempDir;
use crate::dto::{Event, LogLevel};

/// 一版能跑的代码（回复 `v1`）。
const GOOD_V1: &str = "import { defineBot } from 'hbot';\n\
                        export default defineBot({\n\
                          onMessage(ctx) {\n\
                            ctx.reply('v1');\n\
                          },\n\
                        });\n";

/// 第二版能跑的代码（回复 `v2`）：用来验证"修好之后真的换到新版本"。
const GOOD_V2: &str = "import { defineBot } from 'hbot';\n\
                        export default defineBot({\n\
                          onMessage(ctx) {\n\
                            ctx.reply('v2');\n\
                          },\n\
                        });\n";

/// 编译期就失败：裸导入被 §6.1 的模块规则拒绝（`HBOT_BARE_IMPORT`）。
const BROKEN: &str = "import lodash from 'lodash';\nexport default lodash;\n";

/// 运行时死循环：只有超时中断能让它停下来，用来触发 isolate 崩溃预算。
const SPIN: &str = "import { defineBot } from 'hbot';\n\
                    export default defineBot({\n\
                      onMessage() {\n\
                        for (;;) {}\n\
                      },\n\
                    });\n";

/// 先写一行日志、再抛错：P2 缺陷的最小复现（旧实现里那行日志随 error 分支被丢掉）。
const LOG_THEN_THROW: &str = "import { defineBot } from 'hbot';\n\
                              export default defineBot({\n\
                                onMessage(ctx) {\n\
                                  ctx.log('before the throw');\n\
                                  throw new Error('boom');\n\
                                },\n\
                              });\n";

/// 每条消息的测试硬超时：handler 挂住时让用例 10 秒内红掉，而不是让 CI 无限期卡住。
const MESSAGE_TIMEOUT: Duration = Duration::from_secs(10);

/// 一个装配好的 handler 及其依赖（项目目录 + 真 SQLite + 回复通道）。
struct Env {
    _dir: TempDir,
    root: PathBuf,
    store: Arc<Store>,
    events: Arc<EventBus>,
    bot_id: BotId,
    conversation_id: ConversationId,
    handler: Arc<SandboxHandler>,
    replies: mpsc::Receiver<OutboundRequest>,
}

impl Env {
    /// 默认夹具：默认 limits、元数据 TTL 归零（改文件立刻可见）、关闭去抖。
    fn new(label: &str, main_ts: &str) -> Self {
        Self::build(
            label,
            main_ts,
            Limits::new(),
            Duration::ZERO,
            Duration::from_secs(60),
            Duration::ZERO,
        )
    }

    fn build(
        label: &str,
        main_ts: &str,
        limits: Limits,
        metadata_ttl: Duration,
        content_floor: Duration,
        debounce: Duration,
    ) -> Self {
        let dir = TempDir::new(label);
        let root = dir.path().join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src 目录");
        std::fs::write(root.join("src").join("main.ts"), main_ts).expect("写 main.ts");

        let store = Arc::new(Store::open(dir.path().join("hbot.db")).expect("打开测试库"));
        let project_id = ProjectId::from_uuid(Uuid::from_u128(0x1000_0000_0000_0001));
        let bot_id = BotId::from_uuid(Uuid::from_u128(0x2000_0000_0000_0002));
        // 日志表有指向 `bots` 的外键：这两行必须先落库，否则 error 日志写不进去。
        store
            .insert_project(&Project {
                id: project_id,
                name: "test-project".to_owned(),
                path: root.display().to_string(),
                created_at: 1,
            })
            .expect("插入项目");
        store
            .insert_bot(&StoreBot {
                id: bot_id,
                project_id,
                name: "test-bot".to_owned(),
                platform: "onebot".to_owned(),
                config_json: "{}".to_owned(),
                enabled: true,
                created_at: 1,
            })
            .expect("插入 bot");

        let events = Arc::new(EventBus::new());
        let (reply_tx, reply_rx) = mpsc::channel(REPLY_CAPACITY);
        let handler = Arc::new(
            SandboxHandler::new(SandboxHandlerConfig {
                bot_id,
                project_root: root.clone(),
                limits,
                store: Arc::clone(&store),
                events: Arc::clone(&events),
                clock: Arc::new(hbot_adapters::SystemClock),
                replies: reply_tx,
                // 测试夹具不装任何能力：`ctx.*` 一律回明确的 `HBOT_*_UNAVAILABLE`。
                capabilities: SandboxCapabilities::none(),
            })
            .with_debounce(debounce)
            .with_fingerprint_ttls(metadata_ttl, content_floor),
        );

        Self {
            _dir: dir,
            root,
            store,
            events,
            bot_id,
            conversation_id: ConversationId::from_uuid(Uuid::from_u128(0xc0_0000_0000_0003)),
            handler,
            replies: reply_rx,
        }
    }

    /// 改写 `src/main.ts`（模拟用户在 IDE 里保存）。
    fn write_main(&self, contents: &str) {
        std::fs::write(self.root.join("src").join("main.ts"), contents).expect("改写 main.ts");
    }

    /// 造一条入站消息（`external_id` 就是平台消息 ID）。
    fn ctx(&self, external_id: &str, text: &str) -> MessageCtx {
        self.ctx_with_payload(external_id, json!({ "text": text }))
    }

    /// 造一条调试注入消息（`bot_inject` 的载荷：带 `injected` 标记）。
    fn injected_ctx(&self, external_id: &str, text: &str) -> MessageCtx {
        self.ctx_with_payload(external_id, json!({ "text": text, "injected": true }))
    }

    fn ctx_with_payload(&self, external_id: &str, payload: Value) -> MessageCtx {
        let message = hbot_core::InboundMessage {
            id: MessageId::from_uuid(Uuid::from_u128(0x3000_0000_0000_0004)),
            bot_id: self.bot_id,
            conversation_id: self.conversation_id,
            external_id: external_id.to_owned(),
            sender_id: "sender-1".to_owned(),
            payload,
            received_at: Timestamp::from_unix_millis(1_000),
            processed_at: None,
        };
        MessageCtx::new(
            self.bot_id,
            message,
            ConversationRef::new("chat-1", hbot_core::ConversationKind::Group),
        )
    }

    /// 处理一条消息，带**硬超时**：挂住必须变成带位置的失败，不能把 CI 拖成永远。
    ///
    /// 回归价值来自一次真实事故：旧版 `compiled()` 写成
    /// `match lock(&self.hot).last_good() { Some => … lock(&self.hot).mark_failed(…) }`，
    /// `match` 的临时守卫活到整个 match 结尾，于是同一线程对同一个 std Mutex 二次加锁
    /// → 编译失败并且已有上一版时**静默死锁**（用例 60 秒无输出、CPU 0%）。当时没有任何
    /// 超时，所以表现为 CI 无限期卡住；这层 10 秒超时让同类问题在下一次就红。
    async fn handle(&self, ctx: MessageCtx) -> Result<(), HbotError> {
        match tokio::time::timeout(MESSAGE_TIMEOUT, self.handler.on_message(ctx)).await {
            Ok(result) => result,
            Err(_) => panic!("on_message 超过 {MESSAGE_TIMEOUT:?} 没有返回：handler 挂住了"),
        }
    }

    /// 取走目前为止产出的全部回复。
    fn take_replies(&mut self) -> Vec<OutboundRequest> {
        let mut collected = Vec::new();
        while let Ok(request) = self.replies.try_recv() {
            collected.push(request);
        }
        collected
    }

    /// 日志表里以 `needle` 开头的 error 行数。
    ///
    /// 用"开头"而不是"包含"：消息失败那行也会带上编译错误原文
    /// （`消息 … 处理失败：生成代码编译失败…`），包含匹配会把它数进来。
    fn error_lines(&self, needle: &str) -> Vec<String> {
        self.store
            .list_logs(Some(&self.bot_id), 200)
            .expect("读日志")
            .into_iter()
            .filter(|row| row.level == "error" && row.line.starts_with(needle))
            .map(|row| row.line)
            .collect()
    }

    /// 已产出的回复文本。
    fn reply_texts(&mut self) -> Vec<String> {
        self.take_replies()
            .into_iter()
            .map(|request| request.text)
            .collect()
    }
}

/// D2：第一次编译就失败（没有任何可用版本）——消息确实处理不了，必须返回真错误，
/// 让 inbound 保持未处理并在修好代码后重试。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_compile_failure_without_last_good_returns_error() {
    let mut env = Env::new("first-compile-fails", BROKEN);

    let error = env
        .handle(env.ctx("evt-1", "hi"))
        .await
        .expect_err("没有可用版本时必须返回真错误");

    assert_eq!(error.code(), -32002, "编译错误映射为 invalid：{error}");
    let text = error.to_string();
    assert!(
        text.contains("没有可用的已编译版本"),
        "错误文案必须说清「没有可用版本」：{text}"
    );
    assert!(
        text.contains("修好代码后会自动重试"),
        "错误文案必须说清「消息会重试」：{text}"
    );
    assert_eq!(
        env.error_lines("生成代码编译失败").len(),
        1,
        "编译失败必须写一条 error 日志给 logs_tail / UI"
    );
    assert!(
        env.reply_texts().is_empty(),
        "没有可用版本时不该产出任何回复"
    );
}

/// D2 核心：改坏代码后**继续用上一版服务**，消息不失败。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn compile_failure_keeps_serving_last_good_version() {
    let mut env = Env::new("keep-last-good", GOOD_V1);

    env.handle(env.ctx("evt-1", "one"))
        .await
        .expect("第一版能跑");
    assert_eq!(env.reply_texts(), vec!["v1".to_owned()]);

    env.write_main(BROKEN);
    let before = env.handler.compile_count();
    env.handle(env.ctx("evt-2", "two"))
        .await
        .expect("一个错别字不许让每条消息都失败");
    assert_eq!(
        env.handler.compile_count(),
        before + 1,
        "新指纹要真的尝试编译一次"
    );
    assert_eq!(
        env.reply_texts(),
        vec!["v1".to_owned()],
        "编译失败时继续用上一版代码回复"
    );

    // 同一条坏代码再来一条消息：不许再编译（否则每条消息都在烧 CPU）。
    let after_typo = env.handler.compile_count();
    env.handle(env.ctx("evt-3", "three"))
        .await
        .expect("继续用上一版服务");
    assert_eq!(
        env.handler.compile_count(),
        after_typo,
        "同一份坏代码只编译一次，之后直接复用上一版"
    );
    assert_eq!(env.reply_texts(), vec!["v1".to_owned()]);
    assert_eq!(
        env.error_lines("生成代码编译失败").len(),
        1,
        "同一指纹的失败只记一次，不许每条消息都刷一行 error 日志"
    );
}

/// D2：改好代码后真的换到新版本（不是一直卡在上一版）。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fixed_code_is_compiled_and_swapped_in() {
    let mut env = Env::new("swap-in", GOOD_V1);
    env.handle(env.ctx("evt-1", "one")).await.expect("v1");
    assert_eq!(env.reply_texts(), vec!["v1".to_owned()]);

    env.write_main(BROKEN);
    env.handle(env.ctx("evt-2", "two"))
        .await
        .expect("坏代码期间继续服务 v1");
    assert_eq!(env.reply_texts(), vec!["v1".to_owned()]);

    env.write_main(GOOD_V2);
    env.handle(env.ctx("evt-3", "three"))
        .await
        .expect("修好后应该编译成功");
    assert_eq!(
        env.reply_texts(),
        vec!["v2".to_owned()],
        "新指纹编译成功后必须换到新版本"
    );
}

/// D1：代码没变时，连续 N 条消息**一次文件内容读都不做**。
///
/// 旧实现每条消息都 blake3 全项目源码；这里用 `content_reads` 计数器钉住回归
/// （计数器是按"读了几个文件"累加的）。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unchanged_code_is_not_reread_for_consecutive_messages() {
    // 元数据 TTL 取生产值（2s）+ 内容地板拉长到 60s：整轮用例落在一个"信任期"里，
    // 所以任何一次内容读都只可能来自热路径的旧实现。
    let env = Env::build(
        "no-content-reads",
        GOOD_V1,
        Limits::new(),
        super::super::fingerprint_cache::DEFAULT_METADATA_TTL,
        Duration::from_secs(60),
        Duration::ZERO,
    );

    env.handle(env.ctx("evt-0", "warmup"))
        .await
        .expect("首条消息需要编译一次");
    let baseline = env.handler.content_reads();
    assert_eq!(baseline, 1, "项目只有一个源文件，首轮应读一次内容");

    for index in 0..20 {
        env.handle(env.ctx(&format!("evt-{index}"), "hi"))
            .await
            .expect("代码没变，消息必须照常处理");
    }
    assert_eq!(
        env.handler.content_reads(),
        baseline,
        "20 条消息、代码没变：热路径不许再读任何文件内容"
    );
    assert_eq!(env.handler.compile_count(), 1, "没变就不该重编译");
}

/// D2：崩溃预算 —— 同一指纹连崩 3 次封顶，新指纹重置（纯状态机）。
#[test]
fn crash_budget_blocks_after_three_and_resets_on_new_fingerprint() {
    let mut budget = CrashBudget::default();
    assert!(!budget.record_crash("fp-a"), "第 1 次不该封顶");
    assert_eq!(budget.consecutive(), 1);
    assert!(!budget.record_crash("fp-a"), "第 2 次不该封顶");
    assert!(budget.record_crash("fp-a"), "第 3 次必须报告封顶");
    assert_eq!(budget.consecutive(), 3);
    assert!(budget.is_blocked("fp-a"), "封顶后该指纹不再自动重启");
    assert!(!budget.is_blocked("fp-b"), "封顶只对被封的那个指纹生效");

    assert!(
        !budget.record_crash("fp-b"),
        "新指纹是新的诊断对象：计数与封顶都清零"
    );
    assert_eq!(budget.consecutive(), 1);
    assert!(!budget.is_blocked("fp-b"));
    assert!(!budget.is_blocked("fp-a"), "换指纹后旧指纹的封顶也解除了");
}

/// D2：真跑 3 次 isolate 超时（`for(;;)` + 120ms 预算）→ 停止自动重启，第 4 条被拒绝。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_isolate_crashes_stop_auto_restart() {
    let limits = Limits::new().with_handler_timeout(Duration::from_millis(120));
    let env = Env::build(
        "crash-budget",
        SPIN,
        limits,
        Duration::ZERO,
        Duration::from_secs(60),
        Duration::ZERO,
    );

    for attempt in 1..=CRASH_BUDGET_LIMIT {
        let error = match env.handle(env.ctx(&format!("evt-{attempt}"), "spin")).await {
            Ok(()) => panic!("第 {attempt} 次死循环必须超时"),
            Err(error) => error,
        };
        assert_eq!(
            error.code(),
            -32004,
            "第 {attempt} 次超时必须映射为 -32004：{error}"
        );
    }

    let error = env
        .handle(env.ctx("evt-after", "spin"))
        .await
        .expect_err("封顶后必须明确报错，不许静默重启");
    assert!(
        error.to_string().contains("已停止自动重启"),
        "第 4 条消息必须说明自动重启已停止：{error}"
    );
    assert_eq!(error.code(), -32006, "这是平台侧状态，不是用户代码错误");
    assert!(
        !env.error_lines("isolate 连续崩溃").is_empty(),
        "停止自动重启必须写 error 日志，不能只在内存里沉默"
    );
}

/// D2：封顶之后改代码（新指纹）自动恢复服务。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fresh_fingerprint_resets_the_crash_budget() {
    let limits = Limits::new().with_handler_timeout(Duration::from_millis(120));
    let mut env = Env::build(
        "crash-reset",
        SPIN,
        limits,
        Duration::ZERO,
        Duration::from_secs(60),
        Duration::ZERO,
    );

    for attempt in 1..=CRASH_BUDGET_LIMIT {
        let error = env
            .handle(env.ctx(&format!("evt-{attempt}"), "spin"))
            .await
            .expect_err("死循环必须超时");
        assert_eq!(error.code(), -32004, "超时映射为 -32004：{error}");
    }
    assert!(
        env.handle(env.ctx("evt-blocked", "spin")).await.is_err(),
        "前提：此刻应该已经被封顶"
    );

    // 用户改代码 = 新指纹 = 新的诊断对象，预算必须重置。
    env.write_main(GOOD_V2);
    env.handle(env.ctx("evt-fixed", "hi"))
        .await
        .expect("新指纹必须重置崩溃预算并重新部署 isolate");
    assert_eq!(env.reply_texts(), vec!["v2".to_owned()]);
}

/// D2：连番保存（5 条消息同时发现缓存失效）只编译一次。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn debounce_coalesces_concurrent_compiles() {
    let env = Arc::new(Env::build(
        "debounce",
        GOOD_V1,
        Limits::new(),
        Duration::ZERO,
        Duration::from_secs(60),
        Duration::from_millis(80),
    ));

    let mut tasks = Vec::new();
    for index in 0..5 {
        let handler = Arc::clone(&env.handler);
        let ctx = env.ctx(&format!("evt-{index}"), "hi");
        tasks.push(tokio::spawn(async move {
            match tokio::time::timeout(MESSAGE_TIMEOUT, handler.on_message(ctx)).await {
                Ok(result) => result,
                Err(_) => {
                    panic!("on_message 超过 {MESSAGE_TIMEOUT:?} 没有返回：handler 挂住了")
                }
            }
        }));
    }
    for task in tasks {
        task.await
            .expect("任务不该 panic")
            .expect("每条消息都要被处理");
    }
    assert_eq!(
        env.handler.compile_count(),
        1,
        "并发/连番保存期间只许编译一次（300ms 去抖窗口）"
    );
}

/// D3：被动回复必须带上触发它的平台消息 ID。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn replies_carry_the_platform_message_id() {
    let mut env = Env::new("reply-to", GOOD_V1);
    env.handle(env.ctx("msg-777", "hi"))
        .await
        .expect("处理成功");

    let replies = env.take_replies();
    assert_eq!(replies.len(), 1, "一条消息一个回复");
    assert_eq!(replies[0].text, "v1");
    assert_eq!(
        replies[0].reply_to.as_deref(),
        Some("msg-777"),
        "QQ/OneBot 被动回复靠这个 ID 组 reply 段并计入配额"
    );
}

/// D3：调试注入的 `external_id` 是合成去重键，不能当 `reply_to` 用（会被平台拒发）。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn injected_messages_do_not_reuse_a_synthetic_id_as_reply_to() {
    let mut env = Env::new("injected", GOOD_V1);
    env.handle(env.injected_ctx("inject-abc", "hi"))
        .await
        .expect("注入消息照常处理");

    let replies = env.take_replies();
    assert_eq!(replies.len(), 1);
    assert_eq!(
        replies[0].reply_to, None,
        "合成的 inject-… 不是平台消息 ID，只能按主动消息发"
    );
}

/// 平台没给 `message_id` 时，`external_id` 是适配器的兜底去重键，**不能**当引用目标。
///
/// 这条是 parity 抓到的真缺陷：出站载荷长成
/// `{"type":"reply","data":{"id":"111-1794790031-06032ba7feff3e72"}}`，
/// 而 OneBot 的 `reply.data.id` 必须是 `message_id`（数字）。真网关收到这种段会判
/// 参数非法、整条消息发不出去——比"少一个引用"严重。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fallback_dedupe_key_is_never_used_as_the_reply_target() {
    let mut env = Env::new("fallback-reply-to", GOOD_V1);
    // 形状与 `onebot::normalize::fallback_external_id` 一致：
    // `{user_id}-{time}-{fnv1a64:016x}`。
    env.handle(env.ctx("111-1794790031-06032ba7feff3e72", "hi"))
        .await
        .expect("无 message_id 的消息照样处理");

    let replies = env.take_replies();
    assert_eq!(replies.len(), 1, "一条消息一个回复");
    assert_eq!(
        replies[0].reply_to, None,
        "兜底去重键不是平台消息 ID：必须降级成不带引用的回复，否则真网关整条发不出去"
    );
    assert_eq!(replies[0].text, "v1", "降级只影响引用段，正文照发");
}

/// 非数字但**确实是**平台消息 ID 的形态（QQ 官方 `ROBOT1.0_…`）仍要走被动回复。
///
/// 防止把上一条修成"仅纯数字才算平台 id"——那会打断 QQ 官方适配器的被动回复
/// （它的 `external_id` 就是 `d.id`，`ROBOT1.0_…` 形态）。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_platform_id_that_is_not_numeric_still_gets_a_passive_reply() {
    let mut env = Env::new("qq-form-reply-to", GOOD_V1);
    env.handle(env.ctx("ROBOT1.0_AbCdEf0123456789", "hi"))
        .await
        .expect("处理成功");

    let replies = env.take_replies();
    assert_eq!(
        replies[0].reply_to.as_deref(),
        Some("ROBOT1.0_AbCdEf0123456789"),
        "QQ 官方的消息 id 不是纯数字，但它就是平台消息 ID，必须带引用"
    );
}

/// 本层的合成键判据：**形状**交给适配器单源判据，`inject-`/空串由本层负责。
///
/// 形状本身的往返测试在 `hbot-adapters`
/// （`synthetic_id_judgement_round_trips_the_fallback_format`）；这条钉的是
/// "本层确实把三者拼在了一起，且没有把 QQ 形态误判成合成键"。
#[test]
fn synthetic_external_ids_are_recognised_by_shape() {
    // 兜底键：三段、前两段数字、末段 16 位十六进制 → 合成。
    assert!(is_synthetic_external_id("111-1794790031-06032ba7feff3e72"));
    // OneBot 真 message_id（i64）→ 平台 id。
    assert!(!is_synthetic_external_id("77001"));
    // QQ 官方消息 id → 平台 id。
    assert!(!is_synthetic_external_id("ROBOT1.0_AbCdEf0123456789"));
    // 既有用例用的形态（非数字、两段）→ 平台 id。
    assert!(!is_synthetic_external_id("msg-777"));
    // 注入键 → 合成（payload 标记之外的兜底）。
    assert!(is_synthetic_external_id("inject-abc"));
    // 空串没有引用目标可言。
    assert!(is_synthetic_external_id(""));
    // 形状相近但段数/字符集不符的，不误判成合成。
    assert!(!is_synthetic_external_id("111-1794790031-06032ba7feff3e7"));
    assert!(!is_synthetic_external_id("111-abc-06032ba7feff3e72"));
    assert!(!is_synthetic_external_id(
        "111-1794790031-06032ba7feff3e722"
    ));
}

#[test]
fn group_events_never_carry_a_passive_reply_id() {
    let env = Env::new("group-event-reply-to", GOOD_V1);
    let ctx = env.ctx_with_payload(
        "onebot-event-0123456789abcdef",
        json!({
            "text": "",
            "eventType": "member_joined",
            "actorId": "user-9",
            "targetId": null,
            "operatorId": null,
        }),
    );
    assert_eq!(
        passive_reply_id(&ctx),
        None,
        "群事件的 externalId 是事件幂等键，不能当成平台消息 id 去组引用"
    );
}

/// 超时重映射必须保留 `hbot-code` 的 `HBOT_TIMEOUT` 机器标识。
///
/// 起因（parity 的 P3）：`HbotError::timeout("sandbox.dispatch", ms)` 的 Display 只有
/// `timeout after 4000ms: sandbox.dispatch`，运维按 `HBOT_TIMEOUT` grep 一条都搜不到。
/// 这条用例把四处可定位性一起钉住：机器标识、毫秒数、dispatch 阶段、既有 `timeout after`
/// 文案（`crates/hbot-parity/tests/parity_05_*.rs` 按它断言，别改掉）。
#[test]
fn timeout_keeps_the_hbot_code_marker() {
    let error = CodeError::Timeout { budget_ms: 4000 };
    let mapped = timeout_error(&error);
    assert_eq!(mapped.code(), -32004, "超时必须是可重试的 -32004");
    let text = mapped.to_string();
    assert!(
        text.contains("HBOT_TIMEOUT"),
        "重映射后丢了 hbot-code 的机器标识（运维按它 grep）：{text}"
    );
    assert!(text.contains("4000"), "文案里必须带毫秒数：{text}");
    assert!(
        text.contains("sandbox.dispatch"),
        "文案里要能看出是 dispatch 阶段超时：{text}"
    );
    assert!(
        text.contains("timeout after"),
        "既有 grep 与 parity 用例按 `timeout after` 断言，不能丢：{text}"
    );
    assert!(
        text.contains("budget and was interrupted"),
        "原 CodeError 的措辞应当整段保留（单一真源在 hbot-code）：{text}"
    );
}

/// 防呆：上面用例里的 `env.store` / `env.events` 不是死字段（供后续用例扩展）。
#[test]
fn fixture_keeps_store_and_event_bus_alive() {
    let env = Env::new("fixture", GOOD_V1);
    assert!(env.store.schema_version().is_ok());
    assert!(Path::new(&env.root).exists());
    assert_eq!(env.events.receiver_count(), 0);
}

/// P2 回归：handler **抛错之前**用 `ctx.log` 写出的行必须留在日志表与
/// `RunLog` 流里，并且排在"处理失败"那行**之前**。
///
/// 旧实现里 `finish` 的错误分支只返回 `CodeError`，`RawEvent.logs` 在
/// `hbot-code` 内部就被丢掉，rpc 侧 `record_logs` 只有成功路径会走 ——
/// 用户看到的是"我的 bot 出错了，但出错前那三行 log 一条都没有"。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn logs_written_before_a_throw_are_persisted_before_the_error_line() {
    let mut env = Env::new("log-before-throw", LOG_THEN_THROW);
    // 先订阅：`RunLog` 是广播事件，处理完再订阅就收不到已经发出去的那几条。
    let mut run_log = env.events.subscribe();

    let error = env
        .handle(env.ctx("evt-1", "hi"))
        .await
        .expect_err("handler 抛错必须让消息失败");
    assert_eq!(error.code(), -32002, "JS 异常映射为 invalid：{error}");
    assert!(error.to_string().contains("boom"), "{error}");
    assert!(
        env.take_replies().is_empty(),
        "失败路径不交付回复（回复只在成功路径 deliver）"
    );

    // 日志表：`list_logs` 最新在前，所以用户那行的下标必须更大（写得更早）。
    let rows: Vec<(String, String)> = env
        .store
        .list_logs(Some(&env.bot_id), 200)
        .expect("读日志")
        .into_iter()
        .map(|row| (row.level, row.line))
        .collect();
    let user_at = rows
        .iter()
        .position(|(level, line)| level == "info" && line == "before the throw")
        .unwrap_or_else(|| panic!("用户日志行没有落进日志表：{rows:?}"));
    let error_at = rows
        .iter()
        .position(|(level, line)| level == "error" && line.starts_with("消息 "))
        .unwrap_or_else(|| panic!("失败的错误行没有落进日志表：{rows:?}"));
    assert!(
        user_at > error_at,
        "用户那行必须先于错误行落库（最新在前：user_at={user_at}, error_at={error_at}）：{rows:?}"
    );

    // 事件流：`RunLog` 的到达顺序同样必须是"用户日志 → 错误行"。
    let mut emitted: Vec<(bool, String)> = Vec::new();
    while let Ok(event) = run_log.try_recv() {
        if let Event::RunLog { level, line, .. } = event {
            emitted.push((level == LogLevel::Error, line));
        }
    }
    let user_event = emitted
        .iter()
        .position(|(is_error, line)| !is_error && line == "before the throw")
        .unwrap_or_else(|| panic!("RunLog 流里没有用户日志：{emitted:?}"));
    let error_event = emitted
        .iter()
        .position(|(is_error, line)| *is_error && line.starts_with("消息 "))
        .unwrap_or_else(|| panic!("RunLog 流里没有失败错误行：{emitted:?}"));
    assert!(
        user_event < error_event,
        "RunLog 流里用户日志必须先于错误行（user_event={user_event}, error_event={error_event}）：{emitted:?}"
    );
}

/// `hbot.d.ts` 声明 `text: string`，而 `MessageCtx::text()` 是 `Option<&str>`：
/// 纯图片、纯表情这类 payload 里没有 `text` 字段。修复前 `event_json` 把
/// `Option<&str>` 原样丢给 `json!`，落到 JS 就是 `null`，生成代码写
/// `ctx.text.length` 会当场抛 TypeError —— 而 TypeScript 类型检查一个字都不报，
/// 因为声明撒谎。
///
/// 契约：缺文本时 `ctx.text` 是**空串**（不是 `null`、不是 `undefined`），
/// `.length === 0`。
const TEXT_LENGTH: &str = "import { defineBot } from 'hbot';\n\
                           export default defineBot({\n\
                             onMessage(ctx) {\n\
                               ctx.reply('len=' + ctx.text.length + ' type=' + typeof ctx.text);\n\
                             },\n\
                           });\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_message_without_text_still_has_a_string_ctx_text() {
    let mut env = Env::new("no-text", TEXT_LENGTH);
    // 纯图片入站：payload 里没有 `text` 字段（OneBot 的图片消息就是这样）。
    let ctx = env.ctx_with_payload(
        "evt-image",
        json!({ "image": "https://example.invalid/a.png", "postType": "message" }),
    );

    env.handle(ctx)
        .await
        .expect("没有 text 字段的消息不该让 handler 失败");

    assert_eq!(
        env.reply_texts(),
        vec!["len=0 type=string".to_owned()],
        "缺文本时 ctx.text 必须是空串：读 .length 不许抛"
    );
}
