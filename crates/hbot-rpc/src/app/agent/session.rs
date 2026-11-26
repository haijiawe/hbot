//! Agent 会话：内存里的历史、取消令牌与忙闲状态。
//!
//! ## 一个会话一把锁
//!
//! `history` / `cancel` / `busy` 放在**同一把锁**后面：`agent_send` 的
//! "检查忙闲 → 追加用户消息 → 拿令牌"必须是原子的，否则两次并发 `agent_send`
//! 会同时通过检查，把两条用户消息交给两个 `run_turn`（`AGENTS.md`：每会话串行）。
//!
//! ## 取消不留后遗症
//!
//! 一轮结束时**换一个新的取消令牌**（不是复位旧标志）：旧令牌已经被 `cancel()`
//! 永久置位，若下一轮继续用它，`run_turn` 一进循环就退出——会话看起来"卡死"。
//!
//! ## 历史里放什么
//!
//! `run_turn` 每轮自己拼 system prompt，所以历史**不含** system 消息；结束时写回
//! 的是本轮完整对话（用户 → 助手 → 工具结果 → … → 最终助手），下一轮原样接上。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hbot_agent::{CancellationToken, ChatMessage};
use hbot_core::{Clock, HbotError, SessionId, SystemClock, Timestamp, ToolCall};
use serde::{Deserialize, Serialize};

use crate::app::secret;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 会话文件的格式标记。带这个前缀的是 DPAPI 密文；没有的是旧明文（需要迁移）。
///
/// 标记必须在密文之前：DPAPI 的输出是随机字节，靠"能不能 parse 成 JSON"来判断
/// 密文/明文会把损坏的 JSON 当成密文，错误信息完全对不上。
const SESSION_MAGIC: &[u8] = b"HBOT-SESSION-DPAPI-V1\0";

/// 取消回合在回放末尾补的系统行；和当轮 UI 的提示保持同一句话。
const TURN_CANCELLED_NOTE: &str = "（本轮已取消）";

/// `agent_sessions` 单次返回的会话上限。
///
/// 只限制下拉列表长度，不做自动清理：超过上限的旧会话文件仍留在
/// `.hbot/agent_sessions/`，需要时可通过文件或后续分页命令恢复。
pub const SESSION_LIST_LIMIT: usize = 200;

/// 把会话状态序列化后的 JSON 字节密封成落盘字节。
fn encode_session(plaintext: &[u8]) -> Result<Vec<u8>, HbotError> {
    let sealed = secret::seal(secret::SESSION_SCOPE, plaintext)?;
    Ok(match sealed.kind {
        secret::SealKind::Dpapi => {
            let mut bytes = Vec::with_capacity(SESSION_MAGIC.len() + sealed.bytes.len());
            bytes.extend_from_slice(SESSION_MAGIC);
            bytes.extend_from_slice(&sealed.bytes);
            bytes
        }
        secret::SealKind::Plaintext => plaintext.to_vec(),
    })
}

/// 把落盘字节还原成 JSON 字节，并报告它原来是不是密文。
fn decode_session(bytes: &[u8]) -> Result<(Vec<u8>, bool), HbotError> {
    match bytes.strip_prefix(SESSION_MAGIC) {
        Some(ciphertext) => Ok((secret::unseal(secret::SESSION_SCOPE, ciphertext)?, true)),
        None => Ok((bytes.to_vec(), false)),
    }
}

/// 会话内部状态。
struct SessionInner {
    history: Vec<ChatMessage>,
    /// 与 `history` 一一对应的写入时刻；旧会话文件没有这份元数据时按 `updated_at` 回填。
    history_at: Vec<Timestamp>,
    cancel: CancellationToken,
    busy: bool,
    title: String,
    created_at: Timestamp,
    updated_at: Timestamp,
    /// 已完成的工具卡历史；`agent.tool` 的同一份，重启后回放用。
    tools: Vec<ToolCall>,
    /// 最后一轮是否被取消；`view` 会在回放末尾补一行系统提示，重启后仍可见。
    last_turn_cancelled: bool,
}

