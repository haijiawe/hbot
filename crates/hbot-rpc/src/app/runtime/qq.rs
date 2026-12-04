//! QQ 官方机器人的 [`BotAdapter`] 实现（`bots.json` 的 `platform = "qq_official"`）。
//!
//! ## 为什么要有这个文件
//!
//! `hbot_adapters::platforms::qq` 里已经有一套完整的 QQ 官方机器人协议实现
//! （取 access token、连 WebSocket 网关、心跳与 resume、`GROUP_AT_MESSAGE_CREATE` /
//! `C2C_MESSAGE_CREATE` 归一化、被动回复）。但它是**具体协议客户端**，没有任何调用方：
//! 运行时的 `AdapterFactory` 只认 OneBot。这个文件是那把接线钳子 ——
//! 把 `QqClient` 接到 `hbot_bot::BotAdapter` 这个**端口**上，让 `bot_start` 对
//! `platform = "qq_official"` 的 bot 真的能收事件、跑 `bot.ts`、被动回复。
//!
//! ## 所有权：读者任务（与 `onebot.rs` 同一套解法）
//!
//! `QqClient::next_event(&mut self)` 要 `&mut`，而 `BotAdapter::subscribe(&self)` 只有
//! `&self`。解法不是 `Mutex<QqClient>`（读取循环得反复借那把锁，`subscribe` 之后就没法
//! 连续取事件），而是让**一个读者任务独占 client 的可变所有权**：
//!
//! ```text
//! subscribe(): probe_access_token ──► QqClient::start ──► tokio::spawn(reader) ──► mpsc::Sender<PlatformEvent>
//!              （一次性）                └── QqSender ──► 存进 self.reply（Clone，内部有界 channel）
//! subscribe() 返回：那个 mpsc::Receiver（一次性）
//! send():      self.reply.send_group / send_c2c
//! ```
//!
//! 事件 channel 是**有界**的（容量 [`ADAPTER_EVENT_CAPACITY`]）：满了读者的
//! `send().await` 就会卡住 → 不再 `next_event()` → 不再从网关读帧。
//! **暂停读取，不丢消息**（`docs/02-architecture.md` §4.1）。
//!
//! ## 已知边界（不要在这里假装支持）
//!
//! * **被动回复 + 主动消息**。普通消息回复仍必须带触发它的入站消息 ID（事件的 `d.id`），
//!   由 `OutboundEnvelope.reply_to` 传给 `QqSender` 的 `msg_id`；`reply_to` 为 `None`
//!   时走 `POST /v2/{groups|users}/{openid}/messages` 的主动消息（群事件欢迎、定时任务、
//!   `ctx.notify`）。主动消息需要平台授予主动推送权限，没有权限时平台错误原样返回，
//!   不伪造成功。
//! * 会话类型只有 `Group`（群）与 `Private`（单聊 c2c）。`Channel` / `Unknown` 明确报错
//!   —— QQ 官方的频道（`d.channel_id`）走的是另一套端点，适配器侧没有验证过，
//!   这里不猜。
//! * **群成员事件**（`GROUP_MEMBER_ADD` / `GROUP_MEMBER_REMOVE` /
//!   `GROUP_JOIN_REQUEST`）在适配器侧已归一化为 `member_joined` / `member_left` /
//!   `join_request`；运行时仍按 `groupEvents` 开关投递，写库、去重、会话队列与普通消息
//!   共用同一条链路。
//! * **启动前探测 token 放在 `subscribe()`**，不放在 `create()`：`create` 是
//!   `AdapterFactory` 的同步端口，既有语义是"只校验配置、不碰网络"
//!   （`tests/bot_runtime.rs::wss_is_supported_by_the_onebot_adapter` 钉了这条契约），
//!   而 `QqClient::start` 会立刻 spawn 一个去 `bots.qq.com` 取 token 的后台任务。
//!   探测失败经 `subscribe` 冒到 `bot_start` 的错误返回，效果与 OneBot 的
//!   `probe_connection` 相同：配置错在"点启动"那一下就说清楚，而不是启动成功 +
//!   后台无限重连的 warn。
//! * 日志里**不打印 `client_secret`**（`QqConfig` 的 `Debug` 已脱敏；本文件只在
//!   debug 级别打 `app_id`，它不是密钥，但仍然不刷屏）。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hbot_adapters::AdapterError;
use hbot_adapters::HeartbeatMetrics;
use hbot_adapters::qq::{
    NormalizedInbound, QqClient, QqConfig, QqMenuItem, QqSender, SendReceipt, probe_access_token,
};
use hbot_bot::supervisor::ADAPTER_EVENT_CAPACITY;
use hbot_bot::{AdapterSubscription, BotAdapter, ConversationRef, OutboundEnvelope, PlatformEvent};
use hbot_core::GroupMemberPage;
use hbot_core::bot_action::{
    GroupActionError, GroupActionKind, GroupActionRequest, GroupBlacklistPage,
    GroupJoinRequestPage, GroupQueryError,
};
use hbot_core::{
    AttachmentKind, ConversationKind, HbotError, JoinApprovalStrategyCommand,
    JoinApprovalStrategyOutcome, MessageKeyboard,
};
use hbot_store::Bot;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::app::runtime::AdapterFactory;
use crate::app::runtime::config::BotConfig;

/// QQ 官方机器人的平台标识（写进 `bots.json` 的 `platform`）。
pub const PLATFORM: &str = "qq_official";

/// 启动前探测的超时下限：10 秒。
///
/// 与 `onebot.rs` 的 [`PROBE_MIN_TIMEOUT`](super::onebot::PROBE_MIN_TIMEOUT) 同一个理由：
/// 探测的职责是"别让配错的人继续猜"，不是"快速失败"。跨地域 / 公司代理下取 token
/// 慢一点是正常的，用 1 秒那种激进超时会把本来能用的 bot 判成配置错误。
pub const PROBE_MIN_TIMEOUT: Duration = Duration::from_secs(10);

