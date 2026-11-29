use super::*;
use crate::app::ids::ManualClock;
use crate::app::test_support::TempDir;
use hbot_core::ToolCallStatus;

fn session_id() -> SessionId {
    SessionId::from_uuid(uuid::Uuid::nil())
}

fn tool_call(id: &str, status: ToolCallStatus) -> ToolCall {
    ToolCall {
        id: id.to_owned(),
        session_id: session_id(),
        name: "read_file".to_owned(),
        args: serde_json::json!({ "path": "src/main.ts" }),
        result: matches!(status, ToolCallStatus::Succeeded)
            .then(|| serde_json::json!({ "content": "ok" })),
        status,
        approval: None,
        created_at: Timestamp::from_unix_millis(10),
        finished_at: Some(Timestamp::from_unix_millis(11)),
    }
}

fn insert_session(
    registry: &SessionRegistry,
    id: SessionId,
    updated_at: Timestamp,
    path: PathBuf,
    write_file: bool,
) -> Arc<SessionState> {
    if write_file {
        let parent = path.parent().expect("会话文件有父目录");
        std::fs::create_dir_all(parent).expect("建会话目录");
        std::fs::write(&path, b"{}").expect("写会话占位文件");
    }
    let persisted = PersistedSession {
        session_id: id,
        title: format!("会话 {id}"),
        created_at: updated_at,
        updated_at,
        history: Vec::new(),
        history_at: Vec::new(),
        tools: Vec::new(),
        last_turn_cancelled: false,
        usage: Default::default(),
    };
    let session = Arc::new(SessionState::from_persisted(
        path,
        Arc::new(SystemClock),
        persisted,
    ));
    lock(&registry.sessions).insert(id, Arc::clone(&session));
    session
}

#[test]
fn second_turn_is_rejected_while_the_first_is_running() {
    let session = SessionState::new();
    let (_token, history) = session.begin_turn("你好").expect("第一轮");
    assert_eq!(history.len(), 1);
    assert!(session.is_busy());
    let error = session.begin_turn("又一句").expect_err("并发必须被拒");
    assert_eq!(error.code(), -32002);
    assert_eq!(session.history_len(), 1, "被拒的那句不该进历史");
}

#[test]
fn usage_accumulates_across_provider_calls_and_counts_turns() {
    let session = SessionState::new();
    session.begin_turn("你好").expect("第一轮");

    let usage = Usage {
        prompt_tokens: 100,
        completion_tokens: 20,
        total_tokens: 120,
    };
    session.record_usage(usage);
    let second = Usage {
        prompt_tokens: 30,
        completion_tokens: 5,
        ..Default::default()
    };
    // total 缺省时按输入 + 输出补齐，不让会话账少记。
    session.record_usage(second);
    session.end_turn(None, false);

    let summary = session.summary();
    assert_eq!(summary.usage.prompt_tokens, 130);
    assert_eq!(summary.usage.completion_tokens, 25);
    assert_eq!(summary.usage.total_tokens, 155);
    assert_eq!(summary.usage.turns, 1);
    assert_eq!(session.view().usage.total_tokens, 155);
}

#[test]
fn end_turn_rearms_a_fresh_token() {
    let session = SessionState::new();
    let (token, _history) = session.begin_turn("你好").expect("第一轮");
    token.cancel();
    assert!(token.is_cancelled());

    session.end_turn(None, false);
    assert!(!session.is_busy());
    let (next, _history) = session.begin_turn("下一轮").expect("第二轮");
    assert!(!next.is_cancelled(), "新一轮必须拿到没被取消的令牌");
}

#[test]
fn cancel_only_touches_a_running_turn() {
    let session = SessionState::new();
    assert!(!session.cancel_turn(), "空闲时取消不应置位令牌");

    let (token, _history) = session.begin_turn("你好").expect("第一轮");
    assert!(session.cancel_turn());
    assert!(token.is_cancelled());
}