/// 一个 Agent 会话。
///
/// 有 `persist_path` 时，`begin_turn` / `end_turn` 把「历史 + 工具卡 + 标题 +
/// 时间」同步写成 `<data_dir>/agent_sessions/<session_id>.json`；回合内的
/// `record_tool` 走异步合并写，由后台线程在写盘前读最新状态。文件在 `.hbot/` 里，
/// `AppState::open` 会给该目录写自忽略文件；密钥仍只放在 `agent.json`，
/// 不写进会话文件。
pub struct SessionState {
    id: SessionId,
    /// `Arc` 让后台写线程能直接读会话状态生成快照；否则每次工具卡更新都要在
    /// 回合线程复制整份历史。
    inner: Arc<Mutex<SessionInner>>,
    persist_path: Option<PathBuf>,
    /// 工具卡更新的异步写线程；第一次 `record_tool` 时才创建。
    writer: Mutex<Option<SessionWriter>>,
    /// 同步写与删除的互斥门：删除不能在同步写进行中把文件删掉后被写回来。
    write_gate: Mutex<()>,
    /// 删除后的墓碑：在跑的任务还持有 `Arc`，不能在收尾时把刚删掉的文件写回来。
    deleted: AtomicBool,
    clock: Arc<dyn Clock>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedSession {
    session_id: SessionId,
    title: String,
    created_at: Timestamp,
    updated_at: Timestamp,
    history: Vec<ChatMessage>,
    /// 与 `history` 一一对应的消息时刻；旧文件没有这个字段，读取后按 `updated_at` 回填。
    #[serde(default)]
    history_at: Vec<Timestamp>,
    #[serde(default)]
    tools: Vec<ToolCall>,
    /// 最后一轮是否被取消；旧文件没有这个字段时视为未取消。
    #[serde(default)]
    last_turn_cancelled: bool,
}

impl PersistedSession {
    fn from_parts(id: SessionId, inner: &SessionInner) -> Self {
        Self {
            session_id: id,
            title: inner.title.clone(),
            created_at: inner.created_at,
            updated_at: inner.updated_at,
            history: inner.history.clone(),
            history_at: inner.history_at.clone(),
            tools: inner.tools.clone(),
            last_turn_cancelled: inner.last_turn_cancelled,
        }
    }
}

/// 异步落盘队列状态。只保存“有最新一版待写”的标志：后台线程写盘前直接读
/// 会话当前状态，连续工具卡更新自然合并，不需要在回合线程复制快照排队。
struct SessionWriterState {
    pending: bool,
    writing: bool,
    stop: bool,
    finished: bool,
}

struct SessionWriterShared {
    state: Mutex<SessionWriterState>,
    wake: Condvar,
}

/// 一个会话的异步写线程。
///
/// `begin_turn` / `end_turn` 仍同步写（回合边界必须落盘）；只有 `record_tool`
/// 走这里。工具调用密集时，多次更新会合并成最后一次快照，避免整份历史被
/// DPAPI 加密很多遍。
struct SessionWriter {
    shared: Arc<SessionWriterShared>,
}

impl SessionWriter {
    fn new(id: SessionId, path: PathBuf, inner: Arc<Mutex<SessionInner>>) -> Option<Self> {
        let shared = Arc::new(SessionWriterShared {
            state: Mutex::new(SessionWriterState {
                pending: false,
                writing: false,
                stop: false,
                finished: false,
            }),
            wake: Condvar::new(),
        });
        let thread_shared = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("hbot-session-writer".to_owned())
            .spawn(move || writer_loop(id, path, inner, thread_shared))
            .ok()?;
        Some(Self { shared })
    }

    /// 标记“有新状态要写”；不传快照，后台线程写盘前自己读最新状态。
    fn request_write(&self) {
        let mut state = lock(&self.shared.state);
        if state.stop || state.finished {
            return;
        }
        state.pending = true;
        self.shared.wake.notify_one();
    }

