use std::sync::Arc;

use hbot_agent::{
    ChatMessage, EditProposer, Provider, ToolGateway, ToolRegistry, TurnConfig, TurnInput, run_turn,
};
use hbot_core::{HbotError, SessionId};
use hbot_workspace::Workspace;

use crate::app::device::agent_backend::SessionScopedBackend;
use crate::dto::{AgentTurnState, Event};

use super::approvals;
use super::manager::TracingAudit;
use super::prompt::build_system_prompt;
use super::session::{SessionState, TurnGuard};
use super::sink::EventTurnSink;
use super::{AgentManager, ProviderConfig, SandboxConfig};

impl AgentManager {
    /// 装配本轮工具表：内置工具 + 项目运行时插件 + 已接线的自定义 Bot 工具 +
    /// Bot 开发/诊断工具。
    ///
    /// 单独成函数是为了让"哪些工具真的会出现在模型面前"有一个可测试的入口，
    /// 而不是把接线埋在 `start_turn` 的异步体里。
    pub(super) fn tool_registry(
        &self,
        workspace: &Arc<Workspace>,
        sandbox: &SandboxConfig,
    ) -> ToolRegistry {
        let mut registry = ToolRegistry::default_tools_with_allowed_programs(
            sandbox.allowed_programs().iter().cloned(),
        );
        for tool in hbot_agent::plugins::agent_tools(
            workspace.root(),
            sandbox.allowed_programs(),
            sandbox.node_program(),
        ) {
            registry.register(tool);
        }
        // 自定义 Bot 工具面只在组合根显式接线后出现：没有端口的宿主（测试/旧装配）
        // 不该看见这些注定失败的工具。接线见 `AppState::wire_agent_custom_bots`。
        if let Some(control) = self.custom_bots() {
            super::custom_bots::register_tools(&mut registry, control);
        }
        // Bot 开发/诊断工具是另一张显式接线：没有端口的宿主（测试/旧装配）
        // 不该看见七个注定失败的工具。接线见 `AppState::wire_agent_bot_dev`。
        if let Some(control) = self.bot_dev() {
            super::bot_dev::register_tools(&mut registry, control);
        }
        // Bot 管理工具面（列/建/改/起停/删）也是显式接线：宿主没接就没有这六个工具。
        // 接线见 `AppState::wire_agent_bot_admin`。
        if let Some(control) = self.bot_admin() {
            super::bot_admin::register_tools(&mut registry, control);
        }
        // 项目创建工具：只生成/登记，不切 workspace。接线见
        // `AppState::wire_agent_project`。
        if let Some(control) = self.project() {
            super::project::register_tools(&mut registry, control);
        }
        registry
    }

