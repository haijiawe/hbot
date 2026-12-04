//! 巡检设置与自动恢复的纯决策层。
//!
//! 设置落在项目根的 `.hbot/inspection.json`，是核心自有状态；普通文件写入仍被拒绝，
//! 这里只经 `Workspace::write_internal_file` 做原子写 + 乐观并发校验。
//!
//! 自动恢复的真实尝试由调用方（`handlers::inspection` 的常驻 tick 或测试）执行；
//! 本模块只回答“现在允许不允许、算第几次”，不自己起锅。

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use hbot_core::{BotId, HbotError, Timestamp};
use hbot_workspace::{Workspace, hash_bytes};
use serde_json::Value;

pub use crate::dto::{
    InspectionNotificationView, InspectionRecoveryView, InspectionSettingsPatch,
    InspectionSettingsView,
};

/// 巡检设置的相对路径（固定在项目根下）。
pub const SETTINGS_REL: &str = ".hbot/inspection.json";

/// 一次 tick 里对某个 Bot 的恢复决策。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryDecision {
    /// 现在不试（开关关、被排除、冷却未到、已有活动回合）。
    Skip,
    /// 已经用满次数，本次事件不再尝试。
    Exhausted,
    /// 可以尝试，`attempt` 是本次事件里的第几次（从 1 开始）。
    Attempt { attempt: u32 },
}

/// 内存里的恢复事件状态；不持久化“事件 id”。进程重启后从第 1 次重新计，
/// 但历史尝试仍完整留在 `inspection_recoveries` 里。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecoveryMemo {
    pub attempts: u32,
    pub last_attempt_at: Option<i64>,
}

impl RecoveryMemo {
    /// Bot 在冷却窗口之后仍然运行：说明这次事件已经过去，重新计次。
    pub fn observe_running(&mut self, now: i64, cooldown_sec: u64) {
        if self.attempts == 0 {
            return;
        }
        let cooldown_ms = i64::try_from(cooldown_sec.saturating_mul(1_000)).unwrap_or(i64::MAX);
        if self
            .last_attempt_at
            .is_some_and(|last| now.saturating_sub(last) >= cooldown_ms)
        {
            self.attempts = 0;
            self.last_attempt_at = None;
        }
    }
}

/// 判断现在能不能对这个 Bot 发起一次自动恢复。
///
/// `active_turn` 由调用方按运行快照的队列深度判断；不伪造 Agent 的忙碌状态。
pub fn decide_recovery(
    settings: &InspectionSettingsView,
    bot_id: &BotId,
    now: i64,
    active_turn: bool,
    memo: &RecoveryMemo,
) -> RecoveryDecision {
    let config = &settings.auto_recovery;
    if !config.enabled || settings.per_bot_disabled.contains(bot_id) {
        return RecoveryDecision::Skip;
    }
    if config.require_no_active_turn && active_turn {
        return RecoveryDecision::Skip;
    }
    if memo.attempts >= config.max_attempts {
        return RecoveryDecision::Exhausted;
    }
    let cooldown_ms = i64::try_from(config.cooldown_sec.saturating_mul(1_000)).unwrap_or(i64::MAX);
    if memo
        .last_attempt_at
        .is_some_and(|last| now.saturating_sub(last) < cooldown_ms)
    {
        return RecoveryDecision::Skip;
    }
    RecoveryDecision::Attempt {
        attempt: memo.attempts.saturating_add(1),
    }
}

/// 下一次允许尝试的时间；开关关闭、被排除或已用满时为 `None`。
pub fn next_recovery_at(
    settings: &InspectionSettingsView,
    bot_id: &BotId,
    memo: &RecoveryMemo,
) -> Option<Timestamp> {
    let config = &settings.auto_recovery;
    if !config.enabled
        || settings.per_bot_disabled.contains(bot_id)
        || memo.attempts >= config.max_attempts
    {
        return None;
    }
    let cooldown_ms = i64::try_from(config.cooldown_sec.saturating_mul(1_000)).ok()?;
    let next = memo.last_attempt_at?.saturating_add(cooldown_ms);
    Some(Timestamp::from_unix_millis(next))
}

