//! 正式 Bot 会话：写进项目里的多会话历史。
//!
//! 与 [`crate::app::bot_chat`] 的分工：
//!
//! - `bot_chat` 保持无状态：历史由调用方带来，不落库；用于兼容旧试聊/探针。
//! - 本模块把“会话文件 + 轮次”落进 `.hbot/bot_sessions/<bot>/<session>.json`，
//!   再把最近的历史交给 `bot_chat`，不复制模型/角色扮演编译逻辑。
//!
//! 写入只走 [`Workspace::write_internal_file`]：临时文件 + rename，且拒绝 `.hbot`
//! 符号链接逃逸。读取/列目录/删除是核心自有状态，先 canonicalize 再确认仍在项目根内。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hbot_core::{BotId, BotSessionId, HbotError, Timestamp};
use hbot_roleplay::RegexTarget;
use hbot_workspace::Workspace;
use serde::{Deserialize, Serialize};

use crate::app::runtime::bots_doc;
use crate::app::{AppState, bot_chat, roleplay};
use crate::dto::{
    BotChatMessage, BotChatReply, BotSessionDeleteResult, BotSessionReply, BotSessionSummary,
    BotSessionTurn, BotSessionView, Event,
};

/// 会话目录（相对项目根）。
pub const SESSION_DIR: &str = ".hbot/bot_sessions";
/// 当前文件格式版本。
const SESSION_VERSION: u32 = 1;
/// 默认标题。
const DEFAULT_TITLE: &str = "新对话";
/// 标题最多字符数。
const MAX_TITLE_CHARS: usize = 60;
/// 自动标题取用户输入的字符数。
const AUTO_TITLE_CHARS: usize = 30;
/// 列表摘要取最后一条正文的字符数。
const PREVIEW_CHARS: usize = 80;

/// 会话文件的 v1 结构；不直接暴露给 UI（UI 看 [`BotSessionView`]）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionFile {
    /// 格式版本。
    pub version: u32,
    /// 会话 ID。
    pub id: BotSessionId,
    /// 所属 Bot。
    pub bot_id: BotId,
    /// 标题。
    pub title: String,
    /// 创建时间。
    pub created_at: Timestamp,
    /// 最后更新时间。
    pub updated_at: Timestamp,
    /// 轮次（从旧到新）。
    pub turns: Vec<BotSessionTurn>,
}

impl SessionFile {
    fn summary(&self) -> BotSessionSummary {
        let last = self.turns.last();
        BotSessionSummary {
            id: self.id,
            bot_id: self.bot_id,
            title: self.title.clone(),
            created_at: self.created_at,
            updated_at: self.updated_at,
            turn_count: count_u32(self.turns.len()),
            last_role: last.map(|turn| turn.role.clone()),
            last_preview: last
                .map(|turn| turn.content.chars().take(PREVIEW_CHARS).collect())
                .unwrap_or_default(),
        }
    }

    fn view(&self) -> BotSessionView {
        let summary = self.summary();
        BotSessionView {
            id: summary.id,
            bot_id: summary.bot_id,
            title: summary.title,
            created_at: summary.created_at,
            updated_at: summary.updated_at,
            turn_count: summary.turn_count,
            last_role: summary.last_role,
            last_preview: summary.last_preview,
            turns: self.turns.clone(),
        }
    }

    fn validate(&self) -> Result<(), HbotError> {
        if self.version != SESSION_VERSION {
            return Err(HbotError::invalid(format!(
                "Bot 会话版本 {} 不支持（当前只支持 {SESSION_VERSION}）",
                self.version
            )));
        }
        validate_title(&self.title)?;
        if self.turns.len() > u32::MAX as usize {
            return Err(HbotError::invalid("Bot 会话轮次过多"));
        }
        for turn in &self.turns {
            if turn.role != "user" && turn.role != "assistant" {
                return Err(HbotError::invalid(format!(
                    "Bot 会话包含不支持的轮次角色 `{}`",
                    turn.role
                )));
            }
        }
        Ok(())
    }
}

