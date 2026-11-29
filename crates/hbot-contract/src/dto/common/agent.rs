use hbot_core::*;
use serde::{Deserialize, Serialize};

/// 一个会话累计的 token 与回合数（`AgentSessionSummary` / `AgentSessionView.usage`）。
///
/// 计数来自 provider 的 `Usage` 回调，按请求累加；`turns` 只在 `end_turn` 成功收口时
/// 加一（取消/失败也算一次真实回合，但不是“成功对话”）。旧会话文件没有 `usage`
/// 时按 0 处理，不伪造估算。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionUsage {
    /// 累计输入 token。
    pub prompt_tokens: u64,
    /// 累计输出 token。
    pub completion_tokens: u64,
    /// 累计总 token。
    pub total_tokens: u64,
    /// 已收口的回合数。
    pub turns: u32,
}

/// Agent 工具表里的一行（`agent_tool_list`）。
///
/// 只读视图：`builtin` 来自核心默认工具集，`plugin` 来自 `.hbot/plugins` 里**已启用且清单合法**的
/// 插件；停用或坏清单不会出现在这张表里。`name` 是模型看到的唯一名（插件工具形如
/// `plugin__<plugin>__<tool>`）。这里只说明“这一轮会装配什么”，不代表运行时一定可用
/// （命令/网络/设备仍要过沙箱、审批与能力声明）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolView {
    /// 模型看到的工具名。
    pub name: String,
    /// `builtin` / `plugin`。
    pub source: String,
    /// 一句话说明。
    pub description: String,
    /// 风险类别：`read` / `write` / `command` / `network` / `external`。
    pub risk: String,
}

/// 一次 Agent 工具表读取的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolList {
    /// 按注册顺序排列的工具。
    pub tools: Vec<AgentToolView>,
    /// 读取时的说明（例如插件目录不存在），不是错误。
    pub note: Option<String>,
}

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
    /// 本会话累计 token 与回合数（旧会话为 0）。
    #[serde(default)]
    pub usage: AgentSessionUsage,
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
    /// 本会话累计 token 与回合数（旧会话为 0）。
    #[serde(default)]
    pub usage: AgentSessionUsage,
}