/// 读设置；文件不存在返回默认值，`hash` 为空串。文件存在但无法解析时返回错误，
/// 不把损坏的配置悄悄替换成默认值。
pub fn read_settings(workspace: &Workspace) -> Result<InspectionSettingsView, HbotError> {
    let path = workspace.root().join(SETTINGS_REL);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(InspectionSettingsView::default());
        }
        Err(error) => {
            return Err(HbotError::internal(format!(
                "读巡检设置 `{}` 失败：{error}",
                path.display()
            )));
        }
    };
    let mut settings = parse_settings(&bytes, &path)?;
    settings.hash = hash_bytes(&bytes);
    validate_settings(&settings)?;
    Ok(settings)
}

fn parse_settings(bytes: &[u8], path: &Path) -> Result<InspectionSettingsView, HbotError> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(InspectionSettingsView::default());
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|error| {
        HbotError::invalid(format!(
            "`{}` 不是合法 JSON：{error}；拒绝用默认值覆盖",
            path.display()
        ))
    })?;
    let patch: InspectionSettingsPatch = serde_json::from_value(value).map_err(|error| {
        HbotError::invalid(format!(
            "`{}` 字段不合法：{error}；拒绝用默认值覆盖",
            path.display()
        ))
    })?;
    let mut settings = InspectionSettingsView::default();
    apply_patch(&mut settings, &patch);
    Ok(settings)
}

/// 合并 patch；`None` 字段保持原值。`maxLastActivityAgeSec = 0` 归一为 `None`。
pub fn apply_patch(settings: &mut InspectionSettingsView, patch: &InspectionSettingsPatch) {
    if let Some(value) = patch.error_threshold {
        settings.error_threshold = value;
    }
    if let Some(value) = patch.warning_threshold {
        settings.warning_threshold = value;
    }
    if let Some(value) = patch.max_last_activity_age_sec {
        settings.max_last_activity_age_sec = (value > 0).then_some(value);
    }
    if let Some(value) = patch.notify {
        settings.notify = value;
    }
    if let Some(value) = &patch.auto_recovery {
        settings.auto_recovery = value.clone();
    }
    if let Some(value) = &patch.per_bot_disabled {
        let mut seen = HashSet::new();
        settings.per_bot_disabled = value
            .iter()
            .copied()
            .filter(|bot_id| seen.insert(*bot_id))
            .collect();
    }
}

/// 写设置：先读当前文件（含 hash），合入 patch，再用旧 hash 做冲突检测。
///
/// `base_hash = None` 表示跳过冲突检测；`Some("")` 仅在“读的时候还没有文件”时有效，
/// 若此刻文件已存在则报冲突，不会覆盖别人刚写的配置。
pub fn write_settings(
    workspace: &Workspace,
    patch: &InspectionSettingsPatch,
    base_hash: Option<&str>,
) -> Result<InspectionSettingsView, HbotError> {
    let path = workspace.root().join(SETTINGS_REL);
    let current = match fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(HbotError::internal(format!(
                "读巡检设置 `{}` 失败：{error}",
                path.display()
            )));
        }
    };
    let current_hash = current.as_deref().map(hash_bytes);
    if let Some(expected) = base_hash {
        let actual = current_hash.as_deref().unwrap_or("");
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(HbotError::conflict(format!(
                "巡检设置已被修改（expected {expected}, found {actual}）；刷新后再改"
            )));
        }
    }
    let mut settings = match current.as_deref() {
        Some(bytes) => parse_settings(bytes, &path)?,
        None => InspectionSettingsView::default(),
    };
    apply_patch(&mut settings, patch);
    validate_settings(&settings)?;

    let mut value = serde_json::to_value(&settings)
        .map_err(|error| HbotError::internal(format!("巡检设置序列化失败：{error}")))?;
    if let Value::Object(map) = &mut value {
        map.remove("hash");
    }
    let text = serde_json::to_string_pretty(&value)
        .map_err(|error| HbotError::internal(format!("巡检设置格式化失败：{error}")))?;
    // 当前 hash 作为 expected：把“读-改-写”之间的变化也拦掉。
    let expected = current_hash.as_deref();
    let written = workspace.write_internal_file(Path::new(SETTINGS_REL), &text, expected)?;
    settings.hash = written.hash;
    Ok(settings)
}

