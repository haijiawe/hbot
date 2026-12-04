//! 沙箱执行器的装配参数：固定依赖 + 全部能力端口。
//!
//! 单独成文件的原因：这里定义的是**装配契约**（谁必须被接进来），
//! 与 `SandboxHandler` 的运行时逻辑（编译 / isolate / dispatch）分开维护。

use std::sync::Arc;

use hbot_bot::OutboundRequest;
use hbot_code::Limits;
use hbot_core::{BotId, Clock};
use hbot_store::Store;
use tokio::sync::mpsc;

use crate::app::EventBus;

/// 沙箱执行器的装配参数（字段全公开：`bot_start` 处一眼能看到都接了什么）。
pub struct SandboxHandlerConfig {
    /// 这个执行器属于哪个 bot（写日志行时要用）。
    pub bot_id: BotId,
    /// 生成代码的项目根（`src/main.ts` 所在目录）。
    pub project_root: std::path::PathBuf,
    /// 每 isolate 的堆/栈/超时限额（来自 `bots.json`，缺省 32 MiB / 2 s）。
    pub limits: Limits,
    /// 日志落库用（`logs_tail` 从这张表读）。
    pub store: Arc<Store>,
    /// `Event::RunLog` 推给 UI。
    pub events: Arc<EventBus>,
    /// 日志时间戳来源。
    pub clock: Arc<dyn Clock>,
    /// `ctx.reply()` 产出的回复发到这里；由 supervisor 的 drain 任务转成 outbox 行。
    pub replies: mpsc::Sender<OutboundRequest>,
    /// 一次装配进来的全部能力端口。
    ///
    /// 生产路径必须逐个字段写出（[`SandboxCapabilities`] 没有 `Default`）：
    /// 少写一个就是编译错误，而不是“某个 `ctx.*` 运行时静默不可用”。
    /// 测试 / `hbot-bench` 用 [`SandboxCapabilities::none`] 显式表示什么都没装。
    pub capabilities: SandboxCapabilities,
}

/// 设备能力的两个端口 + 装配时刻。
///
/// 为什么白名单不在这里存：应用的清单是**项目文件**，改它不会产生新的 isolate 指纹以外的
/// 信号；每次起 isolate 时现读一遍最省事，也避免"清单改了但沙箱还拿着旧名单"。
pub struct DeviceAssembly {
    pub(super) gate: Arc<dyn hbot_core::DeviceGate>,
    pub(super) backend: Arc<dyn hbot_core::DeviceBackend>,
}

impl DeviceAssembly {
    /// 组装闸与后端。生产装配只允许在 `bot_start` 里调一次。
    pub fn new(
        gate: Arc<dyn hbot_core::DeviceGate>,
        backend: Arc<dyn hbot_core::DeviceBackend>,
    ) -> Self {
        Self { gate, backend }
    }
}

/// 沙箱一次装配的全部能力端口。
///
/// 这是一个**不可省略的清单**：没有 `Default`，生产装配必须逐字段写出；
/// 哪个能力没接上，编译器会先发现，而不是等运行时某条 `ctx.*` 调用回
/// `HBOT_*_UNAVAILABLE`。
pub struct SandboxCapabilities {
    /// 状态能力（`ctx.kv` / `ctx.history`）的工厂（每次起 isolate 现读清单）。
    pub state: Option<Arc<dyn crate::app::state::StateSource>>,
    /// 智能能力（`ctx.ai.complete`）的工厂（每次起 isolate 现读清单与 `agent.json`）。
    pub ai: Option<Arc<dyn crate::app::ai::AiSource>>,
    /// 作业入队端口（`ctx.jobs.enqueue` 落 `bot_jobs` 表）。
    pub jobs: Option<Arc<crate::app::runtime::jobs::StoreJobQueue>>,
    /// 会话等待端口（`ctx.session.prompt` 落 `bot_waits` 表）。
    pub waits: Option<Arc<crate::app::runtime::waits::StoreWaitQueue>>,
    /// 出站端口（`ctx.send` / `ctx.notify`）。
    pub send: Option<Arc<dyn hbot_code::send::SendQueue>>,
    /// SQL 后端（每 bot 一个库文件）。
    pub sql: Option<Arc<crate::app::runtime::sql::StoreSqlBackend>>,
    /// 文件后端（路径钉在项目根里，符号链接也必须落在根内）。
    pub files: Option<Arc<crate::app::runtime::files::ProjectFiles>>,
    /// 群管动作端口（晚绑定到运行中的 supervisor；`None` = 未装配）。
    pub group: Option<Arc<dyn hbot_core::GroupActionSink>>,
    /// 入群申请/黑名单查询端口（与群管动作同一次晚绑定；`None` = 未装配）。
    pub group_requests: Option<Arc<dyn hbot_core::GroupQuerySink>>,
    /// 机器人级入群自动审批策略端口（与群管动作同一次晚绑定；`None` = 未装配）。
    pub group_approval: Option<Arc<dyn hbot_core::GroupApprovalStrategySink>>,
    /// 设备能力的闸与后端。
    pub device: Option<DeviceAssembly>,
}

impl SandboxCapabilities {
    /// 什么都不装。
    ///
    /// 只给测试、`hbot-bench` 和没走 `AppState::start_bot` 的路径用：
    /// 每个 `ctx.*` 调用会回明确的 `HBOT_*_UNAVAILABLE`，不是静默成功。
    pub fn none() -> Self {
        Self {
            state: None,
            ai: None,
            jobs: None,
            waits: None,
            send: None,
            sql: None,
            files: None,
            group: None,
            group_requests: None,
            group_approval: None,
            device: None,
        }
    }
}