/// 列出当前 Bot 的会话；坏文件跳过并 warn，不阻断整个列表。
pub fn list_sessions(
    workspace: &Workspace,
    bot_id: BotId,
) -> Result<Vec<BotSessionSummary>, HbotError> {
    let root = workspace.root();
    let dir = session_dir(root, bot_id);
    let dir = match checked_existing(root, &dir) {
        Ok(dir) => dir,
        Err(error) if is_not_found(&error) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    if !dir.is_dir() {
        return Ok(Vec::new());
    }

    let reading = std::fs::read_dir(&dir)
        .map_err(|error| HbotError::internal(format!("读取 Bot 会话目录失败：{error}")))?;
    let mut summaries = Vec::new();
    for item in reading {
        let entry = match item {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(error = %error, "跳过不可读的 Bot 会话目录项");
                continue;
            }
        };
        let path = entry.path();
        if path.extension().and_then(OsStr::to_str) != Some("json") {
            continue;
        }
        match read_session_file(root, &path, bot_id, None) {
            Ok(file) => summaries.push(file.summary()),
            Err(error) => {
                tracing::warn!(
                    file = %path.file_name().and_then(OsStr::to_str).unwrap_or("<unknown>"),
                    error = %error,
                    "跳过损坏的 Bot 会话文件"
                );
            }
        }
    }
    summaries.sort_by(|left, right| {
        right
            .updated_at
            .unix_millis()
            .cmp(&left.updated_at.unix_millis())
            .then_with(|| left.id.to_string().cmp(&right.id.to_string()))
    });
    Ok(summaries)
}

/// 读取一份会话；不存在时报 `-32001`，坏文件报 `-32002`。
pub fn read_session(
    workspace: &Workspace,
    bot_id: BotId,
    session_id: BotSessionId,
) -> Result<BotSessionView, HbotError> {
    let root = workspace.root();
    let path = session_path(root, bot_id, session_id);
    let file = read_session_file(root, &path, bot_id, Some(session_id))?;
    Ok(file.view())
}

/// 新建一份会话；`greeting` 是已经过 `Assistant` 正则改写的真实开场白。
pub fn create_session(
    workspace: &Workspace,
    bot_id: BotId,
    session_id: BotSessionId,
    title: Option<&str>,
    greeting: Option<String>,
    now: Timestamp,
) -> Result<BotSessionView, HbotError> {
    let title = match title {
        Some(title) if !title.trim().is_empty() => normalize_title(title)?,
        _ => DEFAULT_TITLE.to_owned(),
    };
    let mut turns = Vec::new();
    if let Some(greeting) = greeting.filter(|text| !text.trim().is_empty()) {
        turns.push(BotSessionTurn {
            role: "assistant".to_owned(),
            content: greeting,
            at: now,
            model: Some("roleplay:first_mes".to_owned()),
            prompt_tokens: 0,
            completion_tokens: 0,
            source: Some("first_mes".to_owned()),
        });
    }
    let file = SessionFile {
        version: SESSION_VERSION,
        id: session_id,
        bot_id,
        title,
        created_at: now,
        updated_at: now,
        turns,
    };
    file.validate()?;
    write_session_file(workspace, &file)?;
    Ok(file.view())
}

/// 重命名；只改标题和 `updatedAt`。
pub fn rename_session(
    workspace: &Workspace,
    bot_id: BotId,
    session_id: BotSessionId,
    title: &str,
    now: Timestamp,
) -> Result<BotSessionSummary, HbotError> {
    let root = workspace.root();
    let path = session_path(root, bot_id, session_id);
    let mut file = read_session_file(root, &path, bot_id, Some(session_id))?;
    file.title = normalize_title(title)?;
    file.updated_at = now;
    write_session_file(workspace, &file)?;
    Ok(file.summary())
}