#[test]
fn guard_resets_busy_on_drop() {
    let session = SessionState::new();
    let (_token, _history) = session.begin_turn("你好").expect("第一轮");
    {
        let _guard = TurnGuard::new(&session);
    }
    assert!(!session.is_busy(), "守卫 drop 后必须复位");
}

#[test]
fn guard_finish_writes_history() {
    let session = SessionState::new();
    let (_token, _history) = session.begin_turn("你好").expect("第一轮");
    {
        let guard = TurnGuard::new(&session);
        guard.finish(
            vec![ChatMessage::user("你好"), ChatMessage::assistant_text("在")],
            false,
        );
    }
    assert!(!session.is_busy());
    assert_eq!(session.history_len(), 2);
}

#[test]
fn registry_returns_the_same_session() {
    let registry = SessionRegistry::new();
    let first = registry.get_or_create(session_id());
    let second = registry.get_or_create(session_id());
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(registry.len(), 1);
    assert!(registry.get(session_id()).is_some());
}

#[test]
fn messages_keep_their_own_timestamps_across_restart() {
    let dir = TempDir::new("agent-session-times");
    let id = session_id();
    let manual = Arc::new(ManualClock::new(Timestamp::from_unix_millis(1_000)));
    let clock: Arc<dyn Clock> = manual.clone();
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::clone(&clock));
    let session = registry.get_or_create(id);
    let (_token, _history) = session.begin_turn("第一条").expect("第一轮");
    manual.advance(250);
    session.end_turn(
        Some(vec![
            ChatMessage::user("第一条"),
            ChatMessage::assistant_text("第一条回答"),
        ]),
        false,
    );

    let before = session.view();
    assert_eq!(before.messages[0].at.unix_millis(), 1_000);
    assert_eq!(before.messages[1].at.unix_millis(), 1_250);

    drop(registry);
    drop(session);
    let reloaded = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let after = reloaded.view(id).expect("重启后仍能回放");
    assert_eq!(after.messages[0].at.unix_millis(), 1_000);
    assert_eq!(after.messages[1].at.unix_millis(), 1_250);
}

#[test]
fn cancelled_turn_leaves_a_persisted_system_line() {
    let dir = TempDir::new("agent-session-cancel");
    let id = session_id();
    let manual = Arc::new(ManualClock::new(Timestamp::from_unix_millis(1_000)));
    let clock: Arc<dyn Clock> = manual.clone();
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::clone(&clock));
    let session = registry.get_or_create(id);
    let (_token, _history) = session.begin_turn("跑一半").expect("第一轮");
    manual.advance(100);
    session.end_turn(
        Some(vec![
            ChatMessage::user("跑一半"),
            ChatMessage::assistant_text("半截回答"),
        ]),
        true,
    );

    let view = session.view();
    let last = view.messages.last().expect("至少有一条");
    assert_eq!(last.role, crate::dto::AgentSessionMessageRole::System);
    assert_eq!(last.text, "（本轮已取消）");

    drop(registry);
    drop(session);
    let reloaded = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let restored = reloaded.view(id).expect("重启后仍能回放");
    assert_eq!(
        restored
            .messages
            .last()
            .map(|message| (message.role, message.text.as_str())),
        Some((
            crate::dto::AgentSessionMessageRole::System,
            "（本轮已取消）"
        ))
    );

    // 新一轮开始后旧取消标记必须清掉，否则每次打开会话都像刚被停止。
    let (_, history) = reloaded
        .get_or_create(id)
        .begin_turn("下一轮")
        .expect("新一轮");
    assert_eq!(history.len(), 3, "旧历史保留，再加新一轮用户消息");
    assert!(
        !reloaded
            .view(id)
            .expect("会话还在")
            .messages
            .iter()
            .any(|message| message.role == crate::dto::AgentSessionMessageRole::System)
    );
}

