//! QQ 官方适配器的接线测试：`bots.json` → `PlatformRouter` → 被动回复。
//!
//! **不连真网络**，也不起真 QQ 网关。被测的是三件在接线里最容易写错的事：
//!
//! 1. `bots.json` 的 QQ 字段（`appId` / `clientSecret`）能解析，且 `Debug` 里
//!    **看不到 `clientSecret` 明文**（它会被打进日志与错误上下文）；
//! 2. 校验不许放宽：OneBot 缺 `url`、QQ 缺 `clientSecret`、平台值写错 —— 三种都是
//!    `-32002`，消息里点名缺的字段 / 列出允许值（**不许静默当成 OneBot**）；
//! 3. `PlatformRouter` 按 `bots.platform` 精确匹配造出**对应**的适配器，`bot_start`
//!    默认工厂就是它（不是硬编码的 OneBot）；
//! 4. 被动回复必须把入站消息 ID（`d.id`，在信封里是 `reply_to`）原样当 `msg_id`
//!    传下去；`reply_to` 为 `None` 时 QQ 官方**发不出去**，所以必须是 `Err`
//!    （`-32005`），不许伪造成功、不许静默丢弃。
//!
//! 真 store（sqlite）与真 `AppState` 打开在临时目录里：路由那两条用例要证明的正是
//! "默认工厂从 store 的行上读平台"，而不是"两个结构体名不一样"。
//!
//! `QqSender` 是 `pub(crate)` 且必然发 HTTPS，所以第 4 组用例走
//! [`QqAdapter::with_reply_port`] 注入假出站端口（测试缝在 `hbot-rpc` 侧，
//! `hbot-adapters` 的公开 API 一个字节都没动）。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use hbot_adapters::AdapterError;
use hbot_adapters::SystemClock;
use hbot_adapters::qq::QqConfig;
use hbot_bot::{BotAdapter, ConversationRef, OutboundEnvelope};
use hbot_core::bot_action::{
    GroupActionKind, GroupActionRequest, GroupBlacklistPage, GroupBlacklistUser, GroupJoinRequest,
    GroupJoinRequestPage,
};
use hbot_core::group_member::{GroupMember, GroupMemberPage, GroupMemberRole};
use hbot_core::join_approval::{
    JoinApprovalStrategy, JoinApprovalStrategyCommand, JoinApprovalStrategyCreated,
    JoinApprovalStrategyOutcome, JoinApprovalStrategyPage, JoinApprovalStrategyUpdated,
    JoinApprovalWhitelistResult,
};
use hbot_core::{BotId, ConversationId, ConversationKind, HbotError, OutboundId, ProjectId};
use hbot_rpc::AppState;
use hbot_rpc::UuidIds;
use hbot_rpc::test_support::runtime::config::{BotConfig, read_bot_config};
use hbot_rpc::test_support::runtime::qq::{self, GroupAdmin, PassiveReply, QqAdapter};
use hbot_rpc::test_support::runtime::{AdapterFactory, onebot};

const BOT_UUID: &str = "22222222-2222-4222-8222-222222222222";
const PROJECT_UUID: &str = "11111111-1111-4111-8111-111111111111";
/// 假的 AppSecret。用可搜索的字符串，才能断言它没出现在 `Debug` 里。
const FAKE_SECRET: &str = "qq-client-secret-must-not-leak";

// ---------------------------------------------------------------------------
// 临时目录（与 `bot_runtime.rs` / `debug_commands.rs` 同一套做法）
// ---------------------------------------------------------------------------

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hbot-qqrt-{label}-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    /// 写一份 `bots.json`（`contents` 是完整 JSON 文本）。
    fn write_bots(&self, contents: &str) -> &Self {
        std::fs::write(self.path.join("bots.json"), contents).expect("写 bots.json");
        self
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // sqlite 连接还开着时 Windows 删不掉目录：清理失败不影响断言结果。
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn bot_id() -> BotId {
    BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid"))
}

fn project_id() -> ProjectId {
    ProjectId::from_uuid(uuid::Uuid::parse_str(PROJECT_UUID).expect("project uuid"))
}

fn bot_row(id: BotId, platform: &str) -> hbot_store::Bot {
    hbot_store::Bot {
        id,
        project_id: project_id(),
        name: "qq-bot".to_owned(),
        platform: platform.to_owned(),
        config_json: "{}".to_owned(),
        enabled: true,
        created_at: 0,
    }
}

/// 只保留消息文本（`HbotError` 的 `Display` 带 `invalid:` 前缀，断言里别依赖它）。
fn text_of(error: &HbotError) -> String {
    error.to_string()
}

// ---------------------------------------------------------------------------
// 1. QQ 条目能解析，且 Debug 里没有 secret 明文
// ---------------------------------------------------------------------------

#[test]
fn qq_entry_parses_and_debug_hides_the_secret() {
    let dir = TempDir::new("parse-qq");
    dir.write_bots(&format!(
        r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"qq_official",
             "appId":"10001","clientSecret":"{FAKE_SECRET}"}}]}}"#
    ));

    let config = read_bot_config(dir.path(), &bot_id()).expect("qq_official 条目应该能解析");

    // QQ 官方没有用户可配的 ws 地址：不许退化成空串（空串会一路走到 connect）。
    assert_eq!(config.ws_url, None, "QQ 平台不该有 ws_url");
    assert_eq!(config.app_id.as_deref(), Some("10001"));
    assert_eq!(config.client_secret.as_deref(), Some(FAKE_SECRET));
    assert_eq!(config.effective_platform(), qq::PLATFORM);

    let printed = format!("{config:?}");
    assert!(
        !printed.contains(FAKE_SECRET),
        "Debug 输出里出现了 clientSecret 明文：{printed}"
    );
    assert!(
        printed.contains("<redacted>"),
        "secret 要显式打码，而不是整个字段消失：{printed}"
    );
    // appId 不是密钥，允许明文（但仍然只在 debug 级别打日志）。
    assert!(printed.contains("10001"), "{printed}");
}