    /// 起一轮：追加用户消息、装配网关、spawn 任务，**立刻返回**。
    ///
    /// 返回值只表示"已接受"，回合结果通过事件推给 UI。
    ///
    /// `project_rules` 是项目根目录 `AGENTS.md` 的正文（由调用方在
    /// [`AppState::blocking`] 里读好再传进来 —— 本函数在 async 路径上，
    /// 不能自己同步读盘）。读失败传 `None`，本轮就不注入项目规则。
    pub fn start_turn(
        self: &Arc<Self>,
        session_id: SessionId,
        text: String,
        config: ProviderConfig,
        sandbox: SandboxConfig,
        workspace: Arc<Workspace>,
        project_rules: Option<String>,
    ) -> Result<(), HbotError> {
        if text.trim().is_empty() {
            return Err(HbotError::invalid("agent_send: text 不能为空"));
        }

        let session = self.sessions.get_or_create(session_id);
        // 忙闲检查 + 追加用户消息是原子的；被拒时这里返回，会话状态未变。
        let (cancel, history) = session.begin_turn(&text)?;

        // 从这里开始，任何提前返回都要把会话复位（否则 busy 永久为真）。
        let provider = match (self.provider_factory)(&config) {
            Ok(provider) => provider,
            Err(error) => {
                session.end_turn(None, cancel.is_cancelled());
                return Err(error);
            }
        };

        // 注册表带命令白名单：空清单 = 任何程序都拒（fail-closed）。清单只放具体程序，
        // 不放 `cmd`/`sh` 之类的解释器（`docs/adr/0003-command-isolation.md` §5）。
        // 运行时插件：项目 `.hbot/plugins` 里启用的声明式工具，与内置工具进同一张表，
        // 因而同样走参数 → 沙箱 → 审批 → 审计。command 插件共用命令白名单；node 插件
        // 用独立的 `pluginNode`（见 `SandboxConfig::node_program`），不会把 node 放回
        // `run_command` 的白名单。
        let registry = Arc::new(self.tool_registry(&workspace, &sandbox));
        let system_prompt = build_system_prompt(
            &registry,
            &workspace,
            sandbox.mode(),
            config.max_steps(),
            project_rules,
        );
        // 设备能力的两层接线（`docs/09-device-capability.md` §4），缺一层都等于没判：
        //
        // 1. **声明层**：`hbot.json` 的 `permissions.device.sub` —— 这份项目代码有没有资格
        //    要这一类能力。闸只存项目根，每次 `authorize` 重读清单（改清单立刻生效）。
        // 2. **执行层**：当前平台的设备后端。它只执行、不判断（判据在声明层与 `DeviceGate`）。
        //
        //    但 Agent 侧的执行层**不是裸后端**：包一层
        //    [`crate::app::device::agent_backend::SessionScopedBackend`]，每次调用先问
        //    "这一刻有没有生效的授权"。理由见该类型文档：声明层只答"代码有没有资格要"，
        //    撤销/到期也必须能停住 Agent，否则"限时会话 + 一键撤销"只对一半消费者有效。
        //    没装配登记表时**什么都不装** → `read_screen` 报"没有装配设备后端"（fail-closed）。
        //
        // 项目根与 `AppState::project_root()` 是同一个值（`Workspace::root()`）；这里拿不到
        // `AppState`，所以按本函数的 `workspace` 参数取，不另存一份全局状态。
        let project_root = workspace.root().to_path_buf();
        let mut gateway = ToolGateway::new(
            registry,
            Arc::clone(&workspace),
            sandbox.mode(),
            Arc::clone(&self.approval_store),
            Arc::new(TracingAudit),
        )
        .with_edit_proposer(Arc::clone(self) as Arc<dyn EditProposer>)
        .with_command_runner(Arc::new(hbot_command::PlatformRunner::system()))
        .with_capability_gate(Arc::new(
            crate::app::device::capabilities::ManifestCapabilityGate::new(project_root),
        ));
        if let Some(registry) = &self.device {
            let backend =
                SessionScopedBackend::new(Arc::new(hbot_device::platform_backend()), registry);
            gateway = gateway.with_device(Arc::new(backend) as Arc<dyn hbot_core::DeviceBackend>);
        }
        let approver = approvals::SessionApprover::new(
            Arc::clone(&self.approvals),
            Arc::clone(&self.ids),
            Arc::clone(&self.events),
            session_id,
            cancel.clone(),
        );
        let sink = EventTurnSink::new(
            Arc::clone(&self.events),
            session_id,
            Arc::clone(&session),
            Arc::clone(&self.clock),
            Arc::clone(&self.run_log),
        );
        let turn_config = TurnConfig::new(config.model()).with_max_steps(config.max_steps());
        let session_id_for_task = session_id;
        // 自动回灌文本由 Web 侧 `autoRepairPrompt` 生成，带“自动回灌第 N/2 轮”；
        // 这是 Agent 修复尝试的唯一入口标记。只记次数，不落正文。
        let repair_attempt = text.contains("自动回灌第");
        let metrics = self.metrics.clone();
        if repair_attempt && let Some(metrics) = &metrics {
            metrics.record(None, hbot_store::METRIC_AGENT_REPAIR_ATTEMPT, 1);
        }

        // 回合开始的唯一信号。必须在 spawn 之前发出：spawn 后任务可能瞬间失败并
        // 先发 finished，UI 会看到“先结束后开始”的倒序。
        self.events.send(Event::AgentTurn {
            session_id,
            state: AgentTurnState::Running,
            error: None,
        });

        tokio::spawn(async move {
            run_turn_task(
                session,
                session_id_for_task,
                provider,
                gateway,
                approver,
                sink,
                history,
                system_prompt,
                turn_config,
                cancel,
                metrics,
                repair_attempt,
            )
            .await;
        });

        Ok(())
    }
}

