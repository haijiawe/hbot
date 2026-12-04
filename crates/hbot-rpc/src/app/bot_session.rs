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

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use hbot_bot::{ConversationRef, OutboundEnvelope, SessionJournal};
use hbot_core::{
    BotId, BotSessionId, ConversationKind, HbotError, IdGenerator, InboundMessage, Timestamp,
};
use hbot_roleplay::RegexTarget;
use hbot_workspace::Workspace;
use serde::{Deserialize, Serialize};

use crate::app::runtime::bots_doc;
use crate::app::{AppState, bot_chat, roleplay};
use crate::dto::{
    BotChatMessage, BotChatReply, BotSessionDeleteResult, BotSessionOrigin, BotSessionReply,
    BotSessionSummary, BotSessionTurn, BotSessionView, Event,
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
    /// 平台来源；本地试聊为 `None`。
    #[serde(default)]
    pub origin: Option<BotSessionOrigin>,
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
            origin: self.origin.clone(),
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
            origin: summary.origin,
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

/// 新建会话时写入的开场白；`source` 只允许 `first_mes` / `alternate_greeting`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionGreeting {
    pub text: String,
    pub source: &'static str,
}

impl SessionGreeting {
    fn new(text: impl Into<String>, source: &'static str) -> Self {
        Self {
            text: text.into(),
            source,
        }
    }
}

/// 把 UI 传来的开场白原文映射到角色卡里的真实条目。
///
/// - `None`：默认使用 `first_mes`；
/// - `Some("")`：明确要空白会话，不写 assistant 轮次；
/// - `Some(text)`：必须命中 `first_mes` 或某条非空 `alternate_greetings`。
fn select_greeting(
    runtime: Option<&roleplay::Runtime>,
    requested: Option<&str>,
) -> Result<Option<SessionGreeting>, HbotError> {
    let requested = requested.map(str::trim);
    let Some(runtime) = runtime else {
        return match requested {
            None | Some("") => Ok(None),
            Some(_) => Err(HbotError::invalid(
                "当前 Bot 没有可用的角色卡，不能写入角色卡开场白",
            )),
        };
    };
    let card = &runtime.card;
    let first = card.first_mes.trim();
    let picked = match requested {
        None => (!first.is_empty()).then_some((first, "first_mes")),
        Some("") => None,
        Some(text) if text == first => Some((first, "first_mes")),
        Some(text) => card
            .alternate_greetings
            .iter()
            .map(|greeting| greeting.trim())
            .find(|greeting| !greeting.is_empty() && *greeting == text)
            .map(|greeting| (greeting, "alternate_greeting")),
    };
    match picked {
        Some((text, source)) => Ok(Some(SessionGreeting::new(
            runtime.rewrite(text, RegexTarget::Assistant),
            source,
        ))),
        None if requested.is_some_and(|text| !text.is_empty()) => Err(HbotError::invalid(
            "开场白不在当前角色卡里；请刷新角色卡后重试",
        )),
        None => Ok(None),
    }
}