/// 出站端口：把被动回复与主动消息收窄成四条具体调用。
///
/// 为什么要有这一层（而不是直接 `QqSender`）：`QqSender::new` 是 `pub(crate)`，
/// 外部拿不到一个能注入的实例，`send_group_passive` 又必然发 HTTPS。若 `QqAdapter`
/// 直接持 `QqSender`，**"reply_to 传没传下去"就只能在真网络上验**。
/// 抽象出这个 trait 后，集成测试可以实现一个记录参数、永远返回成功的假端口
/// （`tests/qq_runtime.rs`），生产路径仍然只调 `QqSender` 的对应方法。
///
/// 刻意**不**把 `QqSender` 改成 trait 塞进 `hbot-adapters`：那是适配器库的公开 API，
/// 测试缝属于运行时（谁需要可测谁付抽象成本）。
#[async_trait]
pub trait PassiveReply: Send + Sync + 'static {
    /// 群里被动回复：`group_openid` + 入站消息 ID（`d.id`）。
    async fn send_group(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError>;

    /// 单聊被动回复：`user_openid` + 入站消息 ID（`d.id`）。
    async fn send_c2c(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError>;

    /// 频道被动回复：`channel_id` + 入站消息 ID（`d.id`）。默认实现明确拒绝，
    /// 避免测试端口把频道回复静默当成群消息。
    async fn send_channel(
        &self,
        channel_id: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let _ = (channel_id, msg_id, content);
        Err(AdapterError::unsupported(
            "this qq reply port does not implement channel messages",
        ))
    }

    /// 频道主动消息。默认实现同 [`Self::send_channel`]。
    async fn send_channel_active(
        &self,
        channel_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let _ = (channel_id, content);
        Err(AdapterError::unsupported(
            "this qq reply port does not implement active channel messages",
        ))
    }

    /// 频道图片（multipart `file_image`）。默认实现明确拒绝，避免假端口把图片
    /// 静默降级成文本。
    async fn send_channel_attachment(
        &self,
        channel_id: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: AttachmentKind,
        path: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let _ = (channel_id, msg_id, content, kind, path);
        Err(AdapterError::unsupported(
            "this qq reply port does not implement channel image messages",
        ))
    }

    /// 群聊富媒体（图片/音频/文件）。默认实现明确拒绝，不把附件静默丢掉。
    async fn send_group_attachment(
        &self,
        group_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: AttachmentKind,
        path: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let _ = (group_openid, msg_id, content, kind, path);
        Err(AdapterError::unsupported(
            "this qq reply port does not implement group media messages",
        ))
    }

    /// 单聊富媒体。默认实现同 [`Self::send_group_attachment`]。
    async fn send_c2c_attachment(
        &self,
        user_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: AttachmentKind,
        path: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let _ = (user_openid, msg_id, content, kind, path);
        Err(AdapterError::unsupported(
            "this qq reply port does not implement c2c media messages",
        ))
    }

    /// 群被动回复 + 内嵌键盘。默认实现只在没有键盘时放行：
    /// 测试里的假端口不需要懂键盘，但也不能静默把按钮吞掉。
    async fn send_group_keyboard(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        if keyboard.is_some() {
            return Err(AdapterError::unsupported(
                "this qq reply port does not implement inline keyboards",
            ));
        }
        self.send_group(group_openid, msg_id, content).await
    }

    /// 单聊被动回复 + 内嵌键盘。默认实现同 [`Self::send_group_keyboard`]。
    async fn send_c2c_keyboard(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        if keyboard.is_some() {
            return Err(AdapterError::unsupported(
                "this qq reply port does not implement inline keyboards",
            ));
        }
        self.send_c2c(user_openid, msg_id, content).await
    }

    /// 群主动消息（群事件欢迎、定时任务、`ctx.notify`）。默认实现明确拒绝：
    /// 假的测试端口不该因为没实现主动消息就把一条消息静默当成成功。
    async fn send_group_active(
        &self,
        group_openid: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        let _ = (group_openid, content, keyboard);
        Err(AdapterError::unsupported(
            "this qq outbound port does not implement active group messages",
        ))
    }

    /// 单聊主动消息。默认实现同 [`Self::send_group_active`]。
    async fn send_c2c_active(
        &self,
        user_openid: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        let _ = (user_openid, content, keyboard);
        Err(AdapterError::unsupported(
            "this qq outbound port does not implement active c2c messages",
        ))
    }
}

#[async_trait]
impl PassiveReply for QqSender {
    async fn send_group(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_group_passive(group_openid, msg_id, content).await
    }

    async fn send_c2c(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_c2c_passive(user_openid, msg_id, content).await
    }

    async fn send_channel(
        &self,
        channel_id: &str,
        msg_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_channel_passive(channel_id, msg_id, content).await
    }

    async fn send_channel_active(
        &self,
        channel_id: &str,
        content: &str,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_channel_active(channel_id, content).await
    }

    async fn send_channel_attachment(
        &self,
        channel_id: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: AttachmentKind,
        path: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let attachment = hbot_core::AttachmentRef::new(kind, path);
        self.send_channel_attachment(channel_id, msg_id, content, &attachment)
            .await
    }

    async fn send_group_attachment(
        &self,
        group_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: AttachmentKind,
        path: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let attachment = hbot_core::AttachmentRef::new(kind, path);
        self.send_group_attachment(group_openid, msg_id, content, &attachment)
            .await
    }

    async fn send_c2c_attachment(
        &self,
        user_openid: &str,
        msg_id: Option<&str>,
        content: &str,
        kind: AttachmentKind,
        path: &str,
    ) -> Result<SendReceipt, AdapterError> {
        let attachment = hbot_core::AttachmentRef::new(kind, path);
        self.send_c2c_attachment(user_openid, msg_id, content, &attachment)
            .await
    }

    async fn send_group_keyboard(
        &self,
        group_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_group_passive_with_keyboard(group_openid, msg_id, content, keyboard)
            .await
    }

    async fn send_c2c_keyboard(
        &self,
        user_openid: &str,
        msg_id: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_c2c_passive_with_keyboard(user_openid, msg_id, content, keyboard)
            .await
    }

    async fn send_group_active(
        &self,
        group_openid: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_group_active_with_keyboard(group_openid, content, keyboard)
            .await
    }

    async fn send_c2c_active(
        &self,
        user_openid: &str,
        content: &str,
        keyboard: Option<&MessageKeyboard>,
    ) -> Result<SendReceipt, AdapterError> {
        self.send_c2c_active_with_keyboard(user_openid, content, keyboard)
            .await
    }
}

/// QQ 官方群管端口：把「契约动作」收窄成六个平台调用。
///
/// 和 [`PassiveReply`] 一样，这层存在的意义是让 `QqAdapter::group_action` 的参数映射
/// 能在不连真网络的情况下被测；生产实现就是 [`QqSender`] 的六个方法。
#[async_trait]
pub trait GroupAdmin: Send + Sync + 'static {
    /// 禁言一个成员；`seconds` 由契约层保证在 1..=30 天。
    async fn mute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
        seconds: u32,
    ) -> Result<(), AdapterError>;

    /// 解除一个成员的禁言。
    async fn unmute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError>;

    /// 把一个成员移出群。
    async fn remove_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError>;

    /// 撤回一条群消息。
    async fn recall_group_message(
        &self,
        group_openid: &str,
        message_id: &str,
    ) -> Result<(), AdapterError>;

    /// 通过一条入群申请；`join_request_id` 是平台可选申请 ID。
    async fn approve_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
    ) -> Result<(), AdapterError>;

    /// 拒绝一条入群申请；`reason` 为空时不带 `reject_reason`，`block=true` 时同时拉黑。
    async fn reject_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
        reason: Option<&str>,
        block: bool,
    ) -> Result<(), AdapterError>;

    /// 拉取一页入群申请。
    async fn list_join_requests(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupJoinRequestPage, AdapterError>;

    /// 拉取一页群黑名单。
    async fn list_group_blacklist(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupBlacklistPage, AdapterError>;

    /// 拉取一页群成员。
    async fn list_group_members(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupMemberPage, AdapterError>;

    /// 机器人级入群自动审批策略命令。
    async fn join_approval_strategy(
        &self,
        command: &JoinApprovalStrategyCommand,
    ) -> Result<JoinApprovalStrategyOutcome, AdapterError>;

    /// 把一个成员加入群黑名单。
    async fn add_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError>;

    /// 把一个成员移出群黑名单。
    async fn remove_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError>;
}

#[async_trait]
impl GroupAdmin for QqSender {
    async fn mute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
        seconds: u32,
    ) -> Result<(), AdapterError> {
        QqSender::mute_group_member(self, group_openid, member_openid, seconds).await
    }

    async fn unmute_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        QqSender::unmute_group_member(self, group_openid, member_openid).await
    }

    async fn remove_group_member(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        QqSender::remove_group_member(self, group_openid, member_openid).await
    }

    async fn recall_group_message(
        &self,
        group_openid: &str,
        message_id: &str,
    ) -> Result<(), AdapterError> {
        QqSender::recall_group_message(self, group_openid, message_id).await
    }

    async fn approve_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
    ) -> Result<(), AdapterError> {
        QqSender::approve_join_request(self, group_openid, member_openid, join_request_id).await
    }

    async fn reject_join_request(
        &self,
        group_openid: &str,
        member_openid: &str,
        join_request_id: Option<&str>,
        reason: Option<&str>,
        block: bool,
    ) -> Result<(), AdapterError> {
        QqSender::reject_join_request(
            self,
            group_openid,
            member_openid,
            join_request_id,
            reason,
            block,
        )
        .await
    }

    async fn list_join_requests(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupJoinRequestPage, AdapterError> {
        QqSender::list_join_requests(self, group_openid, cursor, limit).await
    }

    async fn list_group_blacklist(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupBlacklistPage, AdapterError> {
        QqSender::list_group_blacklist(self, group_openid, cursor, limit).await
    }

    async fn list_group_members(
        &self,
        group_openid: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupMemberPage, AdapterError> {
        QqSender::list_group_members(self, group_openid, cursor, limit).await
    }

    async fn join_approval_strategy(
        &self,
        command: &JoinApprovalStrategyCommand,
    ) -> Result<JoinApprovalStrategyOutcome, AdapterError> {
        QqSender::join_approval_strategy(self, command).await
    }

    async fn add_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        QqSender::add_group_blacklist(self, group_openid, member_openid).await
    }

    async fn remove_group_blacklist(
        &self,
        group_openid: &str,
        member_openid: &str,
    ) -> Result<(), AdapterError> {
        QqSender::remove_group_blacklist(self, group_openid, member_openid).await
    }
}

/// 一个 bot 的 QQ 官方适配器：一个读者任务 + 一个出站端口。
pub struct QqAdapter {
    /// 凭据与端点（`Debug` 已脱敏 `client_secret`）。只在这里活一次，日志不外带。
    config: QqConfig,
    /// 出站端口：`subscribe()` 成功时由 `QqClient::sender()` 填入；测试可预置假端口。
    reply: Mutex<Option<Arc<dyn PassiveReply>>>,
    /// 群管端口：与 `reply` 同一次 `subscribe()` 填入；测试可预置假端口。
    group: Mutex<Option<Arc<dyn GroupAdmin>>>,
    /// 读者任务句柄；`Drop` 时 abort（client 在任务里，随之取消）。
    reader: Mutex<Option<JoinHandle<()>>>,
    /// 事件流是一次性交付口：第二次 `subscribe` 必须报错，不能返回一个永远收不到事件的
    /// channel（那会让 supervisor 看起来 Running 却一条消息都收不到）。
    subscribed: AtomicBool,
    /// 最近一次入站 / 成功出站的时刻；常驻读者任务与 `send` 共用。
    last_activity: Arc<Mutex<Option<Instant>>>,
    /// 最近一次启动 token 探测耗时（毫秒）；不是网关心跳 RTT。
    connect_latency: Mutex<Option<Duration>>,
    /// 客户端 `op:1`→`op:11` ACK 的最近往返槽位；`subscribe` 前为 `None`。
    heartbeat: Mutex<Option<Arc<HeartbeatMetrics>>>,
    /// 启动时要同步到 QQ 的全局指令菜单（仅单聊可见）；空 = 不同步。
    menu_items: Vec<QqMenuItem>,
}

impl QqAdapter {
    /// 只校验凭据、**不碰网络**（不取 token、不连网关）。
    ///
    /// 这与 `OneBotAdapter::from_bot_config` 的 `create` 语义一致：`AdapterFactory::create`
    /// 是同步端口，跑不了 `await`，也不该在"还没点启动"的时候就去连平台。
    ///
    /// # Errors
    ///
    /// `appId` / `clientSecret` 为空、容量为 0、端点是非法 scheme —— 来自
    /// `QqConfig::validate`，经 `From<AdapterError> for HbotError` 映射成 -32002。
    pub fn new(config: QqConfig) -> Result<Self, HbotError> {
        config.validate().map_err(HbotError::from)?;
        Ok(Self {
            config,
            reply: Mutex::new(None),
            group: Mutex::new(None),
            reader: Mutex::new(None),
            subscribed: AtomicBool::new(false),
            last_activity: Arc::new(Mutex::new(None)),
            connect_latency: Mutex::new(None),
            heartbeat: Mutex::new(None),
            menu_items: Vec::new(),
        })
    }

    /// 装配启动时要同步的全局指令菜单（仅单聊）。
    #[must_use]
    pub fn with_menu_items(mut self, menu_items: Vec<QqMenuItem>) -> Self {
        self.menu_items = menu_items;
        self
    }

    /// 从项目配置（`bots.json`）建一个 QQ 官方适配器（生产路径）。
    ///
    /// # Errors
    ///
    /// 缺 `appId` / `clientSecret`，或 [`QqAdapter::new`] 的校验失败 —— 都是 -32002，
    /// 消息里点名缺哪个字段。
    pub fn from_bot_config(config: &BotConfig) -> Result<Self, HbotError> {
        Self::new(qq_config(config)?)
    }

    /// 预置一个出站端口（**测试缝**，生产路径由 `subscribe()` 自己填）。
    ///
    /// 有了它，"`reply_to` 有没有作为 `msg_id` 传下去"与"`reply_to` 为 `None` 时是不是
    /// 走主动消息"都能在**不连真网络**的前提下验（`tests/qq_runtime.rs`）。
    #[doc(hidden)]
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_reply_port(
        config: QqConfig,
        reply: Arc<dyn PassiveReply>,
    ) -> Result<Self, HbotError> {
        let adapter = Self::new(config)?;
        *lock(&adapter.reply) = Some(reply);
        Ok(adapter)
    }

    /// 预置一个群管端口（**测试缝**，生产路径由 `subscribe()` 自己填）。
    #[doc(hidden)]
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_group_port(
        config: QqConfig,
        group: Arc<dyn GroupAdmin>,
    ) -> Result<Self, HbotError> {
        let adapter = Self::new(config)?;
        *lock(&adapter.group) = Some(group);
        Ok(adapter)
    }

    /// 这个适配器用的 AppID（诊断用；不是密钥，但仍然只在 debug 级别打）。
    pub fn app_id(&self) -> &str {
        self.config.app_id()
    }
}

impl std::fmt::Debug for QqAdapter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("QqAdapter")
            .field("app_id", &self.config.app_id())
            .field("subscribed", &self.subscribed.load(Ordering::SeqCst))
            .field("has_reply_port", &lock(&self.reply).is_some())
            .field("has_group_port", &lock(&self.group).is_some())
            .finish_non_exhaustive()
    }
}

