use super::*;
use hbot_core::*;
use serde::{Deserialize, Serialize};

/// `AppInfo` 命令的 data：应用与运行时信息。
///
/// 启动时 UI 的第一条命令；`dataDir` 用于"打开日志目录/数据目录"这类入口。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    /// 产品名（如 `hbot`）。
    pub name: String,
    /// 版本号（`CARGO_PKG_VERSION`）。
    pub version: String,
    /// 构建号：编译时 `HBOT_BUILD_ID` 覆盖，否则回落为版本号。
    pub build: String,
    /// 许可证标识（本项目是 Apache-2.0）。
    pub license: String,
    /// 目标平台（`windows` / `macos` / `linux`）。
    pub platform: String,
    /// 数据目录绝对路径（DB、日志、缓存）。
    pub data_dir: String,
}

/// `ProjectCreate` 命令的 data：刚建出来的那个项目的摘要。
///
/// **不要**复用它描述进程（版本 / 平台 / 数据目录是 [`AppInfo`] 的活）：这个类型
/// 说的是"哪个项目"，给 UI 的是打开入口文件所需的三件事。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    /// 项目根目录绝对路径（规范化后的，可直接用作后续文件命令的根）。
    pub path: String,
    /// 展示名（`hbot.json` 的 `name`）。
    pub name: String,
    /// 入口文件的项目内相对路径（默认 `src/main.ts`，`/` 分隔）；UI 打开它即可。
    pub entry: String,
}

/// `ProjectOpen` 命令的 data：核心规范化后的项目根路径。
///
/// **只有路径**：打开一个已有目录不要求它已经有 `hbot.json`（脚手架是
/// [`crate::dto::Command::ProjectCreate`] 的事），所以这里不回 `name` / `entry`。
/// 需要项目摘要的调用方应当用 `project_create` 的 [`ProjectSummary`]。
///
/// 字段是**绝对路径**，Windows 上可能是带 `\\?\` 前缀的 verbatim 路径；它只用来
/// 标识"哪个项目"（拼 journal / 项目表的键），不要拿它做字符串前缀比较。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOpenResult {
    /// 核心规范化后的绝对路径（Windows 上可能带 `\\?\` 前缀）。
    pub path: String,
}

/// `FileRead` / `FileWrite` / `FileCreate` 命令的 data：文件内容与内容哈希。
///
/// `hash` 是 [`crate::dto::Command::FileWrite`] 的 `baseHash` 来源：UI 读文件拿到
/// hash，写回时带上；不匹配则拒绝覆盖（`AGENTS.md` §0.10，禁止静默覆盖）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    /// 文件文本内容（UTF-8）。
    pub content: String,
    /// 内容哈希，算法与格式由 `hbot-workspace` 定义并写入文档（如 `sha256:...`）。
    pub hash: String,
}

/// `FileList` / `DirList` 命令的 data 元素：一层目录项。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    /// 文件 / 目录名（不含父路径）。
    pub name: String,
    /// 路径。`FileList` 给项目内相对路径（`/` 分隔，UI 直接用作树节点 key）；
    /// `DirList` 给**绝对路径**（它不挂在项目上，没有可相对的东西）。
    pub path: String,
    /// 是否目录。
    pub is_dir: bool,
}

/// `DirList` 命令的 data：一层目录 + 往上走的路。
///
/// `path` 为空串表示「起点列表」（家目录 / 当前工作目录），此时 `parent` 也是 `None`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    /// 本次列出的目录绝对路径；空串 = 起点列表。
    pub path: String,
    /// 父目录绝对路径；已是根时为 `None`。
    pub parent: Option<String>,
    /// 条目（目录在前，再按名字忽略大小写）。
    pub entries: Vec<DirEntry>,
}

/// `LogsTail` 命令的 data 元素；与 `run.log` 事件载荷相比多 `source`、少 `botId`
/// （事件只投影单个 bot 的实时日志）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct RunLog {
    /// 产生时间。
    pub at: Timestamp,
    /// 日志级别。
    pub level: LogLevel,
    /// 日志正文（已脱敏）。
    pub line: String,
    /// 日志来源：`bot` / `agent`（`logs_tail` 用它区分 Agent 行）。
    pub source: String,
}