/// 新建一份会话；`greeting` 是已经过 `Assistant` 正则改写的真实开场白。
pub(crate) fn create_session(
    workspace: &Workspace,
    bot_id: BotId,
    session_id: BotSessionId,
    title: Option<&str>,
    greeting: Option<SessionGreeting>,
    now: Timestamp,
) -> Result<BotSessionView, HbotError> {
    let title = match title {
        Some(title) if !title.trim().is_empty() => normalize_title(title)?,
        _ => DEFAULT_TITLE.to_owned(),
    };
    let mut turns = Vec::new();
    if let Some(greeting) = greeting.filter(|greeting| !greeting.text.trim().is_empty()) {
        turns.push(BotSessionTurn {
            role: "assistant".to_owned(),
            content: greeting.text,
            at: now,
            model: Some(format!("roleplay:{}", greeting.source)),
            prompt_tokens: 0,
            completion_tokens: 0,
            source: Some(greeting.source.to_owned()),
            sender_id: None,
        });
    }
    let file = SessionFile {
        version: SESSION_VERSION,
        id: session_id,
        bot_id,
        title,
        created_at: now,
        updated_at: now,
        origin: None,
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
        sender_id: None,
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

/// 平台消息日记：把真实平台收发写进 `.hbot/bot_sessions/<bot>/`。
///
/// 一个平台会话一份文件，群聊里所有成员的消息进同一份，靠每条 user 轮的
/// `senderId` 区分；不按用户拆会话，避免把群聊上下文切碎。
#[derive(Clone)]
pub struct PlatformSessionJournal {
    workspace: Arc<Workspace>,
    ids: Arc<dyn IdGenerator>,
    bot_id: BotId,
    platform: String,
    known: Arc<Mutex<KnownSessions>>,
    /// 同一 Bot 的平台日记串行读改写；文件写锁只保护单次 rename，不保护整段读改写。
    write_lock: Arc<Mutex<()>>,
}

#[derive(Default)]
struct KnownSessions {
    /// 是否已经扫过磁盘上的旧会话；第一次写之前只扫一次。
    loaded: bool,
    /// 平台会话 ID -> 正式会话 ID。
    ids: HashMap<String, BotSessionId>,
}

impl PlatformSessionJournal {
    /// 构造一个 Bot 的平台消息日记。
    pub fn new(
        workspace: Arc<Workspace>,
        ids: Arc<dyn IdGenerator>,
        bot_id: BotId,
        platform: impl Into<String>,
    ) -> Self {
        Self {
            workspace,
            ids,
            bot_id,
            platform: platform.into(),
            known: Arc::new(Mutex::new(KnownSessions::default())),
            write_lock: Arc::new(Mutex::new(())),
        }
    }

    fn record_inbound_sync(
        &self,
        conversation: &ConversationRef,
        sender_id: &str,
        text: &str,
        at: Timestamp,
    ) -> Result<(), HbotError> {
        let _guard = self
            .write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let session_id = self.session_for(conversation, at)?;
        let mut file = self.load_or_create(conversation, session_id, at)?;
        file.turns.push(BotSessionTurn {
            role: "user".to_owned(),
            content: text.to_owned(),
            at,
            model: None,
            prompt_tokens: 0,
            completion_tokens: 0,
            source: Some("platform_user".to_owned()),
            sender_id: Some(sender_id.to_owned()),
        });
        file.updated_at = at;
        file.validate()?;
        write_session_file(&self.workspace, &file)
    }

    fn record_outbound_sync(
        &self,
        conversation: &ConversationRef,
        text: &str,
        at: Timestamp,
    ) -> Result<(), HbotError> {
        let _guard = self
            .write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let session_id = self.session_for(conversation, at)?;
        let mut file = self.load_or_create(conversation, session_id, at)?;
        file.turns.push(BotSessionTurn {
            role: "assistant".to_owned(),
            content: text.to_owned(),
            at,
            model: None,
            prompt_tokens: 0,
            completion_tokens: 0,
            source: Some("platform_reply".to_owned()),
            sender_id: None,
        });
        file.updated_at = at;
        file.validate()?;
        write_session_file(&self.workspace, &file)
    }

    /// 找到或创建平台会话 ID；第一次调用时扫一遍磁盘，兼容启动前已有的会话。
    fn session_for(
        &self,
        conversation: &ConversationRef,
        at: Timestamp,
    ) -> Result<BotSessionId, HbotError> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if !known.loaded {
            for summary in list_sessions(&self.workspace, self.bot_id)? {
                let Some(origin) = &summary.origin else {
                    continue;
                };
                if origin.platform == self.platform
                    && origin.conversation_id == conversation.external_id
                {
                    known
                        .ids
                        .entry(origin.conversation_id.clone())
                        .or_insert(summary.id);
                }
            }
            known.loaded = true;
        }
        if let Some(session_id) = known.ids.get(&conversation.external_id) {
            return Ok(*session_id);
        }

        let session_id = self.ids.bot_session_id();
        let file = self.new_file(conversation, session_id, at);
        file.validate()?;
        write_session_file(&self.workspace, &file)?;
        known
            .ids
            .insert(conversation.external_id.clone(), session_id);
        Ok(session_id)
    }

    /// 读取会话；文件被用户删掉时按同一 ID 补回一份空壳，后续照样能继续记录。
    fn load_or_create(
        &self,
        conversation: &ConversationRef,
        session_id: BotSessionId,
        at: Timestamp,
    ) -> Result<SessionFile, HbotError> {
        let root = self.workspace.root();
        let path = session_path(root, self.bot_id, session_id);
        match read_session_file(root, &path, self.bot_id, Some(session_id)) {
            Ok(file) => Ok(file),
            Err(error) if is_not_found(&error) => {
                let file = self.new_file(conversation, session_id, at);
                file.validate()?;
                write_session_file(&self.workspace, &file)?;
                Ok(file)
            }
            Err(error) => Err(error),
        }
    }

    fn new_file(
        &self,
        conversation: &ConversationRef,
        session_id: BotSessionId,
        at: Timestamp,
    ) -> SessionFile {
        SessionFile {
            version: SESSION_VERSION,
            id: session_id,
            bot_id: self.bot_id,
            title: platform_title(&self.platform, conversation),
            created_at: at,
            updated_at: at,
            origin: Some(BotSessionOrigin {
                platform: self.platform.clone(),
                kind: match conversation.kind {
                    ConversationKind::Private => "private",
                    ConversationKind::Group => "group",
                    ConversationKind::Channel => "channel",
                    ConversationKind::Unknown => "unknown",
                }
                .to_owned(),
                conversation_id: conversation.external_id.clone(),
            }),
            turns: Vec::new(),
        }
    }
}

#[async_trait]
impl SessionJournal for PlatformSessionJournal {
    async fn record_inbound(
        &self,
        message: &InboundMessage,
        conversation: &ConversationRef,
    ) -> Result<(), HbotError> {
        if message.bot_id != self.bot_id {
            return Ok(());
        }
        let Some(text) = message
            .payload
            .get("text")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|text| !text.is_empty())
        else {
            // 非文本消息没有可读正文，留给渠道账本的原始 payload。
            return Ok(());
        };
        let journal = self.clone();
        let conversation = conversation.clone();
        let sender_id = message.sender_id.clone();
        let text = text.to_owned();
        let at = message.received_at;
        tokio::task::spawn_blocking(move || {
            journal.record_inbound_sync(&conversation, &sender_id, &text, at)
        })
        .await
        .map_err(|error| HbotError::internal(format!("平台会话日记任务失败：{error}")))?
    }

    async fn record_outbound(
        &self,
        envelope: &OutboundEnvelope,
        at: Timestamp,
    ) -> Result<(), HbotError> {
        if envelope.bot_id != self.bot_id {
            return Ok(());
        }
        let text = envelope.text.trim();
        if text.is_empty() {
            // 附件/键盘等非文本出站不进正文会话；渠道账本仍保留完整 outbound 行。
            return Ok(());
        }
        let journal = self.clone();
        let conversation = envelope.conversation.clone();
        let text = text.to_owned();
        tokio::task::spawn_blocking(move || journal.record_outbound_sync(&conversation, &text, at))
            .await
            .map_err(|error| HbotError::internal(format!("平台会话日记任务失败：{error}")))?
    }
}

