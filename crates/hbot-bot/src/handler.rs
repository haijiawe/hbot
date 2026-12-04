//! 入站事件处理器抽象。
//!
//! supervisor / 会话队列**不认识**具体执行者：这一批还没有接 QuickJS（见
//! `docs/04-implementation-plan.md` M1），所以这里只定义一个平台无关的
//! [`HandlerExecutor`]，由组合根注入（之后是 `hbot-code` 的 isolate 调度器，
//! 测试里是 fake）。
//!
//! 约束（`AGENTS.md` §0.6 / §4.1）：
//!
//! * 同会话严格串行由 [`crate::queue`] 保证，实现方**不需要**自己加锁；
//! * 不同会话可并发，所以实现必须是 `Send + Sync`；
//! * 幂等键是 [`MessageCtx::message_id`]（`inbound.id`），重放时不变；
//! * 返回 `Err` 视为 handler 崩溃：不标记 `processed_at`，并计入连续失败，
//!   连续 3 次进入 `Degraded`（`docs/02-architecture.md` §12）。

use async_trait::async_trait;
use hbot_core::{
    BotId, ConversationId, ConversationKind, HbotError, InboundMessage, MessageId, Timestamp,
};

use crate::event::ConversationRef;

/// 一条入站事件（消息或群事件）的执行上下文。
///
/// 只带 handler 真正需要的东西：平台无关，不含平台原始事件（原始载荷在
/// [`Self::payload`]，由适配器归一化）。`Clone` 是给队列内部的重试/背压循环用的。
#[derive(Clone, Debug)]
pub struct MessageCtx {
    /// 所属 bot。
    pub bot_id: BotId,
    /// 入站行（含幂等键与载荷）。
    pub message: InboundMessage,
    /// 会话引用（平台外部 ID + 类型），出站回复要靠它定位目标。
    pub conversation: ConversationRef,
}

impl MessageCtx {
    /// 组装上下文。
    pub fn new(bot_id: BotId, message: InboundMessage, conversation: ConversationRef) -> Self {
        Self {
            bot_id,
            message,
            conversation,
        }
    }

    /// 幂等键（`inbound.id`）；同一事件重复投递时取值不变。
    pub fn message_id(&self) -> MessageId {
        self.message.id
    }

    /// 本消息所属会话的本地 ID。
    pub fn conversation_id(&self) -> ConversationId {
        self.message.conversation_id
    }

    /// 会话类型（private / group / channel）。
    pub fn conversation_kind(&self) -> ConversationKind {
        self.conversation.kind
    }

    /// 平台侧事件 ID（`inbound.external_id`）。
    pub fn external_id(&self) -> &str {
        &self.message.external_id
    }

    /// 收到时间（平台给了就用平台的）。
    pub fn received_at(&self) -> Timestamp {
        self.message.received_at
    }

    /// 归一化载荷。
    pub fn payload(&self) -> &serde_json::Value {
        &self.message.payload
    }

    /// 事件类型；普通消息是 `"message"`。
    ///
    /// 非消息事件（入群/退群/入群申请/戳一戳/撤回）复用同一条入站管道，
    /// 通过这个字段区分。旧载荷没有 `eventType` 时按消息处理。
    pub fn event_type(&self) -> &str {
        self.message
            .payload
            .get("eventType")
            .and_then(|value| value.as_str())
            .unwrap_or("message")
    }

    /// 这条入站是不是普通聊天消息（`eventType == "message"`）。
    pub fn is_message(&self) -> bool {
        self.event_type() == "message"
    }

    /// 事件主体平台 ID；普通消息就是发送者。
    pub fn actor_id(&self) -> &str {
        self.message
            .payload
            .get("actorId")
            .and_then(|value| value.as_str())
            .unwrap_or(&self.message.sender_id)
    }

    /// 事件目标平台 ID（被戳的人、被撤回的消息等）。
    pub fn target_id(&self) -> Option<&str> {
        self.message
            .payload
            .get("targetId")
            .and_then(|value| value.as_str())
    }

    /// 事件操作者平台 ID（如批准入群的管理员）。
    pub fn operator_id(&self) -> Option<&str> {
        self.message
            .payload
            .get("operatorId")
            .and_then(|value| value.as_str())
    }

    /// 常见归一化形状 `{"text": "..."}` 的便捷读法。
    ///
    /// 只做便利访问：适配器没归一化 `text` 字段时返回 `None`，不猜编码格式。
    pub fn text(&self) -> Option<&str> {
        self.message
            .payload
            .get("text")
            .and_then(|value| value.as_str())
    }
}

