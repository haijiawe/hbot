use super::super::*;

use crate::models::{MetricsAggregate, NewMetric};

impl Store {
    /// 追加一条本地指标（不上传；窗口统计见 [`Store::metrics_summary`]）。
    pub fn record_metric(&self, entry: NewMetric) -> Result<()> {
        self.submit(|reply| StoreOp::RecordMetric { entry, reply })
    }

    /// 读 `since`（Unix 毫秒）以来的指标聚合。
    ///
    /// 走 db 线程而不是只读连接池：刚 `record_metric` 的调用方紧接着读，必须能看到
    /// 自己写入的那条（与续发类读同一纪律）。
    pub fn metrics_summary(&self, since: i64) -> Result<MetricsAggregate> {
        self.submit(|reply| StoreOp::MetricsSummary { since, reply })
    }
}