/// 删除；文件本来就不存在时返回 `false`，不是错误。
pub fn delete_session(
    workspace: &Workspace,
    bot_id: BotId,
    session_id: BotSessionId,
) -> Result<bool, HbotError> {
    let root = workspace.root();
    let path = session_path(root, bot_id, session_id);
    let path = match checked_existing(root, &path) {
        Ok(path) => path,
        Err(error) if is_not_found(&error) => return Ok(false),
        Err(error) => return Err(error),
    };
    std::fs::remove_file(&path)
        .map_err(|error| HbotError::internal(format!("删除 Bot 会话失败：{error}")))?;
    // 只有目录空了才删；还有其他会话/未知文件时静默保留。
    if let Some(dir) = path.parent()
        && let Ok(dir) = checked_existing(root, dir)
    {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(true)
}

/// 追加一条 user + assistant；调用方保证 `reply` 已成功返回。
pub(crate) fn append_exchange(
    workspace: &Workspace,
    mut file: SessionFile,
    user_text: &str,
    user_at: Timestamp,
    reply: &BotChatReply,
    reply_at: Timestamp,
) -> Result<BotSessionView, HbotError> {
    let had_user = file.turns.iter().any(|turn| turn.role == "user");
    let title_is_default = file.title == DEFAULT_TITLE;
    file.turns.push(BotSessionTurn {
        role: "user".to_owned(),
        content: user_text.to_owned(),
        at: user_at,
        model: None,
        prompt_tokens: 0,
        completion_tokens: 0,
        source: None,
    });
    file.turns.push(assistant_turn(reply, reply_at));
    if !had_user && title_is_default {
        file.title = auto_title(user_text);
    }
    file.updated_at = reply_at;
    file.validate()?;
    write_session_file(workspace, &file)?;
    Ok(file.view())
}

/// 把最后一条 assistant 替换成新回复；失败时调用方不落盘。
pub(crate) fn replace_last_reply(
    workspace: &Workspace,
    mut file: SessionFile,
    reply: &BotChatReply,
    reply_at: Timestamp,
) -> Result<BotSessionView, HbotError> {
    let last = file
        .turns
        .pop()
        .ok_or_else(|| HbotError::invalid("空会话没有可重新生成的回复"))?;
    if last.role != "assistant" {
        return Err(HbotError::invalid("最后一条不是 assistant，不能重新生成"));
    }
    file.turns.push(assistant_turn(reply, reply_at));
    file.updated_at = reply_at;
    file.validate()?;
    write_session_file(workspace, &file)?;
    Ok(file.view())
}

/// 读取会话文件，供 Chat / Regenerate 先取历史。
pub(crate) fn load_file(
    workspace: &Workspace,
    bot_id: BotId,
    session_id: BotSessionId,
) -> Result<SessionFile, HbotError> {
    let root = workspace.root();
    let path = session_path(root, bot_id, session_id);
    read_session_file(root, &path, bot_id, Some(session_id))
}

/// 把会话轮次投影成 `bot_chat` 的最小历史；只取最近 `MAX_CHAT_MESSAGES - 1` 条，
/// 给本次 user 留一个位置。
pub(crate) fn recent_messages(file: &SessionFile) -> Vec<BotChatMessage> {
    let start = file
        .turns
        .len()
        .saturating_sub(bot_chat::MAX_CHAT_MESSAGES - 1);
    file.turns[start..]
        .iter()
        .map(|turn| BotChatMessage {
            role: turn.role.clone(),
            content: turn.content.clone(),
        })
        .collect()
}

/// 命令层：列出。
pub async fn command_list(
    state: &Arc<AppState>,
    bot_id: BotId,
) -> Result<Vec<BotSessionSummary>, HbotError> {
    let workspace = require_bot(state, bot_id).await?;
    let workspace_for_read = Arc::clone(&workspace);
    state
        .blocking(move || list_sessions(&workspace_for_read, bot_id))
        .await
}

/// 命令层：读取。
pub async fn command_get(
    state: &Arc<AppState>,
    bot_id: BotId,
    session_id: BotSessionId,
) -> Result<BotSessionView, HbotError> {
    let workspace = require_bot(state, bot_id).await?;
    state
        .blocking(move || read_session(&workspace, bot_id, session_id))
        .await
}

/// 命令层：新建；有角色卡时只写入真实 `first_mes`，不调模型。
pub async fn command_create(
    state: &Arc<AppState>,
    bot_id: BotId,
    title: Option<String>,
) -> Result<BotSessionView, HbotError> {
    let workspace = require_bot(state, bot_id).await?;
    let now = state.clock().now();
    let root = workspace.root().to_path_buf();
    let runtime = state
        .blocking(move || roleplay::load(&root, bot_id, now))
        .await?;
    let greeting = runtime
        .as_ref()
        .map(|runtime| runtime.rewrite(runtime.card.first_mes.trim(), RegexTarget::Assistant));
    let session_id = state.ids().bot_session_id();
    let workspace_for_write = Arc::clone(&workspace);
    state
        .blocking(move || {
            create_session(
                &workspace_for_write,
                bot_id,
                session_id,
                title.as_deref(),
                greeting,
                now,
            )
        })
        .await
}

/// 把模型文本增量广播给订阅了事件通道的 UI。
///
/// 事件只用于展示；最终轮次仍由命令成功后的 `BotSessionReply` 落盘并返回。
fn chat_delta_sink(
    events: Arc<crate::app::EventBus>,
    bot_id: BotId,
    session_id: BotSessionId,
) -> bot_chat::ChatDeltaSink {
    Arc::new(move |text: &str| {
        if text.is_empty() {
            return;
        }
        let _ = events.send(Event::BotChatDelta {
            bot_id,
            session_id,
            text: text.to_owned(),
        });
    })
}

/// 命令层：发送。模型失败不写 user，避免留下半轮。
pub async fn command_chat(
    state: &Arc<AppState>,
    bot_id: BotId,
    session_id: BotSessionId,
    text: String,
) -> Result<BotSessionReply, HbotError> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err(HbotError::invalid("消息正文不能为空"));
    }
    if text.chars().count() > bot_chat::MAX_CHAT_CHARS {
        return Err(HbotError::invalid(format!(
            "单条消息最多 {} 字符",
            bot_chat::MAX_CHAT_CHARS
        )));
    }
    let workspace = require_bot(state, bot_id).await?;
    let file = {
        let workspace_for_read = Arc::clone(&workspace);
        state
            .blocking(move || load_file(&workspace_for_read, bot_id, session_id))
            .await?
    };
    let mut messages = recent_messages(&file);
    messages.push(BotChatMessage {
        role: "user".to_owned(),
        content: text.clone(),
    });
    let user_at = state.clock().now();
    let reply = bot_chat::chat_with_delta(
        state,
        bot_id,
        messages,
        Some(chat_delta_sink(
            Arc::clone(state.events()),
            bot_id,
            session_id,
        )),
    )
    .await?;
    let reply_at = state.clock().now();
    let workspace_for_write = Arc::clone(&workspace);
    let reply_for_write = reply.clone();
    state
        .blocking(move || {
            append_exchange(
                &workspace_for_write,
                file,
                &text,
                user_at,
                &reply_for_write,
                reply_at,
            )
        })
        .await
        .map(|session| BotSessionReply { session, reply })
}

