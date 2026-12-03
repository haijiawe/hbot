//! 群管能力（`ctx.group.perform`）的宿主侧闸门。
//!
//! 适配器负责“怎么调平台”，这里负责“项目有没有资格调、参数对不对、宿主有没有
//! 装配出口”。三件事分开的原因与 `send` / `jobs` 相同：能力声明在清单里，
//! 参数校验在领域层，真正的平台句柄在组合根，任何一层都不替另一层做决定。

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use hbot_core::{
    GroupActionError, GroupActionKind, GroupActionRequest, GroupActionSink, validate_group_action,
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
}

impl std::fmt::Debug for GroupSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupSlot")
            .field("declared", &*lock(&self.declared))
            .field("has_sink", &lock(&self.sink).is_some())
            .finish()
    }
}

impl GroupSlot {
    /// 构造一个群管槽位；`sink = None` 表示宿主没装平台动作出口。
    #[must_use]
    pub fn new(declared: Vec<GroupActionKind>, sink: Option<Arc<dyn GroupActionSink>>) -> Self {
        Self {
            declared: Mutex::new(declared.into_iter().collect()),
            sink: Mutex::new(sink),
        }
    }

    /// 替换白名单与端口（运行中改清单 / 重连适配器都走这里）。
    pub fn set(&self, declared: Vec<GroupActionKind>, sink: Option<Arc<dyn GroupActionSink>>) {
        *lock(&self.declared) = declared.into_iter().collect();
        *lock(&self.sink) = sink;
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
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbot_core::GroupActionFuture;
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

    #[tokio::test]
    async fn undeclared_rejects_before_touching_sink() {
        let sink = Arc::new(RecordingSink::default());
        let slot = GroupSlot::new(Vec::new(), Some(sink.clone()));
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
        let slot = GroupSlot::new(vec![GroupActionKind::Mute], Some(sink.clone()));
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
        let slot = GroupSlot::new(vec![GroupActionKind::Mute], Some(sink.clone()));
        let request = GroupActionRequest::new("g1", GroupActionKind::Mute).with_user("42");
        assert!(matches!(
            slot.perform(&request).await,
            Err(GroupActionError::Invalid { .. })
        ));
        assert!(sink.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn missing_sink_is_unavailable_after_validation() {
        let slot = GroupSlot::new(vec![GroupActionKind::Mute], None);
        let request = GroupActionRequest::new("g1", GroupActionKind::Mute)
            .with_user("42")
            .with_duration_seconds(60);
        assert!(matches!(
            slot.perform(&request).await,
            Err(GroupActionError::Unavailable { .. })
        ));
    }
}