    /// 等到所有已提交快照都写完（回合边界同步落盘前调用）。
    fn flush(&self) {
        let mut state = lock(&self.shared.state);
        while state.pending || state.writing {
            if state.finished {
                return;
            }
            state = self
                .shared
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Drop 里的等待必须有上限（见坑 19）；超时就放弃等待，但仍停线程。
    fn flush_timeout(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let mut state = lock(&self.shared.state);
        while state.pending || state.writing {
            if state.finished {
                return;
            }
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return;
            };
            let (next, result) = self
                .shared
                .wake
                .wait_timeout(state, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            state = next;
            if result.timed_out() && (state.pending || state.writing) {
                return;
            }
        }
    }

    fn stop(&self) {
        let mut state = lock(&self.shared.state);
        state.stop = true;
        self.shared.wake.notify_all();
    }
}

impl Drop for SessionWriter {
    fn drop(&mut self) {
        // 正常关会话时把最后一份写完；最坏 2 秒，绝不无限等。
        self.flush_timeout(Duration::from_secs(2));
        self.stop();
    }
}

fn writer_loop(
    id: SessionId,
    path: PathBuf,
    inner: Arc<Mutex<SessionInner>>,
    shared: Arc<SessionWriterShared>,
) {
    loop {
        {
            let mut state = lock(&shared.state);
            while !state.pending && !state.stop {
                state = shared
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.stop && !state.pending {
                state.finished = true;
                shared.wake.notify_all();
                return;
            }
            // 必须在同一把锁里清 pending 并置 writing，否则 flush 可能在
            // “已取走、还没置 writing”的缝隙里返回，让同步写和旧快照倒序。
            state.writing = true;
            state.pending = false;
        }

        // 快照在后台线程生成：工具卡连续更新时只会在写盘前读一次最新状态，
        // 回合线程不再为每次工具事件复制整份历史。锁不跨序列化/IO，避免
        // 与 `persist` 的 flush 互相等待。
        let payload = {
            let inner = lock(&inner);
            PersistedSession::from_parts(id, &inner)
        };
        let result = serde_json::to_vec_pretty(&payload)
            .map_err(|error| HbotError::internal(format!("序列化 Agent 会话失败：{error}")))
            .and_then(|bytes| encode_session(&bytes))
            .and_then(|bytes| {
                write_atomic(&path, &bytes).map_err(|error| {
                    HbotError::internal(format!(
                        "写 Agent 会话文件 `{}` 失败：{error}",
                        path.display()
                    ))
                })
            });
        if let Err(error) = result {
            // 异步写不能把回合搞崩；留痕，下一次同步写会重试。
            tracing::warn!(path = %path.display(), %error, "异步写 Agent 会话文件失败");
        }

        let mut state = lock(&shared.state);
        state.writing = false;
        if state.stop && !state.pending {
            state.finished = true;
            shared.wake.notify_all();
            return;
        }
        shared.wake.notify_all();
    }
}

impl Default for SessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionState {
    /// 新建一个不落盘的会话（会话单元测试用）。
    pub fn new() -> Self {
        Self::unpersisted(SessionId::from_uuid(uuid::Uuid::nil()))
    }

    fn unpersisted(id: SessionId) -> Self {
        Self::with_parts(
            id,
            None,
            Arc::new(SystemClock),
            Vec::new(),
            Vec::new(),
            String::new(),
            Timestamp::from_unix_millis(0),
            Vec::new(),
            false,
        )
    }

    fn with_persistence(id: SessionId, path: PathBuf, clock: Arc<dyn Clock>) -> Self {
        Self::with_parts(
            id,
            Some(path),
            clock,
            Vec::new(),
            Vec::new(),
            String::new(),
            Timestamp::from_unix_millis(0),
            Vec::new(),
            false,
        )
    }

    fn from_persisted(path: PathBuf, clock: Arc<dyn Clock>, persisted: PersistedSession) -> Self {
        let history_len = persisted.history.len();
        let history_at = if persisted.history_at.len() == history_len {
            persisted.history_at
        } else {
            // 旧格式没有逐条时刻：统一回填会话的最后更新时间，至少不让前端把
            // 每条都显示成 1970；新会话从第一次 begin_turn 起就有真实时间。
            vec![persisted.updated_at; history_len]
        };
        Self::with_parts(
            persisted.session_id,
            Some(path),
            clock,
            persisted.history,
            history_at,
            persisted.title,
            persisted.created_at,
            persisted.tools,
            persisted.last_turn_cancelled,
        )
        .with_updated_at(persisted.updated_at)
    }

    #[allow(clippy::too_many_arguments)]
    fn with_parts(
        id: SessionId,
        persist_path: Option<PathBuf>,
        clock: Arc<dyn Clock>,
        history: Vec<ChatMessage>,
        history_at: Vec<Timestamp>,
        title: String,
        created_at: Timestamp,
        tools: Vec<ToolCall>,
        last_turn_cancelled: bool,
    ) -> Self {
        let updated_at = created_at;
        Self {
            id,
            inner: Arc::new(Mutex::new(SessionInner {
                history,
                history_at,
                cancel: CancellationToken::new(),
                busy: false,
                title,
                created_at,
                updated_at,
                tools,
                last_turn_cancelled,
            })),
            persist_path,
            writer: Mutex::new(None),
            write_gate: Mutex::new(()),
            deleted: AtomicBool::new(false),
            clock,
        }
    }

    /// 只在加载时用：保留已落盘的 `updated_at`。内部构造，不暴露写入口。
    fn with_updated_at(self, updated_at: Timestamp) -> Self {
        if updated_at.unix_millis() > 0 {
            lock(&self.inner).updated_at = updated_at;
        }
        self
    }

    /// 开一轮：追加用户消息，返回本轮的取消令牌与历史快照。
    ///
    /// 上一个回合还没结束时返回 `-32002`——**不排队**：排队会让 UI 里两条消息的
    /// 顺序与执行顺序不一致，调起来比报错难得多。
    pub fn begin_turn(
        &self,
        text: &str,
    ) -> Result<(CancellationToken, Vec<ChatMessage>), HbotError> {
        let mut inner = lock(&self.inner);
        if inner.busy {
            return Err(HbotError::invalid("该会话上一轮还没结束：先取消或等它完成"));
        }
        let now = self.clock.now();
        if inner.created_at.unix_millis() == 0 {
            inner.created_at = now;
        }
        if inner.title.is_empty() {
            inner.title = title_of(text);
        }
        // 旧格式或异常状态可能让两份数组长度不一致；先补齐再追加，避免 `at`
        // 从这一轮开始整体错位。
        if inner.history_at.len() != inner.history.len() {
            inner.history_at = vec![now; inner.history.len()];
        }
        inner.history.push(ChatMessage::user(text));
        inner.history_at.push(now);
        inner.updated_at = now;
        inner.busy = true;
        inner.last_turn_cancelled = false;
        let snapshot = inner.history.clone();
        let cancel = inner.cancel.clone();
        // 先放锁再同步写：后台工具卡线程生成快照也要拿这把锁，持锁 flush 会互相等待。
        drop(inner);
        self.persist_current();
        Ok((cancel, snapshot))
    }

    /// 结束一轮：写回历史（`None` 表示保持原样），换新令牌，复位忙标志。
    ///
    /// `cancelled` 由回合收尾路径给出；它会和半截历史一起落盘，重启后 `view`
    /// 在最末尾补一行“（本轮已取消）”，而不是只活在当轮 UI 里。
    pub fn end_turn(&self, history: Option<Vec<ChatMessage>>, cancelled: bool) {
        let mut inner = lock(&self.inner);
        let now = self.clock.now();
        if let Some(history) = history {
            let times = merge_history_times(&inner.history, &inner.history_at, &history, now);
            inner.history = history;
            inner.history_at = times;
        }
        inner.updated_at = now;
        inner.cancel = CancellationToken::new();
        inner.busy = false;
        inner.last_turn_cancelled = cancelled;
        drop(inner);
        self.persist_current();
        // 回合结束后不再需要后台写线程：下一次工具卡会重新懒建，空闲会话不占线程。
        self.stop_writer();
    }

    /// 记一条工具卡；同一 call id 只保留最新一条。
    ///
    /// 工具卡是回合内的高频更新，走异步合并写：连续多次更新只保留最新一份
    /// 快照，由后台线程做 DPAPI 密封和原子替换。回合结束时 `persist` 会先
    /// `flush_async`，再同步写最终历史，所以最终文件不会落后于内存。
    pub fn record_tool(&self, call: ToolCall) {
        let mut inner = lock(&self.inner);
        if let Some(existing) = inner.tools.iter_mut().find(|item| item.id == call.id) {
            *existing = call;
        } else {
            inner.tools.push(call);
        }
        inner.updated_at = self.clock.now();
        // 不在这里复制整份历史：放锁后只通知后台“有新状态”，由写线程在写盘前
        // 读最新状态生成快照。
        drop(inner);
        self.schedule_tool_persist();
    }

    /// 是否有一轮正在跑。
    pub fn is_busy(&self) -> bool {
        lock(&self.inner).busy
    }

    /// 当前（或下一次）回合的取消令牌。
    pub fn cancel_token(&self) -> CancellationToken {
        lock(&self.inner).cancel.clone()
    }

    /// 取消当前回合；返回是否确实有回合在跑。
    ///
    /// 即使没有在跑也把令牌置位是**有害的**（下一轮一启动就退出），所以只在
    /// 忙的时候取消。
    pub fn cancel_turn(&self) -> bool {
        let inner = lock(&self.inner);
        if !inner.busy {
            return false;
        }
        inner.cancel.cancel();
        true
    }

    /// 打删除墓碑：之后任何 `end_turn` / `record_tool` 的落盘都会被跳过。
    fn mark_deleted(&self) {
        self.deleted.store(true, Ordering::Release);
    }

    /// 历史条数（诊断/测试用）。
    pub fn history_len(&self) -> usize {
        lock(&self.inner).history.len()
    }

    /// 历史快照（诊断/测试用）。
    pub fn history(&self) -> Vec<ChatMessage> {
        lock(&self.inner).history.clone()
    }

    /// 会话列表项。
    pub fn summary(&self) -> crate::dto::AgentSessionSummary {
        let inner = lock(&self.inner);
        crate::dto::AgentSessionSummary {
            session_id: self.id,
            title: if inner.title.is_empty() {
                "（未命名会话）".to_owned()
            } else {
                inner.title.clone()
            },
            updated_at: inner.updated_at,
            message_count: ui_message_count(&inner.history),
            busy: inner.busy,
        }
    }

    /// 回放视图：用户/助手文本 + 工具卡历史。
    ///
    /// 工具卡里的 `args` / `result` 是**原样**的，可能含文件内容等敏感信息。落盘前
    /// 整个会话 JSON 会在 Windows 上用 DPAPI 密封（`encode_session`）；非 Windows
    /// 平台没有系统密钥保护，仍是明文，设置页/文档必须说清楚。
    pub fn view(&self) -> crate::dto::AgentSessionView {
        let inner = lock(&self.inner);
        let mut messages = history_messages(&inner.history, &inner.history_at, inner.updated_at);
        if inner.last_turn_cancelled {
            messages.push(crate::dto::AgentSessionMessage {
                role: crate::dto::AgentSessionMessageRole::System,
                text: TURN_CANCELLED_NOTE.to_owned(),
                at: inner.updated_at,
            });
        }
        crate::dto::AgentSessionView {
            session_id: self.id,
            title: if inner.title.is_empty() {
                "（未命名会话）".to_owned()
            } else {
                inner.title.clone()
            },
            updated_at: inner.updated_at,
            messages,
            tools: inner.tools.clone(),
        }
    }

    /// 会话文件同步写。回合边界（`begin_turn` / `end_turn`）和旧明文迁移用它，
    /// 保证回合状态在返回前已经落盘；异步工具卡快照先写完，避免旧快照覆盖新状态。
    fn persist_current(&self) {
        let Some(path) = &self.persist_path else {
            return;
        };
        // 被删除的会话不再写回：删除时在跑的回合还持有 Arc，收尾时的
        // `end_turn` 会把文件重新创建出来（用户看到"删了又回来"）。
        if self.deleted.load(Ordering::Acquire) {
            return;
        }
        self.flush_async();
        // 删除路径也拿同一把门；先 flush 再拿门，避免与后台写互相等待。
        let gate = lock(&self.write_gate);
        if self.deleted.load(Ordering::Acquire) {
            return;
        }
        // 快照在门内读；工具卡更新必须先拿门才能通知后台，所以文件不会漏掉
        // 已发生的更新。放锁后才做序列化/加密/IO。
        let payload = {
            let inner = lock(&self.inner);
            PersistedSession::from_parts(self.id, &inner)
        };
        let bytes = match serde_json::to_vec_pretty(&payload) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(session_id = %self.id, %error, "序列化 Agent 会话失败");
                return;
            }
        };
        let sealed = match encode_session(&bytes) {
            Ok(sealed) => sealed,
            Err(error) => {
                // 加密失败就不落盘：宁可不持久化，也不能把本该保护的 JSON 写回明文。
                tracing::warn!(path = %path.display(), %error, "密封 Agent 会话失败，本轮不落盘");
                return;
            }
        };
        if let Err(error) = write_atomic(path, &sealed) {
            // 写盘失败不能把这一轮搞崩：历史还在内存，下一次写会重试；
            // 但必须留痕，否则用户以为“重启后会话还在”。
            tracing::warn!(path = %path.display(), %error, "写 Agent 会话文件失败");
        }
        drop(gate);
    }

    /// 工具卡更新只更新内存并通知后台写线程；快照由后台线程读当前状态生成。
    fn schedule_tool_persist(&self) {
        let Some(path) = &self.persist_path else {
            return;
        };
        // 与同步写共用一把门：同步写进行中时不插队，避免旧快照后落盘覆盖新状态。
        let gate = lock(&self.write_gate);
        if self.deleted.load(Ordering::Acquire) {
            return;
        }
        let mut slot = lock(&self.writer);
        // 删除标记可能在等待门时置位；在 writer 锁内再查一次。
        if self.deleted.load(Ordering::Acquire) {
            return;
        }
        if slot.is_none() {
            match SessionWriter::new(self.id, path.clone(), Arc::clone(&self.inner)) {
                Some(writer) => *slot = Some(writer),
                None => {
                    drop(slot);
                    drop(gate);
                    tracing::warn!("创建 Agent 会话异步写线程失败，退回同步写");
                    self.persist_current();
                    return;
                }
            }
        }
        if let Some(writer) = slot.as_ref() {
            writer.request_write();
        }
    }

    /// 等后台工具卡写完成。删除文件、同步写回合边界前必须先调用。
    fn flush_async(&self) {
        let writer = lock(&self.writer);
        if let Some(writer) = writer.as_ref() {
            writer.flush();
        }
    }

    /// 停掉本回合的后台写线程。`SessionWriter::Drop` 会先 flush（最多 2 秒）再 stop；
    /// 下一次 `record_tool` 会重新懒建，空闲会话不常驻线程。
    fn stop_writer(&self) {
        let writer = lock(&self.writer).take();
        drop(writer);
    }
}

/// 合并新旧历史的逐条时间：前缀里内容没变的旧消息保留原时间，新消息用本轮收尾时间。
///
/// 工具轮可能一次性追加多条消息；这里不做序列对齐，只在同一位置内容相等时保留。
/// 这足够让“用户消息 = 发送时刻、助手回答 = 收尾时刻”成立，也避免用复杂 diff
/// 在热路径上反复比较长文本。
fn merge_history_times(
    old_history: &[ChatMessage],
    old_times: &[Timestamp],
    new_history: &[ChatMessage],
    now: Timestamp,
) -> Vec<Timestamp> {
    new_history
        .iter()
        .enumerate()
        .map(|(index, message)| {
            if old_history.get(index) == Some(message) {
                old_times.get(index).copied().unwrap_or(now)
            } else {
                now
            }
        })
        .collect()
}

fn title_of(text: &str) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut title: String = compact.chars().take(60).collect();
    if compact.chars().count() > 60 {
        title.push('…');
    }
    if title.is_empty() {
        "（未命名会话）".to_owned()
    } else {
        title
    }
}

fn ui_message_count(history: &[ChatMessage]) -> u32 {
    history
        .iter()
        .filter(|message| match message {
            ChatMessage::User { .. } => true,
            ChatMessage::Assistant { content, .. } => {
                content.as_deref().is_some_and(|text| !text.is_empty())
            }
            ChatMessage::System { .. } | ChatMessage::Tool { .. } => false,
        })
        .count() as u32
}

fn history_messages(
    history: &[ChatMessage],
    history_at: &[Timestamp],
    fallback: Timestamp,
) -> Vec<crate::dto::AgentSessionMessage> {
    history
        .iter()
        .enumerate()
        .filter_map(|(index, message)| {
            let at = history_at.get(index).copied().unwrap_or(fallback);
            match message {
                ChatMessage::User { content } => Some(crate::dto::AgentSessionMessage {
                    role: crate::dto::AgentSessionMessageRole::User,
                    text: content.clone(),
                    at,
                }),
                ChatMessage::Assistant { content, .. } => {
                    let text = content.as_deref().unwrap_or("").trim();
                    if text.is_empty() {
                        None
                    } else {
                        Some(crate::dto::AgentSessionMessage {
                            role: crate::dto::AgentSessionMessageRole::Agent,
                            text: text.to_owned(),
                            at,
                        })
                    }
                }
                ChatMessage::System { .. } | ChatMessage::Tool { .. } => None,
            }
        })
        .collect()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&tmp);
            Err(error)
        }
    }
}

