//! 旧全局库 → 项目库的一次性迁移。
//!
//! A 路线把 `<data_dir>/hbot.db` 拆成 `<project>/.hbot/hbot.db` 之后，老用户库里的行
//! 不能凭空消失。这里做的是**只读旧库、写新库**的单向搬家：
//!
//! - 只搬一个项目：`projects.path` 匹配项目根（原始字符串或 canonicalize 后）；
//! - 先写 `projects`，再写 `bots`，最后按 `bot_id` 搬所有子表；
//! - 旧库一个字节都不改，迁完继续留在原处当只读备份；
//! - 新库已经存在就直接返回 `None`，不合并、不覆盖 —— 重复打开必须幂等。
//!
//! ## 为什么不搬 `logs.bot_id IS NULL` 的 Agent 行
//!
//! 旧 schema 的 `logs` 只有 `bot_id`，没有 `project_id`。当 `bot_id` 为空时，库里
//! 没有任何一列能证明这行属于哪个项目；按时间/内容猜归属会把 A 项目的 Agent 日志
//! 塞进 B 项目。这类行留在旧库备份里，报告里显式给出 `skipped_agent_logs`，不静默吞掉。
//!
//! ## 事务与 schema
//!
//! 目标库先跑完整迁移，再在一个事务里 `ATTACH` 旧库并 `INSERT … SELECT`。任何一步
//! 失败整批回滚；目标库不会留下半个项目。源表列名按当前 schema 显式列出（旧库必须
//! 已经是本二进制能打开的版本；坏库会在迁移阶段先报 schema 错，而不是这里猜列）。

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::db::open_connection;
use crate::error::{Result, StoreError};
use crate::migrations;

/// 一次项目迁移的计数报告。
///
/// 所有计数都是**实际插入的行数**，不是旧库里的候选数；`skipped_agent_logs` 是唯一
/// 例外：它表示旧库里有、但因为无法判定项目归属而没有搬走的行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectMigration {
    /// 旧库里的项目 id（原样保留到新库）。
    pub project_id: String,
    /// 旧库里的项目名。
    pub project_name: String,
    /// 搬走的 bot 行。
    pub bots: u64,
    /// 搬走的会话行。
    pub conversations: u64,
    /// 搬走的入站消息行。
    pub inbound: u64,
    /// 搬走的出站消息行。
    pub outbound: u64,
    /// 搬走的 bot 日志行（`bot_id IS NULL` 的 Agent 行不计）。
    pub logs: u64,
    /// 搬走的设备会话行。
    pub device_sessions: u64,
    /// 搬走的设备审计行。
    pub device_audit: u64,
    /// 搬走的 KV 行。
    pub bot_kv: u64,
    /// 搬走的作业行。
    pub bot_jobs: u64,
    /// 搬走的等待行。
    pub bot_waits: u64,
    /// 搬走的文件配额行。
    pub bot_file_usage: u64,
    /// 搬走的巡检告警状态行。
    pub inspection_alerts: u64,
    /// 从旧 `bot_sql/` 复制过来的 SQL 库文件数。
    pub sql_databases: u64,
    /// 旧库里无法判定项目归属、因此没有搬走的 Agent 日志行。
    pub skipped_agent_logs: u64,
}