impl Drop for QqAdapter {
    fn drop(&mut self) {
        // abort 之后 client 在任务里被丢弃，`QqClient::drop` 会发 cancel 并 abort 监督任务。
        if let Some(reader) = lock(&self.reader).take() {
            reader.abort();
        }
    }
}

#[async_trait]
impl BotAdapter for QqAdapter {
    fn id(&self) -> &'static str {
        PLATFORM
    }

    fn health(&self) -> hbot_bot::AdapterHealth {
        // 有出站端口 = `subscribe()` 已取到 token 并填好发送路径；网关连接由
        // `QqClient` 自己监督重连，这里只报“发送路径是否就绪”。QQ 没有可读的
        // WS 连接数（客户端内部私有），所以 `connections` 保持 `None`，不用 1
        // 冒充“一条长连接”。
        let endpoint = hbot_bot::sanitize_endpoint(self.config.api_base());
        let heartbeat_rtt = lock(&self.heartbeat)
            .as_ref()
            .and_then(|metrics| metrics.last_rtt_ms());
        if lock(&self.reply).is_some() {
            hbot_bot::AdapterHealth::connected("出站端口就绪，网关由客户端监督重连")
                .with_endpoint(endpoint)
                .with_last_activity(*lock(&self.last_activity))
                .with_connect_latency(*lock(&self.connect_latency))
                .with_heartbeat_rtt_ms(heartbeat_rtt)
        } else {
            hbot_bot::AdapterHealth::disconnected("尚未订阅，未取得网关 token")
                .with_endpoint(endpoint)
                .with_last_activity(*lock(&self.last_activity))
                .with_connect_latency(*lock(&self.connect_latency))
                .with_heartbeat_rtt_ms(heartbeat_rtt)
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        // 一次性：第二次订阅必须是**错误**，不能静默交出空流。
        if self.subscribed.swap(true, Ordering::SeqCst) {
            return Err(HbotError::conflict(
                "qq 官方适配器只能订阅一次：事件读者任务已经把流交给了上一个订阅者",
            ));
        }

        // 启动前探测：`bot_start` 走到这里时配置与数据库行都已就位，但**还没**开始消费
        // 事件。此刻探一次 access token，成功就继续；失败当场报错，让 `bot_start` 带着
        // 一句人话失败（而不是"启动成功 + 后台无限重连的 warn"）。
        let probe_started = Instant::now();
        probe_startup(&self.config).await?;
        *lock(&self.connect_latency) = Some(probe_started.elapsed());

        // 探测过了才连：配置错时不要留下半个后台监督任务。
        let mut client = QqClient::start(self.config.clone()).map_err(|error| {
            tracing::error!(
                app_id = self.config.app_id(),
                error = %error,
                "qq 官方网关客户端启动失败：bot_start 将被拒绝"
            );
            HbotError::from(error)
        })?;
        // 出站端口在 client 被移交给读者任务之前取出来（`QqSender` 是 Clone + 内部有界
        // channel，不借用 client）。心跳槽位同样在移交前 clone。
        let sender = client.sender();
        // 全局指令菜单是**尽力而为**：它只影响单聊的输入框上方快捷入口，
        // 同步失败（权限/限额/旧版客户端）不应该让 bot 启动失败。失败只记 warn，
        // 用户仍可用 `/帮助` 的消息内按钮。
        if !self.menu_items.is_empty() {
            match sender.set_menu(&self.menu_items).await {
                Ok(()) => tracing::info!(
                    app_id = self.config.app_id(),
                    items = self.menu_items.len(),
                    "qq 全局指令菜单已同步（仅单聊可见）"
                ),
                Err(error) => tracing::warn!(
                    app_id = self.config.app_id(),
                    error = %error,
                    "qq 全局指令菜单同步失败；消息内按钮仍然可用"
                ),
            }
        }
        *lock(&self.reply) = Some(Arc::new(sender.clone()));
        *lock(&self.group) = Some(Arc::new(sender));
        *lock(&self.heartbeat) = Some(client.heartbeat_metrics());

        let (tx, rx) = mpsc::channel::<PlatformEvent>(ADAPTER_EVENT_CAPACITY);
        let last_activity = Arc::clone(&self.last_activity);
        let reader = tokio::spawn(async move {
            read_events(&mut client, &tx, &last_activity).await;
            // 事件流结束（网关关闭 / 订阅者消失）：显式收尾。
            client.stop().await;
        });
        *lock(&self.reader) = Some(reader);

        tracing::info!(
            app_id = self.config.app_id(),
            "qq 官方适配器已订阅（单一读任务 + 有界事件通道）"
        );
        Ok(AdapterSubscription::new(rx))
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        let reply = lock(&self.reply).clone().ok_or_else(|| {
            // 还没订阅就来发：这是**运行顺序错了**，不是用户配置问题。
            HbotError::internal(format!(
                "qq 官方适配器还没有订阅（QqClient 在 subscribe 里才启动）：bot {} 的这条出站无法发送",
                envelope.bot_id
            ))
        })?;

        // `send` 只回 `()`：回执里的 message_id / msg_seq 属于适配器层，进程里没有
        // 第二个消费者（outbox 记录的是我们自己的 OutboundId）。
        let sent = dispatch_outbound(reply.as_ref(), &envelope).await;
        match sent {
            Ok(_receipt) => {
                *lock(&self.last_activity) = Some(Instant::now());
                Ok(())
            }
            Err(error) => {
                tracing::warn!(
                    outbound = %envelope.id,
                    conversation = %envelope.conversation_id,
                    kind = crate::app::runtime::conversation_kind_str(envelope.conversation.kind),
                    error = %error,
                    "qq 官方适配器发送失败"
                );
                Err(error)
            }
        }
    }

    async fn group_action(&self, request: &GroupActionRequest) -> Result<(), GroupActionError> {
        let group = lock(&self.group)
            .clone()
            .ok_or_else(|| GroupActionError::Unavailable {
                reason: "qq 官方适配器尚未订阅，群管出口没有绑定".to_owned(),
            })?;
        match request.action {
            GroupActionKind::Mute => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "mute 需要 user（群成员 openid）".to_owned(),
                    })?;
                let seconds =
                    request
                        .duration_seconds
                        .ok_or_else(|| GroupActionError::Invalid {
                            message: "mute 需要 duration_seconds".to_owned(),
                        })?;
                group
                    .mute_group_member(&request.conversation, user, seconds)
                    .await
                    .map_err(group_failed)
            }
            GroupActionKind::Unmute => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "unmute 需要 user（群成员 openid）".to_owned(),
                    })?;
                group
                    .unmute_group_member(&request.conversation, user)
                    .await
                    .map_err(group_failed)
            }
            GroupActionKind::Kick => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "kick 需要 user（群成员 openid）".to_owned(),
                    })?;
                group
                    .remove_group_member(&request.conversation, user)
                    .await
                    .map_err(group_failed)
            }
            GroupActionKind::Recall => {
                let message_id =
                    request
                        .message_id
                        .as_deref()
                        .ok_or_else(|| GroupActionError::Invalid {
                            message: "recall 需要 message_id（平台消息 ID）".to_owned(),
                        })?;
                group
                    .recall_group_message(&request.conversation, message_id)
                    .await
                    .map_err(group_failed)
            }
            GroupActionKind::SetCard => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "QQ 官方群接口没有修改群名片的能力".to_owned(),
            }),
            GroupActionKind::SetAdmin => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "QQ 官方群接口没有设置管理员的能力".to_owned(),
            }),
            GroupActionKind::SetWholeBan => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "QQ 的 restrict_chat_setting 只支持成员级禁言，没有全员禁言开关".to_owned(),
            }),
            GroupActionKind::SetTitle => Err(GroupActionError::Unsupported {
                action: request.action,
                reason: "QQ 官方群接口没有群头衔能力".to_owned(),
            }),
            GroupActionKind::ApproveJoin => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "approve_join 需要 user（申请人 openid）".to_owned(),
                    })?;
                group
                    .approve_join_request(
                        &request.conversation,
                        user,
                        request.request_id.as_deref(),
                    )
                    .await
                    .map_err(group_failed)
            }
            GroupActionKind::RejectJoin => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: "reject_join 需要 user（申请人 openid）".to_owned(),
                    })?;
                group
                    .reject_join_request(
                        &request.conversation,
                        user,
                        request.request_id.as_deref(),
                        request.text.as_deref(),
                        request.add_to_member_blacklist.unwrap_or(false),
                    )
                    .await
                    .map_err(group_failed)
            }
            GroupActionKind::AddBlacklist | GroupActionKind::RemoveBlacklist => {
                let user = request
                    .user
                    .as_deref()
                    .ok_or_else(|| GroupActionError::Invalid {
                        message: format!("{} 需要 user（成员 openid）", request.action),
                    })?;
                let result = if request.action == GroupActionKind::AddBlacklist {
                    group.add_group_blacklist(&request.conversation, user).await
                } else {
                    group
                        .remove_group_blacklist(&request.conversation, user)
                        .await
                };
                result.map_err(group_failed)
            }
        }
    }

    async fn list_join_requests(
        &self,
        conversation: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupJoinRequestPage, GroupQueryError> {
        let group = lock(&self.group)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "qq 官方适配器尚未订阅，入群申请查询没有绑定".to_owned(),
            })?;
        group
            .list_join_requests(conversation, cursor, limit)
            .await
            .map_err(query_failed)
    }

    async fn list_blacklist(
        &self,
        conversation: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupBlacklistPage, GroupQueryError> {
        let group = lock(&self.group)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "qq 官方适配器尚未订阅，群黑名单查询没有绑定".to_owned(),
            })?;
        group
            .list_group_blacklist(conversation, cursor, limit)
            .await
            .map_err(query_failed)
    }

    async fn list_members(
        &self,
        conversation: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<GroupMemberPage, GroupQueryError> {
        let group = lock(&self.group)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "qq 官方适配器尚未订阅，群成员查询没有绑定".to_owned(),
            })?;
        group
            .list_group_members(conversation, cursor, limit)
            .await
            .map_err(query_failed)
    }

    async fn join_approval_strategy(
        &self,
        command: &JoinApprovalStrategyCommand,
    ) -> Result<JoinApprovalStrategyOutcome, GroupQueryError> {
        let group = lock(&self.group)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "qq 官方适配器尚未订阅，入群自动审批策略没有绑定".to_owned(),
            })?;
        group
            .join_approval_strategy(command)
            .await
            .map_err(query_failed)
    }
}