#[test]
fn summaries_keep_the_newest_sessions_up_to_the_list_limit() {
    let registry = SessionRegistry::new();
    let oldest = SessionId::from_uuid(uuid::Uuid::from_u128(0));

    {
        let mut sessions = lock(&registry.sessions);
        for index in 0..(SESSION_LIST_LIMIT as u128 + 5) {
            let id = SessionId::from_uuid(uuid::Uuid::from_u128(index));
            let stamp = Timestamp::from_unix_millis(index as i64 + 1);
            let persisted = PersistedSession {
                session_id: id,
                title: format!("会话 {index}"),
                created_at: stamp,
                updated_at: stamp,
                history: Vec::new(),
                history_at: Vec::new(),
                tools: Vec::new(),
                last_turn_cancelled: false,
                usage: Default::default(),
            };
            let session = SessionState::from_persisted(
                PathBuf::from(format!("session-{index}.json")),
                Arc::new(SystemClock),
                persisted,
            );
            sessions.insert(id, Arc::new(session));
        }
    }

    let list = registry.summaries(SESSION_LIST_LIMIT);
    assert_eq!(list.len(), SESSION_LIST_LIMIT);
    assert_eq!(
        list[0].session_id,
        SessionId::from_uuid(uuid::Uuid::from_u128(SESSION_LIST_LIMIT as u128 + 4))
    );
    assert!(
        !list.iter().any(|item| item.session_id == oldest),
        "超出上限的旧会话不应进入列表，但文件仍保留在磁盘上"
    );
}

#[test]
fn summaries_pick_up_sessions_written_by_another_runtime() {
    let dir = TempDir::new("agent-session-external-list");
    // 先建 reader，模拟它启动时目录还是空的；writer 再落一个会话。
    let reader = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let writer = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let id = session_id();
    let session = writer.get_or_create(id);
    let (_token, _history) = session.begin_turn("另一个进程写的").expect("第一轮");
    session.end_turn(
        Some(vec![
            ChatMessage::user("另一个进程写的"),
            ChatMessage::assistant_text("回答"),
        ]),
        false,
    );

    let list = reader.summaries(50);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].session_id, id);
    // 列表必须把文件读进 registry；否则点开会拿空会话覆盖原文件。
    assert_eq!(reader.get_or_create(id).history_len(), 2);
}

#[test]
fn persisted_session_round_trips_history_tools_and_title() {
    let dir = TempDir::new("agent-session-persist");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let id = session_id();
    let session = registry.get_or_create(id);
    let (_token, _history) = session.begin_turn("你好，讲一下这个项目").expect("第一轮");
    session.end_turn(
        Some(vec![
            ChatMessage::user("你好，讲一下这个项目"),
            ChatMessage::assistant_text("这是回答"),
        ]),
        false,
    );

    let tool = ToolCall {
        id: "call-1".to_owned(),
        session_id: id,
        name: "read_file".to_owned(),
        args: serde_json::json!({ "path": "src/main.ts" }),
        result: Some(serde_json::json!({ "content": "ok" })),
        status: ToolCallStatus::Succeeded,
        approval: None,
        created_at: Timestamp::from_unix_millis(10),
        finished_at: Some(Timestamp::from_unix_millis(11)),
    };
    session.record_tool(tool.clone());
    assert_eq!(session.summary().message_count, 2);
    assert_eq!(session.summary().title, "你好，讲一下这个项目");
    let path = registry.path_for(id).expect("有持久化目录");
    assert!(path.exists(), "写入后会话文件必须存在");
    #[cfg(windows)]
    {
        let bytes = std::fs::read(&path).expect("读会话文件");
        assert!(
            bytes.starts_with(SESSION_MAGIC),
            "Windows 上会话文件必须是 DPAPI 密文，不能落明文"
        );
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("这是回答"), "会话正文不该出现在密文文件里");
    }

    drop(session);
    drop(registry);

    let reloaded = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let view = reloaded.view(id).expect("重启后必须能回放");
    assert_eq!(view.title, "你好，讲一下这个项目");
    assert_eq!(view.messages.len(), 2);
    assert_eq!(
        view.messages[0].role,
        crate::dto::AgentSessionMessageRole::User
    );
    assert_eq!(view.messages[1].text, "这是回答");
    assert_eq!(view.tools.len(), 1);
    assert_eq!(view.tools[0].id, "call-1");

    reloaded.delete(id).expect("删除持久化会话");
    assert!(!path.exists(), "删除后文件必须消失");
    assert!(reloaded.summaries(50).is_empty());
}