/// 命令层：重新生成。最后一条必须是 assistant，且它前面必须还有用户轮次。
pub async fn command_regenerate(
    state: &Arc<AppState>,
    bot_id: BotId,
    session_id: BotSessionId,
) -> Result<BotSessionReply, HbotError> {
    let workspace = require_bot(state, bot_id).await?;
    let file = {
        let workspace_for_read = Arc::clone(&workspace);
        state
            .blocking(move || load_file(&workspace_for_read, bot_id, session_id))
            .await?
    };
    let mut base = file.clone();
    let last = base
        .turns
        .pop()
        .ok_or_else(|| HbotError::invalid("空会话没有可重新生成的回复"))?;
    if last.role != "assistant" {
        return Err(HbotError::invalid("最后一条不是 assistant，不能重新生成"));
    }
    if !base.turns.last().is_some_and(|turn| turn.role == "user") {
        return Err(HbotError::invalid(
            "最后一条 assistant 前没有用户消息，不能重新生成",
        ));
    }
    let messages = recent_messages(&base);
    let reply = bot_chat::chat_with_delta(
        state,
        bot_id,
        messages,
        Some(chat_delta_sink(
            Arc::clone(state.events()),
            bot_id,
            session_id,
        )),
    )
    .await?;
    let reply_at = state.clock().now();
    let workspace_for_write = Arc::clone(&workspace);
    let reply_for_write = reply.clone();
    state
        .blocking(move || {
            replace_last_reply(&workspace_for_write, file, &reply_for_write, reply_at)
        })
        .await
        .map(|session| BotSessionReply { session, reply })
}

/// 命令层：重命名。
pub async fn command_rename(
    state: &Arc<AppState>,
    bot_id: BotId,
    session_id: BotSessionId,
    title: String,
) -> Result<BotSessionSummary, HbotError> {
    let workspace = require_bot(state, bot_id).await?;
    let now = state.clock().now();
    state
        .blocking(move || rename_session(&workspace, bot_id, session_id, &title, now))
        .await
}