/// 把项目里最常用的功能包命令变成 QQ 全局菜单项。
///
/// 只取**声明过**的命令：菜单里出现一个项目里不存在的命令，用户点了只会得到沉默，
/// 比没有菜单更糟。顺序是固定的优先级列表，不按目录名排 —— 目录名排序会把
/// `ahsai`、`aiimage` 排到最前，`帮助` 反而掉出 10 项之外。
fn menu_items_from_project(root: &std::path::Path) -> Vec<QqMenuItem> {
    // 与 `/帮助` 的消息内按钮共用同一套标签和顺序：单聊底部的全局菜单与消息里的
    // 按钮必须是同一组命令，否则用户会看到两套名字，还得猜哪个对应哪个。
    // 第三个字段是点击后填入输入框的完整文本（`画图` 留一个尾空格等参数）。
    const PRIORITY: &[(&str, &str, &str)] = &[
        ("帮助", "帮助", "/帮助"),
        ("功能", "功能", "/功能"),
        ("签到", "签到", "/签到"),
        ("钱包", "钱包", "/钱包"),
        ("今日签", "今日签", "/今日签"),
        ("画图", "画图", "/画图 "),
        ("小说", "小说", "/小说"),
        ("猜单词", "猜单词", "/猜单词"),
        ("炉石", "炉石", "/炉石"),
        ("一言", "一言", "/一言"),
    ];
    let registry = match hbot_code::FeatureRegistry::load(root) {
        Ok(registry) => registry,
        Err(error) => {
            tracing::warn!(
                root = %root.display(),
                error = %error,
                "读取功能包清单失败：QQ 全局菜单留空；消息内按钮不受影响"
            );
            return Vec::new();
        }
    };
    let mut items = Vec::new();
    let mut used_names = std::collections::HashSet::new();
    for (label, declared, command) in PRIORITY {
        let Some(_feature) = registry
            .features()
            .iter()
            .find(|feature| feature.commands.iter().any(|item| item == declared))
        else {
            continue;
        };
        if !used_names.insert((*label).to_owned()) {
            continue;
        }
        items.push(QqMenuItem {
            name: (*label).to_owned(),
            command: (*command).to_owned(),
        });
    }
    items
}