#[test]
fn tool_updates_are_coalesced_and_flushed_on_drop() {
    let dir = TempDir::new("agent-session-tool-async");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let id = session_id();
    let session = registry.get_or_create(id);
    let (_token, _history) = session.begin_turn("查一下文件").expect("第一轮");

    // 同一 call id 连续更新：后台只应留下最后一版，且 drop 时必须 flush。
    session.record_tool(tool_call("call-1", ToolCallStatus::Running));
    session.record_tool(tool_call("call-1", ToolCallStatus::Succeeded));

    let path = registry.path_for(id).expect("有持久化目录");
    drop(session);
    drop(registry);

    let reloaded = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let view = reloaded.view(id).expect("重启后必须能回放");
    assert_eq!(view.tools.len(), 1, "同一 call id 只能留一张卡");
    assert_eq!(
        view.tools[0].status,
        ToolCallStatus::Succeeded,
        "异步合并写必须保留最新状态"
    );
    assert!(view.tools[0].result.is_some(), "最后一版的 result 不能丢");
    assert!(path.exists());
}

#[test]
fn end_turn_flushes_tool_snapshot_before_final_write() {
    let dir = TempDir::new("agent-session-tool-flush-order");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let id = session_id();
    let session = registry.get_or_create(id);
    let (_token, _history) = session.begin_turn("查一下文件").expect("第一轮");
    session.record_tool(tool_call("call-1", ToolCallStatus::Running));
    session.record_tool(tool_call("call-1", ToolCallStatus::Succeeded));

    // 回合收尾是同步写：必须先等后台工具卡快照写完，不能让旧快照后落盘
    // 把最终文件和内存状态写回 Running。
    session.end_turn(
        Some(vec![
            ChatMessage::user("查一下文件"),
            ChatMessage::assistant_text("文件没问题"),
        ]),
        false,
    );
    drop(session);
    drop(registry);

    let reloaded = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let view = reloaded.view(id).expect("重启后必须能回放");
    assert_eq!(view.messages.len(), 2);
    assert_eq!(view.tools.len(), 1);
    assert_eq!(view.tools[0].status, ToolCallStatus::Succeeded);
    assert!(view.tools[0].result.is_some());
}

#[test]
fn tool_writer_stops_after_turn_and_restarts_on_the_next_tool() {
    let dir = TempDir::new("agent-session-writer-idle");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let id = session_id();
    let session = registry.get_or_create(id);
    let _ = session.begin_turn("第一轮").expect("第一轮");
    session.record_tool(tool_call("call-1", ToolCallStatus::Running));
    assert!(lock(&session.writer).is_some(), "工具卡应创建写线程");

    session.end_turn(
        Some(vec![
            ChatMessage::user("第一轮"),
            ChatMessage::assistant_text("好的"),
        ]),
        false,
    );
    assert!(
        lock(&session.writer).is_none(),
        "回合结束后应停掉空闲写线程"
    );

    let _ = session.begin_turn("第二轮").expect("第二轮");
    session.record_tool(tool_call("call-1", ToolCallStatus::Succeeded));
    assert!(
        lock(&session.writer).is_some(),
        "下一轮第一次工具卡应重建写线程"
    );
    session.end_turn(
        Some(vec![
            ChatMessage::user("第一轮"),
            ChatMessage::assistant_text("好的"),
            ChatMessage::user("第二轮"),
            ChatMessage::assistant_text("完成"),
        ]),
        false,
    );
    assert!(lock(&session.writer).is_none(), "第二轮结束后同样停线程");
}

