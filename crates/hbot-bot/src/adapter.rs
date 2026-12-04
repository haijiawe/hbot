//! 平台适配器抽象（本 crate 的**边界**）。
//!
//! `hbot-adapters` 目前还没有 `PlatformAdapter` 实现（`docs/03-directory.md`：平台协议归
//! `hbot-adapters`）。本批先在 `hbot-bot` 内定义 supervisor 需要的最小契约，好处是
//! supervisor/队列/outbox 都能被 fake 适配器完整测试；下一批接真实 OneBot 时实现的仍是
//! **这个** trait，supervisor 不需要改。
//!
//! 顺序约束（`AGENTS.md` §7.1：旧项目先连平台、后建订阅导致丢消息）：订阅必须在
//! `connect` 之前、由 supervisor 在队列就绪后建立，见 [`crate::supervisor`]。

use async_trait::async_trait;
use hbot_core::{
    AttachmentRef, BotId, ConversationId, GroupActionError, GroupActionRequest, GroupBlacklistPage,
    GroupJoinRequestPage, GroupMemberPage, GroupQueryError, HbotError, JoinApprovalStrategyCommand,
    JoinApprovalStrategyOutcome, MessageKeyboard, OutboundId,
};
use tokio::sync::mpsc;

use crate::event::{ConversationRef, PlatformEvent};

/// 交给适配器发送的一条出站消息。
///
/// 由 [`crate::outbox`] 组装：`id` 是 `outbound.id`，也是发送侧的幂等参考；`payload`
/// 是领域侧的纯文本（这一批只有文本，平台富媒体由适配器后续翻译）。
#[derive(Clone, Debug)]
pub struct OutboundEnvelope {
    /// 出站行主键。
    pub id: OutboundId,
    /// 所属 bot。
    pub bot_id: BotId,
    /// 目标会话本地 ID（日志/指标用）。
    pub conversation_id: ConversationId,
    /// 目标会话（平台外部 ID + 类型），适配器据此定位发送目标。
    pub conversation: ConversationRef,
    /// 待发送文本。
    pub text: String,
    /// 被动回复要引用的平台消息 ID（`None` = 主动消息）。
    ///
    /// 适配器按平台约定把它翻译成“引用段/回复段”：OneBot 走 `reply` 消息段
    /// （`hbot_adapters::platforms::onebot::message::build_outbound`），其它平台按各自协议。
    /// **不要在这里重新生成 ID，也不要复用无关的旧事件 ID**（`AGENTS.md` §4.1）。
    pub reply_to: Option<String>,
    /// 附件（`None` = 纯文本）。
    ///
    /// 适配器负责把它变成一个平台媒体段：路径已在入队前由宿主解析成绝对路径并核验
    /// 过（在项目根内、文件存在、大小不超限），**适配器不要重新按用户输入解析路径**。
    /// 读文件失败要返回 `Err`（交给 outbox 重试 / 死信），不要静默降级成「只发正文」。
    pub attachment: Option<AttachmentRef>,
    /// 内嵌键盘（`None` = 不带按钮）。
    ///
    /// 目前只有 QQ 官方适配器会把它翻译成平台 `keyboard`；其它平台不支持下线时
    /// **不得**静默丢弃：适配器要么实现它，要么返回明确错误（由 outbox 重试/死信）。
    pub keyboard: Option<MessageKeyboard>,
    /// 本条消息已尝试次数（含本次）；用于适配器侧日志与死信判定。
    pub attempts: u32,
}

/// 订阅句柄：适配器建立的入站事件流。
///
/// 用有界通道：适配器写不进去时必须自己施加背压（`docs/02-architecture.md` §10），
/// 不得静默丢弃。
pub struct AdapterSubscription {
    /// 归一化后的入站事件流。
    pub events: mpsc::Receiver<PlatformEvent>,
}

impl AdapterSubscription {
    /// 用已有接收端包装。
    pub fn new(events: mpsc::Receiver<PlatformEvent>) -> Self {
        Self { events }
    }

    /// 建一个 `capacity` 大小的通道，返回（发送端交给适配器，订阅句柄交给 supervisor）。
    pub fn channel(capacity: usize) -> (mpsc::Sender<PlatformEvent>, Self) {
        let (tx, rx) = mpsc::channel(capacity.max(1));
        (tx, Self { events: rx })
    }
}

