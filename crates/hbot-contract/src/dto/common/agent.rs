use hbot_core::*;
use serde::{Deserialize, Serialize};

/// 会话列表里的一行（`agent_sessions`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionSummary {
    /// 会话 ID；继续对话时原样传回 `agent_send`。
    pub session_id: SessionId,
    /// 标题（第一条用户消息截断；当前没有重命名命令）。
    pub title: String,
    /// 最后写入时间（Unix 毫秒）。
    pub updated_at: Timestamp,
    /// 用户 / 助手文本条数（不含 system、tool 与空助手消息）。
    pub message_count: u32,
    /// 本进程里是否正在跑一轮；重启后从持久化加载的会话恒为 `false`。
    pub busy: bool,
}

/// 会话列表的游标：把上一页最后一行的 `updated_at` 与 `session_id` 原样带回
/// 下一页。只靠时间戳会在同毫秒写入时跳行/重行，所以必须带 ID 做稳定排序。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionCursor {
    /// 上一页最后一行的最后写入时间。
    pub updated_at: Timestamp,
    /// 上一页最后一行的会话 ID（同时间戳的次序判据）。
    pub session_id: SessionId,
}

/// 会话保留清理的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionPruneResult {
    /// 是否只是预演（`true` 时不会删除任何文件）。
    pub dry_run: bool,
    /// 命中保留规则、本应删除的会话数（包含因正在运行而跳过的）。
    pub candidates: u32,
    /// 实际删除并移除登记的会话 ID；`dry_run` 时为空。
    pub removed: Vec<SessionId>,
    /// 命中但正在跑回合、被跳过的会话数。
    pub skipped_busy: u32,
}

/// 会话回放里的一条消息角色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum AgentSessionMessageRole {
    /// 用户输入。
    User,
    /// 助手文本（工具调用本身在 `tools` 里，不混进文本）。
    Agent,
    /// 系统行（如“本轮已取消”），不进入模型上下文。
    System,
}

/// 会话回放里的一条消息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionMessage {
    /// 角色。
    pub role: AgentSessionMessageRole,
    /// 文本。
    pub text: String,
    /// 展示时间；新会话逐条记录写入时刻，旧文件回退到会话最后更新时间。
    pub at: Timestamp,
}

/// 一个会话的完整回放（`agent_session_load`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionView {
    /// 会话 ID。
    pub session_id: SessionId,
    /// 标题。
    pub title: String,
    /// 最后写入时间。
    pub updated_at: Timestamp,
    /// 用户/助手文本（按时间顺序）。
    pub messages: Vec<AgentSessionMessage>,
    /// 工具调用历史（按完成顺序）。
    pub tools: Vec<ToolCall>,
}