#[test]
fn tool_update_after_delete_does_not_resurrect_the_file() {
    let dir = TempDir::new("agent-session-tool-delete");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let id = session_id();
    let session = registry.get_or_create(id);
    let (_token, _history) = session.begin_turn("查一下文件").expect("第一轮");
    session.record_tool(tool_call("call-1", ToolCallStatus::Running));

    registry.delete(id).expect("删除");
    // 删除返回后，在跑的回合同样可能继续记工具卡。
    session.record_tool(tool_call("call-1", ToolCallStatus::Succeeded));

    let path = dir.path().join("agent_sessions").join(format!("{id}.json"));
    assert!(!path.exists(), "被删除的会话不能被异步工具卡写复活");
}

#[test]
fn legacy_plaintext_session_is_migrated_on_load() {
    let dir = TempDir::new("agent-session-legacy");
    let id = session_id();
    let path = dir.path().join("agent_sessions").join(format!("{id}.json"));
    std::fs::create_dir_all(path.parent().expect("有父目录")).expect("建目录");
    let legacy = serde_json::json!({
        "sessionId": id.to_string(),
        "title": "旧明文会话",
        "createdAt": Timestamp::from_unix_millis(10),
        "updatedAt": Timestamp::from_unix_millis(11),
        "history": [{ "User": { "content": "旧消息" } }],
        "tools": [],
    });
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&legacy).expect("序列化旧会话"),
    )
    .expect("写旧明文");

    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let view = registry.view(id).expect("旧明文必须能加载");
    assert_eq!(view.title, "旧明文会话");
    assert_eq!(view.messages.len(), 1);
    assert_eq!(
        view.messages[0].at,
        Timestamp::from_unix_millis(11),
        "旧文件没有逐条时间，必须回退到 updated_at"
    );
    #[cfg(windows)]
    {
        let bytes = std::fs::read(&path).expect("读迁移后的会话文件");
        assert!(
            bytes.starts_with(SESSION_MAGIC),
            "加载旧明文后必须改写为密文"
        );
        assert!(
            !String::from_utf8_lossy(&bytes).contains("旧消息"),
            "迁移后不该留下明文正文"
        );
    }
}

#[test]
fn deleting_a_running_session_does_not_resurrect_its_file() {
    let dir = TempDir::new("agent-session-delete-running");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let id = session_id();
    let session = registry.get_or_create(id);
    let (_token, _history) = session.begin_turn("跑一半就删").expect("第一轮");
    let path = registry.path_for(id).expect("有持久化目录");

    registry.delete(id).expect("删除");
    // 删除返回后，回合任务仍持有 Arc；它的收尾不能把文件写回来。
    session.end_turn(Some(vec![ChatMessage::user("跑一半就删")]), false);

    assert!(!path.exists(), "被删除的会话不能在收尾时复活");
}

#[test]
fn summaries_page_walks_equal_timestamps_without_gaps_or_duplicates() {
    let registry = SessionRegistry::new();
    let stamp = Timestamp::from_unix_millis(42);
    let ids: Vec<_> = (0u128..6)
        .map(|index| SessionId::from_uuid(uuid::Uuid::from_u128(index)))
        .collect();
    for (index, id) in ids.iter().enumerate() {
        insert_session(
            &registry,
            *id,
            stamp,
            PathBuf::from(format!("summary-{index}.json")),
            false,
        );
    }

    // 全部同一毫秒：次序只能靠 session_id 倒序，游标也必须带 ID。
    let first = registry.summaries_page(2, None);
    assert_eq!(first.len(), 2);
    assert_eq!(first[0].session_id, ids[5]);
    assert_eq!(first[1].session_id, ids[4]);
    let cursor = crate::dto::AgentSessionCursor {
        updated_at: first[1].updated_at,
        session_id: first[1].session_id,
    };
    let second = registry.summaries_page(2, Some(cursor));
    assert_eq!(second.len(), 2);
    assert_eq!(second[0].session_id, ids[3]);
    assert_eq!(second[1].session_id, ids[2]);
    let cursor = crate::dto::AgentSessionCursor {
        updated_at: second[1].updated_at,
        session_id: second[1].session_id,
    };
    let third = registry.summaries_page(2, Some(cursor));
    assert_eq!(third.len(), 2);
    assert_eq!(third[0].session_id, ids[1]);
    assert_eq!(third[1].session_id, ids[0]);

    let mut walked: Vec<_> = first
        .into_iter()
        .chain(second)
        .chain(third)
        .map(|session| session.session_id)
        .collect();
    walked.sort();
    assert_eq!(walked, ids, "三页必须不重不漏地覆盖全部会话");
}

