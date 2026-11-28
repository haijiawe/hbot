//! Agent 侧的 `RunLog`：把"这一轮干了什么"写进 `logs` 表。
//!
//! ## 为什么要有这一层
//!
//! `logs_tail` 读的是 `logs` 表，而 Agent 链路此前**一条都不写**：模型调了哪个工具、
//! 成功还是失败、花了多久，用户在运行日志面板里完全看不到（`crates/hbot-parity` 的
//! 脱敏测试还专门记了这件事）。本模块补上这条通道，规则只有三条：
//!
//! 1. **一步一条**：每次工具调用写一行（成功/失败 + 耗时），不是"开始一行、结束一行、
//!    再补一行摘要"——那会把库刷爆，而 `logs_tail` 默认只取末尾几十行；
//! 2. **失败了必须留痕**：工具自身报错写 `error` 行，整轮失败也写一行；
//! 3. **密钥不许落库**：工具参数来自模型，里面既有文件内容也可能有 token。写库前一律
//!    过 `redact_json` / `redact_text`（键名命中敏感词、`Bearer xxx`、长十六进制串）。
//!
//! ## 为什么是"可注入的 sink"而不是直接写库
//!
//! `logs.bot_id` 从 0003 起可空：Agent 会话是人机对话（`SessionId`），不是平台会话
//! （`ConversationId`），两者之间没有可反查的外键。所以这一层只定义落点，由装配方注入：
//!
//! * Agent 行 → [`StoreRunLogSink`]（`bot_id = NULL`、`source = 'agent'`）；
//! * 测试或不关心落库 → [`NullRunLogSink`]（默认值，**不写库而不是写错归属**）。
//!
//! `AppState::open` 负责把 [`StoreRunLogSink`] 注入 `AgentManager`；会话 ID 由
//! `EventTurnSink` 以 `[session 3f2a…]` 前缀写进 `line`（`logs` 没有 session 列）。
//!
//! 脱敏判据不在本模块：日志直接调用 `hbot_core::redact`，本模块只保留行格式与落点。桌面崩溃报告与 Agent 日志共用同一份实现。
//!
//! **可见性边界**：本模块是 `hbot-rpc` 内部实现，只通过 `AppState`/`AgentManager`
//! 间接生效；不对外暴露行格式函数或 [`RunLogSink`] trait，外部 crate 无法在这里
//! 另造一套日志入口。

mod format;
mod sink;

#[cfg(test)]
pub use format::{MAX_ARG_CHARS, describe_arguments};
pub(crate) use format::{tool_result_line, turn_cancel_line, turn_failure_line, usage_line};
#[cfg(test)]
pub use sink::NullRunLogSink;
pub(crate) use sink::session_prefix;
pub(crate) use sink::{RunLogSink, StoreRunLogSink};

#[cfg(test)]
mod tests;
