//! 新平台适配器的公共桥：`NormalizedInbound` → `PlatformEvent`。
//!
//! 各平台客户端只产出 [`hbot_adapters::normalize::NormalizedInbound`]；supervisor
//! 要的是 `hbot_bot::PlatformEvent`。这个桥用一条有界通道把两者接起来：
//! 客户端通道满了会反压到 socket/长轮询，不丢消息。

use hbot_adapters::normalize::NormalizedInbound;
use hbot_adapters::platforms::common::SharedHealth;
use hbot_bot::supervisor::ADAPTER_EVENT_CAPACITY;
use hbot_bot::{AdapterHealth, AdapterSubscription, ConversationRef, PlatformEvent};
use tokio::sync::mpsc;

/// 启动桥任务，返回 supervisor 可直接消费的订阅。
pub fn bridge(mut source: mpsc::Receiver<NormalizedInbound>) -> AdapterSubscription {
    let (tx, subscription) = AdapterSubscription::channel(ADAPTER_EVENT_CAPACITY);
    tokio::spawn(async move {
        while let Some(inbound) = source.recv().await {
            let conversation =
                ConversationRef::new(inbound.conversation_external_id.clone(), inbound.kind);
            let event = PlatformEvent::new(
                inbound.external_id.clone(),
                conversation,
                inbound.sender_id.clone(),
                inbound.payload_json(),
            )
            .with_received_at(inbound.received_at);
            if tx.send(event).await.is_err() {
                break;
            }
        }
    });
    subscription
}

/// 把适配器自报状态翻成 supervisor 的 `AdapterHealth`。
pub fn health(shared: &SharedHealth) -> AdapterHealth {
    let state = hbot_adapters::platforms::common::lock(shared);
    let detail = if state.detail.is_empty() {
        "适配器状态未知".to_owned()
    } else {
        state.detail.clone()
    };
    let mut health = if state.connected {
        AdapterHealth::connected(detail)
    } else {
        AdapterHealth::disconnected(detail)
    };
    if let Some(endpoint) = state.endpoint.clone() {
        health = health.with_endpoint(hbot_bot::sanitize_endpoint(&endpoint));
    }
    health
        .with_connections(Some(1))
        .with_last_activity(state.last_activity)
}
