use hbot_core::*;
use serde::{Deserialize, Serialize};

/// 宿主进程指标（`host_process` 的 `data`）。
///
/// Bot 与桌面壳在同一个进程里，所以这里给的是**宿主进程**的指标，不是每个 Bot
/// 各自一个 PID。端口 / 网络延迟没有通用来源，不在这个视图里伪造。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct HostProcessView {
    /// 宿主进程 PID。
    pub pid: u32,
    /// 进程名。
    pub name: String,
    /// CPU 占用百分比（首次采样可能为 0，下一次刷新才有区间值）。
    pub cpu_percent: f32,
    /// 常驻内存字节数。
    pub memory_bytes: u64,
    /// 虚拟内存字节数。
    pub virtual_memory_bytes: u64,
    /// 进程已运行秒数。
    pub uptime_sec: u64,
}

/// 一条 Bot 运行诊断事件。
///
/// `kind` 是开放字符串（`started` / `start_failed` / `stopped` / `crash` /
/// `adapter_error` / `model_error`），不要在前端把它穷举成枚举：以后多一种
/// 运行阶段时，旧 UI 仍应把未知 kind 原样显示，而不是渲染失败。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRuntimeEventView {
    /// 事件类型（开放字符串）。
    pub kind: String,
    /// 事件发生时的时间戳。
    pub at: Timestamp,
    /// 人类可读的一句话；已脱敏，不含密钥正文。
    pub message: String,
}

