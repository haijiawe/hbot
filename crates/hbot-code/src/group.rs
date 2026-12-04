//! 群管能力（`ctx.group.perform`）的宿主侧闸门。
//!
//! 适配器负责“怎么调平台”，这里负责“项目有没有资格调、参数对不对、宿主有没有
//! 装配出口”。三件事分开的原因与 `send` / `jobs` 相同：能力声明在清单里，
//! 参数校验在领域层，真正的平台句柄在组合根，任何一层都不替另一层做决定。

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use hbot_core::{
    CreateJoinApprovalStrategy, GroupActionError, GroupActionKind, GroupActionRequest,
    GroupActionSink, GroupApprovalStrategySink, GroupBlacklistPage, GroupJoinRequestPage,
    GroupMemberPage, GroupQueryError, GroupQuerySink, JoinApprovalStrategyCommand,
    JoinApprovalStrategyCreated, JoinApprovalStrategyOutcome, JoinApprovalStrategyPage,
    JoinApprovalStrategyUpdated, JoinApprovalWhitelistResult, UpdateJoinApprovalStrategy,
    UpdateJoinApprovalWhitelist, validate_create_join_approval_strategy, validate_group_action,
    validate_group_blacklist_query, validate_group_member_query,
    validate_join_approval_strategy_id, validate_join_approval_strategy_query,
    validate_join_approval_whitelist, validate_join_request_query,
    validate_update_join_approval_strategy,
};

/// 一个 Bot 项目的群管动作面。
///
/// `declared` 来自 `hbot.json` 的 `capabilities.group`；`sink` 是组合根接进来的
/// 适配器出口。两者都缺时按“没声明”优先报错 —— 用户先去改清单，而不是去查
/// 为什么适配器没装。
///
/// 内部用 `Mutex` 而不是让调用方重建整个槽：宿主在运行中可以换清单（重新扫描
/// `hbot.json`），worker 侧还握着同一个 `Arc`。
pub struct GroupSlot {
    declared: Mutex<BTreeSet<GroupActionKind>>,
    sink: Mutex<Option<Arc<dyn GroupActionSink>>>,
    query_sink: Mutex<Option<Arc<dyn GroupQuerySink>>>,
    approval_sink: Mutex<Option<Arc<dyn GroupApprovalStrategySink>>>,
}

impl std::fmt::Debug for GroupSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupSlot")
            .field("declared", &*lock(&self.declared))
            .field("has_sink", &lock(&self.sink).is_some())
            .field("has_query_sink", &lock(&self.query_sink).is_some())
            .field("has_approval_sink", &lock(&self.approval_sink).is_some())
            .finish()
    }
}

impl GroupSlot {
    /// 构造一个群管槽位；`sink = None` 表示宿主没装平台动作出口。
    #[must_use]
    pub fn new(
        declared: Vec<GroupActionKind>,
        sink: Option<Arc<dyn GroupActionSink>>,
        query_sink: Option<Arc<dyn GroupQuerySink>>,
    ) -> Self {
        Self {
            declared: Mutex::new(declared.into_iter().collect()),
            sink: Mutex::new(sink),
            query_sink: Mutex::new(query_sink),
            approval_sink: Mutex::new(None),
        }
    }

    /// 装配机器人级入群自动审批策略端口。
    #[must_use]
    pub fn with_approval_sink(self, sink: Arc<dyn GroupApprovalStrategySink>) -> Self {
        *lock(&self.approval_sink) = Some(sink);
        self
    }

    /// 运行中替换自动审批策略端口。
    pub fn install_approval_sink(&self, sink: Arc<dyn GroupApprovalStrategySink>) {
        *lock(&self.approval_sink) = Some(sink);
    }

    /// 装（或清空）自动审批策略端口；热重载时与其它端口一起换。
    pub fn set_approval_sink(&self, sink: Option<Arc<dyn GroupApprovalStrategySink>>) {
        *lock(&self.approval_sink) = sink;
    }

    /// 替换白名单与端口（运行中改清单 / 重连适配器都走这里）。
    pub fn set(
        &self,
        declared: Vec<GroupActionKind>,
        sink: Option<Arc<dyn GroupActionSink>>,
        query_sink: Option<Arc<dyn GroupQuerySink>>,
    ) {
        *lock(&self.declared) = declared.into_iter().collect();
        *lock(&self.sink) = sink;
        *lock(&self.query_sink) = query_sink;
    }