/// 一轮任务的实体：跑循环、翻事件、收尾。
#[allow(clippy::too_many_arguments)]
async fn run_turn_task(
    session: Arc<SessionState>,
    session_id: SessionId,
    provider: Box<dyn Provider>,
    gateway: ToolGateway,
    approver: approvals::SessionApprover,
    mut sink: EventTurnSink,
    history: Vec<ChatMessage>,
    system_prompt: String,
    config: TurnConfig,
    cancel: hbot_agent::CancellationToken,
    metrics: Option<Arc<crate::app::metrics::MetricSink>>,
    repair_attempt: bool,
) {
    let guard = TurnGuard::new(&session);
    let input = TurnInput {
        session_id,
        system_prompt,
        messages: history.clone(),
    };

    let outcome = run_turn(
        provider.as_ref(),
        &gateway,
        input,
        &config,
        &mut sink,
        &cancel,
        &approver,
    )
    .await;

    match outcome {
        Ok(outcome) => {
            // 非流式 provider 一条增量都没发：把最终文本补成一条 delta，UI 才看得见。
            if !sink.emitted_text() && !outcome.text.is_empty() {
                sink.emit_delta(&outcome.text);
            }
            guard.finish(without_system(outcome.messages), false);
            sink.emit_turn(AgentTurnState::Finished, None);
            if repair_attempt && let Some(metrics) = &metrics {
                metrics.record(None, hbot_store::METRIC_AGENT_REPAIR_SUCCESS, 1);
            }
        }
        Err(error) => {
            let cancelled = cancel.is_cancelled();
            let state = if cancelled {
                AgentTurnState::Cancelled
            } else {
                AgentTurnState::Failed
            };
            let note = if cancelled {
                "（本轮已取消）".to_string()
            } else {
                format!("（本轮失败：{error}）")
            };
            if cancelled {
                tracing::info!(session_id = %session_id, "agent turn cancelled");
                sink.log_cancel();
            } else {
                tracing::warn!(session_id = %session_id, error = %error, "agent turn failed");
                // 失败必须留痕：`logs_tail` 里一行，脱敏见 `log::turn_failure_line`。
                sink.log_failure(&error.to_string());
            }
            // 失败/取消也要让 UI 看见一句话，不能静默结束。
            sink.emit_delta(&note);
            // 历史以"本轮输入"为底（里面有刚追加的用户消息），再补上已经流出来的
            // 半截回答 —— 不能拿 sink 的文本反手覆盖整个会话历史，那会把用户消息
            // 和之前所有轮次一起丢掉。
            let mut kept = without_system(history);
            kept.extend(sink.take_messages());
            guard.finish(kept, cancelled);
            let event_error = if cancelled {
                None
            } else {
                Some(error.to_string())
            };
            sink.emit_turn(state, event_error);
        }
    }
}

/// 去掉 system 消息（每轮由 `run_turn` 重新拼），避免历史里重复累积。
fn without_system(messages: Vec<ChatMessage>) -> Vec<ChatMessage> {
    messages
        .into_iter()
        .filter(|message| !matches!(message, ChatMessage::System { .. }))
        .collect()
}