// ---------------------------------------------------------------------------
// 2. OneBot 缺 url → -32002 且点名 url
// ---------------------------------------------------------------------------

#[test]
fn onebot_entry_without_url_is_rejected() {
    let dir = TempDir::new("onebot-no-url");
    dir.write_bots(&format!(
        r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"onebot11"}}]}}"#
    ));

    let error = read_bot_config(dir.path(), &bot_id()).expect_err("缺 url 必须失败");
    assert_eq!(error.code(), -32002, "{error}");
    assert!(
        text_of(&error).contains("url"),
        "错误消息要点名缺 url：{error}"
    );

    // 不写 `platform` 等价于 `onebot11`：同样必须要求 url（缺省不是"随便连"）。
    let dir = TempDir::new("onebot-default-no-url");
    dir.write_bots(&format!(r#"{{"bots":[{{"id":"{BOT_UUID}"}}]}}"#));
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("缺省就是 onebot11，也要 url");
    assert_eq!(error.code(), -32002, "{error}");
    assert!(text_of(&error).contains("url"), "{error}");
}

// ---------------------------------------------------------------------------
// 3. QQ 缺 clientSecret / appId → -32002 且点名那个字段
// ---------------------------------------------------------------------------

#[test]
fn qq_entry_without_client_secret_is_rejected() {
    let dir = TempDir::new("qq-no-secret");
    dir.write_bots(&format!(
        r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"qq_official","appId":"10001"}}]}}"#
    ));

    let error = read_bot_config(dir.path(), &bot_id()).expect_err("缺 clientSecret 必须失败");
    assert_eq!(error.code(), -32002, "{error}");
    assert!(
        text_of(&error).contains("clientSecret"),
        "错误消息要点名 clientSecret：{error}"
    );

    let dir = TempDir::new("qq-no-appid");
    dir.write_bots(&format!(
        r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"qq_official","clientSecret":"{FAKE_SECRET}"}}]}}"#
    ));
    let error = read_bot_config(dir.path(), &bot_id()).expect_err("缺 appId 必须失败");
    assert_eq!(error.code(), -32002, "{error}");
    assert!(
        text_of(&error).contains("appId"),
        "错误消息要点名 appId：{error}"
    );
}

// ---------------------------------------------------------------------------
// 4. 未知平台 → -32002 且同时列出两个允许值（不许静默当 OneBot）
// ---------------------------------------------------------------------------

#[test]
fn unknown_platform_is_rejected_and_lists_allowed_values() {
    let dir = TempDir::new("unknown-platform");
    // slack 带一个看起来合法的 url：如果实现"静默降成 OneBot"，这里就解析成功了。
    dir.write_bots(&format!(
        r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"slack",
             "url":"ws://127.0.0.1:3001"}}]}}"#
    ));

    let error = read_bot_config(dir.path(), &bot_id()).expect_err("未知平台必须失败");
    assert_eq!(error.code(), -32002, "{error}");
    let text = text_of(&error);
    assert!(text.contains(onebot::PLATFORM), "要列出 onebot11：{error}");
    assert!(text.contains(qq::PLATFORM), "要列出 qq_official：{error}");
    for platform in [
        "webhook", "telegram", "feishu", "wecom", "dingtalk", "discord",
    ] {
        assert!(text.contains(platform), "要列出 {platform}：{error}");
    }
}

// ---------------------------------------------------------------------------
// 5. 路由：默认工厂按 store 里的平台选适配器
// ---------------------------------------------------------------------------

/// 真 `AppState`（真 sqlite）的一个薄壳：只用到 store 与默认适配器工厂。
fn open_state(dir: &TempDir) -> AppState {
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).expect("创建项目目录");
    let state = AppState::open(
        dir.path().join("data"),
        Arc::new(SystemClock),
        Arc::new(UuidIds),
    )
    .expect("打开 AppState");
    state
        .store()
        .insert_project(&hbot_store::Project {
            id: project_id(),
            name: "qq-project".to_owned(),
            path: project.display().to_string(),
            created_at: 0,
        })
        .expect("插入 project");
    state
}