/// 消息执行器：一次处理一条入站消息。
///
/// 实现方只需实现 `on_message`；会话串行、幂等、背压都由本 crate 提供。
///
/// ## panic 语义
///
/// `on_message` **panic** 不会杀死会话 worker（RT-07）：队列会捕获展开，把这次 panic
/// 当作一次失败计入连续崩溃计数，记一条带 `bot` / `conversation` 的 `error` 日志（**不**
/// 含消息正文与 payload），然后继续处理该会话后续消息。因此实现方**不必**为了"别把会话
/// 弄死"而把每个 `unwrap` 都改成 `Err`——但仍然应该返回 `Err` 来表达可预期的失败，
/// 因为 panic 只说明"这条消息的处理没做完"，不说明原因。
///
/// 注意队列**不会回滚** handler 自己的内部状态：panic 时已写入的一半数据、已持有的锁
/// 都还是 handler 自己的责任。需要一致性保证的实现方应在内部做事务/重建，而不是依赖
/// 外层捕获。
#[async_trait]
pub trait HandlerExecutor: Send + Sync + 'static {
    /// 处理一条消息。
    ///
    /// 返回 `Err` 表示这次执行失败：不会标记 `processed_at`，并且计入 bot 的连续
    /// 崩溃计数。取消/超时由实现方自己映射成 [`HbotError`]。
    ///
    /// panic 的语义见 trait 文档：会被队列捕获、计数、记日志，且**不**影响同一会话
    /// 后续消息的处理。
    async fn on_message(&self, ctx: MessageCtx) -> Result<(), HbotError>;
}

#[cfg(test)]
mod tests {
    use hbot_core::{
        BotId, ConversationId, ConversationKind, InboundMessage, MessageId, Timestamp,
    };
    use uuid::Uuid;

    use super::{ConversationRef, MessageCtx};

    fn ctx(payload: serde_json::Value) -> MessageCtx {
        let message = InboundMessage {
            id: MessageId::from_uuid(Uuid::from_u128(7)),
            bot_id: BotId::from_uuid(Uuid::from_u128(2)),
            conversation_id: ConversationId::from_uuid(Uuid::from_u128(3)),
            external_id: "evt-1".to_owned(),
            sender_id: "user-7".to_owned(),
            payload,
            received_at: Timestamp::from_unix_millis(1_700_000_000_000),
            processed_at: None,
        };
        MessageCtx::new(
            BotId::from_uuid(Uuid::from_u128(2)),
            message,
            ConversationRef::new("group-42", ConversationKind::Group),
        )
    }

    #[test]
    fn accessors_read_the_message() {
        let ctx = ctx(serde_json::json!({ "text": "hello" }));
        assert_eq!(ctx.text(), Some("hello"));
        assert_eq!(ctx.external_id(), "evt-1");
        assert_eq!(ctx.conversation_kind(), ConversationKind::Group);
        assert_eq!(ctx.received_at().unix_millis(), 1_700_000_000_000);
        assert_eq!(ctx.conversation.external_id, "group-42");
        assert_eq!(ctx.payload()["text"], "hello");
    }

    #[test]
    fn text_is_none_when_payload_is_not_text() {
        let ctx = ctx(serde_json::json!({ "image": "x.png" }));
        assert_eq!(ctx.text(), None);
    }

    #[test]
    fn event_accessors_default_to_a_normal_message() {
        let ctx = ctx(serde_json::json!({ "text": "hello" }));
        assert_eq!(ctx.event_type(), "message");
        assert!(ctx.is_message());
        assert_eq!(ctx.actor_id(), "user-7");
        assert_eq!(ctx.target_id(), None);
        assert_eq!(ctx.operator_id(), None);
    }

    #[test]
    fn group_event_accessors_read_the_normalized_fields() {
        let ctx = ctx(serde_json::json!({
            "text": "",
            "eventType": "member_joined",
            "actorId": "user-9",
            "targetId": "message-1",
            "operatorId": "admin-2",
        }));
        assert_eq!(ctx.event_type(), "member_joined");
        assert!(!ctx.is_message());
        assert_eq!(ctx.actor_id(), "user-9");
        assert_eq!(ctx.target_id(), Some("message-1"));
        assert_eq!(ctx.operator_id(), Some("admin-2"));
    }
}
