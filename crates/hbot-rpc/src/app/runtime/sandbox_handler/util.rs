//! 无状态工具函数：错误映射、稳定哈希、锁与 isolate 回收。
//!
//! 从 `mod.rs` 拆出：这些函数不持有 `SandboxHandler`，兄弟模块直接 `use super::util::*`。

use std::sync::{Mutex, MutexGuard, PoisonError};

use hbot_bot::MessageCtx;
use hbot_code::{CodeError, CompiledProject};
use hbot_core::HbotError;
use serde_json::Value;

use super::compile::Worker;

/// 这条消息的回复应该挂在哪个平台消息 ID 上。
///
/// 有平台消息 ID 时才返回 `Some`，否则返回 `None`（降级为**不带引用**的普通回复）。
/// 两条"`external_id` 不是平台消息 ID"的路：
///
/// 1. **调试注入**（`bot_inject`）：不是平台事件，`external_id` 是合成的去重键
///    （`inject-…`），拿去当 `reply_to` 会被平台拒发。判定依据是注入方写进 payload 的
///    `injected` 标记（见 `crate::app::handlers::bots::inject`），另有 `inject-` 前缀兜底。
/// 2. **平台没给 `message_id`**：适配器会用兜底幂等键
///    `"{user_id}-{time}-{fnv1a64:016x}"` 填 `external_id`
///    （`hbot_adapters::platforms::onebot::normalize`）。那个键**只是本地的去重键**，
///    不是 OneBot `message_id`；拿它组 `{"type":"reply","data":{"id":"111-…-…"}}`
///    发给真网关，整条消息会被判参数非法而**发不出去**（"能回"变"回不出去"），
///    比"少一个引用"糟得多。所以按形状识别出来就降级为主动回复。
///
/// 判别采用**兜底键形状**而不是"必须是纯数字"，因为 `external_id` 不只有 OneBot：
/// QQ 官方适配器的 `external_id` 是 `ROBOT1.0_…`（非纯数字，见
/// `hbot_adapters::platforms::qq::normalize`），要求纯数字会把 QQ 的被动回复全打死；
/// 而本仓库既有断言（`replies_carry_the_platform_message_id`）用的也是 `msg-777`
/// 这种非数字 id。形状识别同时保住三边：OneBot 真 message_id（i64，纯数字）、
/// QQ 官方 id（`ROBOT1.0_…`）、兜底键（`数字-数字-16 位十六进制`）。
pub(super) fn passive_reply_id(ctx: &MessageCtx) -> Option<String> {
    // 群事件没有可引用的平台消息 ID：`external_id` 是事件幂等键（`onebot-event-…`），
    // 拿它当 `reply_to` 会被平台判参数非法。欢迎语等主动回复必须走普通发送。
    if !ctx.is_message() {
        return None;
    }
    let payload = ctx.payload();
    let injected = payload
        .get("injected")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if injected {
        return None;
    }
    // 平台的数字消息 id 优先：Telegram 的 `external_id` 是去重键 `tg-<chat>-<message>`，
    // 直接拿它当 `reply_to_message_id` 会被 Telegram 拒绝（不是数字）。归一化层已经把
    // 真消息 id 放进 `messageId`；OneBot 的值与 `external_id` 相同，QQ 官方为 `None`
    // （不透明 id 只能回退到 `external_id`），所以这里按“有数字就用数字”统一处理。
    if let Some(message_id) = payload.get("messageId").and_then(Value::as_i64) {
        return Some(message_id.to_string());
    }
    let external_id = ctx.external_id();
    if is_synthetic_external_id(external_id) {
        return None;
    }
    Some(external_id.to_owned())
}

/// `external_id` 是不是"本地合成的去重键"（而不是平台侧的消息 id）。
///
/// **形状判据只有一份，在适配器里**：`hbot_adapters::platforms::onebot::
/// is_synthetic_external_id` 与 `fallback_external_id` 的格式串相邻，改一处必须改另一处
/// （那边有往返测试 `synthetic_id_judgement_round_trips_the_fallback_format` 钉住）。
/// 这里只补两件**本层**才知道的合成键，不复制形状判断：
///
/// 1. `bot_inject` 的 `inject-…`（正常情况下 payload 里的 `injected` 标记已经拦住，
///    这里按前缀再兜一次，避免"标记丢了但键明显是合成的"时把合成键发回平台）；
/// 2. 空串——没有引用目标可言。
pub(super) fn is_synthetic_external_id(external_id: &str) -> bool {
    external_id.trim().is_empty()
        || external_id.starts_with("inject-")
        || hbot_adapters::platforms::onebot::is_synthetic_external_id(external_id)
}