/// 校验范围。返回的错误是用户可读的，不暴露内部状态。
pub fn validate_settings(settings: &InspectionSettingsView) -> Result<(), HbotError> {
    if !(1..=1_000).contains(&settings.error_threshold) {
        return Err(HbotError::invalid(format!(
            "errorThreshold={} 超出范围（1–1000）",
            settings.error_threshold
        )));
    }
    if !(1..=1_000).contains(&settings.warning_threshold) {
        return Err(HbotError::invalid(format!(
            "warningThreshold={} 超出范围（1–1000）",
            settings.warning_threshold
        )));
    }
    if settings
        .max_last_activity_age_sec
        .is_some_and(|value| value > 2_592_000)
    {
        return Err(HbotError::invalid(
            "maxLastActivityAgeSec 超过 30 天；请缩到 2592000 秒以内",
        ));
    }
    if !(1..=20).contains(&settings.auto_recovery.max_attempts) {
        return Err(HbotError::invalid(format!(
            "autoRecovery.maxAttempts={} 超出范围（1–20）",
            settings.auto_recovery.max_attempts
        )));
    }
    if !(5..=3_600).contains(&settings.auto_recovery.cooldown_sec) {
        return Err(HbotError::invalid(format!(
            "autoRecovery.cooldownSec={} 超出范围（5–3600）",
            settings.auto_recovery.cooldown_sec
        )));
    }
    if settings.per_bot_disabled.len() > 200 {
        return Err(HbotError::invalid("perBotDisabled 最多 200 个"));
    }
    Ok(())
}

/// 把恢复记录转成 UI 视图；`names` 里没有的 Bot 退回 id，不编造名字。
pub fn recovery_views(
    recoveries: &[hbot_store::InspectionRecovery],
    names: &std::collections::HashMap<BotId, String>,
) -> Vec<InspectionRecoveryView> {
    recoveries
        .iter()
        .map(|row| InspectionRecoveryView {
            bot_id: row.bot_id,
            name: names
                .get(&row.bot_id)
                .cloned()
                .unwrap_or_else(|| row.bot_id.to_string()),
            attempted_at: Timestamp::from_unix_millis(row.attempted_at),
            attempt: row.attempt,
            outcome: row.outcome.clone(),
            error: row.error.clone(),
            notified: row.notified,
        })
        .collect()
}

/// 把通知投递记录转成 UI 视图；`names` 里没有的 Bot 退回 id，不编造名字。
pub fn notification_views(
    notifications: &[hbot_store::InspectionNotification],
    names: &std::collections::HashMap<BotId, String>,
) -> Vec<InspectionNotificationView> {
    notifications
        .iter()
        .map(|row| InspectionNotificationView {
            bot_id: row.bot_id,
            name: names
                .get(&row.bot_id)
                .cloned()
                .unwrap_or_else(|| row.bot_id.to_string()),
            recovery_id: row.recovery_id.clone(),
            attempted_at: Timestamp::from_unix_millis(row.attempted_at),
            attempt: row.attempt,
            outcome: row.outcome.clone(),
            channel: row.channel.clone(),
            state: row.state.clone(),
            error: row.error.clone(),
        })
        .collect()
}

/// 自动恢复 tick 的间隔；与冷却默认 60 秒配合，决定“最多一分钟试一次”。
pub const TICK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);

/// 巡检常驻 tick 的生命周期器；启动/停止都可重入，重复 `start` 会先停旧任务。
#[derive(Debug, Default)]
pub struct InspectionLoop {
    handle: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl InspectionLoop {
    pub fn new() -> Self {
        Self::default()
    }

    /// 启动常驻 tick。任务只持 `Weak<AppState>`：项目关闭/进程退出后自动结束，
    /// 不会因为循环自己拿住 `Arc` 而让整个 AppState 泄漏。
    pub fn start(&self, state: &std::sync::Arc<crate::app::AppState>) {
        self.stop();
        let weak = std::sync::Arc::downgrade(state);
        let handle = tokio::spawn(async move {
            loop {
                tokio::time::sleep(TICK_INTERVAL).await;
                let Some(state) = weak.upgrade() else {
                    break;
                };
                run_tick(&state).await;
            }
        });
        *self
            .handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handle);
    }