/// 通过 `bots.json` 里的 `appId` / `clientSecret` 造真 QQ 官方适配器（生产路径）。
#[derive(Debug, Default, Clone, Copy)]
pub struct QqAdapterFactory;

impl QqAdapterFactory {
    /// 生产装配：从项目根读 `src/features/*/feature.json`，把最常用的命令同步成
    /// QQ 的全局指令菜单。读不到功能包不是错误（项目可以纯手写路由），菜单为空。
    pub fn create_with_project(
        &self,
        bot: &Bot,
        config: &BotConfig,
        project_root: &std::path::Path,
    ) -> Result<Arc<dyn BotAdapter>, HbotError> {
        if bot.platform != PLATFORM {
            return Err(HbotError::invalid(format!(
                "bot {} 的平台是 `{}`，不是 `{PLATFORM}`：不能用 QQ 官方适配器启动",
                bot.id, bot.platform
            )));
        }
        let menu_items = menu_items_from_project(project_root);
        let adapter = QqAdapter::from_bot_config(config)?.with_menu_items(menu_items);
        tracing::info!(
            bot = %bot.id,
            menu_items = adapter.menu_items.len(),
            "qq 官方适配器已就绪（凭据已校验；事件读者任务在 subscribe 时启动）"
        );
        tracing::debug!(bot = %bot.id, app_id = adapter.app_id(), "qq 官方适配器配置");
        Ok(Arc::new(adapter))
    }
}

