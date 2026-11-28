//! Agent 侧的本地指标落点（H-01）。
//!
//! 与 `hbot-bot` 的 supervisor 一样只写 `metrics` 表：不读正文、不推断业务。
//! Agent 指标没有 bot 归属（`bot_id = NULL`）；汇总接口按 kind 聚合并把
//! Bot 与 Agent 的同类指标一起计数，不按 bot_id 拆分展示。

use std::sync::Arc;

use hbot_core::{BotId, Clock};
use hbot_store::{NewMetric, Store};

/// 一个很薄的写入端口：调用方只给 kind/value，时刻由注入的时钟统一取。
#[derive(Clone)]
pub(crate) struct MetricSink {
    store: Arc<Store>,
    clock: Arc<dyn Clock>,
}

impl MetricSink {
    pub(crate) fn new(store: Arc<Store>, clock: Arc<dyn Clock>) -> Self {
        Self { store, clock }
    }

    /// 异步追加；失败只写 warn，不影响 Agent 回合。
    pub(crate) fn record(&self, bot_id: Option<BotId>, kind: &'static str, value: u64) {
        let store = Arc::clone(&self.store);
        let at = self.clock.now().unix_millis();
        tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                store.record_metric(NewMetric {
                    bot_id,
                    kind: kind.to_owned(),
                    value,
                    at,
                })
            })
            .await;
            if let Ok(Err(error)) = result {
                tracing::warn!(%error, kind, "写 Agent 本地指标失败");
            }
        });
    }
}