/// 一个 bot 的运行态读模型（`bot_runtime` 的 `data`，也随 `bot.runtime` 事件推送）。
///
/// 只放当前核心**真的能给出**的字段：`BotSnapshot` 的启动步骤、队列深度、连续失败、
/// 降级标记、outbox 计数，加 `BotRegistry` 的启动时刻、QuickJS isolate 堆占用与
/// isolate 线程 CPU。PID 是宿主进程 PID；CPU 是每个 isolate 自己的 OS 线程 CPU
/// 之和（按 Bot 拆分，不包含宿主 UI / 编译 / DB），不是宿主进程总量。端口由平台
/// 端点表达；**不要用 0 或假值补位**。UI 对 `null` 显示 `—`，表示"核心没有这份
/// 数据"，不是"值就是零"。
///
/// `name` / `platform` 是运行态快照的一部分，避免 UI 为了一张卡再查一次 `bot_list`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotRuntimeView {
    /// Bot ID。
    pub bot_id: BotId,
    /// 展示名（`bots.name`；`bots.json` 声明但未落库时用声明值）。
    pub name: String,
    /// 平台（`bots.platform`；缺省按 `onebot11` 补）。
    pub platform: String,
    /// 当前状态（本进程活跃态优先，与 `BotSummary` 同源）。
    pub status: BotStatus,
    /// 本轮启动时刻；未运行时为 `null`。
    pub started_at: Option<Timestamp>,
    /// 已运行秒数；未运行时为 `null`。
    pub uptime_sec: Option<u64>,
    /// 承载这个 Bot 的宿主进程 PID；未运行时为 `null`。
    ///
    /// **不是每 Bot 独立进程**：所有 Bot 都在同一个 hbot 宿主里跑（QuickJS isolate
    /// 隔离，不是进程隔离），所以同时运行的多个 Bot 会看到同一个 PID。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub host_pid: Option<u32>,
    /// 这个 Bot 所有活 isolate 的 QuickJS 堆字节数（`malloc_size` 求和）。
    ///
    /// 未运行时为 `null`；运行中但还没起 isolate（例如刚启动、还没收到消息）为 `0`，
    /// 这是"确实没有活 isolate"，不是缺数据。不含宿主进程本身、WebView、Rust 堆等
    /// 共用内存，所以不能当成整机或整进程的 RSS。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub isolate_memory_bytes: Option<u64>,
    /// 这个 Bot 当前活 isolate 数（0..=2）；未运行时为 `null`。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub isolate_count: Option<u32>,
    /// 这个 Bot 自启动以来的平均 CPU 占用（单核百分比）。
    ///
    /// 分子是各 isolate 的 OS 线程 CPU 之和（只统计命令执行），分母是本轮
    /// `uptime_sec`；所以它是**平均**占用，不是瞬时值。单个 isolate 上限
    /// 100%，两个并发 isolate 可以到 200%，不 clamp。
    ///
    /// 未运行、没有活 isolate、非 Windows 平台为 `null`；不要补 0。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub cpu_percent: Option<f32>,
    /// 会话队列当前深度；未运行时为 `null`（0 是"在跑但队列空"，不是"没跑"）。
    pub queue_depth: Option<u64>,
    /// 最近一次启动的步骤名（供启动台显示进度）；未运行时为空数组。
    pub startup_steps: Vec<String>,
    /// 连续失败次数；未运行时为 `null`。
    pub consecutive_failures: Option<u32>,
    /// supervisor 是否处于降级态；未运行时为 `null`。
    pub degraded: Option<bool>,
    /// 本次启动恢复的 outbound 行数；未运行时为 `null`。
    pub restored_outbound: Option<u64>,
    /// outbox 已发送条数；未运行时为 `null`。
    pub outbox_sent: Option<u64>,
    /// outbox 重试条数；未运行时为 `null`。
    pub outbox_retried: Option<u64>,
    /// outbox 失败条数；未运行时为 `null`。
    pub outbox_failed: Option<u64>,
    /// 最近一次运行错误（启动失败 / 读循环意外结束 / 适配器断开）。
    ///
    /// 与 `bot.status` 事件里那个瞬时 `error` 不同：这里在 Bot 停止后仍保留，
    /// 让「启动失败 → Bot 看起来没跑」这种最常见的现场还能在 UI 里看到原因。
    /// 正常用户停止不会覆盖上一条真实错误；点「清除」才会清。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub last_error: Option<String>,
    /// `last_error` 的发生时间；没有错误时为 `null`。
    #[serde(default)]
    #[ts(optional = nullable)]
    pub last_error_at: Option<Timestamp>,
    /// 最近的运行事件（新的在前，最多 20 条）。
    ///
    /// 这是一个有界内存环，不落库：它是「这一次宿主进程里发生过什么」的现场，
    /// 不是审计日志。需要长期留存的错误仍然看 `logs_tail`。
    #[serde(default)]
    pub recent_events: Vec<BotRuntimeEventView>,
}

/// `bot_kv_list` 的一条原始 KV 行。
///
/// 核心不解析 `value_json` 的业务语义；`expiresAt = null` 表示永不过期。
/// 这是只读快照，不含删除/写入能力。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotKvEntryView {
    /// 完整 key（含前缀）。
    pub key: String,
    /// 原样 JSON 字符串；坏数据由调用方决定是否跳过。
    pub value_json: String,
    /// 最后一次写入时刻（Unix 毫秒）。
    pub updated_at: i64,
    /// 到期时刻（Unix 毫秒）；`null` = 永不过期。
    pub expires_at: Option<i64>,
}

/// `bot_kv_list` 的完整返回。
///
/// `truncated = true` 表示按前缀取到了超过 `limit` 的行，当前只返回前 `limit` 条；
/// 调用方可以提示“结果被截断”，但不要把它当成错误。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotKvSnapshotView {
    /// 按 key 升序的 KV 行。
    pub entries: Vec<BotKvEntryView>,
    /// 是否因 `limit` 截断。
    pub truncated: bool,
}

/// `bot_player_clear_sessions` 的返回：实际删掉了几条对局记录。
///
/// `cleared = 0` 是幂等结果（键已经被别的路径删掉），不是错误；玩家档案始终不动。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct BotPlayerClearResult {
    /// 实际删除的 `rpg:session:` 键数量。
    pub cleared: usize,
}
