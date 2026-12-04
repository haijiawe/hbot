//! 群管动作端口：把沙箱的 `ctx.group.perform` 接到当前 Bot 的 supervisor。
//!
//! 装配顺序有一个死结：`SandboxHandlerConfig` 要在 `Supervisor` 之前构造（它要作为
//! handler 传给 `SupervisorDeps`），而群管动作只能由 supervisor 的适配器执行。
//! 解法是一个**晚绑定**端口：先把一个空壳装进沙箱，等 supervisor 建好后再把
//! `BotHandle` 塞进去。绑定发生在 `run_lifecycle(Start)` 之前，所以 `onStart` 里
//! 就能用；没绑定之前调用会得到 `HBOT_GROUP_UNAVAILABLE`，不是静默成功。

use std::sync::{Mutex, PoisonError};

use hbot_bot::BotHandle;
use hbot_core::{
    GroupActionError, GroupActionFuture, GroupActionRequest, GroupActionSink,
    GroupApprovalStrategySink, GroupBlacklistFuture, GroupJoinRequestFuture, GroupMemberFuture,
    GroupQueryError, GroupQuerySink, JoinApprovalStrategyCommand, JoinApprovalStrategyFuture,
};

/// 晚绑定的群管端口。
#[derive(Default)]
pub struct LateGroupSink {
    handle: Mutex<Option<BotHandle>>,
}

impl std::fmt::Debug for LateGroupSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LateGroupSink")
            .field(
                "bound",
                &self.handle.lock().map(|h| h.is_some()).unwrap_or(false),
            )
            .finish()
    }
}

impl LateGroupSink {
    /// 绑定当前 Bot 的 supervisor 句柄（启动流程里只调一次）。
    pub fn bind(&self, handle: BotHandle) {
        *self.handle.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
    }
}

impl GroupActionSink for LateGroupSink {
    fn perform<'a>(&'a self, request: &'a GroupActionRequest) -> GroupActionFuture<'a> {
        Box::pin(async move {
            let handle = self
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .ok_or_else(|| GroupActionError::Unavailable {
                    reason: "群管端口尚未绑定到运行中的 Bot（启动流程还没走到 supervisor）".into(),
                })?;
            handle.group_action(request).await
        })
    }
}

impl GroupQuerySink for LateGroupSink {
    fn list_join_requests<'a>(
        &'a self,
        conversation: &'a str,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> GroupJoinRequestFuture<'a> {
        Box::pin(async move {
            let handle = self
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .ok_or_else(|| GroupQueryError::Unavailable {
                    reason: "群列表查询端口尚未绑定到运行中的 Bot（启动流程还没走到 supervisor）"
                        .into(),
                })?;
            handle.list_join_requests(conversation, cursor, limit).await
        })
    }

    fn list_blacklist<'a>(
        &'a self,
        conversation: &'a str,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> GroupBlacklistFuture<'a> {
        Box::pin(async move {
            let handle = self
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .ok_or_else(|| GroupQueryError::Unavailable {
                    reason: "群列表查询端口尚未绑定到运行中的 Bot（启动流程还没走到 supervisor）"
                        .into(),
                })?;
            handle.list_blacklist(conversation, cursor, limit).await
        })
    }

    fn list_members<'a>(
        &'a self,
        conversation: &'a str,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> GroupMemberFuture<'a> {
        Box::pin(async move {
            let handle = self
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .ok_or_else(|| GroupQueryError::Unavailable {
                    reason: "群成员查询端口尚未绑定到运行中的 Bot（启动流程还没走到 supervisor）"
                        .into(),
                })?;
            handle.list_members(conversation, cursor, limit).await
        })
    }
}

impl GroupApprovalStrategySink for LateGroupSink {
    fn execute<'a>(
        &'a self,
        command: &'a JoinApprovalStrategyCommand,
    ) -> JoinApprovalStrategyFuture<'a> {
        Box::pin(async move {
            let handle = self
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .ok_or_else(|| GroupQueryError::Unavailable {
                    reason:
                        "入群自动审批策略端口尚未绑定到运行中的 Bot（启动流程还没走到 supervisor）"
                            .into(),
                })?;
            handle.join_approval_strategy(command).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbot_core::GroupActionKind;

    /// 绑定之前必须明确报“不可用”，不能假装成功：`onStart` 之前若有人调用，
    /// 用户要看到确定的失败，而不是一条静默丢掉的动作。
    #[tokio::test]
    async fn unbound_sink_reports_unavailable() {
        let sink = LateGroupSink::default();
        let request = GroupActionRequest::new("30001", GroupActionKind::Mute)
            .with_user("20001")
            .with_duration_seconds(60);
        assert!(matches!(
            sink.perform(&request).await,
            Err(GroupActionError::Unavailable { .. })
        ));
        assert!(matches!(
            sink.list_join_requests("30001", None, 20).await,
            Err(GroupQueryError::Unavailable { .. })
        ));
        assert!(matches!(
            sink.list_blacklist("30001", None, 20).await,
            Err(GroupQueryError::Unavailable { .. })
        ));
        assert!(matches!(
            sink.list_members("30001", None, 20).await,
            Err(GroupQueryError::Unavailable { .. })
        ));
    }
}