impl AdapterFactory for QqAdapterFactory {
    fn create(&self, bot: &Bot, config: &BotConfig) -> Result<Arc<dyn BotAdapter>, HbotError> {
        if bot.platform != PLATFORM {
            return Err(HbotError::invalid(format!(
                "bot {} 的平台是 `{}`，不是 `{PLATFORM}`：不能用 QQ 官方适配器启动",
                bot.id, bot.platform
            )));
        }
        let adapter = QqAdapter::from_bot_config(config)?;
        // app_id 不是密钥，但没必要每行日志都带：info 只说结果，debug 才带标识。
        tracing::info!(
            bot = %bot.id,
            "qq 官方适配器已就绪（凭据已校验；事件读者任务在 subscribe 时启动）"
        );
        tracing::debug!(bot = %bot.id, app_id = adapter.app_id(), "qq 官方适配器配置");
        Ok(Arc::new(adapter))
    }
}

/// `BotConfig` → `QqConfig`：缺字段就报 -32002 并**点名缺哪个**。
///
/// 这里再做一次校验（`read_bot_config` 已经按 `platform` 校验过）：`BotConfig` 的所有
/// 字段都是 `pub`，测试与将来的 IDE 写入路径都可能绕过文件解析直接造它。
fn qq_config(config: &BotConfig) -> Result<QqConfig, HbotError> {
    let app_id = config
        .app_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            HbotError::invalid(format!(
                "platform = `{PLATFORM}` 的 bot 缺少 appId：bots.json 里该条目要写 \
                 \"appId\" 与 \"clientSecret\"（QQ 开放平台机器人后台的 AppID / AppSecret）"
            ))
        })?;
    let client_secret = config
        .client_secret
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            HbotError::invalid(format!(
                "platform = `{PLATFORM}` 的 bot 缺少 clientSecret：bots.json 里该条目要写 \
                 \"appId\" 与 \"clientSecret\"（QQ 开放平台机器人后台的 AppID / AppSecret）"
            ))
        })?;
    Ok(QqConfig::new(app_id, client_secret).with_group_member_events(qq_group_events_enabled()))
}

/// 群成员事件默认打开；平台未给机器人开通 `GROUP_MEMBER_EVENT` intent 时，
/// 设 `HBOT_QQ_GROUP_EVENTS=0` 可关掉这一位，避免网关因多声明无权限 intent 断开。
fn qq_group_events_enabled() -> bool {
    !matches!(
        std::env::var("HBOT_QQ_GROUP_EVENTS").as_deref(),
        Ok("0") | Ok("false") | Ok("off")
    )
}

/// 探测用的配置：把连接与请求超时抬到不低于 [`PROBE_MIN_TIMEOUT`]。
fn probe_config(config: &QqConfig) -> QqConfig {
    config
        .clone()
        .with_connect_timeout(config.connect_timeout().max(PROBE_MIN_TIMEOUT))
        .with_request_timeout(config.request_timeout().max(PROBE_MIN_TIMEOUT))
}

/// 启动前取一次 access token；失败时把原因翻成一句人话并记日志。
///
/// 只探 token、不连网关：token 端点覆盖"AppID/AppSecret 错"与"出不了网"这两类最常见的
/// 配置/环境错误，而且不会留下一个连上网关又要断开的连接。
async fn probe_startup(config: &QqConfig) -> Result<(), HbotError> {
    match probe_access_token(&probe_config(config)).await {
        Ok(probe) => {
            // 只打长度与有效期：token 本身一个字都不进日志。
            tracing::debug!(
                app_id = config.app_id(),
                token_len = probe.token_len,
                expires_in_ms = u64::try_from(probe.expires_in.as_millis()).unwrap_or(u64::MAX),
                "qq 官方 access token 探测通过"
            );
            Ok(())
        }
        Err(error) => {
            let reason = describe_probe_failure(&error, config);
            // 日志与错误返回用**同一句**原因：用户在控制台看到的那句话必须能在日志里搜到。
            tracing::error!(
                app_id = config.app_id(),
                error = %error,
                reason = %reason,
                "qq 官方 access token 探测失败：bot_start 将被拒绝"
            );
            Err(probe_error(&error, reason))
        }
    }
}