    /// 项目是否声明了任何群管动作。
    #[must_use]
    pub fn is_declared(&self) -> bool {
        !lock(&self.declared).is_empty()
    }

    /// 项目是否声明了某个具体动作。
    #[must_use]
    pub fn allows(&self, action: GroupActionKind) -> bool {
        lock(&self.declared).contains(&action)
    }

    /// 已声明的动作（按种类排序，便于生成 dts / UI）。
    #[must_use]
    pub fn declared(&self) -> Vec<GroupActionKind> {
        lock(&self.declared).iter().copied().collect()
    }

    /// 校验并执行一条群管动作。
    pub async fn perform(&self, request: &GroupActionRequest) -> Result<(), GroupActionError> {
        let declared = lock(&self.declared).clone();
        if declared.is_empty() {
            return Err(GroupActionError::NotDeclared);
        }
        if !declared.contains(&request.action) {
            return Err(GroupActionError::Denied {
                action: request.action,
            });
        }
        validate_group_action(request)?;
        let sink = lock(&self.sink)
            .clone()
            .ok_or_else(|| GroupActionError::Unavailable {
                reason: "宿主没有装配群管出口（当前平台适配器不支持平台动作，或运行在无头模式）"
                    .into(),
            })?;
        sink.perform(request).await
    }

