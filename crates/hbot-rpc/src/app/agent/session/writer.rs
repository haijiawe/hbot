use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use hbot_core::{HbotError, SessionId};

use super::{PersistedSession, SessionInner, encode_session, lock, write_atomic};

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
pub(super) struct SessionWriter {
    shared: Arc<SessionWriterShared>,
}

impl SessionWriter {
    pub(super) fn new(
        id: SessionId,
        path: PathBuf,
        inner: Arc<Mutex<SessionInner>>,
    ) -> Option<Self> {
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
    pub(super) fn request_write(&self) {
        let mut state = lock(&self.shared.state);
        if state.stop || state.finished {
            return;
        }
        state.pending = true;
        self.shared.wake.notify_one();
    }

    /// 等到所有已提交快照都写完（回合边界同步落盘前调用）。
    pub(super) fn flush(&self) {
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

    pub(super) fn stop(&self) {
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