/// 把取 token 的原始错误翻成"用户能照做"的一句话。
///
/// 分类依据只能是错误文本：`AdapterError` 的粒度到不了"401 / 429 / DNS / 超时"这一层
/// （HTTP 状态码只在消息文本里）。所以按子串分流，**每条分支都给可执行的下一步**。
/// 消息里绝不带 `client_secret`（也不带 token：`probe_access_token` 只在成功时返回它）。
fn describe_probe_failure(error: &AdapterError, config: &QqConfig) -> String {
    let raw = error.to_string();
    let lower = raw.to_ascii_lowercase();
    let token_url = config.token_url();
    let hint = if lower.contains("app id or client secret is not accepted")
        || lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
    {
        "AppID / AppSecret 不被 QQ 开放平台接受：去 QQ 开放平台机器人后台核对 appId 与 \
         clientSecret（AppSecret 只在后台重置时显示一次，别把机器人 token 当成它）"
    } else if lower.contains("lookup address")
        || lower.contains("no such host")
        || lower.contains("failed to lookup")
        || lower.contains("dns")
    {
        "域名解析失败（DNS）：连不上 QQ 开放平台的取 token 端点 —— 检查本机 DNS / 代理"
    } else if matches!(error, AdapterError::Tls { .. })
        || lower.contains("certificate")
        || lower.contains("unknown issuer")
    {
        "TLS/证书校验失败：取 token 的 HTTPS 端点证书不受信任（公司代理做了中间人替换？\
         本项目没有跳过校验的开关）"
    } else if matches!(error, AdapterError::Timeout { .. }) || lower.contains("timed out") {
        "取 access token 超时：网络不通或被防火墙/代理拦住（bots.qq.com 需要出网 HTTPS）"
    } else if lower.contains("429")
        || lower.contains("rate limit")
        || matches!(error, AdapterError::Limit { .. })
    {
        "被 QQ 开放平台限流（HTTP 429）：等一会儿再启动，别连续重试"
    } else if matches!(error, AdapterError::Blocked { .. }) {
        "请求被安全策略拒绝（端点不是 http(s) / 指到了内网）：检查 appId 对应的端点配置"
    } else if matches!(error, AdapterError::Unsupported { .. }) {
        "当前构建没有走 HTTPS 的能力（TLS 后端缺失）：这不是配置错误"
    } else {
        "取 access token 失败"
    };
    format!("{hint}；token 端点 {token_url}；原始错误：{raw}")
}

/// 探测失败 → wire 上的错误码。
///
/// 与 `onebot.rs` 的 `probe_error` 口径一致的地方是"**必须让 bot_start 失败**"，
/// 但分类更贴 `hbot_core::errors` 的既有表格：
///
/// * `Protocol` / `Limit` —— 凭据或请求参数不对，能改的是 `bots.json` → -32002 invalid；
/// * `Blocked` / `Unsupported` —— 策略层拒绝（"这么做不允许"）→ -32005 denied；
/// * `Timeout` —— 保留 -32004（探测自己的超时）；
/// * 其余（`Transport` / `Tls`）—— 链路问题，用户改不了程序也改不了 → -32006 internal。
///
/// 为什么这里不像 OneBot 那样把"网络不通"也说成 -32002：QQ 的探测只做一次 HTTPS
/// 取 token，`Transport` 的含义就是"这台机器现在出不了网"，把它报成"参数错误"会让用户
/// 去改一个没写错的 `clientSecret`。原因文本里两种情况都写清楚了，用户不至于无路可走。
fn probe_error(error: &AdapterError, reason: String) -> HbotError {
    match error {
        AdapterError::Protocol { .. } | AdapterError::Limit { .. } => HbotError::invalid(reason),
        AdapterError::Blocked { .. } | AdapterError::Unsupported { .. } => {
            HbotError::denied(reason)
        }
        AdapterError::Timeout {
            operation,
            timeout_ms,
        } => HbotError::timeout(format!("qq access token 探测（{operation}）"), *timeout_ms),
        AdapterError::Transport { .. } | AdapterError::Tls { .. } => HbotError::internal(reason),
    }
}

/// QQ 官方消息的两个端点。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PassiveTarget {
    Group,
    C2c,
    Channel,
}

/// 选端点并调出去 —— **这就是"`reply_to` 有没有变成 `msg_id`"的测试缝**。
///
/// 单独成函数（而不是塞在 `QqAdapter::send` 里）：集成测试可以拿一个假
/// [`PassiveReply`] 直接验参数，不需要 `QqSender`（它 `pub(crate)` 且必然发 HTTPS）。
async fn dispatch_outbound(
    reply: &dyn PassiveReply,
    envelope: &OutboundEnvelope,
) -> Result<SendReceipt, HbotError> {
    let target = outbound_target(envelope)?;
    let openid = envelope.conversation.external_id.trim();
    if openid.is_empty() {
        return Err(HbotError::invalid(
            "qq 会话地址为空：没有 group_openid / user_openid / channel_id 就无法发送",
        ));
    }
    // `None` 是主动消息（群事件欢迎、定时任务、`ctx.notify`）；`Some(空白)` 是
    // 调用方给了 reply_to 但值坏了 —— 不能悄悄降级成主动消息，否则一条本该引用
    // 触发事件的消息会跑到另一个语义里。
    let reply_to = envelope.reply_to.as_deref().map(str::trim);
    if matches!(reply_to, Some("")) {
        return Err(blank_reply_to(envelope.conversation.kind));
    }

    if let Some(attachment) = &envelope.attachment {
        if envelope.keyboard.is_some() {
            return Err(HbotError::denied(
                "qq 官方适配器不支持在同一条消息里同时发附件和内嵌键盘；请拆成两条",
            ));
        }
        let sent = match target {
            PassiveTarget::Group => {
                reply
                    .send_group_attachment(
                        openid,
                        reply_to,
                        &envelope.text,
                        attachment.kind,
                        &attachment.path,
                    )
                    .await
            }
            PassiveTarget::C2c => {
                reply
                    .send_c2c_attachment(
                        openid,
                        reply_to,
                        &envelope.text,
                        attachment.kind,
                        &attachment.path,
                    )
                    .await
            }
            PassiveTarget::Channel => {
                reply
                    .send_channel_attachment(
                        openid,
                        reply_to,
                        &envelope.text,
                        attachment.kind,
                        &attachment.path,
                    )
                    .await
            }
        };
        return sent.map_err(HbotError::from);
    }

    if target == PassiveTarget::Channel && envelope.keyboard.is_some() {
        return Err(HbotError::denied(
            "qq 频道消息不支持内嵌键盘：频道接口没有 keyboard 字段",
        ));
    }

    let sent = match (target, reply_to) {
        (PassiveTarget::Group, None) => {
            reply
                .send_group_active(openid, &envelope.text, envelope.keyboard.as_ref())
                .await
        }
        (PassiveTarget::C2c, None) => {
            reply
                .send_c2c_active(openid, &envelope.text, envelope.keyboard.as_ref())
                .await
        }
        (PassiveTarget::Channel, None) => reply.send_channel_active(openid, &envelope.text).await,
        (PassiveTarget::Group, Some(msg_id)) => {
            reply
                .send_group_keyboard(openid, msg_id, &envelope.text, envelope.keyboard.as_ref())
                .await
        }
        (PassiveTarget::C2c, Some(msg_id)) => {
            reply
                .send_c2c_keyboard(openid, msg_id, &envelope.text, envelope.keyboard.as_ref())
                .await
        }
        (PassiveTarget::Channel, Some(msg_id)) => {
            reply.send_channel(openid, msg_id, &envelope.text).await
        }
    };
    sent.map_err(HbotError::from)
}