/// 一个测试里可能要种好几个 bot：`bots.id` 是主键，所以每个都要新 id。
fn seed_bot(state: &AppState, platform: &str) -> hbot_store::Bot {
    static SEEDED: AtomicU64 = AtomicU64::new(0);
    let seq = SEEDED.fetch_add(1, Ordering::Relaxed);
    let id = BotId::from_uuid(uuid::Uuid::from_u128(
        0x2222_0000_0000_4000_8000_0000_0000_0000 + u128::from(seq),
    ));
    let row = bot_row(id, platform);
    state.store().insert_bot(&row).expect("插入 bot");
    state
        .store()
        .get_bot(&row.id)
        .expect("读 bots")
        .expect("刚插入的 bot 一定读得到")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn router_picks_the_adapter_by_platform() {
    let dir = TempDir::new("router");
    let state = open_state(&dir);
    let factory = state.adapter_factory();

    // onebot11 → OneBot 适配器（`create` 只校验配置：对没人监听的地址也返回 Ok，
    // 这是 `tests/bot_runtime.rs` 钉住的既有契约）。
    let stored = seed_bot(&state, onebot::PLATFORM);
    let adapter = factory
        .create(&stored, &BotConfig::new("ws://127.0.0.1:1"))
        .expect("onebot11 应该造出 OneBot 适配器");
    assert_eq!(
        adapter.id(),
        onebot::PLATFORM,
        "router 给 onebot11 的适配器 id 不对"
    );

    // qq_official → QQ 官方适配器（同样不碰网络：凭据在 `create` 里只做校验）。
    let stored = seed_bot(&state, qq::PLATFORM);
    let config = BotConfig::qq("10001", FAKE_SECRET);
    let adapter = factory
        .create(&stored, &config)
        .expect("qq_official 应该造出 QQ 官方适配器");
    assert_eq!(
        adapter.id(),
        qq::PLATFORM,
        "router 给 qq_official 的适配器 id 不对"
    );

    // 未知平台：路由必须报错并列出允许值。默认工厂如果是硬编码的 OneBot，
    // 这里会得到"不是 onebot11"那句 —— 断言同时看两个平台名就能分辨。
    let stored = seed_bot(&state, "slack");
    // `Arc<dyn BotAdapter>` 没有 `Debug`，所以不用 `expect_err`，直接 match。
    let error = match factory.create(&stored, &BotConfig::new("ws://127.0.0.1:1")) {
        Ok(adapter) => panic!("未知平台不许造出适配器，实际拿到 id = `{}`", adapter.id()),
        Err(error) => error,
    };
    assert_eq!(error.code(), -32002, "{error}");
    let text = text_of(&error);
    assert!(text.contains(onebot::PLATFORM), "{error}");
    assert!(text.contains(qq::PLATFORM), "{error}");

    // 两个具体工厂都还在，并且各自仍然校验平台（测试注入能力保留）。
    let stored_onebot = seed_bot(&state, onebot::PLATFORM);
    let error =
        match qq::QqAdapterFactory.create(&stored_onebot, &BotConfig::new("ws://127.0.0.1:1")) {
            Ok(adapter) => panic!(
                "QQ 工厂不能拿 OneBot 的 bot 启动，实际拿到 `{}`",
                adapter.id()
            ),
            Err(error) => error,
        };
    assert_eq!(error.code(), -32002, "{error}");

    let stored_qq = seed_bot(&state, qq::PLATFORM);
    let error = match onebot::OneBotAdapterFactory
        .create(&stored_qq, &BotConfig::qq("10001", FAKE_SECRET))
    {
        Ok(adapter) => panic!(
            "OneBot 工厂不能拿 QQ 的 bot 启动，实际拿到 `{}`",
            adapter.id()
        ),
        Err(error) => error,
    };
    assert_eq!(error.code(), -32002, "{error}");
}

// ---------------------------------------------------------------------------
// 6. bots.json 显式 platform 与库里的列不一致 → 报错（不猜哪边对）
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn router_rejects_platform_mismatch_between_store_and_bots_json() {
    let dir = TempDir::new("router-mismatch");
    let state = open_state(&dir);
    let stored = seed_bot(&state, onebot::PLATFORM);

    let mut config = BotConfig::new("ws://127.0.0.1:1");
    config.platform = Some(qq::PLATFORM.to_owned());

    let error = match state.adapter_factory().create(&stored, &config) {
        Ok(adapter) => panic!("平台不一致必须失败，实际拿到 `{}`", adapter.id()),
        Err(error) => error,
    };
    assert_eq!(error.code(), -32002, "{error}");
    let text = text_of(&error);
    assert!(text.contains("不一致"), "要说清是两边对不上：{error}");
    assert!(text.contains(onebot::PLATFORM), "{error}");
    assert!(text.contains(qq::PLATFORM), "{error}");
}

// ---------------------------------------------------------------------------
// 7/8. 被动回复：reply_to 必须变成 msg_id；缺失就是真错误
// ---------------------------------------------------------------------------

/// 附件调用：`(openid, msg_id, content, kind, path)`。
type MediaCall = (
    String,
    Option<String>,
    String,
    hbot_core::AttachmentKind,
    String,
);

/// 记录参数的假出站端口（生产路径是 `QqSender`，`pub(crate)` 且必然发 HTTPS）。
#[derive(Default)]
struct FakeReply {
    /// `(openid, msg_id, content)`。
    group: Mutex<Vec<(String, String, String)>>,
    c2c: Mutex<Vec<(String, String, String)>>,
    channel: Mutex<Vec<(String, String, String)>>,
    /// 主动消息：`(openid, content, keyboard)`。
    active_group: Mutex<Vec<(String, String, Option<hbot_core::MessageKeyboard>)>>,
    active_c2c: Mutex<Vec<(String, String, Option<hbot_core::MessageKeyboard>)>>,
    active_channel: Mutex<Vec<(String, String)>>,
    group_media: Mutex<Vec<MediaCall>>,
    c2c_media: Mutex<Vec<MediaCall>>,
    channel_media: Mutex<Vec<MediaCall>>,
    /// 带键盘的调用单独记，证明键盘没有被默认实现吞掉。
    group_keyboards: Mutex<Vec<Option<hbot_core::MessageKeyboard>>>,
    c2c_keyboards: Mutex<Vec<Option<hbot_core::MessageKeyboard>>>,
}

impl FakeReply {
    fn group(&self) -> Vec<(String, String, String)> {
        self.group.lock().expect("群回复记录锁").clone()
    }

    fn c2c(&self) -> Vec<(String, String, String)> {
        self.c2c.lock().expect("单聊回复记录锁").clone()
    }

    fn channel(&self) -> Vec<(String, String, String)> {
        self.channel.lock().expect("频道回复记录锁").clone()
    }

    fn active_channel(&self) -> Vec<(String, String)> {
        self.active_channel
            .lock()
            .expect("频道主动消息记录锁")
            .clone()
    }

    fn group_media(&self) -> Vec<MediaCall> {
        self.group_media.lock().expect("群媒体记录锁").clone()
    }

    fn c2c_media(&self) -> Vec<MediaCall> {
        self.c2c_media.lock().expect("单聊媒体记录锁").clone()
    }

    fn channel_media(&self) -> Vec<MediaCall> {
        self.channel_media.lock().expect("频道媒体记录锁").clone()
    }

    fn active_group(&self) -> Vec<(String, String, Option<hbot_core::MessageKeyboard>)> {
        self.active_group.lock().expect("群主动消息记录锁").clone()
    }

    fn active_c2c(&self) -> Vec<(String, String, Option<hbot_core::MessageKeyboard>)> {
        self.active_c2c.lock().expect("单聊主动消息记录锁").clone()
    }

    fn group_keyboards(&self) -> Vec<Option<hbot_core::MessageKeyboard>> {
        self.group_keyboards.lock().expect("群键盘记录锁").clone()
    }

    fn c2c_keyboards(&self) -> Vec<Option<hbot_core::MessageKeyboard>> {
        self.c2c_keyboards.lock().expect("单聊键盘记录锁").clone()
    }
}

fn receipt(msg_id: &str) -> hbot_adapters::qq::SendReceipt {
    hbot_adapters::qq::SendReceipt {
        message_id: Some("platform-message".to_owned()),
        msg_seq: Some(1),
        reply_to: Some(msg_id.to_owned()),
    }
}

#[async_trait]
impl PassiveReply for FakeReply {
    async fn send_group(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.group.lock().expect("群回复记录锁").push((
            group_openid.to_owned(),
            msg_id.to_owned(),
            content.to_owned(),
        ));
        Ok(receipt(msg_id))
    }

    async fn send_c2c(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.c2c.lock().expect("单聊回复记录锁").push((
            user_openid.to_owned(),
            msg_id.to_owned(),
            content.to_owned(),
        ));
        Ok(receipt(msg_id))
    }

    async fn send_channel(
        &self,
        channel_id: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.channel.lock().expect("频道回复记录锁").push((
            channel_id.to_owned(),
            msg_id.to_owned(),
            content.to_owned(),
        ));
        Ok(receipt(msg_id))
    }

    async fn send_channel_active(
        &self,
        channel_id: &str,
        content: &str,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.active_channel
            .lock()
            .expect("频道主动消息记录锁")
            .push((channel_id.to_owned(), content.to_owned()));
        Ok(hbot_adapters::qq::SendReceipt {
            message_id: Some("active-channel".to_owned()),
            msg_seq: None,
            reply_to: None,
        })
    }

    async fn send_channel_attachment(
        &self,
        channel_id: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: hbot_core::AttachmentKind,
        path: &str,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.channel_media.lock().expect("频道媒体记录锁").push((
            channel_id.to_owned(),
            msg_id.map(str::to_owned),
            content.to_owned(),
            kind,
            path.to_owned(),
        ));
        Ok(hbot_adapters::qq::SendReceipt {
            message_id: Some("channel-media".to_owned()),
            msg_seq: None,
            reply_to: msg_id.map(str::to_owned),
        })
    }

    async fn send_group_attachment(
        &self,
        group_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: hbot_core::AttachmentKind,
        path: &str,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.group_media.lock().expect("群媒体记录锁").push((
            group_openid.to_owned(),
            msg_id.map(str::to_owned),
            content.to_owned(),
            kind,
            path.to_owned(),
        ));
        Ok(hbot_adapters::qq::SendReceipt {
            message_id: Some("group-media".to_owned()),
            msg_seq: msg_id.map(|_| 1),
            reply_to: msg_id.map(str::to_owned),
        })
    }

    async fn send_c2c_attachment(
        &self,
        user_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: hbot_core::AttachmentKind,
        path: &str,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.c2c_media.lock().expect("单聊媒体记录锁").push((
            user_openid.to_owned(),
            msg_id.map(str::to_owned),
            content.to_owned(),
            kind,
            path.to_owned(),
        ));
        Ok(hbot_adapters::qq::SendReceipt {
            message_id: Some("c2c-media".to_owned()),
            msg_seq: msg_id.map(|_| 1),
            reply_to: msg_id.map(str::to_owned),
        })
    }

    async fn send_group_keyboard(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&hbot_core::MessageKeyboard>,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.group.lock().expect("群回复记录锁").push((
            group_openid.to_owned(),
            msg_id.to_owned(),
            content.to_owned(),
        ));
        self.group_keyboards
            .lock()
            .expect("群键盘记录锁")
            .push(keyboard.cloned());
        Ok(receipt(msg_id))
    }

    async fn send_c2c_keyboard(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&hbot_core::MessageKeyboard>,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.c2c.lock().expect("单聊回复记录锁").push((
            user_openid.to_owned(),
            msg_id.to_owned(),
            content.to_owned(),
        ));
        self.c2c_keyboards
            .lock()
            .expect("单聊键盘记录锁")
            .push(keyboard.cloned());
        Ok(receipt(msg_id))
    }

    async fn send_group_active(
        &self,
        group_openid: &str,
        content: &str,
        keyboard: Option<&hbot_core::MessageKeyboard>,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.active_group.lock().expect("群主动消息记录锁").push((
            group_openid.to_owned(),
            content.to_owned(),
            keyboard.cloned(),
        ));
        Ok(hbot_adapters::qq::SendReceipt {
            message_id: Some("active-message".to_owned()),
            msg_seq: None,
            reply_to: None,
        })
    }

    async fn send_c2c_active(
        &self,
        user_openid: &str,
        content: &str,
        keyboard: Option<&hbot_core::MessageKeyboard>,
    ) -> Result<hbot_adapters::qq::SendReceipt, AdapterError> {
        self.active_c2c.lock().expect("单聊主动消息记录锁").push((
            user_openid.to_owned(),
            content.to_owned(),
            keyboard.cloned(),
        ));
        Ok(hbot_adapters::qq::SendReceipt {
            message_id: Some("active-message".to_owned()),
            msg_seq: None,
            reply_to: None,
        })
    }
}

fn envelope(kind: ConversationKind, external_id: &str, reply_to: Option<&str>) -> OutboundEnvelope {
    OutboundEnvelope {
        id: OutboundId::from_uuid(uuid::Uuid::from_u128(
            0x0e00_0000_0000_0000_0000_0000_0000_0001,
        )),
        bot_id: bot_id(),
        conversation_id: ConversationId::from_uuid(uuid::Uuid::from_u128(
            0x0c00_0000_0000_0000_0000_0000_0000_0001,
        )),
        conversation: ConversationRef::new(external_id, kind),
        text: "pong".to_owned(),
        reply_to: reply_to.map(str::to_owned),
        attachment: None,
        keyboard: None,
        attempts: 1,
    }
}

fn fake_adapter(fake: &Arc<FakeReply>) -> QqAdapter {
    QqAdapter::with_reply_port(
        QqConfig::new("10001", FAKE_SECRET),
        Arc::clone(fake) as Arc<dyn PassiveReply>,
    )
    .expect("凭据合法就能建适配器")
}

#[tokio::test]
async fn passive_reply_carries_the_inbound_message_id() {
    let fake = Arc::new(FakeReply::default());
    let adapter = fake_adapter(&fake);

    // 群：`external_id` 是 group_openid，`reply_to` 是 d.id。
    adapter
        .send(envelope(
            ConversationKind::Group,
            "group-openid-1",
            Some("msg-123"),
        ))
        .await
        .expect("群被动回复应该成功");
    assert_eq!(
        fake.group(),
        vec![(
            "group-openid-1".to_owned(),
            "msg-123".to_owned(),
            "pong".to_owned()
        )],
        "入站消息 ID 必须原样作为 msg_id 传给 send_group_passive"
    );

    // 单聊：`external_id` 是 user_openid，端点换成 c2c。
    adapter
        .send(envelope(
            ConversationKind::Private,
            "user-openid-1",
            Some("msg-456"),
        ))
        .await
        .expect("单聊被动回复应该成功");
    assert_eq!(
        fake.c2c(),
        vec![(
            "user-openid-1".to_owned(),
            "msg-456".to_owned(),
            "pong".to_owned()
        )],
        "单聊必须走 send_c2c_passive，且带上 d.id"
    );
    assert_eq!(fake.group().len(), 1, "单聊不该走群端点");
}

#[tokio::test]
async fn passive_reply_passes_the_inline_keyboard_to_the_platform_port() {
    let fake = Arc::new(FakeReply::default());
    let adapter = fake_adapter(&fake);

    let keyboard = hbot_core::MessageKeyboard {
        rows: vec![vec![hbot_core::KeyboardButton {
            label: "帮助".to_owned(),
            command: "/帮助".to_owned(),
            enter: true,
            reply: false,
        }]],
    };
    let mut group_outbound = envelope(ConversationKind::Group, "group-openid-1", Some("msg-123"));
    group_outbound.keyboard = Some(keyboard.clone());
    adapter.send(group_outbound).await.expect("带按钮的群回复");

    assert_eq!(
        fake.group_keyboards(),
        vec![Some(keyboard)],
        "键盘必须原样交给 QqSender，不能在 dispatch 层被丢掉"
    );

    let mut private_outbound =
        envelope(ConversationKind::Private, "user-openid-1", Some("msg-456"));
    private_outbound.keyboard = Some(hbot_core::MessageKeyboard {
        rows: vec![vec![hbot_core::KeyboardButton {
            label: "签到".to_owned(),
            command: "/签到".to_owned(),
            enter: true,
            reply: false,
        }]],
    });
    adapter
        .send(private_outbound)
        .await
        .expect("带按钮的单聊回复");
    assert_eq!(fake.c2c_keyboards().len(), 1, "单聊键盘走 c2c 端口");
    assert_eq!(
        fake.c2c_keyboards()[0].as_ref().expect("keyboard").rows[0][0].label,
        "签到"
    );
}

#[tokio::test]
async fn active_message_without_reply_to_uses_the_active_endpoint() {
    let fake = Arc::new(FakeReply::default());
    let adapter = fake_adapter(&fake);

    // ① 没有 reply_to：走主动消息端点，不能伪造 msg_id，也不能退回被动回复。
    adapter
        .send(envelope(ConversationKind::Group, "group-openid-1", None))
        .await
        .expect("群主动消息应该成功");
    assert_eq!(
        fake.active_group(),
        vec![("group-openid-1".to_owned(), "pong".to_owned(), None)],
        "没有 reply_to 时必须走 send_group_active"
    );
    assert!(fake.group().is_empty(), "主动消息不该走被动回复端口");

    let mut private_outbound = envelope(ConversationKind::Private, "user-openid-1", None);
    private_outbound.keyboard = Some(hbot_core::MessageKeyboard {
        rows: vec![vec![hbot_core::KeyboardButton {
            label: "帮助".to_owned(),
            command: "/帮助".to_owned(),
            enter: true,
            reply: false,
        }]],
    });
    adapter
        .send(private_outbound)
        .await
        .expect("单聊主动消息应该成功");
    assert_eq!(fake.active_c2c().len(), 1, "单聊主动消息走 c2c 端点");
    assert_eq!(
        fake.active_c2c()[0].2.as_ref().expect("keyboard").rows[0][0].label,
        "帮助",
        "主动消息的键盘也必须原样传下去"
    );

    // ② 显式给了空串 / 全空白：不能悄悄降级成主动消息。
    for blank in ["", "   "] {
        let error = adapter
            .send(envelope(
                ConversationKind::Group,
                "group-openid-1",
                Some(blank),
            ))
            .await
            .expect_err("空 msg_id 必须报错");
        assert_eq!(error.code(), -32005, "{error}");
        assert!(
            text_of(&error).contains("reply_to"),
            "错误要点名空 reply_to：{error}"
        );
    }
    assert!(fake.active_group().len() == 1, "空 reply_to 不许发主动消息");
    assert!(fake.group().is_empty(), "空 msg_id 也不许调被动回复");

    // ③ 频道会话：走独立的 `/channels/{channel_id}/messages` 端口。
    adapter
        .send(envelope(
            ConversationKind::Channel,
            "channel-1",
            Some("msg-789"),
        ))
        .await
        .expect("频道被动回复应该成功");
    assert_eq!(
        fake.channel(),
        vec![(
            "channel-1".to_owned(),
            "msg-789".to_owned(),
            "pong".to_owned()
        )],
        "频道回复必须走 send_channel，且带上 d.id"
    );

    // 频道主动消息：没有 reply_to 时同样走频道端点。
    adapter
        .send(envelope(ConversationKind::Channel, "channel-1", None))
        .await
        .expect("频道主动消息应该成功");
    assert_eq!(
        fake.active_channel(),
        vec![("channel-1".to_owned(), "pong".to_owned())]
    );
    assert!(fake.group().is_empty() && fake.c2c().is_empty());

    // ④ 还没订阅过（没有出站端口）：也是真错误（-32006），不是静默丢弃。
    let unsubscribed = QqAdapter::new(QqConfig::new("10001", FAKE_SECRET)).expect("合法凭据");
    let error = unsubscribed
        .send(envelope(ConversationKind::Group, "group-openid-1", None))
        .await
        .expect_err("没有出站端口时必须报错");
    assert_eq!(error.code(), -32006, "{error}");
    assert!(
        text_of(&error).contains("subscribe"),
        "要说清是还没订阅：{error}"
    );
}

#[tokio::test]
async fn attachments_route_to_group_and_c2c_media_ports() {
    let fake = Arc::new(FakeReply::default());
    let adapter = fake_adapter(&fake);

    let attachment =
        hbot_core::AttachmentRef::new(hbot_core::AttachmentKind::Image, "C:\\tmp\\qq-media.png");
    let mut group = envelope(ConversationKind::Group, "group-openid-1", Some("msg-123"));
    group.attachment = Some(attachment.clone());
    group.text = "图片说明".to_owned();
    adapter
        .send(group)
        .await
        .expect("群附件应走 send_group_attachment");
    assert_eq!(
        fake.group_media(),
        vec![(
            "group-openid-1".to_owned(),
            Some("msg-123".to_owned()),
            "图片说明".to_owned(),
            hbot_core::AttachmentKind::Image,
            "C:\\tmp\\qq-media.png".to_owned()
        )]
    );

    let mut private = envelope(ConversationKind::Private, "user-openid-1", None);
    private.attachment = Some(hbot_core::AttachmentRef::new(
        hbot_core::AttachmentKind::File,
        "C:\\tmp\\qq-media.bin",
    ));
    private.text = String::new();
    adapter
        .send(private)
        .await
        .expect("单聊主动附件应走 send_c2c_attachment");
    assert_eq!(
        fake.c2c_media(),
        vec![(
            "user-openid-1".to_owned(),
            None,
            String::new(),
            hbot_core::AttachmentKind::File,
            "C:\\tmp\\qq-media.bin".to_owned()
        )]
    );

    let mut channel = envelope(ConversationKind::Channel, "channel-1", Some("msg-1"));
    channel.attachment = Some(attachment.clone());
    channel.text = "频道图".to_owned();
    adapter
        .send(channel)
        .await
        .expect("频道图片应走 send_channel_attachment");
    assert_eq!(
        fake.channel_media(),
        vec![(
            "channel-1".to_owned(),
            Some("msg-1".to_owned()),
            "频道图".to_owned(),
            hbot_core::AttachmentKind::Image,
            "C:\\tmp\\qq-media.png".to_owned()
        )]
    );

    let mut keyboard_and_attachment =
        envelope(ConversationKind::Group, "group-openid-1", Some("msg-123"));
    keyboard_and_attachment.attachment = Some(attachment);
    keyboard_and_attachment.keyboard = Some(hbot_core::MessageKeyboard {
        rows: vec![vec![hbot_core::KeyboardButton {
            label: "帮助".to_owned(),
            command: "/帮助".to_owned(),
            enter: true,
            reply: false,
        }]],
    });
    let error = adapter
        .send(keyboard_and_attachment)
        .await
        .expect_err("附件 + 键盘必须明确拒绝");
    assert_eq!(error.code(), -32005, "{error}");
    assert!(text_of(&error).contains("键盘"), "{error}");
}

#[tokio::test]
async fn channel_keyboard_is_rejected_instead_of_being_dropped() {
    let fake = Arc::new(FakeReply::default());
    let adapter = fake_adapter(&fake);
    let mut outbound = envelope(ConversationKind::Channel, "channel-1", Some("msg-1"));
    outbound.keyboard = Some(hbot_core::MessageKeyboard {
        rows: vec![vec![hbot_core::KeyboardButton {
            label: "帮助".to_owned(),
            command: "/帮助".to_owned(),
            enter: true,
            reply: false,
        }]],
    });
    let error = adapter
        .send(outbound)
        .await
        .expect_err("频道键盘必须明确拒绝");
    assert_eq!(error.code(), -32005, "{error}");
    assert!(text_of(&error).contains("键盘"), "{error}");
    assert!(fake.channel().is_empty());
}

// ---------------------------------------------------------------------------
// 9. 群管：契约动作 → QQ 的四个端点；不支持的动作不假装成功
// ---------------------------------------------------------------------------

/// 记录群管调用的假端口。
#[derive(Default)]
struct FakeGroup {
    calls: Mutex<Vec<String>>,
}

#[async_trait]
impl GroupAdmin for FakeGroup {
    async fn mute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
        seconds: u32,
    ) -> Result<(), AdapterError> {
        self.calls
            .lock()
            .expect("群管记录锁")
            .push(format!("mute:{group_openid}:{member_openid}:{seconds}"));
        Ok(())
    }

    async fn unmute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        self.calls
            .lock()
            .expect("群管记录锁")
            .push(format!("unmute:{group_openid}:{member_openid}"));
        Ok(())
    }

    async fn remove_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        self.calls
            .lock()
            .expect("群管记录锁")
            .push(format!("kick:{group_openid}:{member_openid}"));
        Ok(())
    }

    async fn recall_group_message(
        &self,
        group_openid: &str,
        message_id: &str,
    ) -> Result<(), AdapterError> {
        self.calls
            .lock()
            .expect("群管记录锁")
            .push(format!("recall:{group_openid}:{message_id}"));
        Ok(())
    }

    async fn approve_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
    ) -> Result<(), AdapterError> {
        self.calls.lock().expect("群管记录锁").push(format!(
            "approve_join:{group_openid}:{member_openid}:{}",
            join_request_id.unwrap_or("")
        ));
        Ok(())
    }

    async fn reject_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
        reason: Option<&str>,
        block: bool,
    ) -> Result<(), AdapterError> {
        self.calls.lock().expect("群管记录锁").push(format!(
            "reject_join:{group_openid}:{member_openid}:{}:{}:{block}",
            join_request_id.unwrap_or(""),
            reason.unwrap_or("")
        ));
        Ok(())
    }

    async fn list_join_requests(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupJoinRequestPage, AdapterError> {
        self.calls.lock().expect("群管记录锁").push(format!(
            "list_join:{group_openid}:{}:{limit}",
            cursor.unwrap_or("")
        ));
        Ok(GroupJoinRequestPage {
            requests: vec![GroupJoinRequest {
                request_id: "JOIN-REQUEST-1".into(),
                user: "APPLICANT-1".into(),
                username: "申请人一".into(),
                apply_at: "2026-12-04T10:00:00+08:00".into(),
                apply_source: "self_apply".into(),
                invited_by: None,
                bot: false,
                verify_method: Some("admin_review_qa".into()),
                verify_message: None,
                risk_tips: None,
                review_qa: Vec::new(),
            }],
            next_cursor: "CURSOR-2".into(),
        })
    }

    async fn list_group_blacklist(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupBlacklistPage, AdapterError> {
        self.calls.lock().expect("群管记录锁").push(format!(
            "list_blacklist:{group_openid}:{}:{limit}",
            cursor.unwrap_or("")
        ));
        Ok(GroupBlacklistPage {
            users: vec![GroupBlacklistUser {
                user: "BLOCKED-1".into(),
                username: "被拉黑成员".into(),
                union_id: Some("UNION-1".into()),
                banned_at: "2026-12-04T11:00:00+08:00".into(),
                bot: false,
            }],
            next_cursor: "CURSOR-2".into(),
        })
    }

    async fn list_group_members(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupMemberPage, AdapterError> {
        self.calls.lock().expect("群管记录锁").push(format!(
            "list_members:{group_openid}:{}:{limit}",
            cursor.unwrap_or("")
        ));
        Ok(GroupMemberPage {
            members: vec![
                GroupMember {
                    user: "MEMBER-1".into(),
                    username: "群主".into(),
                    role: GroupMemberRole::Owner,
                    bot: Some(false),
                    union_id: Some("UNION-1".into()),
                    title: None,
                },
                GroupMember {
                    user: "MEMBER-2".into(),
                    username: "成员二".into(),
                    role: GroupMemberRole::Member,
                    bot: None,
                    union_id: None,
                    title: None,
                },
            ],
            next_cursor: "MEMBERS-CURSOR-2".into(),
        })
    }

    async fn add_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        self.calls
            .lock()
            .expect("群管记录锁")
            .push(format!("add_blacklist:{group_openid}:{member_openid}"));
        Ok(())
    }

    async fn remove_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        self.calls
            .lock()
            .expect("群管记录锁")
            .push(format!("remove_blacklist:{group_openid}:{member_openid}"));
        Ok(())
    }

    async fn join_approval_strategy(
        &self,
        command: &JoinApprovalStrategyCommand,
    ) -> Result<JoinApprovalStrategyOutcome, AdapterError> {
        let mut calls = self.calls.lock().expect("群管记录锁");
        match command {
            JoinApprovalStrategyCommand::List { cursor, limit } => {
                calls.push(format!(
                    "list_strategy:{}:{limit}",
                    cursor.as_deref().unwrap_or("")
                ));
                Ok(JoinApprovalStrategyOutcome::Page(
                    JoinApprovalStrategyPage {
                        strategies: vec![JoinApprovalStrategy {
                            strategy_id: "STRATEGY-1".into(),
                            group_openids: vec!["GROUP-OPENID".into()],
                            group_ids: Vec::new(),
                            whitelist_user_count: 3,
                            is_enable: true,
                            expire_at: "2027-12-04T00:00:00+08:00".into(),
                            created_at: "2026-12-04T00:00:00+08:00".into(),
                            updated_at: "2026-12-04T00:00:00+08:00".into(),
                            remark: "自动通过".into(),
                        }],
                        next_cursor: "STRATEGY-CURSOR-2".into(),
                    },
                ))
            }
            JoinApprovalStrategyCommand::Create(request) => {
                calls.push(format!(
                    "create_strategy:{}:{}",
                    request.group_openids.len(),
                    request.group_ids.len()
                ));
                Ok(JoinApprovalStrategyOutcome::Created(
                    JoinApprovalStrategyCreated {
                        strategy_id: "STRATEGY-2".into(),
                        is_enable: request.is_enable,
                        expire_at: "2027-12-04T00:00:00+08:00".into(),
                    },
                ))
            }
            JoinApprovalStrategyCommand::Update(request) => {
                calls.push(format!("update_strategy:{}", request.strategy_id));
                Ok(JoinApprovalStrategyOutcome::Updated(
                    JoinApprovalStrategyUpdated {
                        is_enable: request.is_enable.unwrap_or(true),
                        expire_at: "2027-12-04T00:00:00+08:00".into(),
                    },
                ))
            }
            JoinApprovalStrategyCommand::Delete { strategy_id } => {
                calls.push(format!("delete_strategy:{strategy_id}"));
                Ok(JoinApprovalStrategyOutcome::Deleted)
            }
            JoinApprovalStrategyCommand::Execute { strategy_id } => {
                calls.push(format!("execute_strategy:{strategy_id}"));
                Ok(JoinApprovalStrategyOutcome::Executed)
            }
            JoinApprovalStrategyCommand::UpdateWhitelist(request) => {
                calls.push(format!(
                    "whitelist_strategy:{}:{}:{}",
                    request.strategy_id,
                    request.op.as_str(),
                    request.whitelist_users.len()
                ));
                Ok(JoinApprovalStrategyOutcome::Whitelist(
                    JoinApprovalWhitelistResult {
                        strategy_id: request.strategy_id.clone(),
                        whitelist_user_count: request.whitelist_users.len() as u64,
                        updated_at: "2026-12-04T00:00:00+08:00".into(),
                    },
                ))
            }
        }
    }
}

