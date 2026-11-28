use std::path::Path;

use hbot_core::HbotError;

use super::read_file_config;

/// `agent.json` 里的会话保留策略。
///
/// 缺省不启用：两个字段都不写时 [`Self::resolve`] 返回 `None`，启动时不会删任何
/// 文件。写了才在 `AgentManager::new` 启动时清理一次；运行中的回合由
/// `crate::app::agent::SessionRegistry::prune_sessions` 跳过。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionRetentionConfig {
    /// 最多保留多少条；`None` 表示不按条数限制。
    pub max_count: Option<usize>,
    /// 最多保留多少天；`None` 表示不按时间限制。
    pub max_age_days: Option<u32>,
}

impl SessionRetentionConfig {
    /// 读取并校验 `<data_dir>/agent.json` 里的保留字段。
    ///
    /// - 两个都没写：`Ok(None)`（不启用）；
    /// - 写了但是 0：`Err`（不会悄悄当成"无限制"）；
    /// - 文件本身不存在：`Ok(None)`。
    pub fn resolve(data_dir: &Path) -> Result<Option<Self>, HbotError> {
        let file = read_file_config(data_dir)?;
        if file.max_sessions.is_none() && file.max_session_age_days.is_none() {
            return Ok(None);
        }
        if file.max_sessions == Some(0) || file.max_session_age_days == Some(0) {
            return Err(HbotError::invalid(
                "`maxSessions` / `maxSessionAgeDays` 必须大于 0（不写才表示不启用）",
            ));
        }
        Ok(Some(Self {
            max_count: file
                .max_sessions
                .map(|count| usize::try_from(count).unwrap_or(usize::MAX)),
            max_age_days: file.max_session_age_days,
        }))
    }
}