/// 适配器错误 → 群管契约错误。
///
/// 保留平台侧原因（状态码 / 平台 code），但不额外包一层“群管失败”前缀；错误码已经由
/// [`GroupActionError::Failed`] 的 `code()` 给出。
fn group_failed(error: AdapterError) -> GroupActionError {
    GroupActionError::Failed {
        message: error.to_string(),
    }
}

/// 适配器错误 → 群信息查询契约错误；同样保留平台侧原因。
fn query_failed(error: AdapterError) -> GroupQueryError {
    GroupQueryError::Failed {
        message: error.to_string(),
    }
}

/// 会话类型 → 端点；QQ 官方有群、单聊与频道三个消息端点。
fn outbound_target(envelope: &OutboundEnvelope) -> Result<PassiveTarget, HbotError> {
    match envelope.conversation.kind {
        ConversationKind::Group => Ok(PassiveTarget::Group),
        ConversationKind::Private => Ok(PassiveTarget::C2c),
        ConversationKind::Channel => Ok(PassiveTarget::Channel),
        other => Err(HbotError::denied(format!(
            "qq 官方适配器没有向 {} 会话发送的接口（QQ 官方平台支持群聊 group、单聊 c2c \
             与频道 channel）",
            crate::app::runtime::conversation_kind_str(other)
        ))),
    }
}

/// 调用方显式给了 `reply_to`、但值是空白时的错误。
///
/// 为什么是 **-32005 denied** 而不是悄悄走主动消息：
///
/// * `reply_to` 由 `sandbox_handler::passive_reply_id` 从入站 `external_id` 透传
///   （QQ 侧 `external_id == d.id`）；空白只可能是上游把 ID 弄丢了。把"弄丢 ID"的
///   消息改成主动推送，会绕过平台对触发事件的关联，也可能被平台限频/拒绝；
/// * 绝不返回 `Ok`：那会把 outbound 行标成已发送，用户永远等不到消息，日志里也没有痕迹。
fn blank_reply_to(kind: ConversationKind) -> HbotError {
    HbotError::denied(format!(
        "qq 官方机器人发往 {} 会话的回复带了一个空 reply_to（触发它的入站消息 ID，即事件的 \
         d.id）；空 ID 不能当主动消息发送，这条消息没有发出去",
        crate::app::runtime::conversation_kind_str(kind)
    ))
}

/// 唯一的事件读者：独占 `QqClient` 的可变所有权，把归一化事件转成 [`PlatformEvent`]。
///
/// 通道满了就在这里 await —— 这是**有意的背压**（§4.1：暂停读取，不丢消息）。
async fn read_events(
    client: &mut QqClient,
    tx: &mpsc::Sender<PlatformEvent>,
    last_activity: &Mutex<Option<Instant>>,
) {
    while let Some(event) = client.next_event().await {
        *lock(last_activity) = Some(Instant::now());
        let platform_event = platform_event_of(&event);
        if tx.send(platform_event).await.is_err() {
            // 订阅者消失（适配器被换掉 / supervisor 停了）：退出去收尾。
            return;
        }
    }
    tracing::info!("qq 官方事件流已结束（网关关闭）");
}

/// `NormalizedInbound` → `PlatformEvent`。
///
/// 关键字段：`external_id` 是 QQ 的 `d.id`（被动回复必须带的那条 ID），
/// `conversation.external_id` 是 `group_openid` / `user_openid`（**不是 QQ 号**）。
/// 两者都由适配器侧归一化好，这里只做搬运，不重新解释。
fn platform_event_of(event: &NormalizedInbound) -> PlatformEvent {
    let conversation = ConversationRef::new(event.conversation_external_id.clone(), event.kind);
    PlatformEvent::new(
        event.external_id.clone(),
        conversation,
        event.sender_id.clone(),
        event.payload_json(),
    )
    .with_received_at(event.received_at)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// QQ 的平台标识是写进 `bots.json` 的字符串，改名等于改用户配置格式。
    #[test]
    fn platform_id_is_stable() {
        assert_eq!(PLATFORM, "qq_official");
    }

    /// 探测的超时地板值不许被调小：调小会把"慢但能连"判成配错。
    #[test]
    fn probe_timeout_floor_is_ten_seconds() {
        assert_eq!(PROBE_MIN_TIMEOUT, Duration::from_secs(10));
    }

    /// `Debug` 的输出里绝不能出现 `client_secret`：日志、错误上下文都会用到它。
    #[test]
    fn adapter_debug_redacts_client_secret() {
        let config = QqConfig::new("10001", "SECRET-for-debug-test");
        let adapter = QqAdapter::new(config).expect("valid config");
        let printed = format!("{adapter:?}");
        assert!(!printed.contains("SECRET-for-debug-test"), "{printed}");
        assert!(printed.contains("10001"), "{printed}");
    }

    /// 缺凭据时点名缺哪个字段（这是 -32002 的验收标准之一）。
    #[test]
    fn missing_credentials_name_the_field() {
        let mut config = BotConfig::new("ws://127.0.0.1:3001");
        config.platform = Some(PLATFORM.to_owned());
        let error = QqAdapter::from_bot_config(&config).expect_err("must fail");
        assert_eq!(error.code(), -32002);
        assert!(error.to_string().contains("appId"), "{error}");

        let mut config = BotConfig::new("ws://127.0.0.1:3001");
        config.platform = Some(PLATFORM.to_owned());
        config.app_id = Some("10001".to_owned());
        let error = QqAdapter::from_bot_config(&config).expect_err("must fail");
        assert_eq!(error.code(), -32002);
        assert!(error.to_string().contains("clientSecret"), "{error}");
    }

    /// 探测失败的错误码分类（与 `probe_error` 的注释一一对应）。
    #[test]
    fn probe_errors_map_to_the_documented_codes() {
        assert_eq!(
            probe_error(&AdapterError::protocol("bad secret"), String::new()).code(),
            -32002
        );
        assert_eq!(
            probe_error(&AdapterError::blocked("blocked"), String::new()).code(),
            -32005
        );
        assert_eq!(
            probe_error(&AdapterError::transport("no route"), String::new()).code(),
            -32006
        );
        assert_eq!(
            probe_error(
                &AdapterError::timeout("qq_token", Duration::from_secs(10)),
                String::new()
            )
            .code(),
            -32004
        );
    }
}