/// 回放里"顺序不同"的一条回复：文本按多重集匹配上了，但相对位次变了。
///
/// 下标都是 0 起：`historicalIndex` 指历史出站里的位次，`replayedIndex` 指本次
/// 重跑结果里的位次。UI 用它把两边并排高亮。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ReplayReplyChange {
    /// 回复文本。
    pub text: String,
    /// 在历史出站里的下标。
    pub historical_index: u32,
    /// 在本次重跑结果里的下标。
    pub replayed_index: u32,
}

/// 一条历史入站事件的回放明细（`ReplayRun` 的 data 元素）。
///
/// `historical` 与 `replayed` 是**原始对照**，`same`/`extra`/`missing`/`reordered`
/// 是同一对数组的分类结果 —— UI 想简单就渲染后者，想自己算就渲染前者。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ReplayEntry {
    /// 入站行主键。
    pub inbound_id: String,
    /// 入站行的 `external_id`（也是历史出站的 `reply_to`）。
    pub external_id: String,
    /// 会话的外部 id。
    pub conversation_external_id: String,
    /// 入站时间（Unix 毫秒，取平台给的 `timestamp`，不是本地收到的时间）。
    pub received_at: i64,
    /// 结论：`match` / `diff` / `error`（开放字符串，未知值 UI 按 `diff` 处理）。
    pub status: String,
    /// 历史出站文本（按 `created_at, rowid` 升序）。
    pub historical: Vec<String>,
    /// 本次重跑产生的回复（按 `reply(...)` 调用顺序）。
    pub replayed: Vec<String>,
    /// 逐条对比：一致。
    pub same: Vec<String>,
    /// 逐条对比：多出（重跑有、历史没有）。
    pub extra: Vec<String>,
    /// 逐条对比：缺少（历史有、重跑没有）。
    pub missing: Vec<String>,
    /// 逐条对比：顺序不同。
    pub reordered: Vec<ReplayReplyChange>,
    /// 结论为 `error` 时的原因。
    pub error: Option<String>,
}

/// `ReplayRun` 的返回：一次回放的完整报告。
///
/// **回放不写库、不联网**：它另起一个全新 isolate 逐条 dispatch，回复只收集在内存里
/// （`dispatch_collecting`），所以对正在跑的 bot 与真实平台都没有副作用。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ReplayReport {
    /// 回放用的项目目录（原样回显）。
    pub project: String,
    /// 回放的 bot id。
    pub bot: String,
    /// 时间下界（Unix 毫秒）；`null` 表示不限。
    pub from: Option<i64>,
    /// 要求的上限；`null` 表示全量。
    pub limit: Option<u32>,
    /// 实际回放的事件条数。
    pub events: u32,
    /// 其中一致的条数。
    pub matched_events: u32,
    /// 其中有差异的条数。
    pub differing_events: u32,
    /// 其中重跑失败的条数。
    pub failed_events: u32,
    /// 逐条回复统计：一致。
    pub same: u32,
    /// 逐条回复统计：多出。
    pub extra: u32,
    /// 逐条回复统计：缺少。
    pub missing: u32,
    /// 逐条回复统计：顺序不同。
    pub reordered: u32,
    /// 逐条明细。
    pub entries: Vec<ReplayEntry>,
}

/// `ReplaySaveFixture` 的返回：刚才那份夹具落到了哪里。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedFixture {
    /// 实际写入的绝对路径（`path` 相对时按项目根解析后的结果）。
    pub path: String,
    /// 写进去的事件条数。
    pub events: u32,
}

/// 夹具里的一条事件跑出来的结果（`FixtureRun` 的 data 元素）。
///
/// 与 [`ReplayEntry`] 的区别：夹具**没有历史出站**可对照，所以这里只报"这条事件
/// 跑出了什么回复 / 有没有抛错"，不做 same/extra/missing 分类。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FixtureEntry {
    /// 在夹具数组里的下标（0 起）。
    pub index: u32,
    /// 原始事件里的 `external_id`（缺失时为空串）。
    pub external_id: String,
    /// 原始事件里的文本（缺失或纯图片时为 `null`）。
    pub text: Option<String>,
    /// 这条事件跑出来的回复（按 `reply(...)` 调用顺序）。
    pub replies: Vec<String>,
    /// 这条事件抛错时的原因；没抛错为 `null`。
    pub error: Option<String>,
}