    /// 停掉 tick；不等待正在执行的恢复动作。
    pub fn stop(&self) {
        if let Some(handle) = self
            .handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            handle.abort();
        }
    }
}

/// 执行一次自动恢复巡检。真实启动失败会落一条 `failed` 记录并广播通知；
/// 成功则落 `started` 并广播。没有开关、没有项目或没有登记行时什么都不做。
pub async fn run_tick(state: &std::sync::Arc<crate::app::AppState>) {
    let Ok(workspace) = state.workspace() else {
        return;
    };
    let settings = match state.blocking(move || read_settings(&workspace)).await {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!(error = %error, "巡检 tick：读设置失败，跳过本轮");
            return;
        }
    };
    if !settings.auto_recovery.enabled {
        return;
    }
    let summaries = match crate::app::handlers::bots::collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => {
            tracing::warn!(error = %error, "巡检 tick：收集 Bot 摘要失败");
            return;
        }
    };
    let project_id = match crate::app::handlers::inspection::project_id_for_state(state).await {
        Ok(Some(project_id)) => project_id,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(error = %error, "巡检 tick：查项目登记行失败");
            return;
        }
    };

    let store = std::sync::Arc::clone(state.store());
    let history = match state
        .blocking(move || {
            store
                .list_inspection_recoveries(&project_id, 200)
                .map_err(|error| hbot_core::HbotError::internal(format!("读恢复历史失败：{error}")))
        })
        .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(error = %error, "巡检 tick：读恢复历史失败");
            return;
        }
    };

    let now = state.clock().now();
    let now_ms = now.unix_millis();
    for summary in &summaries {
        let runtime = crate::app::handlers::bots::runtime_for_summary(state, summary, now);
        if runtime.status == hbot_core::BotStatus::Running {
            if let Some(memo) = recovery_memos(state).get_mut(&summary.bot_id) {
                memo.observe_running(now_ms, settings.auto_recovery.cooldown_sec);
            }
            continue;
        }
        if matches!(
            runtime.status,
            hbot_core::BotStatus::Starting | hbot_core::BotStatus::Stopping
        ) {
            continue;
        }
        match crate::app::handlers::bots::load_bot(state, summary.bot_id).await {
            Ok(Some(bot)) if bot.enabled => {}
            Ok(Some(_)) => continue,
            Ok(None) => continue,
            Err(error) => {
                tracing::warn!(bot = %summary.bot_id, error = %error, "巡检 tick：读 Bot 失败");
                continue;
            }
        }

        let active_turn = runtime.queue_depth.unwrap_or(0) > 0;
        let memo = recovery_memos(state)
            .get(&summary.bot_id)
            .cloned()
            .unwrap_or_default();
        // 历史里最新的记录决定“上次尝试时刻”，保证进程刚启动时也能守住冷却。
        let latest = history.iter().find(|row| row.bot_id == summary.bot_id);
        let mut effective = memo;
        if effective.last_attempt_at.is_none() {
            effective.last_attempt_at = latest.map(|row| row.attempted_at);
        }
        if effective.attempts == 0 {
            effective.attempts = latest.map_or(0, |row| row.attempt);
        }
        if latest.is_some_and(|row| {
            row.outcome == "failed" && row.attempt >= settings.auto_recovery.max_attempts
        }) {
            effective.attempts = settings.auto_recovery.max_attempts;
        }

        let decision = decide_recovery(&settings, &summary.bot_id, now_ms, active_turn, &effective);
        let attempt = match decision {
            RecoveryDecision::Attempt { attempt } => attempt,
            RecoveryDecision::Exhausted | RecoveryDecision::Skip => continue,
        };

        let start_result = crate::app::handlers::bots::start_bot(state, summary.bot_id).await;
        let (outcome, error) = match &start_result {
            Ok(()) => ("started".to_owned(), None),
            Err(failure) => ("failed".to_owned(), Some(failure.to_string())),
        };
        let recovery_id = format!("{}:{now_ms}:{attempt}", summary.bot_id);
        // 只有真的送进事件总线才算投递：`send` 返回 0 表示当前没有任何订阅者，
        // 不能沿用“通知开关开着”这个配置值冒充成功。
        let notified = settings.notify
            && state.events().send(crate::dto::Event::InspectionNotice {
                bot_id: summary.bot_id,
                attempt,
                outcome: outcome.clone(),
                error: error.clone(),
                at: now,
            }) > 0;
        let notify_error =
            (settings.notify && !notified).then(|| "没有事件订阅者（Web 未连接）".to_owned());
        let row = hbot_store::NewInspectionRecovery {
            id: recovery_id.clone(),
            project_id,
            bot_id: summary.bot_id,
            attempted_at: now_ms,
            attempt,
            outcome: outcome.clone(),
            error: error.clone(),
            notified,
        };
        let store = std::sync::Arc::clone(state.store());
        if let Err(failure) = state
            .blocking(move || {
                store.insert_inspection_recovery(&row).map_err(|error| {
                    hbot_core::HbotError::internal(format!("写恢复记录失败：{error}"))
                })
            })
            .await
        {
            tracing::warn!(bot = %summary.bot_id, error = %failure, "巡检 tick：恢复记录落库失败");
        }

        if settings.notify {
            let notification = hbot_store::NewInspectionNotification {
                id: format!("{recovery_id}:in_app"),
                project_id,
                bot_id: summary.bot_id,
                recovery_id,
                attempted_at: now_ms,
                attempt,
                outcome: outcome.clone(),
                channel: "in_app".to_owned(),
                state: if notified { "delivered" } else { "failed" }.to_owned(),
                error: notify_error,
            };
            let store = std::sync::Arc::clone(state.store());
            if let Err(failure) = state
                .blocking(move || {
                    store
                        .insert_inspection_notification(&notification)
                        .map_err(|error| {
                            hbot_core::HbotError::internal(format!("写通知记录失败：{error}"))
                        })
                })
                .await
            {
                tracing::warn!(bot = %summary.bot_id, error = %failure, "巡检 tick：通知记录落库失败");
            }
        }

        let mut memos = recovery_memos(state);
        let memo = memos.entry(summary.bot_id).or_default();
        memo.attempts = attempt;
        memo.last_attempt_at = Some(now_ms);
        drop(memos);

        match start_result {
            Ok(()) => {
                tracing::info!(bot = %summary.bot_id, attempt, "巡检 tick：自动恢复已拉起 Bot")
            }
            Err(failure) => tracing::warn!(
                bot = %summary.bot_id,
                attempt,
                error = %failure,
                "巡检 tick：自动恢复启动失败"
            ),
        }
    }
}

