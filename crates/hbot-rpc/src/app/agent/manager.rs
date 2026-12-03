use std::path::PathBuf;
use std::sync::Arc;

use hbot_agent::provider::{AnthropicProvider, LlmProvider};
use hbot_agent::{
    ApprovalStore, AuditEvent, AuditSink, EditProposer, OpenAiProvider, ProposedEdit, Provider,
    ReqwestTransport,
};
use hbot_core::{Clock, EditId, HbotError, IdGenerator, SessionId};

use crate::app::EventBus;
use crate::dto::{DiffHunk, EditFile, Event};

use super::AgentManager;
use super::approvals::ApprovalInbox;
use super::config::{ProviderConfig, SandboxConfig, SessionRetentionConfig};
use super::edits::{EditRegistry, PendingEdit};
#[cfg(test)]
use super::log::NullRunLogSink;
use super::log::RunLogSink;
use super::session::SessionRegistry;

/// 配置来源（测试可固定为某个配置或缺配置）。
///
/// `Fixed` / `Fail` 只有测试装配会构造——生产永远走 `Resolve`。保留在同一个枚举里
/// （而不是 `cfg(test)` 分支）是为了让 `resolve_config` 只有一条实现路径。
#[derive(Clone)]
#[allow(dead_code)]
pub(super) enum ConfigSource {
    /// 环境变量 → `<data_dir>/agent.json`。
    Resolve,
    /// 固定配置（测试用：不碰进程环境）。
    Fixed(ProviderConfig),
    /// 固定失败（测试用：验证 `-32002` 直通到命令层）。
    Fail(HbotError),
}

/// 建 provider 的工厂。生产装配用 [`default_provider_factory`]，测试注入假 provider。
pub type ProviderFactory =
    dyn Fn(&ProviderConfig) -> Result<Box<dyn Provider>, HbotError> + Send + Sync;

/// 默认工厂：真实 `reqwest` 传输 + 按 [`ProviderConfig::provider`] 选的 SSE 客户端。
///
/// **不跨 provider 重试**：选了哪条就走哪条，失败如实上报（`AGENTS.md` §0.8 —— 悄悄
/// 换一个上游会让"已发送"变成谎话，也让排障时看到的是另一个端点的错误）。
pub fn default_provider_factory(config: &ProviderConfig) -> Result<Box<dyn Provider>, HbotError> {
    let transport = ReqwestTransport::new().map_err(HbotError::from)?;
    match config.provider() {
        LlmProvider::OpenAi => Ok(Box::new(OpenAiProvider::new(
            config.base_url(),
            config.api_key(),
            transport,
        ))),
        LlmProvider::Anthropic => Ok(Box::new(AnthropicProvider::new(
            config.base_url(),
            config.api_key(),
            transport,
        ))),
    }
}

