//! 渲染：把 Rust 类型树摊平成「一类型一文件」的 TypeScript 文本。
//!
//! 纯函数、不碰磁盘，方便在测试里逐字节比对；写盘在 [`super::export_typescript`]。

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};

use hbot_core::{
    ApprovalDecision, ApprovalId, BotId, BotSessionId, BotStatus, ConversationId, ConversationKind,
    EditId, InboundId, JobId, MessageId, OutboundId, OutboundState, ProjectId, SandboxMode,
    SearchId, SessionId, Timestamp, ToolCall, ToolCallStatus, WaitId,
};
use ts_rs::{Config, TS};

use super::{GeneratedFile, HEADER, INDEX_FILE, TsGenError};
use crate::dto::{
    AdapterView, AgentRunLedger, AgentRunLedgerEntry, AgentSessionCursor, AgentSessionMessage,
    AgentSessionMessageRole, AgentSessionPruneResult, AgentSessionSummary, AgentSessionUsage,
    AgentSessionView, AgentToolList, AgentToolView, AgentTurnState, ApiError, ApiKeyStorage,
    AppInfo, BotChatContextMessageView, BotChatContextVariableView, BotChatContextView,
    BotChatMessage, BotChatReply, BotConnectionInput, BotConnectionView, BotHistoryMessage,
    BotKnowledgeRef, BotKvEntryView, BotKvSnapshotView, BotManifestSaveResult, BotMemoryRecordView,
    BotModelConfig, BotModelTestView, BotPersona, BotPlayerClearResult, BotProcessView,
    BotProfileConfig, BotProfileView, BotRoleplayBackupList, BotRoleplayBackupView,
    BotRoleplayCardDraft, BotRoleplayCardEditView, BotRoleplayCardView, BotRoleplayPreviewView,
    BotRoleplaySaveResult, BotRoleplaySection, BotRoleplaySettingsView, BotRoleplayTransferKind,
    BotRoleplayTransferResult, BotRoleplayVariablesView, BotRoleplayView, BotRoleplayWorldBookView,
    BotRoleplayWorldEntryEditView, BotRoleplayWorldEntryView, BotRoleplayWorldSourceView,
    BotRuntimeEventView, BotRuntimeView, BotSecretStatusView, BotSessionDeleteResult,
    BotSessionOrigin, BotSessionReply, BotSessionSummary, BotSessionTurn, BotSessionView,
    BotSummary, BotToolPolicy, Command, ConversationSummary, DebugBreakpoint, DebugScope,
    DeployResult, DeviceSettings, DeviceStatus, Diagnostic, DiagnosticSeverity, DiffHunk, DirEntry,
    DirListing, EditFile, EvaluationCaseResult, EvaluationCaseView, EvaluationCasesView,
    EvaluationReport, Event, FeatureDefaultView, FeatureView, FileChangeKind, FileContent,
    FixtureEntry, FixtureRunReport, HostProcessView, HostSettingsPatch, HostSettingsView,
    InspectionAlertAction, InspectionAlertPhase, InspectionAutoRecoveryView, InspectionBotView,
    InspectionNotificationView, InspectionRecoveryView, InspectionSettingsPatch,
    InspectionSettingsView, InspectionSnapshot, JobView, KnowledgeHit, KnowledgeSearchResult,
    KnowledgeSourceView, LogLevel, MetricPoint, MetricsSummary, MetricsTimeline,
    PlatformCatalogEntry, PluginCatalogEntryView, PluginInvokeResult, PluginToolView, PluginView,
    ProjectFeatureView, ProjectOpenResult, ProjectSummary, ReleaseView, ReplayEntry,
    ReplayReplyChange, ReplayReport, Response, RiskLevel, RunLog, SavedFixture, SearchMatch,
    StackFrame, StepKind, StudioAgentStepView, StudioArtifactItem, StudioCheckItem,
    StudioDerivedArtifactView, StudioDerivedCheckView, StudioLimitItem, StudioManifestView,
    StudioPlanItem, StudioProjectBotView, StudioProjectView, StudioSurfaceView, TicketView,
    WaitView,
};

/// 渲染结果：文件本身 + 它 import 的依赖（供悬空 import 检查）。
struct Rendered {
    file: GeneratedFile,
    deps: Vec<(String, String)>,
}

