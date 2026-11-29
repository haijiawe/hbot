use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hbot_core::{Clock, HbotError, SessionId, SystemClock, Timestamp};

use super::{PersistedSession, SessionState, decode_session, lock};

/// 进程级会话表；带 `data_dir` 时同时是 `.hbot/agent_sessions/` 的索引。
pub struct SessionRegistry {
    pub(super) sessions: Mutex<HashMap<SessionId, Arc<SessionState>>>,
    data_dir: Option<PathBuf>,
    clock: Arc<dyn Clock>,
}

impl Default for SessionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionRegistry {
    /// 空会话表（不落盘；单元测试用）。
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            data_dir: None,
            clock: Arc::new(SystemClock),
        }
    }

    /// 从 `<data_dir>/agent_sessions/` 加载会话。坏文件跳过并留 warn，不让一个
    /// 手改过的 JSON 把整个项目起不来。
    ///
    /// Windows 上文件是 DPAPI 密文；读到旧明文会立刻重写一次完成迁移。非 Windows
    /// 没有系统保护，`decode_session` 原样返回明文，不伪造加密。
    pub fn load(data_dir: PathBuf, clock: Arc<dyn Clock>) -> Self {
        let registry = Self {
            sessions: Mutex::new(HashMap::new()),
            data_dir: Some(data_dir),
            clock,
        };
        let Some(dir) = registry.sessions_dir() else {
            return registry;
        };
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return registry,
            Err(error) => {
                tracing::warn!(path = %dir.display(), %error, "读 Agent 会话目录失败");
                return registry;
            }
        };
        let mut sessions = lock(&registry.sessions);
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "读 Agent 会话文件失败");
                    continue;
                }
            };
            let (json, was_encrypted) = match decode_session(&bytes) {
                Ok(decoded) => decoded,
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "Agent 会话文件解密失败，已跳过");
                    continue;
                }
            };
            match serde_json::from_slice::<PersistedSession>(&json) {
                Ok(persisted) => {
                    let session = Arc::new(SessionState::from_persisted(
                        path,
                        Arc::clone(&registry.clock),
                        persisted,
                    ));
                    if !was_encrypted {
                        // 旧明文：加载成功就重写成密文（Windows）。写失败只 warn，
                        // 会话仍在内存里可用。
                        session.persist_current();
                    }
                    sessions.insert(session.id, session);
                }
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "Agent 会话文件格式坏，已跳过");
                }
            }
        }
        drop(sessions);
        registry
    }

    fn sessions_dir(&self) -> Option<PathBuf> {
        self.data_dir
            .as_ref()
            .map(|data_dir| data_dir.join("agent_sessions"))
    }

    pub(super) fn path_for(&self, session_id: SessionId) -> Option<PathBuf> {
        self.sessions_dir()
            .map(|dir| dir.join(format!("{session_id}.json")))
    }

    /// 取会话，没有就建一个（带持久化目录时就同时登记文件路径）。
    pub fn get_or_create(&self, session_id: SessionId) -> Arc<SessionState> {
        let mut sessions = lock(&self.sessions);
        if let Some(session) = sessions.get(&session_id) {
            return Arc::clone(session);
        }
        let session = match self.path_for(session_id) {
            Some(path) => Arc::new(SessionState::with_persistence(
                session_id,
                path,
                Arc::clone(&self.clock),
            )),
            None => Arc::new(SessionState::unpersisted(session_id)),
        };
        sessions.insert(session_id, Arc::clone(&session));
        session
    }

    /// 取会话（不存在时 `None`）。
    pub fn get(&self, session_id: SessionId) -> Option<Arc<SessionState>> {
        lock(&self.sessions).get(&session_id).map(Arc::clone)
    }

    /// 回放一个会话；内存没有时尝试直接读文件（另一个进程刚写过也能看见）。
    pub fn view(&self, session_id: SessionId) -> Option<crate::dto::AgentSessionView> {
        if let Some(session) = self.get(session_id) {
            return Some(session.view());
        }
        let path = self.path_for(session_id)?;
        let bytes = std::fs::read(&path).ok()?;
        let (json, _) = decode_session(&bytes).ok()?;
        let persisted = serde_json::from_slice::<PersistedSession>(&json).ok()?;
        let session = SessionState::from_persisted(path, Arc::clone(&self.clock), persisted);
        Some(session.view())
    }

    /// 删除会话：先打墓碑并取消在跑的回合，再删文件。
    ///
    /// 墓碑是必须的：删除返回后回合任务可能才收尾，`end_turn` 会重新创建文件。
    /// 文件本来就不存在也算成功。
    pub fn delete(&self, session_id: SessionId) -> Result<(), HbotError> {
        let session = self.get(session_id);
        if let Some(session) = &session {
            session.mark_deleted();
            session.cancel_turn();
            // 先停掉/等到后台工具卡写完成，再删文件；否则删完可能被旧快照写回来。
            session.flush_async();
        }
        lock(&self.sessions).remove(&session_id);
        let Some(path) = self.path_for(session_id) else {
            return Ok(());
        };
        // 同步写可能已经在进行；拿门后删除，保证删除返回时不会再有旧写落盘。
        let _gate = session.as_ref().map(|session| lock(&session.write_gate));
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(HbotError::internal(format!(
                "删除 Agent 会话文件 `{}` 失败：{error}",
                path.display()
            ))),
        }
    }

    /// 最近会话列表（按 `updated_at` 新的在前，最多 `limit` 条）。
    ///
    /// 先扫一遍磁盘：另一个进程刚写出的会话文件也要能出现在列表里，而且必须
    /// 同时登记进内存 registry——否则用户点开后继续发消息，`get_or_create` 会
    /// 拿一个空会话把原文件覆盖掉。
    pub fn summaries(&self, limit: usize) -> Vec<crate::dto::AgentSessionSummary> {
        self.summaries_page(limit, None)
    }

    /// 按游标翻页。排序键固定为 `(updated_at, session_id)` 的倒序；游标是上一页
    /// 最后一行的这两个值，下一页只取严格更小的行，避免同毫秒会话跳行/重行。
    pub fn summaries_page(
        &self,
        limit: usize,
        cursor: Option<crate::dto::AgentSessionCursor>,
    ) -> Vec<crate::dto::AgentSessionSummary> {
        self.load_unknown_sessions_from_disk();
        let mut list = self.sorted_summaries();
        if let Some(cursor) = cursor {
            list.retain(|session| {
                (session.updated_at, session.session_id) < (cursor.updated_at, cursor.session_id)
            });
        }
        list.truncate(limit);
        list
    }

    /// 按条数/天数清理旧会话。`dry_run=true` 只计算候选，不删文件。
    ///
    /// 两个条件同时给时取并集：超过条数的、以及早于天数的都会成为候选。正在跑
    /// 回合的会话跳过，不会为了清理取消它；删除走 [`Self::delete`]（先打墓碑、
    /// 取消回合、等异步写完成，再删文件）。
    pub fn prune_sessions(
        &self,
        max_count: Option<usize>,
        max_age_days: Option<u32>,
        dry_run: bool,
    ) -> Result<crate::dto::AgentSessionPruneResult, HbotError> {
        if max_count == Some(0) || max_age_days == Some(0) {
            return Err(HbotError::invalid(
                "会话清理至少需要 maxCount 或 maxAgeDays（且都必须大于 0）",
            ));
        }
        if max_count.is_none() && max_age_days.is_none() {
            return Err(HbotError::invalid(
                "会话清理至少需要 maxCount 或 maxAgeDays（且都必须大于 0）",
            ));
        }

        self.load_unknown_sessions_from_disk();
        let now = self.clock.now();
        let cutoff = max_age_days.map(|days| {
            let age_ms = i64::from(days).saturating_mul(24 * 60 * 60 * 1000);
            Timestamp::from_unix_millis(now.unix_millis().saturating_sub(age_ms))
        });
        let list = self.sorted_summaries();
        let candidates: Vec<_> = list
            .iter()
            .enumerate()
            .filter(|(index, session)| {
                max_count.is_some_and(|count| *index >= count)
                    || cutoff.is_some_and(|cutoff| session.updated_at < cutoff)
            })
            .map(|(_, session)| session.session_id)
            .collect();
        let candidate_count = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
        let mut removed = Vec::new();
        let mut skipped_busy = 0;
        for session_id in candidates {
            if self
                .get(session_id)
                .is_some_and(|session| session.is_busy())
            {
                skipped_busy += 1;
                continue;
            }
            if dry_run {
                continue;
            }
            self.delete(session_id)?;
            removed.push(session_id);
        }

        Ok(crate::dto::AgentSessionPruneResult {
            dry_run,
            candidates: candidate_count,
            removed,
            skipped_busy,
        })
    }

    fn sorted_summaries(&self) -> Vec<crate::dto::AgentSessionSummary> {
        let mut list: Vec<_> = lock(&self.sessions)
            .values()
            .map(|session| session.summary())
            .collect();
        list.sort_by_key(|session| {
            (
                std::cmp::Reverse(session.updated_at),
                std::cmp::Reverse(session.session_id),
            )
        });
        list
    }

    /// 把目录里尚未登记的会话文件读进内存；坏文件跳过，不阻塞列表。
    fn load_unknown_sessions_from_disk(&self) {
        let Some(dir) = self.sessions_dir() else {
            return;
        };
        let known: HashSet<SessionId> = lock(&self.sessions).keys().copied().collect();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut loaded = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.parse::<SessionId>().ok())
            else {
                continue;
            };
            if known.contains(&id) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Ok((json, _)) = decode_session(&bytes) else {
                continue;
            };
            let Ok(persisted) = serde_json::from_slice::<PersistedSession>(&json) else {
                continue;
            };
            // 文件名只是索引，真正的身份以文件内容为准；两者不一致时不要按
            // 文件名登记，否则 `get_or_create` 会拿错 key。
            let id = persisted.session_id;
            if known.contains(&id) {
                continue;
            }
            let session = SessionState::from_persisted(path, Arc::clone(&self.clock), persisted);
            loaded.push((id, Arc::new(session)));
        }

        let mut sessions = lock(&self.sessions);
        for (id, session) in loaded {
            // 扫描期间可能已有同名会话被 `get_or_create` 建出来（空历史），
            // 以先登记的那个为准，避免第二次扫描把正在跑的会话换掉。
            sessions.entry(id).or_insert(session);
        }
    }

    /// 会话数量（测试用）。
    #[cfg(test)]
    pub fn len(&self) -> usize {
        lock(&self.sessions).len()
    }

    /// 所有会话 id（换项目时逐个取消用）。
    pub fn ids(&self) -> Vec<SessionId> {
        lock(&self.sessions).keys().copied().collect()
    }

    /// 所有会话的回放视图（含刚写出的磁盘会话）。
    ///
    /// 这是只读聚合入口，供工坊工作窗口汇总 Agent 工具步骤；不返回内存句柄，
    /// 避免调用方绕过会话锁。
    pub fn views(&self) -> Vec<crate::dto::AgentSessionView> {
        self.load_unknown_sessions_from_disk();
        let sessions: Vec<Arc<SessionState>> =
            lock(&self.sessions).values().map(Arc::clone).collect();
        sessions.iter().map(|session| session.view()).collect()
    }

    /// 取消所有正在跑的回合，返回取消了几个。
    pub fn cancel_all(&self) -> usize {
        let sessions: Vec<Arc<SessionState>> =
            lock(&self.sessions).values().map(Arc::clone).collect();
        sessions
            .iter()
            .filter(|session| session.cancel_turn())
            .count()
    }
}