impl AgentManager {
    /// 生产装配。`run_log` 由 `AppState::open` 注入。
    pub(crate) fn new(
        data_dir: PathBuf,
        events: Arc<EventBus>,
        ids: Arc<dyn IdGenerator>,
        clock: Arc<dyn Clock>,
        run_log: Arc<dyn RunLogSink>,
        metrics: Option<Arc<crate::app::metrics::MetricSink>>,
    ) -> Self {
        let sessions = SessionRegistry::load(data_dir.clone(), Arc::clone(&clock));
        // 保留策略是显式 opt-in：`agent.json` 没写 `maxSessions` / `maxSessionAgeDays`
        // 时一个字都不删。启动时清理一次，避免把"打开列表"变成隐式删除。
        match SessionRetentionConfig::resolve(&data_dir) {
            Ok(Some(retention)) => {
                match sessions.prune_sessions(retention.max_count, retention.max_age_days, false) {
                    Ok(result) if !result.removed.is_empty() => {
                        tracing::info!(
                            removed = result.removed.len(),
                            candidates = result.candidates,
                            skipped_busy = result.skipped_busy,
                            "按 agent.json 的会话保留策略清理了旧会话"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(error = %error, "会话保留清理失败，保留原文件");
                    }
                }
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(error = %error, "会话保留配置无效，跳过自动清理");
            }
        }
        Self {
            data_dir,
            events,
            ids,
            clock,
            sessions,
            edits: EditRegistry::new(),
            approvals: Arc::new(ApprovalInbox::new()),
            approval_store: Arc::new(ApprovalStore::new()),
            config_source: ConfigSource::Resolve,
            provider_factory: Box::new(default_provider_factory),
            run_log,
            device: None,
            metrics,
            custom_bots: std::sync::RwLock::new(None),
            bot_dev: std::sync::RwLock::new(None),
            bot_admin: std::sync::RwLock::new(None),
            project: std::sync::RwLock::new(None),
        }
    }

    /// 接线项目创建工具面（组合根在 `Arc::new(AppState)` 之后调用）。
    pub(crate) fn set_project(&self, control: Arc<dyn super::project::ProjectControl>) {
        *self
            .project
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(control);
    }

    /// 当前项目创建控制端口；未接线时为 `None`（工具不注册）。
    pub(crate) fn project(&self) -> Option<Arc<dyn super::project::ProjectControl>> {
        self.project
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 接线 Bot 管理工具面（组合根在 `Arc::new(AppState)` 之后调用）。
    pub(crate) fn set_bot_admin(&self, control: Arc<dyn super::bot_admin::BotAdminControl>) {
        *self
            .bot_admin
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(control);
    }

    /// 当前 Bot 管理工具端口；未接线时为 `None`（工具不注册）。
    pub(crate) fn bot_admin(&self) -> Option<Arc<dyn super::bot_admin::BotAdminControl>> {
        self.bot_admin
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 接线 Bot 开发/诊断工具面（组合根在 `Arc::new(AppState)` 之后调用）。
    pub(crate) fn set_bot_dev(&self, control: Arc<dyn super::bot_dev::BotDevControl>) {
        *self
            .bot_dev
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(control);
    }

    /// 当前 Bot 开发工具端口；未接线时为 `None`（工具不注册）。
    pub(crate) fn bot_dev(&self) -> Option<Arc<dyn super::bot_dev::BotDevControl>> {
        self.bot_dev
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 接线自定义 Bot 工具面（组合根在 `Arc::new(AppState)` 之后调用）。
    pub(crate) fn set_custom_bots(&self, control: Arc<dyn super::custom_bots::CustomBotControl>) {
        *self
            .custom_bots
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(control);
    }

    /// 当前自定义 Bot 控制端口；未接线时为 `None`（工具不注册）。
    pub(crate) fn custom_bots(&self) -> Option<Arc<dyn super::custom_bots::CustomBotControl>> {
        self.custom_bots
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 注入设备授权登记表（生产装配由 `AppState::open` 调用）。
    ///
    /// 不注入时 Agent 侧没有设备能力：`read_screen` 会返回"没有装配设备后端"，
    /// 而不是绕过会话判据去读屏 —— 装配缺失必须 fail-closed。
    #[must_use]
    pub fn with_device_registry(
        mut self,
        registry: Arc<crate::app::device::DeviceRegistry>,
    ) -> Self {
        self.device = Some(registry);
        self
    }

    /// 当前 `RunLog` 落点（测试与诊断用）。
    #[cfg(test)]
    pub(crate) fn run_log_sink(&self) -> &Arc<dyn RunLogSink> {
        &self.run_log
    }

    /// 测试装配：固定配置 + 假 provider + 记录审批的通道。
    #[cfg(test)]
    pub fn for_test(
        data_dir: PathBuf,
        events: Arc<EventBus>,
        ids: Arc<dyn IdGenerator>,
        clock: Arc<dyn Clock>,
        config: Result<ProviderConfig, HbotError>,
        provider_factory: Box<ProviderFactory>,
    ) -> Self {
        let config_source = match config {
            Ok(config) => ConfigSource::Fixed(config),
            Err(error) => ConfigSource::Fail(error),
        };
        Self {
            config_source,
            provider_factory,
            ..Self::new(data_dir, events, ids, clock, Arc::new(NullRunLogSink), None)
        }
    }

    /// 解析本轮 provider 配置（同步读文件：调用方在 async 上下文里走
    /// [`crate::app::AppState::blocking`]）。
    pub fn resolve_config(&self) -> Result<ProviderConfig, HbotError> {
        match &self.config_source {
            ConfigSource::Resolve => ProviderConfig::resolve(&self.data_dir),
            ConfigSource::Fixed(config) => Ok(config.clone()),
            ConfigSource::Fail(error) => Err(error.clone()),
        }
    }

    /// 解析沙箱档与命令白名单（`HBOT_SANDBOX` / `HBOT_COMMAND_ALLOW` / `agent.json`）。
    ///
    /// 与 [`Self::resolve_config`] 分开：模型配置缺失不该让"只读档"也解析失败，
    /// 反过来沙箱档写错也不该被说成"未配置模型"。两者都是同步读盘，调用方在
    /// `async fn` 里要走 [`crate::app::AppState::blocking`]。
    pub fn resolve_sandbox_config(&self) -> Result<SandboxConfig, HbotError> {
        SandboxConfig::resolve(&self.data_dir)
    }

    /// 最近会话列表（只读；按最后写入时间倒序）。
    pub fn session_summaries(&self, limit: usize) -> Vec<crate::dto::AgentSessionSummary> {
        self.sessions.summaries(limit)
    }

    /// 游标翻页（第一页传 `None`）。
    pub fn session_summaries_page(
        &self,
        limit: usize,
        cursor: Option<crate::dto::AgentSessionCursor>,
    ) -> Vec<crate::dto::AgentSessionSummary> {
        self.sessions.summaries_page(limit, cursor)
    }

    /// 按条数/天数清理旧会话；`dry_run=true` 只预演不删文件。
    pub fn prune_sessions(
        &self,
        max_count: Option<usize>,
        max_age_days: Option<u32>,
        dry_run: bool,
    ) -> Result<crate::dto::AgentSessionPruneResult, HbotError> {
        self.sessions
            .prune_sessions(max_count, max_age_days, dry_run)
    }

    /// 回放一个旧会话。
    pub fn session_view(&self, session_id: SessionId) -> Option<crate::dto::AgentSessionView> {
        self.sessions.view(session_id)
    }

    /// 删除一个会话的持久化文件；在跑的回合先取消。
    pub fn delete_session(&self, session_id: SessionId) -> Result<(), HbotError> {
        self.approvals.deny_all(session_id);
        self.sessions.delete(session_id)
    }

    /// 会话是否正在跑一轮（测试与诊断用）。
    pub fn is_busy(&self, session_id: SessionId) -> bool {
        self.sessions
            .get(session_id)
            .is_some_and(|session| session.is_busy())
    }

    /// 某会话的历史条数（测试与诊断用）。
    #[cfg(test)]
    pub(crate) fn history_len(&self, session_id: SessionId) -> usize {
        self.sessions
            .get(session_id)
            .map_or(0, |session| session.history_len())
    }

    /// 取消某一轮。
    ///
    /// 三件事一起做，缺一不可：
    /// 1. 置位取消令牌（provider / 工具 / HTTP 都看它）；
    /// 2. 把该会话所有等待中的审批按拒绝答复（否则回合卡在审批上）；
    /// 3. 什么都不做时也返回 `Ok`（取消是幂等的，UI 不该收到错误）。
    pub fn cancel(&self, session_id: SessionId) -> bool {
        let Some(session) = self.sessions.get(session_id) else {
            return false;
        };
        let cancelled = session.cancel_turn();
        self.approvals.deny_all(session_id);
        cancelled
    }

    /// 取消所有会话正在跑的回合，并关闭它们的审批通道（换项目时调用）。
    pub fn cancel_all(&self) -> usize {
        let cancelled = self.sessions.cancel_all();
        for session_id in self.sessions.ids() {
            self.approvals.deny_all(session_id);
        }
        cancelled
    }

    /// 丢弃全部待审编辑（换项目时调用：旧项目的 Diff 不该写进新项目）。
    pub fn clear_edits(&self) {
        self.edits.clear();
    }

    /// 落一次审批答复。
    pub fn resolve_approval(
        &self,
        approval_id: hbot_core::ApprovalId,
        decision: hbot_core::ApprovalDecision,
        always: bool,
    ) -> Result<(), HbotError> {
        self.approvals.resolve(approval_id, decision, always)
    }

    /// 取一条待审编辑（不删除）。
    pub fn peek_edit(&self, edit_id: EditId) -> Result<PendingEdit, HbotError> {
        self.edits
            .get(edit_id)
            .ok_or_else(|| HbotError::not_found("edit", edit_id.to_string()))
    }

    /// 丢弃一条待审编辑。
    pub fn drop_edit(&self, edit_id: EditId) -> Result<(), HbotError> {
        self.edits
            .remove(edit_id)
            .map(|_| ())
            .ok_or_else(|| HbotError::not_found("edit", edit_id.to_string()))
    }

    /// 删除一条已经落盘的编辑（`edit_apply` 成功后调用）。
    pub fn forget_edit(&self, edit_id: EditId) {
        self.edits.remove(edit_id);
    }

    /// 待审编辑条数（测试与诊断用）。
    #[cfg(test)]
    pub(crate) fn pending_edits(&self) -> usize {
        self.edits.len()
    }

    /// 当前会话表的条数（诊断用）。
    #[cfg(test)]
    pub(crate) fn session_count(&self) -> usize {
        self.sessions.len()
    }
}

impl EditProposer for AgentManager {
    /// 登记待审编辑并推 `agent.diff`；**不写盘**。
    fn propose(
        &self,
        session_id: SessionId,
        call_id: &str,
        edit: ProposedEdit,
    ) -> Result<EditId, HbotError> {
        let edit_id = self.ids.edit_id();
        let path = edit.path.clone();
        let files = vec![EditFile {
            path,
            hunks: edit
                .hunks
                .iter()
                .map(|hunk| DiffHunk {
                    index: hunk.index,
                    old_start: hunk.old_start,
                    old_lines: hunk.old_lines,
                    new_start: hunk.new_start,
                    new_lines: hunk.new_lines,
                    lines: hunk.lines.clone(),
                })
                .collect(),
        }];

        // 先登记再推事件：UI 收到 `agent.diff` 后立刻 `edit_apply` 也能找到这条。
        self.edits
            .insert(edit_id, PendingEdit::from_proposal(session_id, edit));
        self.events.send(Event::AgentDiff { edit_id, files });
        tracing::debug!(
            session_id = %session_id,
            call_id,
            edit_id = %edit_id,
            "已登记待审编辑"
        );
        Ok(edit_id)
    }
}

/// 审计落点：只写 tracing，**不含工具参数**（参数里可能有文件内容或密钥）。
pub struct TracingAudit;

impl AuditSink for TracingAudit {
    fn record(&self, event: &AuditEvent) {
        // 刻意不打印 `event.key` 的规范化参数：那是完整动作，可能含正文。
        tracing::debug!(
            session_id = %event.session_id,
            call_id = event.call_id.as_str(),
            tool = event.tool.as_str(),
            sandbox = event.sandbox.as_str(),
            outcome = event.outcome.as_str(),
            duration_ms = event.duration_ms,
            "tool audit"
        );
    }
}