/// 适配器自报的连接健康度。
///
/// `connected: None` 表示**这个适配器没有连接状态可报**（例如只写 run log 的本地
/// 试跑），不是 `false`。`detail` 是给人看的一行说明，不要放 token / cookie。
///
/// 可观测字段同样是“能报就报，不能报就 None”：没有端口概念的适配器不要编一个
/// 假端口，没有独立连接的本地试跑不要报 `connections: Some(1)`。UI 按 `None`
/// 显示“不适用”，而不是把它当成 0。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdapterHealth {
    /// `Some(true)` 已连上平台；`Some(false)` 明确断开；`None` 没有这个概念。
    pub connected: Option<bool>,
    /// 诊断说明（例如“已订阅，动作句柄就绪”）；不含凭据。
    pub detail: Option<String>,
    /// 脱敏后的平台端点（scheme + host + path，不含 userinfo / query / token）。
    pub endpoint: Option<String>,
    /// 当前活连接数。没有连接概念时为 `None`，不要用 0 冒充“不支持”。
    pub connections: Option<u32>,
    /// 距离最近一次入站或成功出站的秒数；启动后还没活动过就是 `None`。
    pub last_activity_age_sec: Option<u64>,
    /// 最近一次连接/探测耗时（毫秒）；只测到这里，不代表当前网络 RTT。
    pub connect_latency_ms: Option<u64>,
    /// 最近一次**协议心跳**往返（毫秒）；`None` 表示还没测到或不适用。
    ///
    /// OneBot = 客户端主动 WS `Ping` → 对端 `Pong`；QQ 官方 = `op:1` Heartbeat →
    /// `op:11` Heartbeat ACK。启动 probe 的 `connect_latency_ms` 不是这个值。
    pub heartbeat_rtt_ms: Option<u64>,
}

impl AdapterHealth {
    /// 没有连接状态可报。
    pub fn unknown() -> Self {
        Self::default()
    }

    /// 已连接，附一句说明。
    pub fn connected(detail: impl Into<String>) -> Self {
        Self {
            connected: Some(true),
            detail: Some(detail.into()),
            ..Self::default()
        }
    }

    /// 明确断开，附一句说明。
    pub fn disconnected(detail: impl Into<String>) -> Self {
        Self {
            connected: Some(false),
            detail: Some(detail.into()),
            ..Self::default()
        }
    }

    /// 附上脱敏端点；调用方负责先去掉 query / userinfo / token。
    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        let endpoint = endpoint.into();
        if !endpoint.trim().is_empty() {
            self.endpoint = Some(endpoint);
        }
        self
    }

    /// 附上当前连接数；`None` 表示该平台没有这个读数。
    pub fn with_connections(mut self, connections: Option<u32>) -> Self {
        self.connections = connections;
        self
    }

    /// 用“最近一次活动时刻”折算秒数；`None` 表示从未活动。
    pub fn with_last_activity(mut self, at: Option<std::time::Instant>) -> Self {
        self.last_activity_age_sec = at.map(|at| at.elapsed().as_secs());
        self
    }

    /// 最近一次连接/探测耗时。
    pub fn with_connect_latency(mut self, elapsed: Option<std::time::Duration>) -> Self {
        self.connect_latency_ms =
            elapsed.map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX));
        self
    }

    /// 最近一次协议心跳往返；`None` 表示还没测到或不适用。
    pub fn with_heartbeat_rtt_ms(mut self, rtt_ms: Option<u64>) -> Self {
        self.heartbeat_rtt_ms = rtt_ms;
        self
    }
}

/// 把 WebSocket / HTTP 端点脱敏成“可展示”的形态：丢掉 userinfo、query 与 fragment。
///
/// 为什么不能直接把配置里的 `ws_url` 交给 UI：OneBot 的 URL 可能写成
/// `ws://user:token@host:3001/?access_token=…`，渲染一次就等于把凭据写进 DOM。
/// 这里只保留 `scheme://host[:port]/path`。
pub fn sanitize_endpoint(raw: &str) -> String {
    let base = raw.split(['?', '#']).next().unwrap_or(raw).trim();
    let Some((scheme, rest)) = base.split_once("://") else {
        return base.to_owned();
    };
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (rest, String::new()),
    };
    let host = authority.rsplit('@').next().unwrap_or(authority);
    format!("{scheme}://{host}{path}")
}