/// 旧全局库 → 项目库。
///
/// - `legacy_db`：旧 `<data_dir>/hbot.db`；不存在时返回 `Ok(None)`。
/// - `target_db`：新 `<project>/.hbot/hbot.db`；已存在时返回 `Ok(None)`（不合并）。
/// - `project_root`：项目根；用原始字符串与 canonicalize 两种形态匹配旧库。
/// - `now`：写迁移记账用的 Unix 毫秒（目标库 `schema_migrations.applied_at`）。
///
/// 返回 `Ok(Some(report))` 表示这次真的搬了行；`Ok(None)` 表示没有可搬的东西。
pub fn migrate_project_from_legacy(
    legacy_db: &Path,
    target_db: &Path,
    project_root: &Path,
    now: i64,
) -> Result<Option<ProjectMigration>> {
    if !legacy_db.is_file() || target_db.exists() {
        return Ok(None);
    }

    // 先在只读连接上确认旧库里有这个项目。没有就不创建目标库 —— "打开一个没在旧库
    // 登记过的项目"应该得到全新的空库，而不是一个带 schema 的迁移残骸。
    let (project_id, project_name, raw_path, canonical_path) =
        match find_legacy_project(legacy_db, project_root)? {
            Some(row) => row,
            None => return Ok(None),
        };

    if let Some(parent) = target_db.parent() {
        fs::create_dir_all(parent)?;
    }

    // 先写临时文件，全部成功后再原子改名到目标路径：迁移失败（坏库、磁盘满、进程
    // 被杀）不会留下一个“已存在但只有半个项目”的 `hbot.db`。下一次启动看到目标不
    // 存在会重新迁移，而不是因为“目标已存在”永远跳过。
    let temp_db =
        target_db.with_file_name(format!(".hbot-project-migrating-{}.db", std::process::id()));
    if temp_db.exists() {
        fs::remove_file(&temp_db)?;
    }

    let result = migrate_into_temp(
        legacy_db,
        &temp_db,
        &project_id,
        &project_name,
        &raw_path,
        &canonical_path,
        now,
    );

    let mut report = match result {
        Ok(report) => report,
        Err(error) => {
            let _ = fs::remove_file(&temp_db);
            return Err(error);
        }
    };

    // bot_sql/ 与项目库同一层；先复制（失败可重试），再改名主库。
    match copy_bot_sql_databases(legacy_db, &temp_db, &report.project_id) {
        Ok(count) => report.sql_databases = count,
        Err(error) => {
            let _ = fs::remove_file(&temp_db);
            return Err(error);
        }
    }

    if let Err(error) = fs::rename(&temp_db, target_db) {
        let _ = fs::remove_file(&temp_db);
        return Err(StoreError::Io(error));
    }

    Ok(Some(report))
}

/// 把行写进临时库；成功返回报告（不含 bot_sql 计数）。
fn migrate_into_temp(
    legacy_db: &Path,
    temp_db: &Path,
    project_id: &str,
    project_name: &str,
    raw_path: &str,
    canonical_path: &str,
    now: i64,
) -> Result<ProjectMigration> {
    let mut connection = open_connection(temp_db, "role=project-migration")?;
    migrations::apply(&mut connection, now)?;

    connection.execute(
        "ATTACH DATABASE ?1 AS legacy",
        params![legacy_db.to_string_lossy().into_owned()],
    )?;

    let skipped_agent_logs: u64 = query_count(
        &connection,
        "SELECT COUNT(*) FROM legacy.logs WHERE bot_id IS NULL",
        [],
    )
    .unwrap_or(0);

    let copied = copy_rows(
        &mut connection,
        project_id,
        project_name,
        raw_path,
        canonical_path,
    );

    let detach = connection.execute_batch("DETACH DATABASE legacy;");
    let report = match (copied, detach) {
        (Ok(mut report), Ok(())) => {
            report.project_id = project_id.to_owned();
            report.project_name = project_name.to_owned();
            report.skipped_agent_logs = skipped_agent_logs;
            report
        }
        (Err(error), _) => return Err(error),
        (_, Err(error)) => return Err(StoreError::Sqlite(error)),
    };

    Ok(report)
}

