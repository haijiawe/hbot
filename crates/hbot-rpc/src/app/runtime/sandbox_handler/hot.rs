//! 热重载状态机：上次成功版本、失败指纹、去抖窗口与崩溃预算。
//!
//! 这里只有纯状态转换，不碰沙箱与 I/O；`SandboxHandler` 用一把 `Mutex` 把它包起来。

use std::sync::Arc;
use std::time::{Duration, Instant};

use hbot_code::CompiledProject;

use super::CRASH_BUDGET_LIMIT;

/// 上一次编译成功的项目。
struct CachedProject {
    fingerprint: String,
    project: Arc<CompiledProject>,
}

/// isolate 崩溃预算（风格对齐 `crates/hbot-bot/src/queue.rs` 的 `FailureTracker`）。
///
/// 只记"同一指纹的连续崩溃"：改代码产生新指纹就清零，因为新代码是新的诊断对象——
/// 把旧指纹的崩溃次数算到新版本头上会让用户改一次代码就永远起不来。
#[derive(Debug, Default)]
pub(super) struct CrashBudget {
    fingerprint: Option<String>,
    consecutive: u32,
    blocked: bool,
}

impl CrashBudget {
    /// 记一次崩溃；本次让预算转为"已封顶"时返回 `true`（只转换一次）。
    pub(super) fn record_crash(&mut self, fingerprint: &str) -> bool {
        if self.fingerprint.as_deref() != Some(fingerprint) {
            // 新指纹：新的诊断对象，计数与封顶状态全部重置（§6.4）。
            self.fingerprint = Some(fingerprint.to_owned());
            self.consecutive = 0;
            self.blocked = false;
        }
        self.consecutive = self.consecutive.saturating_add(1);
        if self.consecutive >= CRASH_BUDGET_LIMIT && !self.blocked {
            self.blocked = true;
            return true;
        }
        false
    }

    /// 记一次成功（isolate 正常跑完一条消息）：清连续计数，但**不**解除封顶。
    ///
    /// 与 `FailureTracker::record_success` 一致：封顶之后只有新指纹能解锁，否则
    /// "崩三次 → 成功一次 → 再崩三次"会变成无限重启。
    fn record_success(&mut self) {
        self.consecutive = 0;
    }

    /// 该指纹是否已经封顶（停止自动重启）。
    pub(super) fn is_blocked(&self, fingerprint: &str) -> bool {
        self.blocked && self.fingerprint.as_deref() == Some(fingerprint)
    }

    /// 当前连续崩溃次数（日志用）。
    pub(super) fn consecutive(&self) -> u32 {
        self.consecutive
    }
}

/// 热重载状态机：上次成功版本 + 失败指纹 + 去抖窗口 + 崩溃预算。
#[derive(Default)]
pub(super) struct HotReload {
    /// 上一次编译成功的项目（编译失败时继续用它服务）。
    compiled: Option<CachedProject>,
    /// 最近一次编译失败的指纹（同指纹不再反复重试编译）。
    failed_fingerprint: Option<String>,
    /// 去抖：某个待编译指纹第一次被观测到的时刻。
    pending: Option<(String, Instant)>,
    /// isolate 崩溃预算。
    crashes: CrashBudget,
}

impl HotReload {
    /// 指纹与当前编译产物一致 → 直接命中。
    pub(super) fn hit(&self, fingerprint: &str) -> Option<(String, Arc<CompiledProject>)> {
        let cached = self.compiled.as_ref()?;
        if cached.fingerprint != fingerprint {
            return None;
        }
        Some((cached.fingerprint.clone(), Arc::clone(&cached.project)))
    }

    /// 这个指纹已经确认编译失败：有上一版就复用它（**不再重编译**）。
    pub(super) fn fallback_on_failure(
        &self,
        fingerprint: &str,
    ) -> Option<(String, Arc<CompiledProject>)> {
        if self.failed_fingerprint.as_deref() != Some(fingerprint) {
            return None;
        }
        self.last_good()
    }

    /// 上一次编译成功的版本。
    pub(super) fn last_good(&self) -> Option<(String, Arc<CompiledProject>)> {
        self.compiled
            .as_ref()
            .map(|cached| (cached.fingerprint.clone(), Arc::clone(&cached.project)))
    }

    /// 记录一次编译失败（同指纹后续请求直接走上一版）。
    pub(super) fn mark_failed(&mut self, fingerprint: &str) {
        self.failed_fingerprint = Some(fingerprint.to_owned());
        self.pending = None;
    }

    /// 记录一次编译成功：缓存换新，失败指纹清空，去抖窗口关闭。
    pub(super) fn mark_compiled(&mut self, fingerprint: &str, project: Arc<CompiledProject>) {
        self.compiled = Some(CachedProject {
            fingerprint: fingerprint.to_owned(),
            project,
        });
        self.failed_fingerprint = None;
        self.pending = None;
    }

    /// 去抖：返回"等到这个时刻再编译"的 deadline；`None` 表示不必等。
    ///
    /// 同一指纹只记第一次观测的时刻（连番保存时不断有更新的指纹覆盖它，所以窗口从
    /// **最后一次**变化起算）。已经等够窗口就返回 `None`。
    pub(super) fn debounce(
        &mut self,
        fingerprint: &str,
        now: Instant,
        window: Duration,
    ) -> Option<Instant> {
        if window.is_zero() {
            return None;
        }
        let started = match &self.pending {
            Some((pending, at)) if pending == fingerprint => *at,
            Some((pending, at)) if pending != fingerprint => {
                self.pending = Some((fingerprint.to_owned(), now));
                return Some(now + window);
            }
            _ => {
                self.pending = Some((fingerprint.to_owned(), now));
                return Some(now + window);
            }
        };
        let deadline = started + window;
        if now >= deadline {
            None
        } else {
            Some(deadline)
        }
    }

    /// 记一次崩溃，返回（是否刚封顶，当前连续次数）。
    pub(super) fn record_crash(&mut self, fingerprint: &str) -> (bool, u32) {
        let exhausted = self.crashes.record_crash(fingerprint);
        (exhausted, self.crashes.consecutive())
    }

    /// 该指纹是否已封顶。
    pub(super) fn is_blocked(&self, fingerprint: &str) -> bool {
        self.crashes.is_blocked(fingerprint)
    }

    /// 记一次成功（不清封顶，理由见 `CrashBudget::record_success`）。
    pub(super) fn record_success(&mut self) {
        self.crashes.record_success();
    }
}