/// 平台会话标题：优先平台给的展示名，否则用“平台 · 会话 ID”；最多 60 字。
fn platform_title(platform: &str, conversation: &ConversationRef) -> String {
    let raw = conversation
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{platform} · {}", conversation.external_id));
    let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = one_line.chars().take(MAX_TITLE_CHARS).collect();
    let title = title.trim();
    if title.is_empty() {
        DEFAULT_TITLE.to_owned()
    } else {
        title.to_owned()
    }
}

/// 本地试聊/重生成只能写没有平台来源的会话。
fn ensure_local_session(file: &SessionFile) -> Result<(), HbotError> {
    if file.origin.is_some() {
        return Err(HbotError::invalid(
            "这是平台会话，由 runtime 自动记录；请在平台或渠道会话里回复，不能从本地试聊继续",
        ));
    }
    Ok(())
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

/// 命令层：新建；按角色卡写入 `first_mes` / 备选开场白，或按 `Some("")` 建空白会话。
pub async fn command_create(
    state: &Arc<AppState>,
    bot_id: BotId,
    title: Option<String>,
    greeting: Option<String>,
) -> Result<BotSessionView, HbotError> {
    let workspace = require_bot(state, bot_id).await?;
    let now = state.clock().now();
    let root = workspace.root().to_path_buf();
    let runtime = state
        .blocking(move || roleplay::load(&root, bot_id, now))
        .await?;
    let greeting = select_greeting(runtime.as_ref(), greeting.as_deref())?;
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
    ensure_local_session(&file)?;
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
    ensure_local_session(&file)?;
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
        sender_id: None,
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
            Some(SessionGreeting::new("你好", "first_mes")),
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
                sender_id: None,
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
            origin: None,
            turns: (0..bot_chat::MAX_CHAT_MESSAGES + 10)
                .map(|index| BotSessionTurn {
                    role: if index % 2 == 0 { "user" } else { "assistant" }.to_owned(),
                    content: format!("m{index}"),
                    at: now(index as i64),
                    model: None,
                    prompt_tokens: 0,
                    completion_tokens: 0,
                    source: None,
                    sender_id: None,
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

    #[tokio::test]
    async fn platform_journal_keeps_one_session_per_conversation_and_sender_per_turn() {
        let (_dir, workspace, bot_id) = fixture("bot-session-platform");
        let workspace = Arc::new(workspace);
        let journal = PlatformSessionJournal::new(
            Arc::clone(&workspace),
            Arc::new(crate::app::ids::UuidIds),
            bot_id,
            "local",
        );
        let conversation =
            ConversationRef::new("group-42", ConversationKind::Group).with_title("测试群");
        let message = InboundMessage {
            id: hbot_core::MessageId::from_uuid(uuid::Uuid::from_u128(0x11)),
            bot_id,
            conversation_id: hbot_core::ConversationId::from_uuid(uuid::Uuid::from_u128(0x22)),
            external_id: "m-1".to_owned(),
            sender_id: "player-7".to_owned(),
            payload: serde_json::json!({ "text": "晚上好" }),
            received_at: now(10),
            processed_at: None,
        };
        journal
            .record_inbound(&message, &conversation)
            .await
            .expect("record inbound");
        let reply = OutboundEnvelope {
            id: hbot_core::OutboundId::from_uuid(uuid::Uuid::from_u128(0x33)),
            bot_id,
            conversation_id: message.conversation_id,
            conversation: conversation.clone(),
            text: "晚上好，玩家 7".to_owned(),
            reply_to: Some("m-1".to_owned()),
            attachment: None,
            keyboard: None,
            attempts: 0,
        };
        journal
            .record_outbound(&reply, now(11))
            .await
            .expect("record outbound");

        let listed = list_sessions(&workspace, bot_id).expect("list");
        assert_eq!(listed.len(), 1, "同一群会话只能有一份正式会话");
        let origin = listed[0].origin.as_ref().expect("platform origin");
        assert_eq!(origin.platform, "local");
        assert_eq!(origin.kind, "group");
        assert_eq!(origin.conversation_id, "group-42");
        assert_eq!(listed[0].title, "测试群");
        assert_eq!(listed[0].turn_count, 2);

        let view = read_session(&workspace, bot_id, listed[0].id).expect("read");
        assert_eq!(view.turns[0].role, "user");
        assert_eq!(view.turns[0].sender_id.as_deref(), Some("player-7"));
        assert_eq!(view.turns[0].source.as_deref(), Some("platform_user"));
        assert_eq!(view.turns[1].role, "assistant");
        assert_eq!(view.turns[1].source.as_deref(), Some("platform_reply"));
        assert!(
            ensure_local_session(&load_file(&workspace, bot_id, listed[0].id).unwrap()).is_err()
        );

        let another = ConversationRef::new("private-9", ConversationKind::Private);
        let other_message = InboundMessage {
            external_id: "m-2".to_owned(),
            sender_id: "player-8".to_owned(),
            payload: serde_json::json!({ "text": "私聊" }),
            received_at: now(12),
            ..message
        };
        journal
            .record_inbound(&other_message, &another)
            .await
            .expect("record second conversation");
        let listed = list_sessions(&workspace, bot_id).expect("list after second");
        assert_eq!(listed.len(), 2, "不同平台会话不能合并");
    }

    #[test]
    fn platform_journal_serializes_concurrent_read_modify_write() {
        let (_dir, workspace, bot_id) = fixture("bot-session-platform-concurrent");
        let journal = Arc::new(PlatformSessionJournal::new(
            Arc::new(workspace),
            Arc::new(crate::app::ids::UuidIds),
            bot_id,
            "local",
        ));
        let conversation =
            ConversationRef::new("group-concurrent", ConversationKind::Group).with_title("并发群");

        std::thread::scope(|scope| {
            for worker in 0..4 {
                let journal = Arc::clone(&journal);
                let conversation = conversation.clone();
                scope.spawn(move || {
                    for index in 0..10 {
                        journal
                            .record_inbound_sync(
                                &conversation,
                                &format!("player-{worker}"),
                                &format!("消息 {worker}-{index}"),
                                now(100 + index),
                            )
                            .expect("concurrent inbound");
                    }
                });
            }
        });

        let listed = list_sessions(&journal.workspace, bot_id).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(
            listed[0].turn_count, 40,
            "并发入站不能丢轮次：读改写必须串行"
        );
    }
}