#[tokio::test]
async fn qq_group_actions_map_to_openids_and_refuse_unsupported_kinds() {
    let fake = Arc::new(FakeGroup::default());
    let adapter = QqAdapter::with_group_port(
        QqConfig::new("10001", FAKE_SECRET),
        Arc::clone(&fake) as Arc<dyn GroupAdmin>,
    )
    .expect("凭据合法就能建适配器");

    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::Mute)
                .with_user("MEMBER-OPENID")
                .with_duration_seconds(600),
        )
        .await
        .expect("mute 应该映射成功");
    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::Unmute)
                .with_user("MEMBER-OPENID"),
        )
        .await
        .expect("unmute 应该映射成功");
    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::Kick)
                .with_user("MEMBER-OPENID"),
        )
        .await
        .expect("kick 应该映射成功");
    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::Recall)
                .with_message_id("MSG-1"),
        )
        .await
        .expect("recall 应该映射成功");
    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::ApproveJoin)
                .with_user("APPLICANT-1")
                .with_request_id("JOIN-1"),
        )
        .await
        .expect("approve_join 应该映射成功");
    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::RejectJoin)
                .with_user("APPLICANT-2")
                .with_request_id("JOIN-2")
                .with_text("广告账号")
                .with_add_to_member_blacklist(true),
        )
        .await
        .expect("reject_join 应该映射成功");
    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::AddBlacklist)
                .with_user("MEMBER-3"),
        )
        .await
        .expect("add_blacklist 应该映射成功");
    adapter
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::RemoveBlacklist)
                .with_user("MEMBER-4"),
        )
        .await
        .expect("remove_blacklist 应该映射成功");

    assert_eq!(
        fake.calls.lock().expect("群管记录锁").clone(),
        vec![
            "mute:GROUP-OPENID:MEMBER-OPENID:600".to_owned(),
            "unmute:GROUP-OPENID:MEMBER-OPENID".to_owned(),
            "kick:GROUP-OPENID:MEMBER-OPENID".to_owned(),
            "recall:GROUP-OPENID:MSG-1".to_owned(),
            "approve_join:GROUP-OPENID:APPLICANT-1:JOIN-1".to_owned(),
            "reject_join:GROUP-OPENID:APPLICANT-2:JOIN-2:广告账号:true".to_owned(),
            "add_blacklist:GROUP-OPENID:MEMBER-3".to_owned(),
            "remove_blacklist:GROUP-OPENID:MEMBER-4".to_owned(),
        ]
    );

    // 入群申请列表走同一条 GroupAdmin 端口，错误与动作失败共用 `HBOT_GROUP_FAILED`。
    let page = adapter
        .list_join_requests("GROUP-OPENID", Some("CURSOR-1"), 20)
        .await
        .expect("list_join_requests 应该映射成功");
    assert_eq!(page.requests.len(), 1);
    assert_eq!(page.requests[0].request_id, "JOIN-REQUEST-1");
    assert_eq!(page.next_cursor, "CURSOR-2");
    assert_eq!(
        fake.calls.lock().expect("群管记录锁").last().cloned(),
        Some("list_join:GROUP-OPENID:CURSOR-1:20".to_owned())
    );

    // 群黑名单查询也走同一个 GroupAdmin 端口。
    let blacklist = adapter
        .list_blacklist("GROUP-OPENID", Some("CURSOR-1"), 100)
        .await
        .expect("list_blacklist 应该映射成功");
    assert_eq!(blacklist.users.len(), 1);
    assert_eq!(blacklist.users[0].user, "BLOCKED-1");
    assert_eq!(blacklist.next_cursor, "CURSOR-2");
    assert_eq!(
        fake.calls.lock().expect("群管记录锁").last().cloned(),
        Some("list_blacklist:GROUP-OPENID:CURSOR-1:100".to_owned())
    );

    // 群成员列表同样走 GroupAdmin，不另开一条宿主侧通道。
    let members = adapter
        .list_members("GROUP-OPENID", Some("0"), 20)
        .await
        .expect("list_members 应该映射成功");
    assert_eq!(members.members.len(), 2);
    assert_eq!(members.members[0].role, GroupMemberRole::Owner);
    assert_eq!(members.next_cursor, "MEMBERS-CURSOR-2");
    assert_eq!(
        fake.calls.lock().expect("群管记录锁").last().cloned(),
        Some("list_members:GROUP-OPENID:0:20".to_owned())
    );

    // QQ 没有这些动作对应的官方接口：必须是 Unsupported，不是 Failed/成功。
    for kind in [
        GroupActionKind::SetCard,
        GroupActionKind::SetAdmin,
        GroupActionKind::SetWholeBan,
        GroupActionKind::SetTitle,
    ] {
        let error = adapter
            .group_action(&GroupActionRequest::new("GROUP-OPENID", kind))
            .await
            .expect_err("QQ 不支持的动作必须报错");
        assert_eq!(error.code(), "HBOT_GROUP_UNSUPPORTED", "{error}");
    }

    // 未订阅（没有群管端口）时是 Unavailable，不是 Unsupported。
    let unsubscribed = QqAdapter::new(QqConfig::new("10001", FAKE_SECRET)).expect("合法凭据");
    let error = unsubscribed
        .group_action(
            &GroupActionRequest::new("GROUP-OPENID", GroupActionKind::Mute)
                .with_user("MEMBER-OPENID")
                .with_duration_seconds(60),
        )
        .await
        .expect_err("没有群管端口时必须报错");
    assert_eq!(error.code(), "HBOT_GROUP_UNAVAILABLE", "{error}");
}