    /// 拉取一页入群申请。
    ///
    /// 查询本身不是处罚动作，但会读取申请人资料，所以只在项目声明了
    /// `approve_join` 或 `reject_join` 时放行；没有声明入群审批的项目不该顺手拿到
    /// 群成员申请列表。
    pub async fn list_join_requests(
        &self,
        conversation: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<GroupJoinRequestPage, GroupQueryError> {
        let declared = lock(&self.declared).clone();
        if declared.is_empty() {
            return Err(GroupQueryError::NotDeclared);
        }
        if !declared.contains(&GroupActionKind::ApproveJoin)
            && !declared.contains(&GroupActionKind::RejectJoin)
        {
            return Err(GroupQueryError::Denied {
                reason:
                    "查询入群申请需要先在 capabilities.group 声明 `approve_join` 或 `reject_join`"
                        .into(),
            });
        }
        let limit = validate_join_request_query(conversation, cursor, limit)?;
        let sink = lock(&self.query_sink)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "宿主没有装配入群申请查询出口（当前平台适配器不支持，或运行在无头模式）"
                    .into(),
            })?;
        sink.list_join_requests(conversation, cursor, limit).await
    }

    /// 拉取一页群黑名单。
    ///
    /// 只有声明了 `add_blacklist` 或 `remove_blacklist` 的项目才能查：黑名单里
    /// 是平台侧处罚对象，不能因为项目“有群管”就默认看到整份名单。
    pub async fn list_blacklist(
        &self,
        conversation: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<GroupBlacklistPage, GroupQueryError> {
        let declared = lock(&self.declared).clone();
        if declared.is_empty() {
            return Err(GroupQueryError::NotDeclared);
        }
        if !declared.contains(&GroupActionKind::AddBlacklist)
            && !declared.contains(&GroupActionKind::RemoveBlacklist)
        {
            return Err(GroupQueryError::Denied {
                reason:
                    "查询群黑名单需要先在 capabilities.group 声明 `add_blacklist` 或 `remove_blacklist`"
                        .into(),
            });
        }
        let limit = validate_group_blacklist_query(conversation, cursor, limit)?;
        let sink = lock(&self.query_sink)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "宿主没有装配群黑名单查询出口（当前平台适配器不支持，或运行在无头模式）"
                    .into(),
            })?;
        sink.list_blacklist(conversation, cursor, limit).await
    }

    /// 拉取一页群成员。
    ///
    /// 成员列表能枚举全群，所以只放给声明了 `kick` 的项目：踢人前要选目标，
    /// 这是该动作的必要前置；只声明撤回/禁言的项目不该顺手拿到整份名单。
    pub async fn list_members(
        &self,
        conversation: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<GroupMemberPage, GroupQueryError> {
        let declared = lock(&self.declared).clone();
        if declared.is_empty() {
            return Err(GroupQueryError::NotDeclared);
        }
        if !declared.contains(&GroupActionKind::Kick) {
            return Err(GroupQueryError::Denied {
                reason: "查询群成员列表需要先在 capabilities.group 声明 `kick`".into(),
            });
        }
        let limit = validate_group_member_query(conversation, cursor, limit)?;
        let sink = lock(&self.query_sink)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason: "宿主没有装配群成员查询出口（当前平台适配器不支持，或运行在无头模式）"
                    .into(),
            })?;
        sink.list_members(conversation, cursor, limit).await
    }

    /// 查询机器人级入群自动审批策略列表。
    pub async fn list_join_approval_strategies(
        &self,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<JoinApprovalStrategyPage, GroupQueryError> {
        self.require_approve_join()?;
        let limit = validate_join_approval_strategy_query(cursor, limit)?;
        let sink = self.approval_sink()?;
        let outcome = sink
            .execute(&JoinApprovalStrategyCommand::List {
                cursor: cursor.map(str::to_owned),
                limit,
            })
            .await?;
        match outcome {
            JoinApprovalStrategyOutcome::Page(page) => Ok(page),
            other => Err(unexpected_outcome("策略列表", &other)),
        }
    }

    /// 创建一条入群自动审批策略。
    pub async fn create_join_approval_strategy(
        &self,
        request: CreateJoinApprovalStrategy,
    ) -> Result<JoinApprovalStrategyCreated, GroupQueryError> {
        self.require_approve_join()?;
        let request = validate_create_join_approval_strategy(request)?;
        let sink = self.approval_sink()?;
        let outcome = sink
            .execute(&JoinApprovalStrategyCommand::Create(request))
            .await?;
        match outcome {
            JoinApprovalStrategyOutcome::Created(created) => Ok(created),
            other => Err(unexpected_outcome("创建策略", &other)),
        }
    }

    /// 修改一条入群自动审批策略。
    pub async fn update_join_approval_strategy(
        &self,
        request: UpdateJoinApprovalStrategy,
    ) -> Result<JoinApprovalStrategyUpdated, GroupQueryError> {
        self.require_approve_join()?;
        let request = validate_update_join_approval_strategy(request)?;
        let sink = self.approval_sink()?;
        let outcome = sink
            .execute(&JoinApprovalStrategyCommand::Update(request))
            .await?;
        match outcome {
            JoinApprovalStrategyOutcome::Updated(updated) => Ok(updated),
            other => Err(unexpected_outcome("修改策略", &other)),
        }
    }

    /// 删除一条入群自动审批策略。
    pub async fn delete_join_approval_strategy(
        &self,
        strategy_id: &str,
    ) -> Result<(), GroupQueryError> {
        self.require_approve_join()?;
        validate_join_approval_strategy_id(strategy_id)?;
        let sink = self.approval_sink()?;
        let outcome = sink
            .execute(&JoinApprovalStrategyCommand::Delete {
                strategy_id: strategy_id.trim().to_owned(),
            })
            .await?;
        match outcome {
            JoinApprovalStrategyOutcome::Deleted => Ok(()),
            other => Err(unexpected_outcome("删除策略", &other)),
        }
    }

    /// 对一条策略关联的所有群发起全量扫描。
    pub async fn execute_join_approval_strategy(
        &self,
        strategy_id: &str,
    ) -> Result<(), GroupQueryError> {
        self.require_approve_join()?;
        validate_join_approval_strategy_id(strategy_id)?;
        let sink = self.approval_sink()?;
        let outcome = sink
            .execute(&JoinApprovalStrategyCommand::Execute {
                strategy_id: strategy_id.trim().to_owned(),
            })
            .await?;
        match outcome {
            JoinApprovalStrategyOutcome::Executed => Ok(()),
            other => Err(unexpected_outcome("执行策略", &other)),
        }
    }

    /// 批量新增或删除策略白名单号码。
    pub async fn update_join_approval_whitelist(
        &self,
        request: UpdateJoinApprovalWhitelist,
    ) -> Result<JoinApprovalWhitelistResult, GroupQueryError> {
        self.require_approve_join()?;
        let request = validate_join_approval_whitelist(request)?;
        let sink = self.approval_sink()?;
        let outcome = sink
            .execute(&JoinApprovalStrategyCommand::UpdateWhitelist(request))
            .await?;
        match outcome {
            JoinApprovalStrategyOutcome::Whitelist(result) => Ok(result),
            other => Err(unexpected_outcome("修改白名单", &other)),
        }
    }

    /// 自动审批策略是“代替机器人审批入群”，所以只认 `approve_join`。
    fn require_approve_join(&self) -> Result<(), GroupQueryError> {
        let declared = lock(&self.declared).clone();
        if declared.is_empty() {
            return Err(GroupQueryError::NotDeclared);
        }
        if !declared.contains(&GroupActionKind::ApproveJoin) {
            return Err(GroupQueryError::Denied {
                reason: "管理入群自动审批策略需要先在 capabilities.group 声明 `approve_join`"
                    .into(),
            });
        }
        Ok(())
    }

    fn approval_sink(&self) -> Result<Arc<dyn GroupApprovalStrategySink>, GroupQueryError> {
        lock(&self.approval_sink)
            .clone()
            .ok_or_else(|| GroupQueryError::Unavailable {
                reason:
                    "宿主没有装配入群自动审批策略出口（当前平台适配器不支持，或运行在无头模式）"
                        .into(),
            })
    }
}