/// 平台适配器：一个 bot 一个实例，订阅入站、发送出站。
#[async_trait]
pub trait BotAdapter: Send + Sync + 'static {
    /// 平台标识（`onebot11` / `webhook` / `telegram`…），用于日志与 `bots.platform` 校验。
    fn id(&self) -> &'static str;

    /// 适配器自报的连接健康度。默认“没有这个概念”，实现方按真实状态覆写。
    fn health(&self) -> AdapterHealth {
        AdapterHealth::unknown()
    }

    /// 启动时需要预先补建会话行的会话（例如已配置的群）。
    ///
    /// 这些会话在订阅之前就写入 `conversations`，保证第一波入站事件不需要临时建行
    /// （`ensure_conversation` 仍然兜底，见 [`crate::dedupe`]）。默认空。
    fn declared_conversations(&self) -> Vec<ConversationRef> {
        Vec::new()
    }

    /// 建立订阅：返回归一化事件流。
    ///
    /// 必须在 `conversations` 行就绪**之后**调用（supervisor 的启动顺序）。
    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError>;

    /// 发送一条出站消息；返回 `Err` 由 outbox 决定重试/死信。
    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError>;

    /// 执行一条群管动作（禁言、踢人、撤回……）。
    ///
    /// 默认实现返回 `UNSUPPORTED`，而不是假装成功：平台没有这个动作时，调用方
    /// 必须看到“这个适配器不支持”，不能把一次踢人静默当成已完成。支持群管的
    /// 适配器覆写它，并且仍然要自己校验一次平台侧参数（这里的 `validate_group_action`
    /// 只保证形状，平台 ID 能否解析是适配器的事）。
    async fn group_action(&self, request: &GroupActionRequest) -> Result<(), GroupActionError> {
        Err(GroupActionError::Unsupported {
            action: request.action,
            reason: format!("{} 适配器没有实现群管动作", self.id()),
        })
    }

    /// 拉取一页入群申请。
    ///
    /// 默认实现返回 `UNSUPPORTED`：平台没有列表接口时，调用方必须看到确定失败，
    /// 不能拿到一个空列表就以为“没有待审批申请”。支持的适配器覆写它。
    async fn list_join_requests(
        &self,
        _conversation: &str,
        _cursor: Option<&str>,
        _limit: u32,
    ) -> Result<GroupJoinRequestPage, GroupQueryError> {
        Err(GroupQueryError::Unsupported {
            reason: format!("{} 适配器没有实现入群申请查询", self.id()),
        })
    }

    /// 拉取一页群黑名单。
    ///
    /// 与入群申请列表同样的规则：平台没有查询接口时必须明确失败，不能返回空列表
    /// 让调用方误以为“没有黑名单成员”。
    async fn list_blacklist(
        &self,
        _conversation: &str,
        _cursor: Option<&str>,
        _limit: u32,
    ) -> Result<GroupBlacklistPage, GroupQueryError> {
        Err(GroupQueryError::Unsupported {
            reason: format!("{} 适配器没有实现群黑名单查询", self.id()),
        })
    }

    /// 拉取一页群成员。
    ///
    /// 与其它群查询同样的规则：平台没有成员列表接口时必须明确失败，不能返回空列表
    /// 让调用方误以为“这个群一个人都没有”。
    async fn list_members(
        &self,
        _conversation: &str,
        _cursor: Option<&str>,
        _limit: u32,
    ) -> Result<GroupMemberPage, GroupQueryError> {
        Err(GroupQueryError::Unsupported {
            reason: format!("{} 适配器没有实现群成员列表查询", self.id()),
        })
    }

    /// 执行一条机器人级入群自动审批策略命令。
    ///
    /// 默认 `UNSUPPORTED`：平台没有策略接口时，调用方必须看到确定失败，
    /// 不能把“策略没生效”当成“策略为空”。
    async fn join_approval_strategy(
        &self,
        _command: &JoinApprovalStrategyCommand,
    ) -> Result<JoinApprovalStrategyOutcome, GroupQueryError> {
        Err(GroupQueryError::Unsupported {
            reason: format!("{} 适配器没有实现入群自动审批策略", self.id()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_endpoint_drops_userinfo_query_and_fragment() {
        let raw = "ws://bot:secret-token@127.0.0.1:3001/?access_token=abc#frag";
        assert_eq!(sanitize_endpoint(raw), "ws://127.0.0.1:3001/");
        assert!(!sanitize_endpoint(raw).contains("secret-token"));
        assert!(!sanitize_endpoint(raw).contains("abc"));
    }

    #[test]
    fn sanitize_endpoint_keeps_plain_host_and_path() {
        assert_eq!(
            sanitize_endpoint("https://api.sgroup.qq.com/gateway"),
            "https://api.sgroup.qq.com/gateway"
        );
        assert_eq!(sanitize_endpoint("127.0.0.1:3001"), "127.0.0.1:3001");
    }

    #[test]
    fn health_builders_do_not_fake_missing_signals() {
        let unknown = AdapterHealth::unknown();
        assert_eq!(unknown.connections, None);
        assert_eq!(unknown.endpoint, None);

        let health = AdapterHealth::connected("已连接")
            .with_endpoint("ws://127.0.0.1:3001/")
            .with_connections(Some(1))
            .with_connect_latency(Some(std::time::Duration::from_millis(42)))
            .with_heartbeat_rtt_ms(Some(28));
        assert_eq!(health.connections, Some(1));
        assert_eq!(health.connect_latency_ms, Some(42));
        assert_eq!(health.heartbeat_rtt_ms, Some(28));
        assert_eq!(health.last_activity_age_sec, None);
        assert_eq!(unknown.heartbeat_rtt_ms, None, "没有读数就是 None，不是 0");
    }
}