/// 命令层：删除。
pub async fn command_delete(
    state: &Arc<AppState>,
    bot_id: BotId,
    session_id: BotSessionId,
) -> Result<BotSessionDeleteResult, HbotError> {
    let workspace = require_bot(state, bot_id).await?;
    let deleted = state
        .blocking(move || delete_session(&workspace, bot_id, session_id))
        .await?;
    Ok(BotSessionDeleteResult { deleted })
}

/// 校验当前项目与 Bot 存在，并返回 workspace 快照。
async fn require_bot(state: &Arc<AppState>, bot_id: BotId) -> Result<Arc<Workspace>, HbotError> {
    let workspace = state.workspace()?;
    let root = workspace.root().to_path_buf();
    let doc = state.blocking(move || bots_doc::read_doc(&root)).await?;
    if !bots_doc::contains(&doc, bot_id) {
        return Err(HbotError::invalid(format!("bots.json 里没有 bot {bot_id}")));
    }
    Ok(workspace)
}

fn assistant_turn(reply: &BotChatReply, at: Timestamp) -> BotSessionTurn {
    BotSessionTurn {
        role: "assistant".to_owned(),
        content: reply.text.clone(),
        at,
        model: Some(reply.model.clone()),
        prompt_tokens: reply.prompt_tokens,
        completion_tokens: reply.completion_tokens,
        source: Some(reply.source.clone()),
    }
}

fn write_session_file(workspace: &Workspace, file: &SessionFile) -> Result<(), HbotError> {
    let rel = session_rel(file.bot_id, file.id);
    let mut text = serde_json::to_string_pretty(file)
        .map_err(|error| HbotError::internal(format!("序列化 Bot 会话失败：{error}")))?;
    text.push('\n');
    workspace.write_internal_file(Path::new(&rel), &text, None)?;
    Ok(())
}

fn read_session_file(
    root: &Path,
    path: &Path,
    bot_id: BotId,
    expected_id: Option<BotSessionId>,
) -> Result<SessionFile, HbotError> {
    let path = checked_existing(root, path)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| HbotError::internal(format!("读取 Bot 会话失败：{error}")))?;
    let file: SessionFile = serde_json::from_str(&text)
        .map_err(|error| HbotError::invalid(format!("Bot 会话 JSON 不合法：{error}")))?;
    file.validate()?;
    if file.bot_id != bot_id {
        return Err(HbotError::invalid("Bot 会话与当前 Bot 不匹配"));
    }
    if let Some(expected) = expected_id
        && file.id != expected
    {
        return Err(HbotError::invalid("Bot 会话 ID 与请求不匹配"));
    }
    if let Some(stem) = path.file_stem().and_then(OsStr::to_str)
        && stem != file.id.to_string()
    {
        return Err(HbotError::invalid("Bot 会话文件名与文件内 ID 不匹配"));
    }
    Ok(file)
}

/// 解析一个已存在的路径并确认仍在项目根内；`NotFound` 的映射由调用方决定。
fn checked_existing(root: &Path, path: &Path) -> Result<PathBuf, HbotError> {
    let canonical = std::fs::canonicalize(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            HbotError::not_found("Bot 会话文件", path.display().to_string())
        } else {
            HbotError::internal(format!("解析 Bot 会话路径失败：{error}"))
        }
    })?;
    if !canonical.starts_with(root) {
        return Err(HbotError::invalid("Bot 会话路径逃出了项目根"));
    }
    Ok(canonical)
}

fn is_not_found(error: &HbotError) -> bool {
    matches!(error, HbotError::NotFound { .. })
}

fn session_rel(bot_id: BotId, session_id: BotSessionId) -> String {
    format!("{SESSION_DIR}/{bot_id}/{session_id}.json")
}

fn session_dir(root: &Path, bot_id: BotId) -> PathBuf {
    root.join(SESSION_DIR).join(bot_id.to_string())
}

fn session_path(root: &Path, bot_id: BotId, session_id: BotSessionId) -> PathBuf {
    session_dir(root, bot_id).join(format!("{session_id}.json"))
}

