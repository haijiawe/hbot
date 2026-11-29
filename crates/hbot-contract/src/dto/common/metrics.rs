//! 本地最小指标集的读模型（H-01）。
//!
//! 这是设置页“指标导出”看到的唯一形状：只含计数、毫秒与 token，
//! **不含** prompt、回复正文、密钥或 Bot 配置。全部由本地 `metrics` 表现算，
//! 不上传、不依赖外部监控。

use hbot_core::*;
use serde::{Deserialize, Serialize};

/// 设置页/导出使用的指标窗口（`metrics_summary` 的 `data`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSummary {
    /// 生成这份汇总的时刻。
    pub generated_at: Timestamp,
    /// 统计窗口起点（含）。
    pub window_start: Timestamp,
    /// 窗口天数（默认 30，调用方可传 1..=90）。
    pub window_days: u32,
    /// 首条消息耗时样本数（每个 Bot 启动一条）。
    pub first_message_samples: u64,
    /// 首条消息耗时 p50（毫秒；没有样本为 `null`）。
    pub first_message_p50_ms: Option<u64>,
    /// 首条消息耗时 p95（毫秒；没有样本为 `null`）。
    pub first_message_p95_ms: Option<u64>,
    /// 会话崩溃次数（handler 连续失败进入降级）。
    pub session_crashes: u64,
    /// Agent 自动回灌修复尝试次数。
    pub agent_repair_attempts: u64,
    /// Agent 自动回灌修复成功次数。
    pub agent_repair_successes: u64,
    /// `ctx.ai.complete` 累计 prompt token。
    pub ai_prompt_tokens: u64,
    /// `ctx.ai.complete` 累计 completion token。
    pub ai_completion_tokens: u64,
    /// `ctx.ai.complete` 调用次数。
    pub ai_calls: u64,
}

/// 消息曲线的单个时间桶；`inbound/outbound` 是真实消息表计数，不是采样估算。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct MetricPoint {
    /// 桶起点（Unix 毫秒，UTC 对齐）。
    pub at: Timestamp,
    /// 本桶入站消息数。
    pub inbound: u64,
    /// 本桶出站消息数。
    pub outbound: u64,
}

/// 启动台消息曲线（`metrics_timeline` 的 `data`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct MetricsTimeline {
    /// 生成时刻。
    pub generated_at: Timestamp,
    /// 查询窗口起点。
    pub since: Timestamp,
    /// 桶宽（毫秒）。
    pub bucket_ms: u64,
    /// 只包含有消息的桶；没有数据的时段不补 0 点。
    pub points: Vec<MetricPoint>,
}