fn recovery_memos(
    state: &crate::app::AppState,
) -> std::sync::MutexGuard<'_, std::collections::HashMap<BotId, RecoveryMemo>> {
    state
        .recovery_memos()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::InspectionAutoRecoveryView;

    fn workspace() -> (std::path::PathBuf, Workspace) {
        let root = std::env::temp_dir().join(format!("hbot-inspection-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let workspace = Workspace::open(root.clone()).expect("open workspace");
        (root, workspace)
    }

    fn bot() -> BotId {
        BotId::from_uuid(uuid::Uuid::new_v4())
    }

    #[test]
    fn missing_settings_default_to_conservative_values() {
        let (_root, workspace) = workspace();
        let settings = read_settings(&workspace).expect("default");
        assert_eq!(settings.error_threshold, 1);
        assert_eq!(settings.warning_threshold, 5);
        assert!(!settings.auto_recovery.enabled);
        assert_eq!(settings.auto_recovery.max_attempts, 3);
        assert_eq!(settings.auto_recovery.cooldown_sec, 60);
        assert!(settings.hash.is_empty());
    }

    #[test]
    fn write_settings_persists_patch_and_returns_new_hash() {
        let (root, workspace) = workspace();
        let patch = InspectionSettingsPatch {
            error_threshold: Some(3),
            warning_threshold: Some(9),
            max_last_activity_age_sec: Some(600),
            notify: Some(false),
            auto_recovery: Some(InspectionAutoRecoveryView {
                enabled: true,
                max_attempts: 2,
                cooldown_sec: 30,
                require_no_active_turn: true,
            }),
            per_bot_disabled: None,
        };
        let first = write_settings(&workspace, &patch, None).expect("write");
        assert!(first.hash.len() == 64, "hash 应是完整 blake3");
        let raw = std::fs::read_to_string(root.join(SETTINGS_REL)).expect("file");
        assert!(!raw.contains("\"hash\""), "hash 是读模型，不落盘");
        let read_back = read_settings(&workspace).expect("read");
        assert_eq!(read_back.error_threshold, 3);
        assert_eq!(read_back.max_last_activity_age_sec, Some(600));
        assert!(!read_back.notify);
        assert!(read_back.auto_recovery.enabled);
        assert_eq!(read_back.hash, first.hash);

        // 拿旧 hash 再写必须冲突。
        let stale = write_settings(
            &workspace,
            &InspectionSettingsPatch {
                error_threshold: Some(4),
                ..InspectionSettingsPatch::default()
            },
            Some(&"0".repeat(64)),
        )
        .expect_err("stale hash 必须拒绝");
        assert_eq!(stale.code(), -32003);
    }

    #[test]
    fn invalid_threshold_is_rejected_without_writing() {
        let (root, workspace) = workspace();
        let error = write_settings(
            &workspace,
            &InspectionSettingsPatch {
                error_threshold: Some(0),
                ..InspectionSettingsPatch::default()
            },
            None,
        )
        .expect_err("0 不合法");
        assert_eq!(error.code(), -32002);
        assert!(!root.join(SETTINGS_REL).exists(), "校验失败不该落文件");
    }

    #[test]
    fn corrupt_settings_are_reported_not_silently_defaulted() {
        let (root, workspace) = workspace();
        std::fs::create_dir_all(root.join(".hbot")).expect("mkdir");
        std::fs::write(root.join(SETTINGS_REL), "{not json").expect("write");
        let error = read_settings(&workspace).expect_err("损坏必须报错");
        assert_eq!(error.code(), -32002);
    }

    #[test]
    fn recovery_decision_honours_switch_cooldown_and_max_attempts() {
        let bot = bot();
        let mut settings = InspectionSettingsView::default();
        assert!(matches!(
            decide_recovery(&settings, &bot, 0, false, &RecoveryMemo::default()),
            RecoveryDecision::Skip
        ));
        settings.auto_recovery.enabled = true;
        settings.auto_recovery.max_attempts = 2;
        settings.auto_recovery.cooldown_sec = 30;
        let memo = RecoveryMemo {
            attempts: 1,
            last_attempt_at: Some(1_000),
        };
        assert!(matches!(
            decide_recovery(&settings, &bot, 1_000 + 29_999, false, &memo),
            RecoveryDecision::Skip
        ));
        assert!(matches!(
            decide_recovery(&settings, &bot, 1_000 + 30_000, false, &memo),
            RecoveryDecision::Attempt { attempt: 2 }
        ));
        let exhausted = RecoveryMemo {
            attempts: 2,
            last_attempt_at: Some(1_000),
        };
        assert!(matches!(
            decide_recovery(&settings, &bot, 1_000_000, false, &exhausted),
            RecoveryDecision::Exhausted
        ));
        settings.per_bot_disabled = vec![bot];
        assert!(matches!(
            decide_recovery(&settings, &bot, 1_000_000, false, &exhausted),
            RecoveryDecision::Skip
        ));
    }

    #[test]
    fn running_after_cooldown_resets_the_event_counter() {
        let mut memo = RecoveryMemo {
            attempts: 2,
            last_attempt_at: Some(1_000),
        };
        memo.observe_running(1_000 + 59_999, 60);
        assert_eq!(memo.attempts, 2, "冷却未过不重置");
        memo.observe_running(1_000 + 60_000, 60);
        assert_eq!(memo.attempts, 0);
        assert!(memo.last_attempt_at.is_none());
    }
}