/// `FixtureRun` 的返回：把一份夹具从头跑一遍的结果。
///
/// **不写库、不联网**：与回放一样另起一个全新 isolate 逐条 dispatch，回复只在内存里。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FixtureRunReport {
    /// 夹具文件的绝对路径（原样回显）。
    pub path: String,
    /// 实际跑的事件条数。
    pub events: u32,
    /// 回复总条数。
    pub replies: u32,
    /// 抛错的事件条数。
    pub errors: u32,
    /// 逐条明细。
    pub entries: Vec<FixtureEntry>,
}

/// `BotJobs` 命令的 data 元素：一条后台作业的只读快照（`bot_jobs` 一行）。
///
/// 字段全是**开放字符串**（`state` 不是枚举）：状态集合在 `hbot_core::bot_jobs` 里
/// 还会长，UI 遇到不认识的值要当「未知状态」原样显示，不能 throw。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    /// 作业行主键。
    pub id: JobId,
    /// 作业类型名（清单里 `capabilities.jobs` 的那一条的 `name`）。
    pub name: String,
    /// 状态原样字符串：`pending` / `running` / `done` / `failed` / `cancelled`。
    pub state: String,
    /// 已经跑过几次（含当前这一次）；重试策略按它判。
    pub attempts: u32,
    /// 入队当时冻结的单次预算（毫秒）。
    pub budget_ms: u64,
    /// 回复目标的平台会话 `externalId`；`null` = 只能记日志。
    pub conversation: Option<String>,
    /// 下一次可派发的时刻（Unix 毫秒）。
    pub next_at: i64,
    /// 最近一次失败正文；没失败过或已成功为 `null`。
    pub last_error: Option<String>,
    /// 入队时刻（Unix 毫秒）。
    pub created_at: i64,
}

/// `BotWaits` 命令的 data 元素：一条会话等待的只读快照（`bot_waits` 一行）。
///
/// 与 [`JobView`] 同一口径：`state` / `scope` 是开放字符串，不认识的按原样显示。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct WaitView {
    /// 等待行主键。
    pub id: WaitId,
    /// 等待键（`onResume` 的 `ctx.waitKey`）。
    pub key: String,
    /// 注册时发给用户的提示文本（面板原样显示，**不再**重发）。
    pub prompt: String,
    /// 谁可以回答：`sender` / `conversation`。
    pub scope: String,
    /// 状态原样字符串：`pending` / `fulfilled` / `expired` / `cancelled`。
    pub state: String,
    /// 会话的平台外部 ID（回复目标）。
    pub conversation: String,
    /// 到这个时刻还没人回答就算超时（Unix 毫秒）。
    pub deadline: i64,
    /// 还能重发几次提示（0 = 到点就 expired）。
    pub reminders_left: u8,
    /// 每一轮等多久（毫秒）；重发时用它推后 `deadline`。
    pub timeout_ms: i64,
    /// 注册时刻（Unix 毫秒）。
    pub created_at: i64,
}

/// `BotTickets` 命令的 data 元素：一条人工工单的只读快照。
///
/// 工单不是核心表，而是 chat / workflow / support / voice 模板按约定写在 `bot_kv` 的
/// `ticket:<conversationId>` 键里；核心只按这个前缀读出并原样展示。字段用开放
/// 字符串，模板换实现时 UI 仍能显示不认识的状态，不把整块面板变红。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct TicketView {
    /// 工单 ID（模板生成，如 `TABC123` 或 `R...`）。
    pub id: String,
    /// 触发工单的本地会话 ID；模板早期数据可能没有，由键名后缀补。
    pub conversation_id: Option<String>,
    /// 触发工单的用户 ID；模板早期数据可能没有。
    pub sender_id: Option<String>,
    /// 用户最后一条消息；support / voice 没有原文时用 `reason` 兜底。
    pub text: String,
    /// 转人工原因：`用户请求人工` / `命中高风险关键词` 等。
    pub reason: String,
    /// 状态原样字符串：`open` / `claimed` / `closed` / `cancelled`；不认识的按原样显示。
    pub status: String,
    /// 建单时刻（Unix 毫秒）；坏数据可能没有。
    pub created_at: Option<i64>,
}
