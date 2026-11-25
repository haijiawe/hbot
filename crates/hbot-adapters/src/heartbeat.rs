//! 协议层心跳往返观测。
//!
//! 这里只记**最近一次真正测到的往返**：OneBot 是客户端主动发 WebSocket
//! `Ping` → 对端 `Pong`；QQ 官方是 `op:1` Heartbeat → `op:11` Heartbeat ACK。
//! 启动 probe 的握手耗时是另一件事，不能塞进这个槽位冒充心跳。
//!
//! `None` 表示还没测到（例如连接刚建立、对端不回 Pong）或该平台没有心跳；
//! **不要**用 0 表示“不适用”。

use std::sync::Mutex;
use std::time::Duration;

/// 最近一次心跳往返的毫秒值；由协议客户端写、适配器读。
#[derive(Debug, Default)]
pub struct HeartbeatMetrics {
    last_rtt_ms: Mutex<Option<u64>>,
}

impl HeartbeatMetrics {
    /// 新建一个空槽位（还没测到任何往返）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记一次往返；后写覆盖先写，只保留最近一次。
    pub fn record(&self, rtt: Duration) {
        let millis = u64::try_from(rtt.as_millis()).unwrap_or(u64::MAX);
        let mut guard = self
            .last_rtt_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(millis);
    }

    /// 最近一次往返（毫秒）；还没测到就是 `None`。
    pub fn last_rtt_ms(&self) -> Option<u64> {
        *self
            .last_rtt_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_latest_round_trip_only() {
        let metrics = HeartbeatMetrics::new();
        assert_eq!(metrics.last_rtt_ms(), None);
        metrics.record(Duration::from_millis(12));
        assert_eq!(metrics.last_rtt_ms(), Some(12));
        metrics.record(Duration::from_millis(7));
        assert_eq!(metrics.last_rtt_ms(), Some(7), "后写覆盖先写");
    }

    #[test]
    fn a_zero_millisecond_round_trip_is_still_a_reading() {
        let metrics = HeartbeatMetrics::new();
        metrics.record(Duration::ZERO);
        assert_eq!(metrics.last_rtt_ms(), Some(0), "0 是有效读数，不是 None");
    }
}
