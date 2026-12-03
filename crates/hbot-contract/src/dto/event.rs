//! [`Event`]：核心 → UI 的推送。
//!
//! 线格式：`"type"` 是点分小写（`agent.delta`、`bot.status`），字段一律
//! camelCase（`sessionId`、`callStack`）。点分名无法由 `rename_all` 推导，
//! 所以在每个变体上用 `#[serde(rename = "...")]` 显式写出。
//!
//! 投递语义见 `docs/02-architecture.md` §9.2：每连接有界队列（1024），
//! `agent.delta` 可合并，`approval.request` / `bot.status` 优先；UI 断线重连后
//! 先拉快照再订阅增量。

use hbot_core::{
    ApprovalId, BotId, BotSessionId, BotStatus, EditId, SearchId, SessionId, Timestamp, ToolCall,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    BotRuntimeView, DebugScope, Diagnostic, EditFile, FileChangeKind, LogLevel, RiskLevel,
    SearchMatch, StackFrame,
};

/// 一轮 Agent 对话的生命周期状态（`agent.turn` 的载荷）。
///
/// 这是 UI 判断“还能不能发下一条”的唯一依据：`running` 到非 `running` 的变化
/// 必须由核心发出，不能由前端根据 dispatch 返回时间推断。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum AgentTurnState {
    /// 回合已开始，模型/工具正在跑。
    Running,
    /// 回合正常结束（包括模型给出最终回答）。
    Finished,
    /// 用户取消（取消令牌贯穿 provider / 工具 / 命令）。
    Cancelled,
    /// 回合失败（provider、工具或内部错误）。
    Failed,
}