/// 生成全部文件内容（纯函数，不碰磁盘）。
///
/// 顺序稳定：按文件名排序，所以同一个仓库跑两次结果逐字节相同。
pub fn generated_files() -> Result<Vec<GeneratedFile>, TsGenError> {
    // `large_int("number")`：`i64` 在线上是 JSON 数字；ts-rs 默认给 `bigint`，
    // 那样 UI 侧 `JSON.parse` 出来的 number 无法直接赋值，属于契约事故。
    let cfg = Config::new().with_large_int("number");

    let mut rendered: Vec<Rendered> = Vec::new();
    macro_rules! export {
        ($($ty:ty),* $(,)?) => {
            $( rendered.push(render::<$ty>(&cfg)?); )*
        };
    }

    // 契约根类型：Command/Event 及其载荷；Response/ApiError 给 dispatch 用。
    export!(
        Command,
        Event,
        // `agent.turn` 的载荷：UI 用这个枚举收口 busy 状态。
        AgentTurnState,
        // Agent 会话历史：列表 / 回放（`agent_sessions` / `agent_session_load`）。
        AgentSessionSummary,
        AgentSessionUsage,
        AgentSessionView,
        AgentToolList,
        AgentToolView,
        AgentSessionMessage,
        AgentSessionMessageRole,
        // 游标分页与保留清理：新增命令的入参/结果。
        AgentSessionCursor,
        AgentSessionPruneResult,
        Response,
        ApiError,
        AppInfo,
        FileContent,
        DirEntry,
        // `dir_list` 的 data：宿主级目录选择器（不经过 workspace，路径是绝对路径）。
        DirListing,
        RunLog,
        Diagnostic,
        DiagnosticSeverity,
        SearchMatch,
        EditFile,
        DiffHunk,
        DebugScope,
        // `debug_set_breakpoints` 的条目：行号 + 可选的 JS 条件表达式。
        DebugBreakpoint,
        StackFrame,
        StepKind,
        RiskLevel,
        LogLevel,
        FileChangeKind,
        // `bot_list` 的行：UI 拿它播种运行态，必须与 `bot.status` 事件同一套枚举。
        BotSummary,
        // 功能包在某个会话里的状态（`bot_features` / `bot_feature_set`）。
        FeatureView,
        // 功能包在当前 Bot 默认层里的状态（`bot_feature_defaults`）。
        FeatureDefaultView,
        // 项目功能包只读目录（`project_features`）：不依赖会话。
        ProjectFeatureView,
        // `bot_runtime` / `bot.runtime` 的载荷：单个 bot 的运行指标。
        BotRuntimeView,
        // 运行诊断事件：`BotRuntimeView.recentEvents` 的元素。
        BotRuntimeEventView,
        // `bot_profile` 的载荷：身份 + 项目 hbot.json 的人设/能力。
        BotProfileView,
        BotManifestSaveResult,
        // `bot_roleplay` 的只读载荷：角色卡、世界书、设置、变量、记忆与 system 预览。
        BotRoleplayView,
        BotRoleplayCardView,
        BotRoleplayCardEditView,
        BotRoleplayCardDraft,
        BotRoleplayWorldEntryView,
        BotRoleplayWorldBookView,
        BotRoleplayWorldSourceView,
        BotRoleplayWorldEntryEditView,
        BotRoleplaySettingsView,
        BotRoleplayVariablesView,
        BotMemoryRecordView,
        BotRoleplayPreviewView,
        BotRoleplaySection,
        BotRoleplaySaveResult,
        BotRoleplayTransferKind,
        BotRoleplayTransferResult,
        BotRoleplayBackupList,
        BotRoleplayBackupView,
        BotProfileConfig,
        BotModelConfig,
        BotKnowledgeRef,
        BotToolPolicy,
        BotConnectionInput,
        BotConnectionView,
        BotPersona,
        // `host_process` 的载荷：宿主进程 PID / CPU / 内存。
        HostProcessView,
        // `adapter_list` 的行：适配器自报的连接状态。
        AdapterView,
        // `inspection_snapshot` 的载荷：只读聚合，含每 bot 最近日志计数。
        InspectionSnapshot,
        InspectionBotView,
        InspectionAlertPhase,
        InspectionAlertAction,
        InspectionSettingsView,
        InspectionSettingsPatch,
        InspectionAutoRecoveryView,
        InspectionRecoveryView,
        InspectionNotificationView,
        // 工坊项目聚合读模型（`studio_project`）。
        StudioProjectView,
        StudioManifestView,
        StudioProjectBotView,
        StudioLimitItem,
        StudioPlanItem,
        StudioArtifactItem,
        StudioCheckItem,
        // 工作窗口自动汇总：Agent 工具步骤 / 制品 / 检查（只读，不写回 studio.json）。
        StudioAgentStepView,
        StudioDerivedArtifactView,
        StudioDerivedCheckView,
        // `studio_surface_set` 的返回。
        StudioSurfaceView,
        // 平台能力目录：native 与 catalog 必须一眼分开。
        PlatformCatalogEntry,
        // 知识检索与评测。
        KnowledgeSourceView,
        KnowledgeHit,
        KnowledgeSearchResult,
        EvaluationCaseResult,
        EvaluationReport,
        // 评测用例编辑器：完整用例与读/存结果。
        EvaluationCaseView,
        EvaluationCasesView,
        // Agent 运行账本（按会话短前缀聚合日志）。
        AgentRunLedgerEntry,
        AgentRunLedger,
        // 每 Bot 进程策略（一项目一 runtime 进程；`bot` 模式仅在单 Bot 项目成立）。
        BotProcessView,
        // Bot 详情试聊（UI 持有历史，后端不落会话库）。
        BotChatMessage,
        BotChatReply,
        BotChatContextView,
        BotChatContextMessageView,
        BotChatContextVariableView,
        // 正式 Bot 会话：列表摘要、完整轮次、发送/重生成结果、删除结果。
        BotSessionSummary,
        BotSessionView,
        BotSessionTurn,
        BotSessionOrigin,
        BotSessionReply,
        BotSessionDeleteResult,
        // 每 Bot 密钥只写入口与状态（只回 present/storage，不回显 key）。
        BotSecretStatusView,
        // 每 Bot 模型连通性探针结果。
        BotModelTestView,
        PluginToolView,
        PluginView,
        PluginCatalogEntryView,
        PluginInvokeResult,
        // 本地发布版本（`release_publish` / `release_list` / `release_rollback`）。
        ReleaseView,
        // 远端部署结果（`release_deploy`）：2xx 只代表“目标端收了”，不代表健康。
        DeployResult,
        // `project_create` 的结果：新项目的根 / 名字 / 入口文件。
        ProjectSummary,
        // `project_open` 的结果：只有规范化后的项目根（打开不要求已有 hbot.json）。
        ProjectOpenResult,
        // `bot_conversations` 的行：`bot_inject` 要的 conversationId 由这里给。
        ConversationSummary,
        // `bot_history` 的行：真实入站 + 出站账本，时间升序；出站只代表已入队。
        BotHistoryMessage,
        // `device_status` / `device_grant` 的快照，也是 `device.status` 的载荷。
        //
        // 字段全是开放字符串（`state` / `sub` / `allowedApps` 不是枚举）：设备能力是
        // 产品面最容易继续长的一处，加一种子能力不该逼着 UI 重新生成一遍枚举。
        // 代价是前端要自己把未知值当"不认识的能力"忽略，不能 throw。
        DeviceStatus,
        // `bot_jobs` / `bot_waits` 的行：作业与等待面板的快照。
        //
        // `state` / `scope` 同样是开放字符串：作业状态集合还会长，UI 遇到不认识的值
        // 按原样显示即可，不能 throw（与 DeviceStatus 同一口径）。
        JobView,
        WaitView,
        // `bot_tickets` 的行：客服工单面板的只读快照；工单来自 KV，不是核心表。
        TicketView,
        // `bot_kv_list` 的原始 KV 快照：项目自己的读模型（RPG 玩家数据等）用。
        BotKvEntryView,
        BotKvSnapshotView,
        // `bot_player_clear_sessions` 的返回：只清对局，不动玩家档案。
        BotPlayerClearResult,
    );
    // 宿主级设备设置（`device_settings_get` / `device_settings_set` 的载荷）。
    export!(DeviceSettings);
    // 宿主模型/沙箱设置（`settings_get` / `settings_set` 的载荷）。
    // `HostSettingsView` 是安全投影（密钥只给存在性与来源），`HostSettingsPatch` 是写入口。
    export!(HostSettingsView, HostSettingsPatch, ApiKeyStorage);
    // 本地最小指标集（`metrics_summary` 的载荷）。
    export!(MetricsSummary);
    // 启动台消息曲线（`metrics_timeline` 的载荷）。
    export!(MetricsTimeline, MetricPoint);
    // 回放报告（`replay_run` 的载荷）：UI 按 entries 渲染逐条对照。
    export!(ReplayReport, ReplayEntry, ReplayReplyChange);
    // 夹具（replay_save_fixture / fixture_run 的载荷）：导出与重跑，不查库。
    export!(SavedFixture, FixtureRunReport, FixtureEntry);
    // 领域类型：事件载荷里出现的枚举 / 结构。
    export!(
        BotStatus,
        ConversationKind,
        OutboundState,
        SandboxMode,
        ApprovalDecision,
        ToolCall,
        ToolCallStatus,
        Timestamp,
    );
    // ID 新类型：UI 侧就是 string。
    export!(
        ProjectId,
        BotId,
        ConversationId,
        SessionId,
        BotSessionId,
        MessageId,
        InboundId,
        OutboundId,
        ApprovalId,
        EditId,
        SearchId,
        JobId,
        WaitId,
    );

    rendered.sort_by(|a, b| a.file.path.cmp(&b.file.path));

    // 悬空 import 检查：依赖必须也是根类型，否则 UI 侧 import 会指向不存在的文件。
    let known: BTreeSet<&str> = rendered.iter().map(|r| r.file.path.as_str()).collect();
    for item in &rendered {
        for (type_name, file) in &item.deps {
            if !known.contains(file.as_str()) {
                return Err(TsGenError::Missing {
                    type_name: type_name.clone(),
                    file: file.clone(),
                    referenced_by: item.file.path.clone(),
                });
            }
        }
    }

    let mut files: Vec<GeneratedFile> = rendered.into_iter().map(|r| r.file).collect();
    let index = index_file(&files);
    files.push(index);
    Ok(files)
}

