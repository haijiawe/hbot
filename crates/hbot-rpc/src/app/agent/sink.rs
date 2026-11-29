use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hbot_agent::{ChatMessage, ToolCallRequest, ToolOutput, TurnSink, Usage};
use hbot_core::{Clock, SessionId, ToolCall, ToolCallStatus};

use crate::app::EventBus;
use crate::dto::{AgentTurnState, Event};

use super::log::{self, RunLogSink};
use super::session::SessionState;

/// 工具结果进 `agent.tool` 事件时的正文上限。
const MAX_TOOL_RESULT_CHARS: usize = 2000;

/// 把 `run_turn` 的进度翻成 UI 事件。
pub struct EventTurnSink {
    events: Arc<EventBus>,
    session_id: SessionId,
    /// 同一份会话：工具卡落进历史，下一次启动还能回放。
    session: Arc<SessionState>,
    clock: Arc<dyn Clock>,
    /// 本轮已执行的工具调用（`on_tool_call` 记，`on_tool_result` 用）。
    calls: HashMap<String, ToolCallRequest>,
    /// 每次工具调用**开始**的时刻（`on_tool_result` 用它算耗时）。用 `Instant` 而不是
    /// `clock.now()`：耗时是进程内的单调读数，不该被墙上时钟跳变污染。
    started: HashMap<String, Instant>,
    /// `RunLog` 落点（一步一行，见 [`log`]）。
    run_log: Arc<dyn RunLogSink>,
    /// 本轮流式文本（失败时写回历史用）。
    text: String,
    /// 是否发过至少一条增量。
    emitted: bool,
}

impl EventTurnSink {
    pub(super) fn new(
        events: Arc<EventBus>,
        session_id: SessionId,
        session: Arc<SessionState>,
        clock: Arc<dyn Clock>,
        run_log: Arc<dyn RunLogSink>,
    ) -> Self {
        Self {
            events,
            session_id,
            session,
            clock,
            calls: HashMap::new(),
            started: HashMap::new(),
            run_log,
            text: String::new(),
            emitted: false,
        }
    }

    /// 是否已经推过文本增量。
    pub(super) fn emitted_text(&self) -> bool {
        self.emitted
    }

    /// 直接推一条增量（补最终文本 / 失败说明）。
    pub(super) fn emit_delta(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.emitted = true;
        self.events.send(Event::AgentDelta {
            session_id: self.session_id,
            text: text.to_string(),
        });
    }

    fn emit_step(&self, step: u32) {
        self.events.send(Event::AgentStep {
            session_id: self.session_id,
            step,
        });
    }

    /// 回合收口：正常、失败、取消都从这里发。`sending` 的前端状态只认这一条。
    pub(super) fn emit_turn(&self, state: AgentTurnState, error: Option<String>) {
        self.events.send(Event::AgentTurn {
            session_id: self.session_id,
            state,
            error,
        });
    }

    /// 失败/取消时写回历史的助手消息（保留已生成的部分，方便用户追问）。
    pub(super) fn take_messages(&mut self) -> Vec<ChatMessage> {
        if self.text.is_empty() {
            return Vec::new();
        }
        vec![ChatMessage::assistant_text(self.text.clone())]
    }

    /// 给日志行加会话前缀：`logs` 没有 session 列，面板靠 `[session 3f2a…]` 区分会话。
    fn run_log_line(&self, line: String) -> String {
        format!("{}{line}", log::session_prefix(&self.session_id))
    }

    /// 整轮失败：写一行 `error`（`logs_tail` 里能看见"这一轮为什么没做成"）。
    pub(super) fn log_failure(&self, error: &str) {
        self.run_log
            .append("error", self.run_log_line(log::turn_failure_line(error)));
    }

    /// 整轮取消：写一行 `info`（取消不是故障，别用 error 吓人）。
    pub(super) fn log_cancel(&self) {
        self.run_log
            .append("info", self.run_log_line(log::turn_cancel_line()));
    }
}

impl TurnSink for EventTurnSink {
    fn on_step(&mut self, step: u32) {
        self.emit_step(step);
    }

    fn on_usage(&mut self, usage: Usage) {
        // 一次请求一行：账本按会话把 token 加起来；不含密钥，只有计数。
        self.run_log
            .append("info", self.run_log_line(log::usage_line(&usage)));
        // 会话自身的用量卡与账本分开：账本按日志短前缀聚合，不能拿它恢复会话。
        self.session.record_usage(usage);
    }

    fn on_text_delta(&mut self, delta: &str) {
        self.text.push_str(delta);
        self.emit_delta(delta);
    }

    fn on_tool_call(&mut self, call: &ToolCallRequest) {
        // 执行前的状态先记下：执行结果由 `on_tool_result` 补。
        self.started.insert(call.id.clone(), Instant::now());
        self.calls.insert(call.id.clone(), call.clone());
    }

    fn on_tool_result(&mut self, call_id: &str, output: &ToolOutput) {
        let Some(call) = self.calls.get(call_id) else {
            tracing::warn!(call_id, "工具结果没有对应的调用记录");
            return;
        };
        // 一步一条：工具名 + 成功/失败 + 耗时（参数与输出都过脱敏，见 `log` 模块）。
        let elapsed = self
            .started
            .remove(call_id)
            .map_or(Duration::ZERO, |started| started.elapsed());
        let (level, line) = log::tool_result_line(call, output, elapsed);
        self.run_log.append(level, self.run_log_line(line));

        let now = self.clock.now();
        let content = truncate_chars(&output.content, MAX_TOOL_RESULT_CHARS);
        let result = serde_json::json!({
            "content": content,
            "isError": output.is_error,
            "truncated": output.truncated,
        });
        let call_record = ToolCall {
            id: call.id.clone(),
            session_id: self.session_id,
            name: call.name.clone(),
            args: call.arguments.clone(),
            result: Some(result),
            status: if output.is_error {
                ToolCallStatus::Failed
            } else {
                ToolCallStatus::Succeeded
            },
            approval: None,
            created_at: now,
            finished_at: Some(now),
        };
        self.session.record_tool(call_record.clone());
        self.events.send(Event::AgentTool {
            session_id: self.session_id,
            call: call_record,
        });
    }
}

/// 按字符截断（不切 UTF-8）。
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}
