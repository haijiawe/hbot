//! The QuickJS side of the sandbox: one isolate, one worker thread, one host
//! surface.
//!
//! Module map:
//!
//! * [`isolate`] — thread + `LocalSet` + `AsyncContext`, the command loop, the
//!   ES module loader and per-event invocation;
//! * [`host_api`] — `log`/`reply`/`sleep`/`http.get`/`device.*` bindings and the
//!   virtual `hbot` module;
//! * [`device_api`] — the `ctx.device` methods themselves (parsing, the gate call,
//!   `spawn_blocking` around the backend);
//! * [`ai_api`] — the `ctx.ai.complete` method (parameter gate first, then the
//!   assembly slot, then the model call whose wait is charged against the
//!   handler budget);
//! * [`state_api`] — the `ctx.kv.*` / `ctx.history` methods (parameter gate first,
//!   then the assembly slot, then `spawn_blocking` around the state backend).
//!
//! Limits live in [`crate::limits`]; compile-time work in [`crate::compile`].

pub(crate) mod ai_api;
pub(crate) mod cpu_time;
pub(crate) mod debug_host;
pub(crate) mod device_api;
pub(crate) mod feature_api;
pub(crate) mod file_api;
pub(crate) mod group_api;
pub(crate) mod host_api;
mod isolate;
pub(crate) mod jobs_api;
pub(crate) mod send_api;
pub(crate) mod session_api;
pub(crate) mod sql_api;
pub(crate) mod state_api;

use std::time::Duration;

pub use crate::limits::Limits;
pub use host_api::HostOutput;
pub use isolate::Sandbox;

use crate::error::CodeError;

/// Heap numbers as QuickJS reports them.
///
/// All three are bytes. `limit_bytes` is [`Limits::memory_bytes`] echoed back, so
/// a report is self-contained for logs and the S1 measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryReport {
    /// Bytes currently used by the isolate (`JSMemoryUsage::memory_used_size`).
    pub used_bytes: i64,
    /// Bytes allocated from malloc for the isolate (`malloc_size`).
    pub heap_bytes: i64,
    /// Configured cap (`malloc_limit`).
    pub limit_bytes: i64,
}

/// What one host-side event dispatch produced.
#[derive(Clone, Debug)]
pub struct EventOutcome {
    /// Everything the handler passed to `log(...)`, in call order.
    pub logs: Vec<String>,
    /// Everything the handler passed to `reply(...)`, in call order.
    pub replies: Vec<String>,
    /// 与 `replies` 等长：第 i 条回复附带的键盘（`None` = 纯文本）。
    pub keyboards: Vec<Option<hbot_core::MessageKeyboard>>,
    /// Wall-clock time spent inside the handler.
    pub duration: Duration,
    /// Heap after the handler returned.
    pub memory: MemoryReport,
}

impl EventOutcome {
    /// Whether the handler produced no observable output at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.logs.is_empty() && self.replies.is_empty()
    }
}

/// Wrap a bare `rquickjs` error in [`CodeError`] when no exception object is
/// available to describe it.
pub(crate) fn js_error(error: rquickjs::Error) -> CodeError {
    CodeError::JsException {
        message: error.to_string(),
        stack: None,
    }
}
