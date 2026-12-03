//! Agent 装配层：把 [`hbot_agent`] 的单循环接到 RPC 上。
//!
//! ## 这一层只做三件事
//!
//! 1. **配置**：读环境变量 / `agent.json`（[`config`]），缺配置就报 `-32002`；
//! 2. **会话**：内存里的历史、取消令牌、忙闲（`session`）；
//! 3. **接线**：每个 `agent_send` 起一个 tokio 任务跑 [`hbot_agent::run_turn`]，
//!    把流式增量、工具调用、步进翻成 [`crate::dto::Event`]，并把工具调用交给
//!    [`hbot_agent::ToolGateway`]（**唯一**授权路径，不在本层再判一次）。
//!
//! ## 为什么审批不在这一层判
//!
//! `docs/00-assessment.md` P0-7 与 `AGENTS.md` §0.6 都要求"审批判据只有一份"。
//! 网关负责：沙箱档 → 路径 realpath → 审批规则 → 执行 → 审计；本层只提供
//! [`hbot_agent::Approver`] 的传输实现（`approvals::SessionApprover`）与
//! [`hbot_agent::EditProposer`] 的登记实现（[`hbot_agent::EditProposer::propose`]）。
//!
//! ## 写入为什么不落盘
//!
//! Agent 的 `write_file` / `edit_file` 在网关里已经去掉"直接写"的通道（装配了
//! [`hbot_agent::EditProposer`] 时），本层把提案登记进 `EditRegistry` 并推 `agent.diff`；
//! 真正落盘只有在 `edit_apply` 时、带**提案时的基线哈希**发生一次（`-32003` 即
//! "文件已被别人改过"）。
//!
//! ## 可见性边界
//!
//! [`config`] 是外部输入契约；`AgentManager` 及 `approvals` / `edits` / `ledger`
//! / `session` / `log` / `prompt` / `sink` / `turn` 都是 crate 私有装配细节。
//! 外部只能通过 `AppState` 的只读查询（如 `agent_is_busy`）使用，不能另造状态表、
//! 审批通道或日志入口。

use std::path::PathBuf;
use std::sync::Arc;

use hbot_agent::ApprovalStore;
use hbot_core::{Clock, IdGenerator};

use crate::app::EventBus;

use manager::ConfigSource;

pub(crate) mod approvals;
pub(crate) mod bot_admin;
pub(crate) mod bot_dev;
pub mod config;
pub(crate) mod custom_bots;
pub(crate) mod edits;
pub(crate) mod ledger;
pub(crate) mod log;
pub(crate) mod project;
pub(crate) mod session;

mod manager;
mod prompt;
mod sink;
mod turn;

pub(crate) use approvals::ApprovalInbox;
pub use config::{ProviderConfig, SandboxConfig, normalize_base_url};
pub(crate) use edits::EditRegistry;
#[cfg(test)]
pub(crate) use log::NullRunLogSink;
pub(crate) use log::{RunLogSink, StoreRunLogSink};
pub use manager::{ProviderFactory, default_provider_factory};
pub(crate) use prompt::read_project_rules;
#[cfg(test)]
pub(crate) use prompt::{MAX_PROJECT_RULES_CHARS, PROJECT_RULES_FILE};
#[cfg(test)]
pub(crate) use session::SessionState;
pub(crate) use session::{SESSION_LIST_LIMIT, SessionRegistry};
#[cfg(test)]
pub(crate) use sink::EventTurnSink;

/// Agent 装配层：会话表、待审编辑、审批通道、provider 工厂。
pub(crate) struct AgentManager {
    data_dir: PathBuf,
    events: Arc<EventBus>,
    ids: Arc<dyn IdGenerator>,
    clock: Arc<dyn Clock>,
    sessions: SessionRegistry,
    edits: EditRegistry,
    approvals: Arc<ApprovalInbox>,
    approval_store: Arc<ApprovalStore>,
    config_source: ConfigSource,
    provider_factory: Box<ProviderFactory>,
    /// Agent 运行日志的落点（`logs` 表）。由装配方显式注入：Agent 会话没有 bot
    /// 归属，生产装配用 `StoreRunLogSink`（`bot_id = NULL`、`source = 'agent'`）。
    run_log: Arc<dyn RunLogSink>,
    /// 设备授权登记表。`None` = **没有设备能力**（工具表里的 `read_screen` 会诚实拒绝）。
    ///
    /// 为什么 Agent 也要这一层：`ToolGateway` 的 `Capability` 步只判"项目清单声明了没有"，
    /// 那是"代码有没有资格要"。撤销/到期必须也能停住 IDE 里的 Agent，
    /// 否则"限时会话 + 一键撤销"只对 bot 代码那一半消费者有效
    /// （实现见 [`crate::app::device::agent_backend::SessionScopedBackend`]）。
    device: Option<Arc<crate::app::device::DeviceRegistry>>,
    /// 本地指标写入端口（H-01）。`None` 只出现在不接指标的测试装配。
    metrics: Option<Arc<crate::app::metrics::MetricSink>>,
    /// 自定义 Bot 控制端口。`None` = 这个宿主没有接工具面（工具不注册）。
    ///
    /// 由组合根在 `Arc::new(AppState)` 之后显式接线（见
    /// [`crate::AppState::wire_agent_custom_bots`]）：端口里是 `Weak<AppState>`，
    /// 不能反过来让 `AppState` 拥有一个强引用。
    custom_bots: std::sync::RwLock<Option<Arc<dyn custom_bots::CustomBotControl>>>,
    /// Bot 开发/诊断工具端口。`None` = 宿主没有接这七个工具。
    bot_dev: std::sync::RwLock<Option<Arc<dyn bot_dev::BotDevControl>>>,
    /// Bot 管理工具端口（任意平台的列/建/改/起停/删）。`None` = 宿主没有接这六个工具。
    bot_admin: std::sync::RwLock<Option<Arc<dyn bot_admin::BotAdminControl>>>,
    /// 项目创建工具端口。`None` = 宿主没有接这一个工具。
    project: std::sync::RwLock<Option<Arc<dyn project::ProjectControl>>>,
}

impl AgentManager {
    /// 只读会话表（工坊工作窗口汇总 Agent 步骤用）。
    pub(crate) fn sessions(&self) -> &SessionRegistry {
        &self.sessions
    }
}

#[cfg(test)]
mod tests;
