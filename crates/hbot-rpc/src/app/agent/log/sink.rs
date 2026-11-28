use std::sync::Arc;

use hbot_core::{Clock, SessionId};
use hbot_store::{NewAgentLog, Store};

/// 会话前缀里保留的字符数。UUID 前 8 位足够在一个面板里辨认会话。
pub const SESSION_PREFIX_CHARS: usize = 8;

/// 把会话 ID 转成日志行前缀：`[session 3f2a1b9c…] `。
///
/// `logs` 没有 session 列（见 0003 迁移注释）：UI 只需要"这行属于哪个会话"，
/// 放进 `line` 前缀比为一个展示字段扩表更小。
pub(crate) fn session_prefix(session_id: &SessionId) -> String {
    let full = session_id.to_string();
    let short: String = full.chars().take(SESSION_PREFIX_CHARS).collect();
    if short.chars().count() < full.chars().count() {
        format!("[session {short}…] ")
    } else {
        format!("[session {short}] ")
    }
}

/// `RunLog` 的落点。
///
/// 实现必须是**不阻塞调用方**的：`TurnSink` 的回调是同步 `fn`，跑在 tokio 任务里，
/// 在回调里等 SQLite 写会把整轮对话卡住。`StoreRunLogSink` 因此把写库丢给
/// `spawn_blocking`，落库失败只打 `tracing::error`（日志丢一行不该让对话失败）。
pub trait RunLogSink: Send + Sync + 'static {
    /// 追加一行；`level` 取 `"info"` / `"warn"` / `"error"`（与 `logs.level` 同词表）。
    fn append(&self, level: &str, line: String);
}

/// 不落库的 sink：测试装配用。
#[cfg(test)]
#[derive(Debug, Default, Clone, Copy)]
pub struct NullRunLogSink;

#[cfg(test)]
impl RunLogSink for NullRunLogSink {
    fn append(&self, _level: &str, _line: String) {}
}

/// 把 Agent 日志写到 `logs` 表：`bot_id = NULL`、`source = 'agent'`。
pub struct StoreRunLogSink {
    store: Arc<Store>,
    clock: Arc<dyn Clock>,
    /// 上一次 append 派出去的落库任务。
    ///
    /// `logs.id` 是自增主键、`logs_tail` 按 `id DESC` 读，所以**插入顺序就是显示顺序**。
    /// 若两次 append 各自起一个任务，两次 `spawn_blocking` 谁先拿到连接是抢跑的，
    /// 面板上"本轮失败"就可能排到"工具成功"前面（表现是同一毫秒里顺序颠倒）。
    /// 这里把同一 sink 的落库串成一条链：新任务先 `await` 前一个任务的句柄再写。
    /// 与 `AGENTS.md` 第 5 节第 7 条"同一落点的写入串成一条链"是同一个思路。
    tail: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl StoreRunLogSink {
    /// 构造一个 Agent 日志 sink（不绑定 bot）。
    pub fn new(store: Arc<Store>, clock: Arc<dyn Clock>) -> Self {
        Self {
            store,
            clock,
            tail: std::sync::Mutex::new(None),
        }
    }
}

impl RunLogSink for StoreRunLogSink {
    fn append(&self, level: &str, line: String) {
        let entry = NewAgentLog {
            level: level.to_owned(),
            line,
            at: self.clock.now().unix_millis(),
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let store = Arc::clone(&self.store);
                // 取走"上一个任务的句柄"，让这次的写排在它后面（见 `tail` 字段的注释）。
                let previous = {
                    let mut tail = self
                        .tail
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    tail.take()
                };
                let task = runtime.spawn(async move {
                    // 等前一条落库完成再写：顺序是 `logs.id` 给的，不是调度给的。
                    if let Some(previous) = previous {
                        let _ = previous.await;
                    }
                    match tokio::task::spawn_blocking(move || store.append_agent_log(entry)).await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => {
                            tracing::error!(error = %error, "agent 运行日志落库失败");
                        }
                        Err(error) => {
                            tracing::error!(error = %error, "agent 运行日志落库任务失败");
                        }
                    }
                });
                // 把自己挂到链尾：下一次 append 会先等它。
                let mut tail = self
                    .tail
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *tail = Some(task);
            }
            // 没有运行时（同步上下文直接调用）：宁可慢一步也不能丢。
            Err(_) => {
                if let Err(error) = self.store.append_agent_log(entry) {
                    tracing::error!(error = %error, "agent 运行日志落库失败");
                }
            }
        }
    }
}