#[test]
fn prune_sessions_is_dry_run_by_default_and_respects_the_count() {
    let dir = TempDir::new("agent-session-prune-count");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let ids: Vec<_> = (0u128..5)
        .map(|index| SessionId::from_uuid(uuid::Uuid::from_u128(index)))
        .collect();
    let mut paths = Vec::new();
    for (index, id) in ids.iter().enumerate() {
        let path = registry.path_for(*id).expect("有持久化目录");
        insert_session(
            &registry,
            *id,
            Timestamp::from_unix_millis(index as i64 + 100),
            path.clone(),
            true,
        );
        paths.push(path);
    }

    let dry = registry
        .prune_sessions(Some(2), None, true)
        .expect("预演清理");
    assert!(dry.dry_run);
    assert_eq!(dry.candidates, 3);
    assert!(dry.removed.is_empty());
    assert_eq!(dry.skipped_busy, 0);
    assert!(paths.iter().all(|path| path.exists()), "预演不能删文件");

    let applied = registry
        .prune_sessions(Some(2), None, false)
        .expect("执行清理");
    assert!(!applied.dry_run);
    assert_eq!(applied.candidates, 3);
    assert_eq!(applied.removed.len(), 3);
    assert_eq!(applied.removed, vec![ids[2], ids[1], ids[0]]);
    assert!(!paths[0].exists(), "超出条数的最旧会话文件应删除");
    assert!(!paths[1].exists(), "超出条数的旧会话文件应删除");
    assert!(!paths[2].exists(), "超出条数的旧会话文件应删除");
    assert!(paths[3].exists(), "保留最近两条中的第一条");
    assert!(paths[4].exists(), "保留最近两条中的第二条");
    assert_eq!(registry.len(), 2);
}

#[test]
fn prune_sessions_skips_busy_and_honours_the_age_rule() {
    let dir = TempDir::new("agent-session-prune-age-busy");
    let registry = SessionRegistry::load(dir.path().to_path_buf(), Arc::new(SystemClock));
    let now = SystemClock.now();
    let day = 24 * 60 * 60 * 1000;
    let old = Timestamp::from_unix_millis(now.unix_millis() - 10 * day);
    let fresh = Timestamp::from_unix_millis(now.unix_millis() - day / 2);
    let old_id = SessionId::from_uuid(uuid::Uuid::from_u128(0));
    let fresh_id = SessionId::from_uuid(uuid::Uuid::from_u128(1));
    let old_path = registry.path_for(old_id).expect("有持久化目录");
    insert_session(&registry, old_id, old, old_path.clone(), true);
    let fresh_path = registry.path_for(fresh_id).expect("有持久化目录");
    insert_session(&registry, fresh_id, fresh, fresh_path.clone(), true);

    // 让旧会话处于 busy：它是唯一命中“超过 1 天”的候选，清理必须跳过它。
    let old_session = registry.get(old_id).expect("旧会话还在");
    lock(&old_session.inner).busy = true;
    let result = registry
        .prune_sessions(None, Some(1), false)
        .expect("按天清理");
    assert_eq!(result.candidates, 1);
    assert_eq!(result.skipped_busy, 1);
    assert!(result.removed.is_empty());
    assert!(old_path.exists(), "busy 会话不能被保留清理删掉");
    assert!(fresh_path.exists(), "一天内的会话不在候选里");

    assert!(registry.prune_sessions(None, None, true).is_err());
    assert!(registry.prune_sessions(Some(0), Some(0), true).is_err());
}