fn unexpected_outcome(expected: &str, outcome: &JoinApprovalStrategyOutcome) -> GroupQueryError {
    GroupQueryError::Failed {
        message: format!("宿主返回了错误的策略结果：期望{expected}，收到 {outcome:?}"),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbot_core::{
        GroupActionFuture, GroupBlacklistFuture, GroupBlacklistUser, GroupJoinRequest,
        GroupJoinRequestFuture, GroupMember, GroupMemberFuture, GroupMemberPage, GroupMemberRole,
    };
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingSink {
        seen: Mutex<Vec<GroupActionRequest>>,
    }

    impl GroupActionSink for RecordingSink {
        fn perform<'a>(&'a self, request: &'a GroupActionRequest) -> GroupActionFuture<'a> {
            self.seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(request.clone());
            Box::pin(async { Ok(()) })
        }
    }

    #[derive(Default)]
    struct RecordingQuerySink {
        seen: Mutex<Vec<(String, Option<String>, u32)>>,
        seen_blacklist: Mutex<Vec<(String, Option<String>, u32)>>,
        seen_members: Mutex<Vec<(String, Option<String>, u32)>>,
    }

    impl GroupQuerySink for RecordingQuerySink {
        fn list_join_requests<'a>(
            &'a self,
            conversation: &'a str,
            cursor: Option<&'a str>,
            limit: u32,
        ) -> GroupJoinRequestFuture<'a> {
            self.seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((conversation.to_owned(), cursor.map(str::to_owned), limit));
            Box::pin(async {
                Ok(GroupJoinRequestPage {
                    requests: vec![GroupJoinRequest {
                        request_id: "JOIN-1".into(),
                        user: "42".into(),
                        username: String::new(),
                        apply_at: String::new(),
                        apply_source: "self_apply".into(),
                        invited_by: None,
                        bot: false,
                        verify_method: None,
                        verify_message: None,
                        risk_tips: None,
                        review_qa: Vec::new(),
                    }],
                    next_cursor: String::new(),
                })
            })
        }

        fn list_blacklist<'a>(
            &'a self,
            conversation: &'a str,
            cursor: Option<&'a str>,
            limit: u32,
        ) -> GroupBlacklistFuture<'a> {
            self.seen_blacklist
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((conversation.to_owned(), cursor.map(str::to_owned), limit));
            Box::pin(async {
                Ok(GroupBlacklistPage {
                    users: vec![GroupBlacklistUser {
                        user: "42".into(),
                        username: String::new(),
                        union_id: None,
                        banned_at: String::new(),
                        bot: false,
                    }],
                    next_cursor: String::new(),
                })
            })
        }

        fn list_members<'a>(
            &'a self,
            conversation: &'a str,
            cursor: Option<&'a str>,
            limit: u32,
        ) -> GroupMemberFuture<'a> {
            self.seen_members
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((conversation.to_owned(), cursor.map(str::to_owned), limit));
            Box::pin(async {
                Ok(GroupMemberPage {
                    members: vec![GroupMember {
                        user: "42".into(),
                        username: "成员".into(),
                        role: GroupMemberRole::Member,
                        bot: Some(false),
                        union_id: None,
                        title: None,
                    }],
                    next_cursor: String::new(),
                })
            })
        }
    }

    #[derive(Default)]
    struct RecordingApprovalSink {
        seen: Mutex<Vec<JoinApprovalStrategyCommand>>,
        outcome: Mutex<Option<JoinApprovalStrategyOutcome>>,
    }

    impl GroupApprovalStrategySink for RecordingApprovalSink {
        fn execute<'a>(
            &'a self,
            command: &'a JoinApprovalStrategyCommand,
        ) -> hbot_core::JoinApprovalStrategyFuture<'a> {
            self.seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(command.clone());
            let outcome = self
                .outcome
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            Box::pin(async move {
                outcome.ok_or_else(|| GroupQueryError::Failed {
                    message: "测试没有预设策略结果".into(),
                })
            })
        }
    }

    fn approval_slot(sink: Arc<RecordingApprovalSink>) -> GroupSlot {
        GroupSlot::new(vec![GroupActionKind::ApproveJoin], None, None).with_approval_sink(sink)
    }

    #[tokio::test]
    async fn strategy_management_requires_approve_join_and_a_sink() {
        let empty = GroupSlot::new(Vec::new(), None, None);
        assert_eq!(
            empty.list_join_approval_strategies(None, None).await,
            Err(GroupQueryError::NotDeclared)
        );
        let denied = GroupSlot::new(vec![GroupActionKind::RejectJoin], None, None);
        assert!(matches!(
            denied.list_join_approval_strategies(None, None).await,
            Err(GroupQueryError::Denied { .. })
        ));
        let no_sink = GroupSlot::new(vec![GroupActionKind::ApproveJoin], None, None);
        assert!(matches!(
            no_sink.list_join_approval_strategies(None, None).await,
            Err(GroupQueryError::Unavailable { .. })
        ));
    }

    #[tokio::test]
    async fn strategy_list_reaches_sink_and_maps_outcome() {
        let sink = Arc::new(RecordingApprovalSink::default());
        *sink.outcome.lock().unwrap() = Some(JoinApprovalStrategyOutcome::Page(
            JoinApprovalStrategyPage {
                strategies: Vec::new(),
                next_cursor: "NEXT".into(),
            },
        ));
        let slot = approval_slot(sink.clone());
        let page = slot
            .list_join_approval_strategies(Some("CURSOR-1"), None)
            .await
            .expect("列表应当成功");
        assert_eq!(page.next_cursor, "NEXT");
        assert_eq!(
            *sink.seen.lock().unwrap(),
            vec![JoinApprovalStrategyCommand::List {
                cursor: Some("CURSOR-1".into()),
                limit: 20,
            }]
        );
    }

    #[tokio::test]
    async fn strategy_validation_precedes_sink() {
        let sink = Arc::new(RecordingApprovalSink::default());
        let slot = approval_slot(sink.clone());
        let error = slot
            .create_join_approval_strategy(CreateJoinApprovalStrategy {
                group_openids: vec!["OPENID-1".into()],
                group_ids: vec!["10001".into()],
                is_enable: true,
                expire_at: None,
                remark: None,
            })
            .await
            .expect_err("两个群选择器必须被拒绝");
        assert!(matches!(error, GroupQueryError::Invalid { .. }));
        assert!(sink.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn strategy_delete_and_execute_trim_ids() {
        let sink = Arc::new(RecordingApprovalSink::default());
        let slot = approval_slot(sink.clone());
        *sink.outcome.lock().unwrap() = Some(JoinApprovalStrategyOutcome::Deleted);
        slot.delete_join_approval_strategy("  S-1  ")
            .await
            .expect("删除应当成功");
        *sink.outcome.lock().unwrap() = Some(JoinApprovalStrategyOutcome::Executed);
        slot.execute_join_approval_strategy("  S-2  ")
            .await
            .expect("执行应当成功");
        assert_eq!(
            *sink.seen.lock().unwrap(),
            vec![
                JoinApprovalStrategyCommand::Delete {
                    strategy_id: "S-1".into()
                },
                JoinApprovalStrategyCommand::Execute {
                    strategy_id: "S-2".into()
                },
            ]
        );
    }

    #[tokio::test]
    async fn strategy_wrong_outcome_is_a_failure() {
        let sink = Arc::new(RecordingApprovalSink::default());
        *sink.outcome.lock().unwrap() = Some(JoinApprovalStrategyOutcome::Deleted);
        let slot = approval_slot(sink);
        assert!(matches!(
            slot.list_join_approval_strategies(None, None).await,
            Err(GroupQueryError::Failed { .. })
        ));
    }

    #[tokio::test]
    async fn strategy_whitelist_reaches_sink() {
        let sink = Arc::new(RecordingApprovalSink::default());
        *sink.outcome.lock().unwrap() = Some(JoinApprovalStrategyOutcome::Whitelist(
            JoinApprovalWhitelistResult {
                strategy_id: "S-1".into(),
                whitelist_user_count: 2,
                updated_at: "2026-12-04T00:00:00+08:00".into(),
            },
        ));
        let slot = approval_slot(sink.clone());
        let result = slot
            .update_join_approval_whitelist(UpdateJoinApprovalWhitelist {
                strategy_id: "S-1".into(),
                op: hbot_core::JoinApprovalGroupOp::Add,
                whitelist_users: vec!["12345".into()],
            })
            .await
            .expect("白名单修改应当成功");
        assert_eq!(result.whitelist_user_count, 2);
        assert!(matches!(
            sink.seen.lock().unwrap().first(),
            Some(JoinApprovalStrategyCommand::UpdateWhitelist(_))
        ));
    }

    #[tokio::test]
    async fn join_query_requires_a_join_action() {
        let slot = GroupSlot::new(vec![GroupActionKind::Mute], None, None);
        assert!(matches!(
            slot.list_join_requests("g1", None, None).await,
            Err(GroupQueryError::Denied { .. })
        ));
        let empty = GroupSlot::new(Vec::new(), None, None);
        assert_eq!(
            empty.list_join_requests("g1", None, None).await,
            Err(GroupQueryError::NotDeclared)
        );
    }

    #[tokio::test]
    async fn join_query_validates_before_touching_sink() {
        let sink = Arc::new(RecordingQuerySink::default());
        let slot = GroupSlot::new(vec![GroupActionKind::ApproveJoin], None, Some(sink.clone()));
        assert!(matches!(
            slot.list_join_requests("g1", None, Some(0)).await,
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(sink.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn join_query_defaults_limit_and_reaches_sink_once() {
        let sink = Arc::new(RecordingQuerySink::default());
        let slot = GroupSlot::new(vec![GroupActionKind::RejectJoin], None, Some(sink.clone()));
        let page = slot
            .list_join_requests("g1", Some("CURSOR-1"), None)
            .await
            .expect("查询应当成功");
        assert_eq!(page.requests.len(), 1);
        let seen = sink.seen.lock().unwrap();
        assert_eq!(
            *seen,
            vec![("g1".to_owned(), Some("CURSOR-1".to_owned()), 20)]
        );
    }

    #[tokio::test]
    async fn blacklist_query_requires_a_blacklist_action() {
        let slot = GroupSlot::new(vec![GroupActionKind::ApproveJoin], None, None);
        assert!(matches!(
            slot.list_blacklist("g1", None, None).await,
            Err(GroupQueryError::Denied { .. })
        ));
        let empty = GroupSlot::new(Vec::new(), None, None);
        assert_eq!(
            empty.list_blacklist("g1", None, None).await,
            Err(GroupQueryError::NotDeclared)
        );
    }

    #[tokio::test]
    async fn blacklist_query_reaches_sink_with_default_limit() {
        let sink = Arc::new(RecordingQuerySink::default());
        let slot = GroupSlot::new(
            vec![GroupActionKind::RemoveBlacklist],
            None,
            Some(sink.clone()),
        );
        let page = slot
            .list_blacklist("g1", Some("CURSOR-1"), None)
            .await
            .expect("查询应当成功");
        assert_eq!(page.users.len(), 1);
        assert!(sink.seen.lock().unwrap().is_empty());
        assert_eq!(
            *sink.seen_blacklist.lock().unwrap(),
            vec![("g1".to_owned(), Some("CURSOR-1".to_owned()), 20)]
        );
    }

    #[tokio::test]
    async fn blacklist_query_validates_before_touching_sink() {
        let sink = Arc::new(RecordingQuerySink::default());
        let slot = GroupSlot::new(
            vec![GroupActionKind::AddBlacklist],
            None,
            Some(sink.clone()),
        );
        assert!(matches!(
            slot.list_blacklist("g1", None, Some(101)).await,
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(sink.seen_blacklist.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn member_query_requires_kick_and_a_declaration() {
        let empty = GroupSlot::new(
            Vec::new(),
            None,
            Some(Arc::new(RecordingQuerySink::default())),
        );
        assert_eq!(
            empty.list_members("g1", None, None).await,
            Err(GroupQueryError::NotDeclared)
        );
        let recall_only = GroupSlot::new(
            vec![GroupActionKind::Recall],
            None,
            Some(Arc::new(RecordingQuerySink::default())),
        );
        assert!(matches!(
            recall_only.list_members("g1", None, None).await,
            Err(GroupQueryError::Denied { .. })
        ));
    }

    #[tokio::test]
    async fn member_query_reaches_sink_with_default_limit() {
        let sink = Arc::new(RecordingQuerySink::default());
        let slot = GroupSlot::new(vec![GroupActionKind::Kick], None, Some(sink.clone()));
        let page = slot
            .list_members("g1", Some("0"), None)
            .await
            .expect("查询应当成功");
        assert_eq!(page.members.len(), 1);
        assert_eq!(
            *sink.seen_members.lock().unwrap(),
            vec![("g1".to_owned(), Some("0".to_owned()), 20)]
        );
    }

    #[tokio::test]
    async fn member_query_validates_before_touching_sink() {
        let sink = Arc::new(RecordingQuerySink::default());
        let slot = GroupSlot::new(vec![GroupActionKind::Kick], None, Some(sink.clone()));
        assert!(matches!(
            slot.list_members("g1", None, Some(31)).await,
            Err(GroupQueryError::Invalid { .. })
        ));
        assert!(sink.seen_members.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn member_query_without_sink_is_unavailable() {
        let slot = GroupSlot::new(vec![GroupActionKind::Kick], None, None);
        assert!(matches!(
            slot.list_members("g1", None, None).await,
            Err(GroupQueryError::Unavailable { .. })
        ));
    }

    #[tokio::test]
    async fn undeclared_rejects_before_touching_sink() {
        let sink = Arc::new(RecordingSink::default());
        let slot = GroupSlot::new(Vec::new(), Some(sink.clone()), None);
        let request = GroupActionRequest::new("g1", GroupActionKind::Mute)
            .with_user("42")
            .with_duration_seconds(60);
        assert_eq!(
            slot.perform(&request).await,
            Err(GroupActionError::NotDeclared)
        );
        assert!(sink.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn action_not_in_allowlist_is_denied() {
        let sink = Arc::new(RecordingSink::default());
        let slot = GroupSlot::new(vec![GroupActionKind::Mute], Some(sink.clone()), None);
        let request = GroupActionRequest::new("g1", GroupActionKind::Kick).with_user("42");
        assert_eq!(
            slot.perform(&request).await,
            Err(GroupActionError::Denied {
                action: GroupActionKind::Kick
            })
        );
        assert!(sink.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn valid_action_reaches_sink_once() {
        let sink = Arc::new(RecordingSink::default());
        let slot = GroupSlot::new(
            vec![GroupActionKind::Mute, GroupActionKind::Recall],
            Some(sink.clone()),
            None,
        );
        let request = GroupActionRequest::new("g1", GroupActionKind::Mute)
            .with_user("42")
            .with_duration_seconds(60);
        assert!(slot.perform(&request).await.is_ok());
        let seen = sink.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0], request);
    }

    #[tokio::test]
    async fn invalid_request_does_not_reach_sink() {
        let sink = Arc::new(RecordingSink::default());
        let slot = GroupSlot::new(vec![GroupActionKind::Mute], Some(sink.clone()), None);
        let request = GroupActionRequest::new("g1", GroupActionKind::Mute).with_user("42");
        assert!(matches!(
            slot.perform(&request).await,
            Err(GroupActionError::Invalid { .. })
        ));
        assert!(sink.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn missing_sink_is_unavailable_after_validation() {
        let slot = GroupSlot::new(vec![GroupActionKind::Mute], None, None);
        let request = GroupActionRequest::new("g1", GroupActionKind::Mute)
            .with_user("42")
            .with_duration_seconds(60);
        assert!(matches!(
            slot.perform(&request).await,
            Err(GroupActionError::Unavailable { .. })
        ));
    }
}