/// 旧库里按项目根找一行；返回 `(id, name, 原始路径, canonical 路径)`。
fn find_legacy_project(
    legacy_db: &Path,
    project_root: &Path,
) -> Result<Option<(String, String, String, String)>> {
    let raw = project_root.to_string_lossy().into_owned();
    let canonical = fs::canonicalize(project_root)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| raw.clone());

    let connection = Connection::open_with_flags(legacy_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.busy_timeout(std::time::Duration::from_millis(u64::from(
        crate::BUSY_TIMEOUT_MS,
    )))?;

    let found = connection
        .query_row(
            "SELECT id, name, path FROM projects WHERE path = ?1 OR path = ?2 LIMIT 1",
            params![raw, canonical],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;

    Ok(found.map(|(id, name, path)| (id, name, raw, path)))
}

/// 在目标库事务里搬一个项目的全部行。
fn copy_rows(
    connection: &mut Connection,
    project_id: &str,
    project_name: &str,
    raw_path: &str,
    canonical_path: &str,
) -> Result<ProjectMigration> {
    let transaction = connection.transaction()?;

    // 项目行：优先保留旧库的 id / path / created_at。名字用旧库的，只有在旧库没有
    // 名字时才用调用方给的项目根目录名。
    transaction.execute(
        "INSERT INTO projects (id, name, path, created_at)
         SELECT id, COALESCE(NULLIF(name, ''), ?2), path, created_at
         FROM legacy.projects WHERE id = ?1",
        params![project_id, project_name],
    )?;

    // 旧库的 path 可能是 `\\?\C:\…`，新库用原始项目根登记；两者必须在同一行上。
    // 直接改 path 会破坏 `bots` 外键前的唯一约束吗？不会：先插入再 UPDATE。
    transaction.execute(
        "UPDATE projects SET path = ?2 WHERE id = ?1",
        params![project_id, raw_path],
    )?;

    let project_filter = "SELECT id FROM bots WHERE project_id = ?1";
    let bots = transaction.execute(
        "INSERT INTO bots (id, project_id, name, platform, config_json, enabled, created_at, status, updated_at)
         SELECT id, project_id, name, platform, config_json, enabled, created_at, status, updated_at
         FROM legacy.bots WHERE project_id = ?1",
        params![project_id],
    )? as u64;

    let conversations = transaction.execute(
        "INSERT INTO conversations (id, bot_id, external_id, kind, created_at)
         SELECT id, bot_id, external_id, kind, created_at
         FROM legacy.conversations WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let inbound = transaction.execute(
        "INSERT INTO inbound (
             id, bot_id, external_id, conversation_id, payload_json, received_at, sender_id, processed_at
         )
         SELECT id, bot_id, external_id, conversation_id, payload_json, received_at, sender_id, processed_at
         FROM legacy.inbound WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let outbound = transaction.execute(
        "INSERT INTO outbound (
             id, bot_id, conversation_id, text, state, attempts, created_at, sent_at,
             target_json, reply_to, kind, attachment_json
         )
         SELECT id, bot_id, conversation_id, text, state, attempts, created_at, sent_at,
                target_json, reply_to, kind, attachment_json
         FROM legacy.outbound WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    // Agent 日志（bot_id IS NULL）没有项目列，无法判断归属，明确留给旧库备份。
    let logs = transaction.execute(
        "INSERT INTO logs (id, bot_id, level, line, at, source)
         SELECT id, bot_id, level, line, at, source
         FROM legacy.logs
         WHERE bot_id IS NOT NULL
           AND bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let device_sessions = transaction.execute(
        "INSERT INTO device_sessions (
             id, bot_id, state, sub_json, allowed_apps_json, granted_at, deadline, ended_at, created_at
         )
         SELECT id, bot_id, state, sub_json, allowed_apps_json, granted_at, deadline, ended_at, created_at
         FROM legacy.device_sessions WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let device_audit = transaction.execute(
        "INSERT INTO device_audit (id, at, bot_id, actor, action, target, outcome)
         SELECT id, at, bot_id, actor, action, target, outcome
         FROM legacy.device_audit WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let bot_kv = transaction.execute(
        "INSERT INTO bot_kv (bot_id, key, value_json, updated_at, expires_at)
         SELECT bot_id, key, value_json, updated_at, expires_at
         FROM legacy.bot_kv WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let bot_jobs = transaction.execute(
        "INSERT INTO bot_jobs (
             id, bot_id, name, payload_json, idempotency_key, state, attempts,
             budget_ms, conversation, next_at, last_error, created_at, updated_at
         )
         SELECT id, bot_id, name, payload_json, idempotency_key, state, attempts,
                budget_ms, conversation, next_at, last_error, created_at, updated_at
         FROM legacy.bot_jobs WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let bot_waits = transaction.execute(
        "INSERT INTO bot_waits (
             id, bot_id, conversation_id, conversation_external_id, owner, key, prompt, scope,
             state, deadline, fulfilled_message_id, created_at, updated_at, reminders_left, timeout_ms
         )
         SELECT id, bot_id, conversation_id, conversation_external_id, owner, key, prompt, scope,
                state, deadline, fulfilled_message_id, created_at, updated_at, reminders_left, timeout_ms
         FROM legacy.bot_waits WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let bot_file_usage = transaction.execute(
        "INSERT INTO bot_file_usage (bot_id, bytes, updated_at)
         SELECT bot_id, bytes, updated_at
         FROM legacy.bot_file_usage WHERE bot_id IN (SELECT id FROM legacy.bots WHERE project_id = ?1)",
        params![project_id],
    )? as u64;

    let inspection_alerts = transaction.execute(
        "INSERT INTO inspection_alert_states (project_id, bot_id, acked_at, silenced_until, updated_at)
         SELECT project_id, bot_id, acked_at, silenced_until, updated_at
         FROM legacy.inspection_alert_states WHERE project_id = ?1",
        params![project_id],
    )? as u64;

    // `raw_path` / `canonical_path` 目前只用于上面的发现；保留参数是为了让以后把
    // 旧 path 形态记进报告时不用再改签名。
    let _ = (raw_path, canonical_path, project_filter);

    transaction.commit()?;

    Ok(ProjectMigration {
        bots,
        conversations,
        inbound,
        outbound,
        logs,
        device_sessions,
        device_audit,
        bot_kv,
        bot_jobs,
        bot_waits,
        bot_file_usage,
        inspection_alerts,
        ..ProjectMigration::default()
    })
}

/// 把旧 `<data_dir>/bot_sql/<bot_id>.db` 复制到项目自己的 `bot_sql/`。
///
/// 只复制与该项目 bot 同名的文件；不复制别的项目的 SQL 库，也不复制目录本身。
/// `-wal` / `-shm` 一起带上，保证复制过去的库能恢复出与旧库一致的状态。
fn copy_bot_sql_databases(legacy_db: &Path, target_db: &Path, project_id: &str) -> Result<u64> {
    let Some(legacy_dir) = legacy_db.parent() else {
        return Ok(0);
    };
    let Some(target_dir) = target_db.parent() else {
        return Ok(0);
    };
    let source_sql = legacy_dir.join("bot_sql");
    if !source_sql.is_dir() {
        return Ok(0);
    }

    let connection = Connection::open_with_flags(legacy_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut statement = connection.prepare("SELECT id FROM bots WHERE project_id = ?1")?;
    let ids = statement.query_map(params![project_id], |row| row.get::<_, String>(0))?;

    let target_sql = target_dir.join("bot_sql");
    let mut copied = 0;
    for id in ids {
        let id = id?;
        let source = source_sql.join(format!("{id}.db"));
        if !source.is_file() {
            continue;
        }
        fs::create_dir_all(&target_sql)?;
        let target = target_sql.join(format!("{id}.db"));
        if target.exists() {
            continue;
        }
        fs::copy(&source, &target)?;
        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{suffix}", source.display()));
            if sidecar.is_file() {
                let target_sidecar = PathBuf::from(format!("{}{suffix}", target.display()));
                fs::copy(sidecar, target_sidecar)?;
            }
        }
        copied += 1;
    }
    Ok(copied)
}

/// 只读计数；表不存在时当作 0（老库可能还没跑到这一条迁移）。
fn query_count<P: rusqlite::Params>(connection: &Connection, sql: &str, params: P) -> Result<u64> {
    match connection.query_row(sql, params, |row| row.get::<_, i64>(0)) {
        Ok(value) => Ok(u64::try_from(value).unwrap_or(0)),
        Err(rusqlite::Error::SqliteFailure(error, _))
            if error.code == rusqlite::ErrorCode::Unknown =>
        {
            Ok(0)
        }
        Err(error) => Err(StoreError::Sqlite(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Bot, Conversation, NewAgentLog, NewInbound, NewLog, Project};
    use crate::{BotId, ConversationId, InboundId, ProjectId, Store};
    use uuid::Uuid;

    /// 旧库只读、新库独立：A 的行搬走，B 的行一行都不许过来；Agent 日志明确跳过。
    #[test]
    fn migrates_only_the_matching_project_and_reports_skipped_agent_logs() {
        let root = std::env::temp_dir().join(format!(
            "hbot-project-migration-{}",
            Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(root.join("legacy")).expect("建测试目录");
        let legacy_db = root.join("legacy").join("hbot.db");
        let target_db = root.join("project").join(".hbot").join("hbot.db");

        let project_a = ProjectId::from_uuid(Uuid::from_u128(1));
        let project_b = ProjectId::from_uuid(Uuid::from_u128(2));
        let bot_a = BotId::from_uuid(Uuid::from_u128(3));
        let bot_b = BotId::from_uuid(Uuid::from_u128(4));
        let conversation_a = ConversationId::from_uuid(Uuid::from_u128(5));
        let inbound_a = InboundId::from_uuid(Uuid::from_u128(6));

        {
            let store = Store::open(&legacy_db).expect("开旧库");
            store
                .insert_project(&Project {
                    id: project_a,
                    name: "项目 A".to_owned(),
                    path: root.join("project").to_string_lossy().into_owned(),
                    created_at: 1,
                })
                .expect("插项目 A");
            store
                .insert_project(&Project {
                    id: project_b,
                    name: "项目 B".to_owned(),
                    path: root.join("other").to_string_lossy().into_owned(),
                    created_at: 1,
                })
                .expect("插项目 B");
            for (id, project_id, name) in [(bot_a, project_a, "bot A"), (bot_b, project_b, "bot B")]
            {
                store
                    .insert_bot(&Bot {
                        id,
                        project_id,
                        name: name.to_owned(),
                        platform: "local".to_owned(),
                        config_json: "{}".to_owned(),
                        enabled: true,
                        created_at: 1,
                    })
                    .expect("插 bot");
            }
            store
                .insert_conversation(&Conversation {
                    id: conversation_a,
                    bot_id: bot_a,
                    external_id: "conv-a".to_owned(),
                    kind: "local".to_owned(),
                    created_at: 1,
                })
                .expect("插会话");
            store
                .insert_inbound_if_new(NewInbound {
                    id: inbound_a,
                    bot_id: bot_a,
                    external_id: "msg-a".to_owned(),
                    conversation_id: conversation_a,
                    payload_json: "{}".to_owned(),
                    received_at: 1,
                })
                .expect("插入站");
            store
                .append_log(NewLog {
                    bot_id: bot_a,
                    level: "info".to_owned(),
                    line: "migrated".to_owned(),
                    at: 1,
                })
                .expect("插日志");
            store
                .append_agent_log(NewAgentLog {
                    level: "info".to_owned(),
                    line: "agent-global".to_owned(),
                    at: 2,
                })
                .expect("插 Agent 日志");
            store
                .set_kv(&bot_a, "count", "{\"n\":1}", None, 1)
                .expect("插 KV");
        }

        // 旧全局库里这个 bot 的 SQL 库，也要跟到项目自己的 bot_sql/。
        let legacy_sql = root.join("legacy").join("bot_sql");
        std::fs::create_dir_all(&legacy_sql).expect("建旧 bot_sql");
        std::fs::write(legacy_sql.join(format!("{bot_a}.db")), b"sqlite-test")
            .expect("写旧 SQL 库");

        let report = migrate_project_from_legacy(&legacy_db, &target_db, &root.join("project"), 10)
            .expect("迁移")
            .expect("应有一份报告");
        assert_eq!(report.project_id, project_a.to_string());
        assert_eq!(report.bots, 1);
        assert_eq!(report.conversations, 1);
        assert_eq!(report.inbound, 1);
        assert_eq!(report.logs, 1);
        assert_eq!(report.bot_kv, 1);
        assert_eq!(
            report.skipped_agent_logs, 1,
            "Agent 日志没有项目列，必须跳过"
        );
        assert_eq!(report.sql_databases, 1);

        let target = Connection::open_with_flags(&target_db, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .expect("开新库");
        let project_count: i64 = target
            .query_row("SELECT COUNT(*) FROM projects", [], |row| row.get(0))
            .expect("数项目");
        assert_eq!(project_count, 1, "另一个项目不许跟过来");
        let bot_count: i64 = target
            .query_row("SELECT COUNT(*) FROM bots", [], |row| row.get(0))
            .expect("数 bot");
        assert_eq!(bot_count, 1);
        let agent_count: i64 = target
            .query_row(
                "SELECT COUNT(*) FROM logs WHERE bot_id IS NULL",
                [],
                |row| row.get(0),
            )
            .expect("数 Agent 日志");
        assert_eq!(agent_count, 0);
        assert!(
            target_db
                .parent()
                .expect("项目库父目录")
                .join("bot_sql")
                .join(format!("{bot_a}.db"))
                .is_file()
        );

        // 目标库已经存在：第二次打开必须是幂等 no-op，不能把 B 的行合并进来。
        assert!(
            migrate_project_from_legacy(&legacy_db, &target_db, &root.join("project"), 11)
                .expect("重复迁移")
                .is_none()
        );

        drop(target);
        std::fs::remove_dir_all(&root).expect("清测试目录");
    }

    /// 旧库里根本没有这个项目：不创建目标库。
    #[test]
    fn leaves_an_unregistered_project_untouched() {
        let root = std::env::temp_dir().join(format!(
            "hbot-project-migration-empty-{}",
            Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&root).expect("建测试目录");
        let legacy_db = root.join("legacy.db");
        let target_db = root.join("project").join("hbot.db");
        let store = Store::open(&legacy_db).expect("开旧库");
        store
            .insert_project(&Project {
                id: ProjectId::from_uuid(Uuid::from_u128(7)),
                name: "别的项目".to_owned(),
                path: root.join("other").to_string_lossy().into_owned(),
                created_at: 1,
            })
            .expect("插项目");
        drop(store);

        assert!(
            migrate_project_from_legacy(&legacy_db, &target_db, &root.join("missing"), 10)
                .expect("迁移")
                .is_none()
        );
        assert!(!target_db.exists(), "没有匹配项目时不能创建目标库");

        std::fs::remove_dir_all(&root).expect("清测试目录");
    }

    /// 迁移中途失败（旧库缺表）不能留下“目标库已存在但只有半个项目”。
    #[test]
    fn failed_migration_removes_the_temp_database() {
        let root = std::env::temp_dir().join(format!(
            "hbot-project-migration-fail-{}",
            Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&root).expect("建测试目录");
        let legacy_db = root.join("legacy.db");
        let project_root = root.join("project");
        let target_db = project_root.join(".hbot").join("hbot.db");

        {
            let connection = Connection::open(&legacy_db).expect("开旧库");
            connection
                .execute_batch(&format!(
                    "CREATE TABLE projects (id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL, created_at INTEGER NOT NULL);
                     INSERT INTO projects (id, name, path, created_at)
                     VALUES ('{project}', '失败项目', '{}', 1);",
                    project_root.to_string_lossy(),
                    project = Uuid::from_u128(9).hyphenated(),
                ))
                .expect("写最小旧库");
        }

        let error = migrate_project_from_legacy(&legacy_db, &target_db, &project_root, 10)
            .expect_err("旧库缺 bots 表，迁移必须失败");
        assert!(
            !target_db.exists(),
            "失败后不能把半成品改名成目标库：{error}"
        );
        let parent = target_db.parent().expect("项目库父目录");
        if parent.is_dir() {
            let leftovers: Vec<_> = std::fs::read_dir(parent)
                .expect("读目录")
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(".hbot-project-migrating-"))
                .collect();
            assert!(leftovers.is_empty(), "临时库必须清理：{leftovers:?}");
        }

        std::fs::remove_dir_all(&root).expect("清测试目录");
    }
}