/// 把一个（崩溃的）worker 在阻塞线程里释放。
///
/// 必须整包 move 进 `spawn_blocking`：`Worker` 里那个 `Arc<Sandbox>` 的最后一次 drop
/// 会 join 隔离线程，在 reactor 线程上做会卡住整个运行时。
pub(super) async fn release_isolate(worker: Worker) {
    if let Err(error) = tokio::task::spawn_blocking(move || drop(worker)).await {
        tracing::error!(error = %error, "崩溃 isolate 回收任务失败");
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 清单里的设备应用白名单（`permissions.device.apps`），已归一化（trim + 小写 + 去重）。
///
/// 与 `crate::app::device::DeviceRegistry::declared_apps` **同一份口径**，但这里不能复用：
/// 那个方法在闸（`AppState` 侧）上，而装沙箱发生在 `spawn_blocking` 里、手上只有项目根。
///
/// 读不到清单 / 没写 `device` 段 → 空表。空表在设备后端就是"任何 `input` 目标都不放"
/// （fail-closed），与 `ctx.device.screen()` 无关（截屏不需要应用白名单）。
pub(super) fn device_apps(root: &std::path::Path) -> Vec<String> {
    let Ok(manifest) = hbot_code::manifest::load(root) else {
        return Vec::new();
    };
    let Some(device) = manifest.permissions.device else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::with_capacity(device.apps.len());
    for app in device.apps {
        let app = app.trim().to_ascii_lowercase();
        if app.is_empty() || out.contains(&app) {
            continue;
        }
        out.push(app);
    }
    out
}

/// 清单里声明的定时计划（`capabilities.timer`），读不到就是空表。
///
/// 与 [`device_apps`] 同一口径：清单是项目文件，改它除了指纹没有别的信号，所以每次
/// 起 isolate 时现读一遍。空表 = 没有定时器，tick 循环据此**不编译、不建 isolate**。
pub(super) fn declared_schedules(root: &std::path::Path) -> Vec<hbot_core::ScheduleSpec> {
    let Ok(manifest) = hbot_code::manifest::load(root) else {
        return Vec::new();
    };
    manifest.capabilities.timer().to_vec()
}

/// 清单里声明的群管动作白名单（`capabilities.group`），读不到就是空表。
pub(super) fn declared_group(root: &std::path::Path) -> Vec<hbot_core::GroupActionKind> {
    let Ok(manifest) = hbot_code::manifest::load(root) else {
        return Vec::new();
    };
    manifest.capabilities.group.clone()
}

/// 会话 → worker 的稳定映射（FNV-1a，非加密；只要求同会话恒定）。
pub(super) fn stable_index(key: &str, modulo: usize) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if modulo == 0 {
        0
    } else {
        usize::try_from(hash % modulo as u64).unwrap_or(0)
    }
}

/// isolate 起不来：没有隔离就不执行代码（§6.3），错误码按原因区分。
pub(super) fn sandbox_start_error(error: CodeError) -> HbotError {
    match error {
        CodeError::MemoryLimit { .. } | CodeError::Timeout { .. } => {
            HbotError::invalid(error.to_string())
        }
        other => HbotError::internal(other.to_string()),
    }
}

/// 这次失败算不算"isolate 崩了"（要计崩溃预算、要丢弃 isolate）。
///
/// 只有运行时级的死亡算：超时被中断、内存超限、进程级死亡。用户代码抛异常（`JsException`）
/// 是**消息级**失败，同一个 isolate 还能继续服务，不该被计进崩溃预算。
pub(super) fn is_crash_class(error: &CodeError) -> bool {
    matches!(
        error,
        CodeError::SandboxDead { .. } | CodeError::Timeout { .. } | CodeError::MemoryLimit { .. }
    )
}

/// dispatch 期错误 → wire 错误码。
///
/// 只做三件事：**超时 → -32004**（可重试的运行时问题）、**进程级死亡 → -32006**、
/// 其余（语法/JS 异常/内存超限）→ -32002。不要把它们都塞进 internal，否则 UI 分不出
/// "用户代码写错了"和"平台坏了"。
pub(super) fn remap_error(error: &CodeError, project: &CompiledProject) -> HbotError {
    // 按引用匹配：`JsException` 里的 `stack` 要借用去重映射栈，move 出来会让
    // `error` 变成部分移动，后面 `error.to_string()` 就用不了了。
    match error {
        CodeError::Timeout { .. } => timeout_error(error),
        CodeError::SandboxDead { .. } => HbotError::internal(error.to_string()),
        CodeError::JsException {
            stack: Some(stack), ..
        } => {
            let remapped = project.remap_stack(stack);
            HbotError::invalid(format!("{error}\n{remapped}"))
        }
        _ => HbotError::invalid(error.to_string()),
    }
}

/// 超时 → `-32004`，**保留 `hbot-code` 的 `HBOT_TIMEOUT` 机器标识**。
///
/// 为什么不能只用 `HbotError::timeout("sandbox.dispatch", ms)`：那句的 Display 是
/// `timeout after 4000ms: sandbox.dispatch`，运维按 `HBOT_TIMEOUT` grep 超时会一条都
/// 搜不到（真正的原因文案在 `crates/hbot-code/src/error.rs` 的
/// `CodeError::Timeout`，是 `HBOT_TIMEOUT: handler exceeded the …`）。
///
/// 所以把原始的 `CodeError` 文案整段括在操作名后面：
/// `timeout after 4000ms: sandbox.dispatch (HBOT_TIMEOUT: handler exceeded the 4000 ms
/// budget and was interrupted)`。这样四处都还能定位：
/// * `HBOT_TIMEOUT` —— 运维/告警的机器标识（本函数存在的唯一理由）；
/// * `timeout after` + 毫秒数 —— 老的 grep 与 `crates/hbot-parity` 的用例；
/// * `sandbox.dispatch` —— 还看得出是 dispatch 阶段的超时，不是编译期。
///
/// 文案不在这里重抄：`{error}` 走 `CodeError` 的 Display，那段文字的唯一真源在
/// `hbot-code`；在这边手写第二份会在对方改措辞时悄悄漂移。
pub(super) fn timeout_error(error: &CodeError) -> HbotError {
    match error {
        CodeError::Timeout { budget_ms } => HbotError::Timeout {
            operation: format!("sandbox.dispatch ({error})"),
            timeout_ms: *budget_ms,
        },
        // 只有 `Timeout` 会进来（上面的匹配臂决定）。保守回退成 internal 而不是 panic：
        // 这条路径在"处理消息失败"的日志链上，辅助函数不该因为将来多一个变体就把
        // bot 打死。
        other => HbotError::internal(other.to_string()),
    }
}