/// 一轮的收尾守卫：无论正常返回、报错还是任务被 abort，都会把会话复位。
///
/// 没有它，任何一条提前 `return` 的分支都会让 `busy` 永久为真——UI 上表现为
/// "这个会话再也发不出消息了"。
pub struct TurnGuard<'a> {
    session: &'a SessionState,
    finished: bool,
}

impl<'a> TurnGuard<'a> {
    /// 接管一个已经 `begin_turn` 的会话。
    pub fn new(session: &'a SessionState) -> Self {
        Self {
            session,
            finished: false,
        }
    }

    /// 收尾：写回本轮历史；`cancelled` 为真时把“本轮已取消”一并落盘。
    pub fn finish(mut self, history: Vec<ChatMessage>, cancelled: bool) {
        self.session.end_turn(Some(history), cancelled);
        self.finished = true;
    }
}

impl Drop for TurnGuard<'_> {
    fn drop(&mut self) {
        if !self.finished {
            // 非正常收尾（panic/abort）：只复位忙标志，不猜这一轮是否被取消。
            self.session.end_turn(None, false);
        }
    }
}

/// 进程级会话表；带 `data_dir` 时同时是 `.hbot/agent_sessions/` 的索引。
pub struct SessionRegistry {
    sessions: Mutex<HashMap<SessionId, Arc<SessionState>>>,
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

    fn path_for(&self, session_id: SessionId) -> Option<PathBuf> {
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

    /// 会话数量。
    pub fn len(&self) -> usize {
        lock(&self.sessions).len()
    }

    /// 是否没有会话。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 所有会话 id（换项目时逐个取消用）。
    pub fn ids(&self) -> Vec<SessionId> {
        lock(&self.sessions).keys().copied().collect()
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

#[cfg(test)]
mod tests {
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
}
