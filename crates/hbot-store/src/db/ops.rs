use super::*;

use crate::models::{
    BotFeatureDefaultRow, InspectionAlertState, InspectionNotification, InspectionRecovery,
    MessageBucket, MetricsAggregate, NewInspectionNotification, NewInspectionRecovery, NewMetric,
};

/// 单次请求的回复通道（容量 1：一对一应答）。
pub(super) type Reply<T> = SyncSender<Result<T>>;

/// 交给 db 线程执行的操作（写 + 需要与写同序的读）。
///
/// 每个变体携带自己的回复类型，避免用“万能 Result”丢失类型信息。
pub(super) enum StoreOp {
    Shutdown,
    InsertProject {
        project: Project,
        reply: Reply<()>,
    },
    /// 按 `projects.path` 查项目：`bot_start` 需要判断"这个项目根是否已登记过"。
    ///
    /// 为什么不能"先 list 再在内存里筛"：项目行数没有上限，而 `bot_start` 每次都会调它。
    GetProjectByPath {
        path: String,
        reply: Reply<Option<Project>>,
    },
    InsertBot {
        bot: Bot,
        reply: Reply<()>,
    },
    InsertConversation {
        conversation: Conversation,
        reply: Reply<()>,
    },
    InsertConversationIfAbsent {
        conversation: Conversation,
        reply: Reply<bool>,
    },
    InsertInbound {
        message: NewInbound,
        sender_id: String,
        reply: Reply<Option<InboundId>>,
    },
    MarkInboundProcessed {
        id: InboundId,
        processed_at: i64,
        reply: Reply<bool>,
    },
    EnqueueOutbound {
        message: NewOutbound,
        target: OutboundTarget,
        reply: Reply<OutboundId>,
    },
    MarkOutboundSent {
        id: OutboundId,
        sent_at: i64,
        reply: Reply<bool>,
    },
    MarkOutboundAttempt {
        id: OutboundId,
        reply: Reply<Option<u32>>,
    },
    MarkOutboundFailed {
        id: OutboundId,
        attempts: u32,
        reply: Reply<bool>,
    },
    AppendLog {
        entry: NewLog,
        reply: Reply<()>,
    },
    AppendAgentLog {
        entry: NewAgentLog,
        reply: Reply<()>,
    },
    RecordMetric {
        entry: NewMetric,
        reply: Reply<()>,
    },
    MetricsSummary {
        since: i64,
        reply: Reply<MetricsAggregate>,
    },
    MessageTimeline {
        since: i64,
        until: i64,
        bucket_ms: u64,
        reply: Reply<Vec<MessageBucket>>,
    },
    UpdateBotStatus {
        id: BotId,
        status: String,
        updated_at: i64,
        reply: Reply<bool>,
    },
    DeleteBot {
        id: BotId,
        reply: Reply<bool>,
    },
    ListPendingOutbound {
        limit: u32,
        reply: Reply<Vec<OutboundRow>>,
    },
    ListPendingOutboundForBot {
        bot_id: BotId,
        limit: u32,
        reply: Reply<Vec<OutboundRow>>,
    },
    CountPendingOutbound {
        reply: Reply<u32>,
    },
    GetOutbound {
        id: OutboundId,
        reply: Reply<Option<OutboundRow>>,
    },
    ListUnprocessedInbound {
        limit: u32,
        reply: Reply<Vec<InboundRow>>,
    },
    /// 启动补偿：按 `(received_at, rowid)` 分批取某个 bot 的未处理入站消息。
    ///
    /// `after` 是上一批最后一行的游标（`None` = 从头开始）。必须走 db 线程（与写同序），
    /// 否则刚插入的 inbound 行可能看不到，补偿会漏行。
    ListInboundReplay {
        bot_id: BotId,
        after: Option<(i64, i64)>,
        limit: u32,
        reply: Reply<Vec<InboundReplayRow>>,
    },
    GetConversation {
        id: ConversationId,
        reply: Reply<Option<Conversation>>,
    },
    GetConversationByExternal {
        bot_id: BotId,
        external_id: String,
        reply: Reply<Option<Conversation>>,
    },
    /// 按 bot 列出全部会话（`bot_conversations` 的数据源）。
    ///
    /// 与同组的两条会话读一样走 db 线程（不是只读连接池）：它排在已入队的写后面，
    /// 所以 `bot_start` 刚刚幂等建好的 `local:default` 行不会被这条读漏掉。
    ListConversationsForBot {
        bot_id: BotId,
        reply: Reply<Vec<Conversation>>,
    },
    GetBotStatus {
        id: BotId,
        reply: Reply<Option<BotStatusRow>>,
    },
    ListLogs {
        bot_id: Option<BotId>,
        limit: u32,
        reply: Reply<Vec<LogRow>>,
    },
    /// 读整个项目的巡检告警状态（确认/静默）。
    ListInspectionAlertStates {
        project_id: ProjectId,
        reply: Reply<Vec<(BotId, InspectionAlertState)>>,
    },
    /// 写入一个 bot 的巡检告警状态；upsert。
    SetInspectionAlertState {
        project_id: ProjectId,
        bot_id: BotId,
        state: InspectionAlertState,
        reply: Reply<()>,
    },
    /// 追加一条巡检自动恢复的真实尝试。
    InsertInspectionRecovery {
        recovery: NewInspectionRecovery,
        reply: Reply<()>,
    },
    /// 读最近的巡检恢复记录。
    ListInspectionRecoveries {
        project_id: ProjectId,
        limit: u32,
        reply: Reply<Vec<InspectionRecovery>>,
    },
    /// 追加一条巡检通知投递记录。
    InsertInspectionNotification {
        notification: NewInspectionNotification,
        reply: Reply<()>,
    },
    /// 读最近的巡检通知投递记录。
    ListInspectionNotifications {
        project_id: ProjectId,
        limit: u32,
        reply: Reply<Vec<InspectionNotification>>,
    },
    /// 插入一条设备会话，返回落库后的行（读回，不回显入参）。
    InsertDeviceSession {
        session: NewDeviceSession,
        reply: Reply<DeviceSessionRow>,
    },
    /// 取某个 bot 最近一次设备会话。**必须与写同序**（走 db 线程而不是只读池）：
    /// 撤销返回后紧接着的这条读不能还看到 `active`（`docs/09` §4.3 要求撤销立即生效）。
    LatestDeviceSession {
        bot_id: BotId,
        reply: Reply<Option<DeviceSessionRow>>,
    },
    UpdateDeviceSessionState {
        id: String,
        state: String,
        ended_at: Option<i64>,
        reply: Reply<bool>,
    },
    /// 撤销 / 到期的统一落点：把该 bot 所有 `active` 行一次 UPDATE 置为新状态。
    EndLiveDeviceSessions {
        bot_id: BotId,
        state: String,
        ended_at: i64,
        reply: Reply<usize>,
    },
    AppendDeviceAudit {
        entry: NewDeviceAudit,
        reply: Reply<()>,
    },
    ListDeviceAudit {
        bot_id: BotId,
        limit: usize,
        reply: Reply<Vec<DeviceAuditRow>>,
    },
    /// 读一个 KV 键；过期行不算存在。**必须与写同序**（走 db 线程而不是只读池）：
    /// `set_kv` 返回后紧接着的这条读不能还看到旧值（与 [`StoreOp::LatestDeviceSession`]
    /// 同一条理由）。
    GetKv {
        bot_id: BotId,
        key: String,
        now: i64,
        reply: Reply<Option<String>>,
    },
    /// 写一个 KV 键（存在则覆盖，`expires_at` 可把旧 TTL 清成 NULL）。
    SetKv {
        bot_id: BotId,
        key: String,
        value_json: String,
        expires_at: Option<i64>,
        now: i64,
        reply: Reply<()>,
    },
    /// 删一个 KV 键；返回是否真的删到行。
    DeleteKv {
        bot_id: BotId,
        key: String,
        reply: Reply<bool>,
    },
    /// 列出未过期的 KV 键名（按 key 升序，可选前缀）。与写同序的理由同 [`StoreOp::GetKv`]。
    ListKv {
        bot_id: BotId,
        prefix: Option<String>,
        limit: u32,
        now: i64,
        reply: Reply<Vec<String>>,
    },
    /// 列出未过期的完整 KV 行（按 key 升序，可选前缀）。只读快照用。
    ListKvRows {
        bot_id: BotId,
        prefix: Option<String>,
        limit: u32,
        now: i64,
        reply: Reply<Vec<KvRow>>,
    },
    /// 一次事务里批量 upsert（全成或全不成）。
    SetKvMany {
        bot_id: BotId,
        entries: Vec<NewKvEntry>,
        now: i64,
        reply: Reply<()>,
    },
    /// 读一个 bot 的文件占用（`C3.file` 的磁盘配额）。没有行 = 0。
    ///
    /// **必须与写同序**（走 db 线程而不是只读池）：写文件之前的「查额度」必须看到
    /// 上一次写已经记上的账，否则同一拍里的两次写会都以为自己还有空间。
    FileUsage {
        bot_id: BotId,
        reply: Reply<u64>,
    },
    /// 原子预留一段文件额度；超出上限返回 `None` 且**一行都不改**。
    ReserveFileUsage {
        bot_id: BotId,
        delta: u64,
        limit: u64,
        now: i64,
        reply: Reply<Option<u64>>,
    },
    /// 释放一段文件额度（删文件、覆盖写变短）；减到 0 时删行。
    ReleaseFileUsage {
        bot_id: BotId,
        delta: u64,
        now: i64,
        reply: Reply<u64>,
    },
    /// 把占用直接设成某个值（对账用，生产热路径不调用）。
    SetFileUsage {
        bot_id: BotId,
        bytes: u64,
        now: i64,
        reply: Reply<()>,
    },
    /// 列出一个会话的功能包状态。
    ///
    /// 走 db 线程而不是只读池：UI 刚 `set` 完紧接着 `list` 必须看到新值，
    /// 与 `get_kv` 同一条「读写同序」理由。
    ListBotFeatures {
        bot_id: BotId,
        conversation_id: ConversationId,
        reply: Reply<Vec<BotFeatureRow>>,
    },
    /// 写一条功能包状态（upsert）。
    SetBotFeature {
        bot_id: BotId,
        conversation_id: ConversationId,
        feature_id: String,
        enabled: bool,
        config_json: String,
        updated_at: i64,
        reply: Reply<()>,
    },
    /// 删除一条功能包会话覆盖（幂等）。
    DeleteBotFeature {
        bot_id: BotId,
        conversation_id: ConversationId,
        feature_id: String,
        reply: Reply<()>,
    },
    /// 列出一个 Bot 的功能包默认状态。
    ListBotFeatureDefaults {
        bot_id: BotId,
        reply: Reply<Vec<BotFeatureDefaultRow>>,
    },
    /// 写一条 Bot 级功能包默认（upsert）。
    SetBotFeatureDefault {
        bot_id: BotId,
        feature_id: String,
        enabled: bool,
        config_json: String,
        updated_at: i64,
        reply: Reply<()>,
    },
    /// 删除一条 Bot 级功能包默认（幂等）。
    DeleteBotFeatureDefault {
        bot_id: BotId,
        feature_id: String,
        reply: Reply<()>,
    },
    /// 合成 `inbound` / `outbound` 的会话历史，最近 `limit` 条、升序。
    ///
    /// **生产读路径不走这个变体**：历史只追加、不回读刚写的行，所以
    /// [`Store::list_history`] 走只读连接池（见那边的注释）。这里保留 db 线程的孪生分支是因为
    /// 两条路径必须给出同一答案，而 SQL 只能出现在 `repositories/`（本 crate 的硬规则）——
    /// 所以孪生分支调的是同一个 `repositories::history::history`，
    /// `crate::tests::history_reads_agree_on_both_paths` 对拍两条路径的结果。
    /// 非测试构建里它不被构造，因此显式 `allow(dead_code)`：留着它是为了"读写同序"这条路
    /// 随时可用，而不是忘了删。
    #[allow(dead_code)]
    ListHistory {
        bot_id: BotId,
        conversation_id: ConversationId,
        limit: u32,
        reply: Reply<Vec<HistoryRow>>,
    },
    /// 入队一条后台作业。命中 `(bot_id, idempotency_key)` 时返回 `None` —— 这不是错误。
    EnqueueJob {
        bot_id: BotId,
        job: NewJob,
        reply: Reply<Option<JobId>>,
    },
    /// 取到期作业、就地改成 `running` 并把 `attempts` 加一，返回改完的行（见
    /// `repositories::jobs` 的模块文档：这是唯一关得掉"先查后改"窗口的形状）。
    ClaimDueJobs {
        now: i64,
        limit: u32,
        reply: Reply<Vec<JobRow>>,
    },
    /// 取**某个 bot** 的到期作业（`update_jobs` / `bot_stop` 之外的第三种用法：per-bot tick）。
    ///
    /// 与 `ClaimDueJobs` 同一份 SQL 判据，只多一个 `bot_id` 条件 —— 没有它，per-bot 的
    /// tick 会互相抢作业，然后在错的 bot 的 isolate 里跑。
    ClaimDueJobsForBot {
        bot_id: BotId,
        now: i64,
        limit: u32,
        reply: Reply<Vec<JobRow>>,
    },
    /// 按主键读一条作业（排障 / 面板）。
    GetJob {
        id: JobId,
        reply: Reply<Option<JobRow>>,
    },
    /// 标成功：落 `done` 终态并清掉 `last_error`。
    MarkJobDone {
        id: JobId,
        now: i64,
        reply: Reply<bool>,
    },
    /// 排下一次重试：回 `pending`、改 `next_at`、记 `last_error`（`attempts` 不动）。
    RescheduleJob {
        id: JobId,
        next_at: i64,
        error: String,
        now: i64,
        reply: Reply<bool>,
    },
    /// 落 `failed` 终态并写错误正文（行保留，不作删除）。
    MarkJobFailed {
        id: JobId,
        error: String,
        now: i64,
        reply: Reply<bool>,
    },
    /// 人工重试一条 failed / cancelled 作业：回 pending、attempts 归零。
    RetryJob {
        bot_id: BotId,
        id: JobId,
        now: i64,
        reply: Reply<bool>,
    },
    /// 人工取消一条 pending 作业（运行中的不在这里取消）。
    CancelJob {
        bot_id: BotId,
        id: JobId,
        now: i64,
        reply: Reply<bool>,
    },
    /// `bot_stop`：把这个 bot 的未完成作业全改成 `cancelled`，返回取消了几条。
    CancelJobsForBot {
        bot_id: BotId,
        now: i64,
        reply: Reply<u32>,
    },
    /// 进程启动时把残留的 `running` 退回 `pending`，返回恢复了几条。
    ResumeInterruptedJobs {
        now: i64,
        reply: Reply<u32>,
    },
    /// 注册一条会话等待；撞「同会话已有 pending」时返回 `StoreError::WaitPending`。
    RegisterWait {
        bot_id: BotId,
        wait: NewWait,
        reply: Reply<WaitId>,
    },
    /// 一条消息唤醒唯一那个等待（挑 + 改 `fulfilled` + 返回，一条 SQL）。
    ClaimWait {
        bot_id: BotId,
        conversation_id: ConversationId,
        sender_id: String,
        message_id: String,
        now: i64,
        reply: Reply<Option<WaitRow>>,
    },
    /// 超时结算：把到期的 `pending` 改成 `expired` 并返回。
    ExpireDueWaits {
        bot_id: BotId,
        now: i64,
        limit: u32,
        reply: Reply<Vec<WaitRow>>,
    },
    /// 重发：把到点但还有额度的等待推后一轮并返回它们。
    PromoteWaitReminders {
        bot_id: BotId,
        now: i64,
        limit: u32,
        reply: Reply<Vec<WaitRow>>,
    },
    /// 读这个会话当前未结的那条等待。
    CurrentWait {
        bot_id: BotId,
        conversation_id: ConversationId,
        reply: Reply<Option<WaitRow>>,
    },
    /// 取消这个会话未结的那条等待（返回是否命中）。
    CancelWait {
        bot_id: BotId,
        conversation_id: ConversationId,
        now: i64,
        reply: Reply<bool>,
    },
    /// 数一个 bot 的未结等待（容量闸的判据）。
    CountPendingWaitsForBot {
        bot_id: BotId,
        reply: Reply<u32>,
    },
    /// `bot_stop`：取消这个 bot 的全部未结等待，返回取消了几条。
    CancelWaitsForBot {
        bot_id: BotId,
        now: i64,
        reply: Reply<u32>,
    },
    /// 数一个 bot 的未完成作业（作业池上限的判据）。
    CountActiveJobsForBot {
        bot_id: BotId,
        reply: Reply<u32>,
    },
    /// 列一个 bot 的作业行（按入队时刻升序）。
    ListJobsForBot {
        bot_id: BotId,
        limit: u32,
        reply: Reply<Vec<JobRow>>,
    },
    /// 列一个 bot 最近的作业行（新的在前。面板用）。
    ListRecentJobsForBot {
        bot_id: BotId,
        limit: u32,
        reply: Reply<Vec<JobRow>>,
    },
    /// 列一个 bot 最近的等待行（新的在前。面板用）。
    ListRecentWaitsForBot {
        bot_id: BotId,
        limit: u32,
        reply: Reply<Vec<WaitRow>>,
    },
}