/// 渲染一个类型。
fn render<T: TS + 'static>(cfg: &Config) -> Result<Rendered, TsGenError> {
    let rel = <T as TS>::output_path().ok_or_else(|| TsGenError::NotExportable {
        name: <T as TS>::name(cfg),
    })?;
    let path = rel.to_string_lossy().replace('\\', "/");

    let mut imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut deps = Vec::new();
    for dep in <T as TS>::dependencies(cfg) {
        if dep.type_id == TypeId::of::<T>() {
            continue;
        }
        let dep_file = dep.output_path.to_string_lossy().replace('\\', "/");
        imports
            .entry(import_spec(&path, &dep_file))
            .or_default()
            .insert(dep.ts_name.clone());
        deps.push((dep.ts_name, dep_file));
    }

    let mut out = String::with_capacity(512);
    out.push_str(HEADER);
    out.push('\n');
    if let Some(docs) = <T as TS>::docs() {
        out.push('\n');
        out.push_str(docs.trim_end());
        out.push('\n');
    }
    if !imports.is_empty() {
        out.push('\n');
        for (spec, names) in &imports {
            out.push_str("import type { ");
            out.push_str(&names.iter().cloned().collect::<Vec<_>>().join(", "));
            out.push_str(" } from \"");
            out.push_str(spec);
            out.push_str("\";\n");
        }
    }
    out.push('\n');
    out.push_str("export ");
    out.push_str(&<T as TS>::decl(cfg));
    out.push('\n');

    Ok(Rendered {
        file: GeneratedFile { path, content: out },
        deps,
    })
}

/// 索引文件：只转发，保持 UI 侧可以 `from "../generated"` 一次拿到全部类型。
fn index_file(files: &[GeneratedFile]) -> GeneratedFile {
    let mut content = String::from(HEADER);
    content.push('\n');
    content.push('\n');
    for file in files {
        let stem = file.path.strip_suffix(".ts").unwrap_or(&file.path);
        content.push_str("export type { ");
        content.push_str(stem);
        content.push_str(" } from \"./");
        content.push_str(stem);
        content.push_str("\";\n");
    }
    GeneratedFile {
        path: INDEX_FILE.to_owned(),
        content,
    }
}

/// 从 `from`（含目录）指向 `to` 的 TS import 说明符。
fn import_spec(from: &str, to: &str) -> String {
    let from_dir = match from.rsplit_once('/') {
        Some((dir, _)) => dir,
        None => "",
    };
    let to_no_ext = to.strip_suffix(".ts").unwrap_or(to);
    match to_no_ext.strip_prefix(&format!("{from_dir}/")) {
        Some(rest) if !from_dir.is_empty() => format!("./{rest}"),
        _ => format!("./{to_no_ext}"),
    }
}