/// 核心推给 UI 的事件。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    /// Agent 回合生命周期。
    ///
    /// `agent_send` 只表示“已接受”，真正的忙闲由这条事件收口：`running` 时 UI
    /// 应禁用输入与新会话；`finished` / `cancelled` / `failed` 才能恢复。
    /// 没有这条事件时，前端只能在 dispatch 返回时猜“回合结束”，猜早就是假空闲。
    #[serde(rename = "agent.turn")]
    AgentTurn {
        /// Agent 会话 ID。
        session_id: SessionId,
        /// 当前回合状态。
        state: AgentTurnState,
        /// `failed` 时的错误文案；其他状态为 `None`。
        #[serde(default)]
        error: Option<String>,
    },

    /// 助手流式文本增量。
    #[serde(rename = "agent.delta")]
    AgentDelta {
        /// Agent 会话 ID。
        session_id: SessionId,
        /// 本段增量文本。
        text: String,
    },

    /// Bot 正式会话的流式文本增量（`bot_session_chat` / `bot_session_regenerate`）。
    ///
    /// 只用于边生成边显示，**不是**最终结果：命令返回的 `BotSessionReply` 才是
    /// 已落盘的权威轮次。事件丢失时 UI 仍会在命令返回后拿到完整文本。
    #[serde(rename = "bot.chat.delta")]
    BotChatDelta {
        /// Bot ID。
        bot_id: BotId,
        /// 正式会话 ID。
        session_id: BotSessionId,
        /// 本段增量文本。
        text: String,
    },

    /// 一步执行完成（工具调用批次或最终回复）。
    #[serde(rename = "agent.step")]
    AgentStep {
        /// Agent 会话 ID。
        session_id: SessionId,
        /// 从 1 开始的步序。
        step: u32,
    },

    /// 一次工具调用的状态变化。
    #[serde(rename = "agent.tool")]
    AgentTool {
        /// Agent 会话 ID。
        session_id: SessionId,
        /// 工具调用快照。
        call: ToolCall,
    },

    /// 需要用户审批（阻塞等待，超时按拒绝处理）。
    #[serde(rename = "approval.request")]
    ApprovalRequest {
        /// 审批请求 ID，回应时带回 `AgentApprove.approvalId`。
        approval_id: ApprovalId,
        /// 工具名。
        tool: String,
        /// 已校验的调用参数（用于展示"完整动作"）。
        #[ts(type = "unknown")]
        args: Value,
        /// 风险等级（UI 用颜色/文案区分）。
        risk: RiskLevel,
    },

    /// bot 运行状态变化。
    #[serde(rename = "bot.status")]
    BotStatus {
        /// Bot ID。
        bot_id: BotId,
        /// 新状态。
        status: BotStatus,
        /// 进入该状态的原因（如断线、编译错误）；正常状态为 `None`。
        #[serde(default)]
        error: Option<String>,
    },

    /// bot 运行指标变化（启动成功后推一次；周期刷新由 UI 轮询 `bot_runtime`）。
    ///
    /// 与 `bot.status` 分开：状态只有五个枚举值，指标是逐个 bot 的读模型。UI 收到后
    /// 直接覆盖 `runtimes[botId]`，不拿它反推状态；状态仍以 `bot.status` 为准。
    #[serde(rename = "bot.runtime")]
    BotRuntime {
        /// 运行态读模型。
        runtime: BotRuntimeView,
    },

    /// 运行日志一行（`logs` 表的流式投影）。
    #[serde(rename = "run.log")]
    RunLog {
        /// Bot ID。
        bot_id: BotId,
        /// 日志级别。
        level: LogLevel,
        /// 日志正文（已脱敏）。
        line: String,
        /// 产生时间。
        at: Timestamp,
    },

    /// 巡检自动恢复的一次尝试（站内通知；开关关闭时不发）。
    #[serde(rename = "inspection.notice")]
    InspectionNotice {
        /// Bot ID。
        bot_id: BotId,
        /// 本次事件里的第几次尝试。
        attempt: u32,
        /// `started` / `failed`。
        outcome: String,
        /// 失败原因；成功为 `None`。
        #[serde(default)]
        error: Option<String>,
        /// 尝试时间。
        at: Timestamp,
    },

    /// 项目目录变化（文件监听，已去抖）。
    #[serde(rename = "project.changed")]
    ProjectChanged {
        /// 变化文件的项目内相对路径。
        path: String,
        /// 变化类型。
        kind: FileChangeKind,
    },

    /// Agent 创建了一个项目，但**没有**切换过去。
    ///
    /// UI 收到后显示「打开项目」卡片；真正的切换仍由用户点击，走
    /// `project.open`（先 flush 未保存缓冲区）。事件丢失不致命：Agent 的最终回答
    /// 里也会带路径，用户仍可手动打开。
    #[serde(rename = "project.created")]
    ProjectCreated {
        /// 新项目根的绝对路径（已去掉 Windows `\\?\` 前缀）。
        path: String,
        /// 用户/模型给的项目名。
        name: String,
    },

    /// 搜索结果增量（流式，可能多次）。
    #[serde(rename = "file.search")]
    FileSearch {
        /// 搜索 ID（用于 `SearchCancel`）。
        search_id: SearchId,
        /// 本次匹配。
        matches: Vec<SearchMatch>,
    },

    /// 诊断结果（编译错误 / 语言服务）。
    #[serde(rename = "diagnostics")]
    Diagnostics {
        /// 文件路径。
        path: String,
        /// 该文件的诊断项。
        items: Vec<Diagnostic>,
    },

    /// 待审查的 Agent 写入（Diff）；用户逐块接受或整体拒绝。
    #[serde(rename = "agent.diff")]
    AgentDiff {
        /// 编辑 ID（用于 `EditApply` / `EditReject`）。
        edit_id: EditId,
        /// 涉及的文件与块。
        files: Vec<EditFile>,
    },

    /// 调试命中断点，worker 已阻塞等待。
    #[serde(rename = "debug.paused")]
    DebugPaused {
        /// Bot ID。
        bot_id: BotId,
        /// 命中断点的文件。
        file: String,
        /// 命中行号（1-based）。
        line: u32,
        /// 这次暂停命中的条件表达式原文（`Some` = 条件断点自己算出为真才停的）；
        /// `None`（wire 上是 `null`）= 无条件断点，或单步停在这里。
        ///
        /// 只用于 UI 显示"为什么停在这"，**不要**拿它去重新求值：条件在 isolate
        /// 的 JS 侧算过一次，编辑器这一侧没有那个作用域。
        condition: Option<String>,
        /// 作用域与局部变量（不可序列化的值显示为 `<unserializable>`）。
        scopes: Vec<DebugScope>,
        /// 逻辑调用栈（外层在前）。
        call_stack: Vec<StackFrame>,
    },

    /// 调试继续执行。
    #[serde(rename = "debug.resumed")]
    DebugResumed {
        /// Bot ID。
        bot_id: BotId,
    },

    /// 命中了**日志点**：不暂停，只是一条打印。
    ///
    /// 与 `debug.paused` 的区别是"它不会阻塞 handler"，所以这条事件**不是** critical
    /// 通道：丢掉最多是少了一行调试输出。UI 应当把它当普通日志行处理（同一处排序、可清空）。
    #[serde(rename = "debug.log")]
    DebugLog {
        /// Bot ID。
        bot_id: BotId,
        /// 日志点所在的文件（项目内相对路径）。
        file: String,
        /// 行号（1-based）。
        line: u32,
        /// 展开后的消息（模板里的 `{表达式}` 已替换；展开失败则原样保留）。
        message: String,
    },

    /// 设备会话状态变了（开了 / 到期 / 被撤销 / 被拒）。
    ///
    /// **critical 通道**（`crates/hbot-rpc/src/ws.rs` 的 `classify`）：这条丢了，
    /// UI 会显示"没有会话在跑"，而鼠标可能正在被控制。宁可丢 `agent.delta`
    /// 也不能丢它。
    ///
    /// `state` 为 `none` 的载荷也会发一次（用于"会话结束、干净了"），UI 只需
    /// 按 `state` 渲染，不必自己推断。
    #[serde(rename = "device.status")]
    DeviceStatus {
        /// 会话快照（`state == "none"` 时只有 `botId` 与 `state` 有意义）。
        status: super::DeviceStatus,
    },

    /// Agent 请求一次设备授权，等用户点。
    ///
    /// 与 `approval.request` 分开的两个理由（`docs/09` §13 问 4）：一次动作 vs
    /// 一段时间的会话，语义不同；合并会让审批卡片长出两种完全不同的交互。
    /// 但**走同一个 critical 通道**。
    #[serde(rename = "device.request")]
    DeviceRequest {
        /// Bot ID。
        bot_id: BotId,
        /// 请求的子能力。
        sub: Vec<String>,
        /// Agent 给的理由（**不可信数据**：可能含提示注入，UI 只展示）。
        reason: String,
        /// 请求 ID（用户点"允许"时带回 `device_grant`）。
        request_id: String,
    },

    /// 宿主设备设置变了（`device_settings_set` 写完，或 `device.json` 被外部改动
    /// 后由 tick 发现）。UI 收到就重画设置页，不用轮询。
    ///
    /// `critical = false` 的普通事件：丢一条不影响判断，因为下一次
    /// `device_settings_get` 一定拿得到真值。
    #[serde(rename = "device.settings")]
    DeviceSettings {
        /// 新的整份设置。
        settings: super::DeviceSettings,
    },
}
