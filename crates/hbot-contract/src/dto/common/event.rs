use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 调试步进方向（`DebugStep.kind`），语义见 `docs/02-architecture.md` §6.5。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// 同深度下一条语句（step over）。
    Over,
    /// 进入被调用函数（step into）。
    Into,
    /// 回到上一层（step out）。
    Out,
}

/// 审批风险等级（`approval.request.risk`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    /// 只读、项目内、可逆。
    Low,
    /// 写文件、外部只读访问。
    Medium,
    /// 执行命令、项目外写入、访问密钥。
    High,
}

/// 日志级别（`run.log.level`，对应 `tracing` 的五档）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// 追踪（默认不展示）。
    Trace,
    /// 调试。
    Debug,
    /// 信息。
    Info,
    /// 警告。
    Warn,
    /// 错误。
    Error,
}

/// 文件变化类型（`project.changed.kind`，由文件监听去抖后分类）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    /// 新建。
    Created,
    /// 内容或元数据变化。
    Updated,
    /// 删除。
    Deleted,
    /// 重命名 / 移动（旧路径与新路径各发一次）。
    Renamed,
}

/// 一条搜索匹配（`file.search.matches`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    /// 项目内相对路径。
    pub path: String,
    /// 行号（1-based）。
    pub line: u32,
    /// 列号（1-based；单位由 `hbot-workspace` 统一后写进实现文档，UI 只做展示）。
    pub column: u32,
    /// 命中行文本（已截断，长度由搜索实现控制）。
    pub text: String,
}

/// 一条诊断（`diagnostics.items`，也是 `Diagnostics` 命令的 data 元素）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    /// 文件路径。
    pub path: String,
    /// 起始行（1-based）。
    pub line: u32,
    /// 起始列（1-based）。
    pub column: u32,
    /// 严重级别。
    pub severity: DiagnosticSeverity,
    /// 可展示的消息。
    pub message: String,
    /// 错误码（如 `TS2304`）；没有时为 `None`。
    #[serde(default)]
    pub code: Option<String>,
}

/// 诊断严重级别（与 LSP 对齐）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    /// 错误。
    Error,
    /// 警告。
    Warning,
    /// 信息。
    Info,
    /// 提示（弱化展示）。
    Hint,
}

/// 一个待审查文件的 Diff（`agent.diff.files`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct EditFile {
    /// 文件路径。
    pub path: String,
    /// Diff 块；用户可逐块接受。
    pub hunks: Vec<DiffHunk>,
}

/// 一个 Diff 块。
///
/// `index` 用于 [`crate::dto::Command::EditApply`] 的 `acceptHunks`；行号都是 1-based，
/// 与 `docs/02-architecture.md` §5.3 的"逐块接受/拒绝"对应。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    /// 块序号（在一次编辑内唯一，从 0 开始）。
    pub index: u32,
    /// 原文件起始行。
    pub old_start: u32,
    /// 原文件行数。
    pub old_lines: u32,
    /// 新文件起始行。
    pub new_start: u32,
    /// 新文件行数。
    pub new_lines: u32,
    /// 统一 diff 文本行（含 `+` / `-` / 空格前缀）。
    pub lines: Vec<String>,
}

/// 一个作用域及其局部变量（`debug.paused.scopes`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DebugScope {
    /// 作用域名（如 `locals`、函数名）。
    pub name: String,
    /// 变量名 → 值；无法序列化的值由宿主替换成字符串 `<unserializable>`。
    ///
    /// 值是任意 JSON，TS 侧只能给 `unknown`（`any` 会关掉全部检查，禁止使用）。
    #[ts(type = "Record<string, unknown>")]
    pub variables: BTreeMap<String, Value>,
}

/// 一帧逻辑调用栈（`debug.paused.callStack`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StackFrame {
    /// 函数名（匿名函数为 `<anonymous>`）。
    pub name: String,
    /// 所在文件路径。
    pub file: String,
    /// 行号（1-based）。
    pub line: u32,
    /// 列号（1-based）。
    pub column: u32,
}

/// 一个断点：行号 + 可选条件。
///
/// 这是 [`Command::DebugSetBreakpoints`](crate::dto::Command::DebugSetBreakpoints)
/// 的元素类型。断点是**整份替换**语义：一次命令给出该文件的全部断点，不在列表里的行
/// 会被清掉；空数组表示取消该文件的全部断点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DebugBreakpoint {
    /// 行号（1-based）。`0` 无意义，宿主会忽略。
    pub line: u32,
    /// 停下之前必须为真的条件；`null` 表示无条件断点。
    ///
    /// 是一段**同步 JS 表达式**，在 bot 的 isolate 里求值——那里才有 `ctx`、局部变量
    /// 与模块作用域，也只有那里求值才和用户在编辑器里看到的一致。两条硬规则：
    ///
    /// - 只支持同步表达式：`await` 是语法错误（会当成"不命中"并记一条 warn），
    ///   而不是"异步等待后判断"。
    /// - 求值抛错、编译失败、引用了不存在的名字，一律当作**不命中**，绝不打断 handler；
    ///   同一行只 warn 一次，免得一个坏条件刷满日志。
    ///
    /// 副作用允许（那是用户自己的代码在自己的 isolate 里跑），但求值次数受命中点数量
    /// 限制：只有真的执行到这一行才会求值。
    pub condition: Option<String>,
    /// 日志点消息模板；`null` 表示这是一个**断点**（会停下来）。
    ///
    /// 非 `null` 时这一行变成**日志点**：命中时**不暂停**，只发一条
    /// [`Event::DebugLog`](crate::dto::Event::DebugLog)，然后照常往下跑。模板里可以写
    /// `{表达式}`，由 isolate 在命中那一刻展开（例如 `"count={count}"`）——单个表达式
    /// 求值失败就把**那一段**换成 `<错误>`（同一条消息的其余部分照常输出），模板本身
    /// 编译失败（括号不配对等）则这个日志点静默（同一行只 warn 一次），两种情况都
    /// 绝不打断 handler。
    ///
    /// **`log` 与 `condition` 不能在同一条条目上组合**：带非空 `log` 的条目一律按
    /// "只打印、不停下"处理，它自己的 `condition` 会被丢弃（宿主不报错，因为 wire 上
    /// 表达"带条件的日志点"还有另一条路）。要在某一行**既打印又停下**，就给该行发
    /// **两条**条目：一条 `log: null`（可带 `condition`，命中并条件为真时停下），一条
    /// `log: "..."`（无条件打印）。两路各记各的表，互不清除。
    pub log: Option<String>,
}