fn normalize_title(title: &str) -> Result<String, HbotError> {
    let title = title.trim();
    let count = title.chars().count();
    if count == 0 {
        return Err(HbotError::invalid("会话标题不能为空"));
    }
    if count > MAX_TITLE_CHARS {
        return Err(HbotError::invalid(format!(
            "会话标题最多 {MAX_TITLE_CHARS} 个字符"
        )));
    }
    validate_title(title)?;
    Ok(title.to_owned())
}

fn validate_title(title: &str) -> Result<(), HbotError> {
    if title.trim().is_empty() {
        return Err(HbotError::invalid("会话标题不能为空"));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(HbotError::invalid(format!(
            "会话标题最多 {MAX_TITLE_CHARS} 个字符"
        )));
    }
    Ok(())
}

fn auto_title(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = one_line.chars().take(AUTO_TITLE_CHARS).collect();
    let title = title.trim();
    if title.is_empty() {
        DEFAULT_TITLE.to_owned()
    } else {
        title.to_owned()
    }
}

fn count_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::TempDir;

    fn fixture(label: &str) -> (TempDir, Workspace, BotId) {
        let dir = TempDir::new(label);
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).expect("mkdir project");
        let workspace = Workspace::open(root).expect("open workspace");
        let bot_id = BotId::from_uuid(uuid::Uuid::from_u128(0x1234));
        (dir, workspace, bot_id)
    }

    fn now(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis)
    }

    #[tokio::test]
    async fn chat_delta_sink_emits_scoped_event_and_skips_empty_text() {
        let bus = Arc::new(crate::app::EventBus::new());
        let mut receiver = bus.subscribe();
        let bot_id = BotId::from_uuid(uuid::Uuid::from_u128(0x1234));
        let session_id = BotSessionId::from_uuid(uuid::Uuid::from_u128(0x5678));
        let sink = chat_delta_sink(Arc::clone(&bus), bot_id, session_id);

        sink("");
        sink("你");
        sink("好");

        let first = receiver.recv().await.expect("first delta");
        let second = receiver.recv().await.expect("second delta");
        match first {
            Event::BotChatDelta {
                bot_id: event_bot,
                session_id: event_session,
                text,
            } => {
                assert_eq!(event_bot, bot_id);
                assert_eq!(event_session, session_id);
                assert_eq!(text, "你");
            }
            other => panic!("unexpected event: {other:?}"),
        }
        match second {
            Event::BotChatDelta { text, .. } => assert_eq!(text, "好"),
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(receiver.try_recv().is_err(), "空增量不应发事件");
    }

    #[test]
    fn create_list_read_rename_delete() {
        let (_dir, workspace, bot_id) = fixture("bot-session-crud");
        let session_id = BotSessionId::from_uuid(uuid::Uuid::from_u128(0x5678));
        let created = create_session(
            &workspace,
            bot_id,
            session_id,
            None,
            Some("你好".to_owned()),
            now(100),
        )
        .expect("create");
        assert_eq!(created.title, DEFAULT_TITLE);
        assert_eq!(created.turns.len(), 1);
        assert_eq!(created.turns[0].source.as_deref(), Some("first_mes"));

        let listed = list_sessions(&workspace, bot_id).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, session_id);
        assert_eq!(listed[0].turn_count, 1);

        let read = read_session(&workspace, bot_id, session_id).expect("read");
        assert_eq!(read.turns[0].content, "你好");

        let renamed =
            rename_session(&workspace, bot_id, session_id, "新标题", now(200)).expect("rename");
        assert_eq!(renamed.title, "新标题");
        assert_eq!(renamed.updated_at.unix_millis(), 200);

        assert!(delete_session(&workspace, bot_id, session_id).expect("delete"));
        assert!(
            !delete_session(&workspace, bot_id, session_id).expect("delete twice"),
            "第二次删除应为 false"
        );
        assert!(
            list_sessions(&workspace, bot_id)
                .expect("list empty")
                .is_empty()
        );
    }

    #[test]
    fn list_sorts_by_updated_at_desc_and_skips_bad_json() {
        let (_dir, workspace, bot_id) = fixture("bot-session-list");
        let first = BotSessionId::from_uuid(uuid::Uuid::from_u128(1));
        let second = BotSessionId::from_uuid(uuid::Uuid::from_u128(2));
        create_session(&workspace, bot_id, first, Some("first"), None, now(10)).expect("first");
        create_session(&workspace, bot_id, second, Some("second"), None, now(20)).expect("second");
        let bad = session_dir(workspace.root(), bot_id).join("broken.json");
        std::fs::create_dir_all(bad.parent().unwrap()).unwrap();
        std::fs::write(&bad, "{ not json").unwrap();

        let listed = list_sessions(&workspace, bot_id).expect("list");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, second);
        assert_eq!(listed[1].id, first);
    }

    #[test]
    fn append_exchange_keeps_full_history_and_auto_titles() {
        let (_dir, workspace, bot_id) = fixture("bot-session-chat");
        let session_id = BotSessionId::from_uuid(uuid::Uuid::from_u128(3));
        let created = create_session(&workspace, bot_id, session_id, None, None, now(1))
            .expect("create empty");
        let file = load_file(&workspace, bot_id, session_id).expect("load");
        let reply = BotChatReply {
            text: "收到".to_owned(),
            model: "mock".to_owned(),
            prompt_tokens: 2,
            completion_tokens: 1,
            source: "model".to_owned(),
            context: None,
        };
        let view = append_exchange(
            &workspace,
            file,
            "这是第一条用户消息",
            now(2),
            &reply,
            now(3),
        )
        .expect("append");
        assert_eq!(view.turns.len(), 2);
        assert_eq!(view.turns[1].role, "assistant");
        assert_eq!(view.turns[1].content, "收到");
        assert_eq!(view.title, "这是第一条用户消息");
        assert_eq!(view.turn_count, 2);

        let file = load_file(&workspace, bot_id, session_id).expect("reload");
        let view = append_exchange(&workspace, file, "第二条", now(4), &reply, now(5))
            .expect("append again");
        assert_eq!(view.title, "这是第一条用户消息", "已有用户轮次后不再改名");
        assert_eq!(view.turns.len(), 4);
        assert_eq!(created.turns.len(), 0);
    }

    #[test]
    fn replace_last_reply_requires_assistant() {
        let (_dir, workspace, bot_id) = fixture("bot-session-regen");
        let session_id = BotSessionId::from_uuid(uuid::Uuid::from_u128(4));
        create_session(&workspace, bot_id, session_id, None, None, now(1)).expect("create");
        let file = load_file(&workspace, bot_id, session_id).expect("load");
        let reply = BotChatReply {
            text: "hello".to_owned(),
            model: "mock".to_owned(),
            prompt_tokens: 0,
            completion_tokens: 0,
            source: "model".to_owned(),
            context: None,
        };
        let file = {
            let mut file = file;
            file.turns.push(BotSessionTurn {
                role: "user".to_owned(),
                content: "hi".to_owned(),
                at: now(2),
                model: None,
                prompt_tokens: 0,
                completion_tokens: 0,
                source: None,
            });
            file.turns.push(assistant_turn(&reply, now(3)));
            file
        };
        let view = replace_last_reply(&workspace, file, &reply, now(4)).expect("replace");
        assert_eq!(view.turns.last().unwrap().at.unix_millis(), 4);
        assert_eq!(view.turns.len(), 2);
        assert!(view.turns.last().unwrap().role == "assistant");
    }

    #[test]
    fn recent_messages_is_capped_and_keeps_the_tail() {
        let file = SessionFile {
            version: SESSION_VERSION,
            id: BotSessionId::from_uuid(uuid::Uuid::from_u128(5)),
            bot_id: BotId::from_uuid(uuid::Uuid::from_u128(6)),
            title: DEFAULT_TITLE.to_owned(),
            created_at: now(0),
            updated_at: now(0),
            turns: (0..bot_chat::MAX_CHAT_MESSAGES + 10)
                .map(|index| BotSessionTurn {
                    role: if index % 2 == 0 { "user" } else { "assistant" }.to_owned(),
                    content: format!("m{index}"),
                    at: now(index as i64),
                    model: None,
                    prompt_tokens: 0,
                    completion_tokens: 0,
                    source: None,
                })
                .collect(),
        };
        let messages = recent_messages(&file);
        assert_eq!(messages.len(), bot_chat::MAX_CHAT_MESSAGES - 1);
        assert_eq!(messages.first().unwrap().content, "m11");
        assert_eq!(
            messages.last().unwrap().content,
            format!("m{}", bot_chat::MAX_CHAT_MESSAGES + 9)
        );
    }
}
