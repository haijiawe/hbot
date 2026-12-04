//! 平台消息日记：把真实平台收发写进宿主侧的可读会话。
//!
//! 这是宿主扩展点，不是 Bot 行为：`hbot-bot` 只负责在“入站去重成功”和
//! “出站真正送达”这两个时点调用，具体写到哪里由组合根决定。默认不装，测试与
//! 纯运行时不受影响。

use async_trait::async_trait;
use hbot_core::{HbotError, InboundMessage, Timestamp};

use crate::adapter::OutboundEnvelope;
use crate::event::ConversationRef;

/// 平台消息落盘端口。
///
/// 语义边界：
/// - `record_inbound` 只在 `inbound` 去重返回 `New` 后调用一次，重复投递不会重复写；
/// - `record_outbound` 只在适配器发送成功且 `mark_outbound_sent` 成功后调用一次，
///   失败、重试、死信都不写“已回复”；
/// - 实现失败只记日志，不能反向阻断收发：消息已经落库/已发送，日记是旁路证据。
#[async_trait]
pub trait SessionJournal: Send + Sync + 'static {
    /// 记录一条平台入站消息。
    async fn record_inbound(
        &self,
        message: &InboundMessage,
        conversation: &ConversationRef,
    ) -> Result<(), HbotError>;

    /// 记录一条已经成功发送的平台出站消息。
    async fn record_outbound(
        &self,
        envelope: &OutboundEnvelope,
        at: Timestamp,
    ) -> Result<(), HbotError>;
}
