//! [`Dispatcher`]：UI 命令的唯一入口。
//!
//! 桌面模式由 Tauri 命令调用，后台模式由 `ws.rs` 的 JSON-RPC `dispatch` 方法调用；
//! 两条路径进的是同一个函数，不存在"桌面能做的事后台做不了"。
//!
//! # M0 覆盖范围
//!
//! 只实现 [`Command::AppInfo`]（UI 启动第一条命令，必须真数据）；其余命令统一返回
//! `-32006` + `尚未实现：<command>`。**不返回假数据**：宁可报错，也不让 UI 以为功能
//! 已上线（`AGENTS.md` §0.8 不静默吞错）。
//!
//! 依赖的服务以 `Option<Arc<dyn …>>` 持有：M0 装配方还没有把 store / agent / workspace
//! 接进来，`None` 表示"这个能力还没装配"，实现某个命令时再取用。

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use hbot_core::{Clock, EventSink, HbotError, IdGenerator};

use crate::dto::{ApiError, AppInfo, Command, Event, Response};

/// 未实现命令的错误码。
///
/// 与 [`HbotError::Internal`] 的码相同（`-32006`，唯一真源
/// `docs/02-architecture.md` §9.4）。这里不经过 `From<HbotError>` 是因为 `message`
/// 要精确等于 `尚未实现：<command>`，而 `HbotError::Display` 会加 `internal: ` 前缀；
/// `unimplemented_code_matches_hbot_error` 测试盯着这两个值不许分叉。
const UNIMPLEMENTED_CODE: i32 = -32006;

/// 命令分发器。
///
/// 持有装配方注入的服务（均可缺省）。字段私有，靠 `with_*` 构造、`*()` 读取，
/// 避免实现方绕过入口直接调用服务。
#[derive(Default)]
pub struct Dispatcher {
    clock: Option<Arc<dyn Clock>>,
    ids: Option<Arc<dyn IdGenerator>>,
    events: Option<Arc<dyn EventSink<Event>>>,
    state: Option<Arc<crate::app::AppState>>,
}

impl Dispatcher {
    /// 空装配：只有 `AppInfo` 可用。M0 的默认状态。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注入事件出口（`EventSink<Event>`；`hbot-core` 不依赖 `hbot-rpc`，所以这里具体化）。
    pub fn with_events(mut self, events: Arc<dyn EventSink<Event>>) -> Self {
        self.events = Some(events);
        self
    }

    /// 接上真实应用状态：此后命令走真实实现（store / workspace / bot / agent）。
    ///
    /// 没有调用这个构造的命令分发器是 M0 的空壳：除 `AppInfo` 外全部 `-32006`。
    /// 两条路径共用同一个 `dispatch`，所以"桌面能做的事后台做不了"不会发生
    /// （`docs/02-architecture.md` §2）。
    pub fn with_state(mut self, state: Arc<crate::app::AppState>) -> Self {
        self.clock = Some(Arc::clone(state.clock()));
        self.ids = Some(Arc::clone(state.ids()));
        self.events = Some(state.events().clone());
        self.state = Some(state);
        self
    }

    /// 已装配的应用状态；`None` 表示空壳。
    pub fn state(&self) -> Option<&Arc<crate::app::AppState>> {
        self.state.as_ref()
    }

    /// 已注入的时钟。
    pub fn clock(&self) -> Option<&Arc<dyn Clock>> {
        self.clock.as_ref()
    }

    /// 已注入的 ID 生成器。
    pub fn ids(&self) -> Option<&Arc<dyn IdGenerator>> {
        self.ids.as_ref()
    }

    /// 已注入的事件出口。
    pub fn events(&self) -> Option<&Arc<dyn EventSink<Event>>> {
        self.events.as_ref()
    }

    /// 执行一条命令。
    ///
    /// 永不 panic、永不以 `Result` 报错：失败也走 [`Response::Error`]，保证 wire 上
    /// 只有一种返回形状（`AGENTS.md` §4.3 加字段要兼容旧 UI，形状不能漂）。
    pub async fn dispatch(&self, command: Command) -> Response {
        let Some(state) = &self.state else {
            // 空壳模式：除 `AppInfo` 外一律"尚未实现"（M0 行为，测试钉住它）。
            return match command {
                Command::AppInfo => app_info(),
                other => unimplemented(&other),
            };
        };

        match &command {
            Command::AppInfo => crate::app::handlers::system::app_info(state),
            Command::ProjectOpen { path } => {
                let response =
                    crate::app::handlers::system::project_open(state, path.clone()).await;
                if matches!(response, Response::Ok { .. }) {
                    state.inspection_loop().start(state);
                    // 自动启动在后台跑：项目打开先回，单个 Bot 起不来只写日志。
                    let state_for_autostart = std::sync::Arc::clone(state);
                    tokio::spawn(async move {
                        crate::app::handlers::bots::autostart_project(&state_for_autostart).await;
                    });
                }
                response
            }
            Command::ProjectCreate {
                path,
                name,
                template,
                preset,
            } => {
                let response = crate::app::handlers::system::project_create(
                    state,
                    path.clone(),
                    name.clone(),
                    template.clone(),
                    preset.clone(),
                )
                .await;
                if matches!(response, Response::Ok { .. }) {
                    state.inspection_loop().start(state);
                }
                response
            }
            Command::ProjectConnectRemote { .. } => Response::error(ApiError {
                code: -32002,
                message: "project_connect_remote 只能由桌面宿主执行：它不经过项目 runtime 的 WS"
                    .to_owned(),
                data: None,
            }),
            Command::HostProcess => crate::app::handlers::system::host_process(),
            Command::DirList { .. } => crate::app::handlers::dirs::handle(state, command).await,
            Command::FileRead { .. }
            | Command::FileWrite { .. }
            | Command::FileList { .. }
            | Command::FileCreate { .. }
            | Command::FileRename { .. }
            | Command::FileDelete { .. }
            | Command::SearchStart { .. }
            | Command::SearchCancel { .. }
            | Command::Diagnostics { .. } => {
                crate::app::handlers::files::handle(state, command).await
            }
            Command::BotStart { .. }
            | Command::BotStop { .. }
            | Command::BotInject { .. }
            | Command::BotList
            | Command::BotRuntime { .. }
            | Command::BotProfile { .. }
            | Command::BotRoleplay { .. }
            | Command::BotRoleplaySave { .. }
            | Command::BotRoleplayBackups { .. }
            | Command::BotRoleplayRestore { .. }
            | Command::BotRoleplayCardCreate { .. }
            | Command::BotRoleplayImport { .. }
            | Command::BotRoleplayExport { .. }
            | Command::BotManifestSet { .. }
            | Command::BotCreate { .. }
            | Command::BotUpdate { .. }
            | Command::BotDelete { .. }
            | Command::BotAutostartSet { .. }
            | Command::BotProfileSet { .. }
            | Command::BotSecretSet { .. }
            | Command::BotSecretStatus { .. }
            | Command::BotModelTest { .. }
            | Command::BotPersonaSet { .. }
            | Command::BotChat { .. }
            | Command::BotSessionList { .. }
            | Command::BotSessionCreate { .. }
            | Command::BotSessionGet { .. }
            | Command::BotSessionChat { .. }
            | Command::BotSessionRegenerate { .. }
            | Command::BotSessionRename { .. }
            | Command::BotSessionDelete { .. }
            | Command::BotProcessModel
            | Command::BotProcessModeSet { .. }
            | Command::AdapterList
            | Command::BotConversations { .. }
            | Command::ProjectFeatures
            | Command::BotFeatures { .. }
            | Command::BotFeatureSet { .. }
            | Command::BotFeatureReset { .. }
            | Command::BotFeatureDefaults { .. }
            | Command::BotFeatureDefaultSet { .. }
            | Command::BotFeatureDefaultReset { .. }
            | Command::BotHistory { .. }
            | Command::BotJobs { .. }
            | Command::BotJobRetry { .. }
            | Command::BotJobCancel { .. }
            | Command::BotWaits { .. }
            | Command::BotTickets { .. }
            | Command::BotTicketSetStatus { .. }
            | Command::BotPlayerClearSessions { .. }
            | Command::BotKvList { .. }
            | Command::LogsTail { .. } => crate::app::handlers::bots::handle(state, command).await,
            Command::InspectionSnapshot
            | Command::InspectionAlertSet { .. }
            | Command::InspectionSettingsGet
            | Command::InspectionSettingsSet { .. } => {
                crate::app::handlers::inspection::handle(state, command).await
            }
            Command::StudioProject => crate::app::services::releases::project(state).await,
            Command::StudioSurfaceSet { surface, base_hash } => {
                crate::app::services::releases::set_surface(
                    state,
                    surface.to_owned(),
                    base_hash.clone(),
                )
                .await
            }
            Command::StudioProjectSet {
                brief,
                success,
                version,
                channels,
                limits,
                policy,
                plan,
                artifacts,
                checks,
                base_hash,
            } => {
                crate::app::services::releases::set_project(
                    state,
                    crate::app::studio_state::ProjectPatch {
                        brief: brief.clone(),
                        success: success.clone(),
                        version: version.clone(),
                        channels: channels.clone(),
                        limits: limits.clone(),
                        policy: policy.clone(),
                        plan: plan.clone(),
                        artifacts: artifacts.clone(),
                        checks: checks.clone(),
                    },
                    base_hash.clone(),
                )
                .await
            }
            Command::PlatformCatalog
            | Command::KnowledgeSearch { .. }
            | Command::EvaluationCasesRead
            | Command::EvaluationCasesSave { .. }
            | Command::EvaluationRun { .. }
            | Command::AgentRunLedger { .. }
            | Command::AgentToolList => crate::app::handlers::catalog::handle(state, command).await,
            Command::PluginList
            | Command::PluginCatalog
            | Command::PluginInstall { .. }
            | Command::PluginUninstall { .. }
            | Command::PluginSetEnabled { .. }
            | Command::PluginInvokeTool { .. } => {
                crate::app::handlers::plugins::handle(state, command).await
            }
            Command::ReleasePublish => crate::app::services::releases::publish(state).await,
            Command::ReleaseList => crate::app::services::releases::list(state),
            Command::ReleaseRollback { version } => {
                crate::app::services::releases::rollback(state, version).await
            }
            Command::ReleaseDeploy { version, target } => {
                crate::app::services::deploy::deploy(state, version, target).await
            }
            Command::SettingsGet | Command::SettingsSet { .. } => {
                crate::app::handlers::settings::handle(state, command).await
            }
            Command::MetricsSummary | Command::MetricsTimeline { .. } => {
                crate::app::handlers::metrics::handle(state, command).await
            }
            Command::AgentSend { .. }
            | Command::AgentCancel { .. }
            | Command::AgentSessions
            | Command::AgentSessionsPage { .. }
            | Command::AgentSessionsPrune { .. }
            | Command::AgentSessionLoad { .. }
            | Command::AgentSessionDelete { .. }
            | Command::AgentApprove { .. }
            | Command::EditApply { .. }
            | Command::EditReject { .. } => {
                crate::app::handlers::agent::handle(state, command).await
            }
            Command::DebugSetBreakpoints { .. }
            | Command::DebugResume { .. }
            | Command::DebugStep { .. } => {
                crate::app::handlers::debug::handle(state, command).await
            }
            Command::DeviceStatus { .. }
            | Command::DeviceGrant { .. }
            | Command::DeviceRevoke { .. }
            | Command::DeviceRequest { .. }
            | Command::DeviceSettingsGet
            | Command::DeviceSettingsSet { .. } => {
                crate::app::handlers::device::handle(state, command).await
            }

            // 回放：只读历史 + 用当前代码重跑，不写库不联网。
            Command::ReplayRun { .. }
            | Command::ReplaySaveFixture { .. }
            | Command::FixtureRun { .. } => {
                crate::app::handlers::replay::handle(state, command).await
            }
        }
    }
}

impl fmt::Debug for Dispatcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dispatcher")
            .field("clock", &self.clock.is_some())
            .field("ids", &self.ids.is_some())
            .field("events", &self.events.is_some())
            .finish()
    }
}

/// [`Command::AppInfo`]：真实构建事实，不查库、不联网。
fn app_info() -> Response {
    let info = AppInfo {
        name: "hbot".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        build: option_env!("HBOT_BUILD_ID")
            .unwrap_or(env!("CARGO_PKG_VERSION"))
            .to_owned(),
        license: "Apache-2.0".to_owned(),
        platform: std::env::consts::OS.to_owned(),
        data_dir: default_data_dir().to_string_lossy().into_owned(),
    };

    match serde_json::to_value(info) {
        Ok(value) => Response::with_data(value),
        // 这个结构没有非 UTF-8 / 非有限浮点，理论上不会失败；仍然显式报错而不是
        // `unwrap`（库代码禁用，`AGENTS.md` §5）。
        Err(error) => Response::error(ApiError::from(HbotError::internal(format!(
            "序列化 AppInfo 失败：{error}"
        )))),
    }
}

/// 未实现命令：`-32006` + `尚未实现：<command>`。
fn unimplemented(command: &Command) -> Response {
    Response::error(ApiError {
        code: UNIMPLEMENTED_CODE,
        message: format!("尚未实现：{}", command.kind()),
        data: None,
    })
}

/// 数据目录：算法只有一份，在 [`hbot_core::paths`]。
///
/// 这里**不再自己算**。曾经这段逻辑在 `hbot-rpc`、`hbot-cli::serve` 各抄一份，
/// 而桌面壳走 Tauri 的 `app_data_dir()`（`%APPDATA%\com.hbot.app`）—— 同一个产品
/// 的桌面端和后台端因此各开一个库，且改 identifier 就等于静默搬家。
fn default_data_dir() -> PathBuf {
    hbot_core::data_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::str::FromStr;

    const BOT: &str = "22222222-2222-4222-8222-222222222222";
    const CONVERSATION: &str = "33333333-3333-4333-8333-333333333333";
    const SESSION: &str = "44444444-4444-4444-8444-444444444444";
    const APPROVAL: &str = "88888888-8888-4888-8888-888888888888";
    const EDIT: &str = "99999999-9999-4999-8999-999999999999";
    const SEARCH: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    const JOB: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

    fn parse<T: FromStr>(raw: &str) -> T
    where
        T::Err: std::fmt::Debug,
    {
        T::from_str(raw).expect("测试 UUID 必须合法")
    }

    /// 71 条命令各一条样例；与 `Command` 的变体一一对应。
    fn sample_commands() -> Vec<Command> {
        vec![
            Command::AppInfo,
            Command::ProjectOpen {
                path: "C:\\work\\demo".to_owned(),
            },
            Command::ProjectCreate {
                path: "C:\\work\\created".to_owned(),
                name: "created".to_owned(),
                template: None,
                preset: None,
            },
            Command::AgentSend {
                session_id: Some(parse(SESSION)),
                text: "hello".to_owned(),
            },
            Command::AgentCancel {
                session_id: parse(SESSION),
            },
            Command::AgentSessions,
            Command::AgentSessionsPage {
                cursor: None,
                limit: None,
            },
            Command::AgentSessionsPrune {
                max_count: Some(200),
                max_age_days: None,
                dry_run: Some(true),
            },
            Command::AgentSessionLoad {
                session_id: parse(SESSION),
            },
            Command::AgentSessionDelete {
                session_id: parse(SESSION),
            },
            Command::AgentApprove {
                approval_id: parse(APPROVAL),
                decision: hbot_core::ApprovalDecision::Approve,
                always: false,
            },
            Command::FileRead {
                path: "src/main.rs".to_owned(),
            },
            Command::FileWrite {
                path: "src/main.rs".to_owned(),
                content: "fn main() {}\n".to_owned(),
                base_hash: Some("sha256:00".to_owned()),
            },
            Command::DirList { path: None },
            Command::FileList {
                path: "src".to_owned(),
            },
            Command::FileCreate {
                path: "src/lib.rs".to_owned(),
                content: String::new(),
            },
            Command::FileRename {
                from: "a.rs".to_owned(),
                to: "b.rs".to_owned(),
            },
            Command::FileDelete {
                path: "a.rs".to_owned(),
                to_trash: true,
            },
            Command::EditApply {
                edit_id: parse(EDIT),
                accept_hunks: vec![0, 2],
            },
            Command::EditReject {
                edit_id: parse(EDIT),
            },
            Command::SearchStart {
                query: "fn main".to_owned(),
                regex: false,
                globs: vec!["**/*.rs".to_owned()],
            },
            Command::SearchCancel {
                search_id: parse(SEARCH),
            },
            Command::Diagnostics {
                path: Some("src/main.rs".to_owned()),
            },
            Command::BotStart { bot_id: parse(BOT) },
            Command::BotStop { bot_id: parse(BOT) },
            Command::BotInject {
                bot_id: parse(BOT),
                conversation_id: parse(CONVERSATION),
                text: "ping".to_owned(),
            },
            Command::BotList,
            Command::BotCreate {
                name: "新建 Bot".to_owned(),
                platform: Some("local".to_owned()),
                profile: None,
                connection: None,
                base_hash: None,
            },
            Command::BotUpdate {
                bot_id: parse(BOT),
                name: Some("改名".to_owned()),
                platform: None,
                profile: None,
                connection: None,
                base_hash: None,
            },
            Command::BotDelete {
                bot_id: parse(BOT),
                base_hash: None,
            },
            Command::BotAutostartSet {
                bot_id: parse(BOT),
                autostart: true,
                base_hash: None,
            },
            Command::BotProfileSet {
                bot_id: parse(BOT),
                profile: crate::dto::BotProfileConfig::default(),
                base_hash: None,
            },
            Command::BotSecretSet {
                bot_id: parse(BOT),
                api_key: "sk-test".to_owned(),
            },
            Command::BotSecretStatus { bot_id: parse(BOT) },
            Command::BotModelTest { bot_id: parse(BOT) },
            Command::BotConversations { bot_id: parse(BOT) },
            Command::BotHistory {
                bot_id: parse(BOT),
                conversation_id: parse(CONVERSATION),
                limit: 50,
            },
            Command::BotJobs {
                bot_id: parse(BOT),
                limit: 50,
            },
            Command::BotJobRetry {
                bot_id: parse(BOT),
                job_id: parse(JOB),
            },
            Command::BotJobCancel {
                bot_id: parse(BOT),
                job_id: parse(JOB),
            },
            Command::BotWaits {
                bot_id: parse(BOT),
                limit: 50,
            },
            Command::BotTicketSetStatus {
                bot_id: parse(BOT),
                ticket_id: "TDEMO001".to_owned(),
                status: "closed".to_owned(),
                expected_status: "open".to_owned(),
            },
            Command::BotPlayerClearSessions {
                bot_id: parse(BOT),
                sender_id: "u-demo".to_owned(),
                keys: vec!["rpg:session:local:default:u-demo".to_owned()],
            },
            Command::DeviceStatus { bot_id: parse(BOT) },
            Command::DeviceGrant {
                bot_id: parse(BOT),
                sub: vec!["screen".to_owned(), "ocr".to_owned()],
                allowed_apps: vec!["msedge.exe".to_owned()],
                minutes: Some(10),
            },
            Command::DeviceRevoke { bot_id: parse(BOT) },
            Command::DeviceRequest {
                bot_id: parse(BOT),
                sub: vec!["input".to_owned()],
                reason: "需要点一下同意按钮".to_owned(),
            },
            Command::DeviceSettingsGet,
            Command::MetricsSummary,
            Command::MetricsTimeline { hours: 24 },
            Command::DeviceSettingsSet {
                settings: crate::dto::DeviceSettings {
                    enabled: true,
                    capabilities: vec!["screen".to_owned()],
                    allowed_apps: vec!["notepad.exe".to_owned()],
                    default_minutes: 5,
                    max_minutes: 30,
                    max_actions_per_session: 100,
                },
            },
            Command::ReplayRun {
                bot_id: parse(BOT),
                from: Some(1_700_000_000_000),
                limit: Some(50),
            },
            Command::DebugSetBreakpoints {
                bot_id: parse(BOT),
                file: "src/main.rs".to_owned(),
                breakpoints: vec![
                    // 两个变体都要进样本：无条件 + 有条件，否则生成的 TS 夹具里
                    // `condition` 只出现 `null` 一种取值，前端就测不到真条件。
                    crate::dto::DebugBreakpoint {
                        line: 3,
                        condition: None,
                        log: None,
                    },
                    crate::dto::DebugBreakpoint {
                        line: 7,
                        condition: Some("count > 3".to_owned()),
                        log: None,
                    },
                ],
            },
            Command::DebugResume { bot_id: parse(BOT) },
            Command::DebugStep {
                bot_id: parse(BOT),
                kind: crate::dto::StepKind::Over,
            },
            Command::LogsTail {
                bot_id: Some(parse(BOT)),
                limit: 50,
            },
            Command::ReplaySaveFixture {
                bot_id: parse(BOT),
                from: None,
                limit: Some(10),
                path: ".hbot/fixtures/a.json".to_owned(),
            },
            Command::FixtureRun {
                bot_id: parse(BOT),
                path: ".hbot/fixtures/a.json".to_owned(),
            },
            Command::StudioSurfaceSet {
                surface: "workbench".to_owned(),
                base_hash: None,
            },
            Command::StudioProjectSet {
                brief: None,
                success: None,
                version: None,
                channels: None,
                limits: None,
                policy: None,
                plan: None,
                artifacts: None,
                checks: None,
                base_hash: None,
            },
            Command::PlatformCatalog,
            Command::KnowledgeSearch {
                bot_id: parse(BOT),
                query: "退款".to_owned(),
                limit: 5,
            },
            Command::EvaluationCasesRead,
            Command::EvaluationCasesSave {
                cases: Vec::new(),
                base_hash: None,
            },
            Command::EvaluationRun {
                bot_id: parse(BOT),
                path: None,
            },
            Command::AgentRunLedger { limit: 10 },
            Command::AgentToolList,
            Command::InspectionSnapshot,
            Command::InspectionAlertSet {
                bot_id: parse(BOT),
                action: crate::dto::InspectionAlertAction::Ack,
                silence_minutes: None,
            },
            Command::InspectionSettingsGet,
            Command::InspectionSettingsSet {
                patch: crate::dto::InspectionSettingsPatch::default(),
                base_hash: None,
            },
        ]
    }

    #[test]
    fn kind_matches_the_wire_type() {
        let commands = sample_commands();
        assert_eq!(
            commands.len(),
            71,
            "命令数与 Command 变体数不一致：新增/删除命令时同步这张表"
        );
        for command in commands {
            let value = serde_json::to_value(&command).expect("命令必须可序列化");
            let wire = value["type"].as_str().expect("必须有 type 字段");
            assert_eq!(wire, command.kind(), "kind() 与 serde tag 分叉");
        }
    }

    #[tokio::test]
    async fn app_info_returns_real_build_facts() {
        let response = Dispatcher::new().dispatch(Command::AppInfo).await;
        let Response::Ok { data } = response.clone() else {
            panic!("AppInfo 必须成功，实际 {response:?}");
        };
        let info: AppInfo =
            serde_json::from_value(data.expect("AppInfo 必须带 data")).expect("data 应是 AppInfo");

        assert_eq!(info.name, "hbot");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.platform, std::env::consts::OS);
        assert!(
            info.data_dir.ends_with("hbot"),
            "dataDir 应该以 hbot 结尾，实际 {}",
            info.data_dir
        );
    }

    #[tokio::test]
    async fn every_other_command_reports_unimplemented() {
        let dispatcher = Dispatcher::new();
        for command in sample_commands() {
            if matches!(command, Command::AppInfo) {
                continue;
            }
            let expected = format!("尚未实现：{}", command.kind());
            match dispatcher.dispatch(command).await {
                Response::Error { error } => {
                    assert_eq!(error.code, UNIMPLEMENTED_CODE);
                    assert_eq!(error.message, expected);
                    assert!(error.data.is_none(), "未实现错误不该带 data");
                }
                other => panic!("未实现命令必须报错，实际 {other:?}"),
            }
        }
    }

    #[test]
    fn unimplemented_code_matches_hbot_error() {
        assert_eq!(
            UNIMPLEMENTED_CODE,
            HbotError::internal("x").code(),
            "-32006 必须在 hbot-core 与 dispatch 之间保持一致"
        );
    }

    #[test]
    fn response_wire_shape_is_tagged() {
        let ok = serde_json::to_value(Response::with_data(json!({ "a": 1 }))).expect("ok");
        assert_eq!(ok, json!({ "type": "ok", "data": { "a": 1 } }));

        let empty = serde_json::to_value(Response::ok()).expect("ok");
        assert_eq!(empty, json!({ "type": "ok", "data": null }));

        let error = serde_json::to_value(Response::error(ApiError {
            code: UNIMPLEMENTED_CODE,
            message: "x".to_owned(),
            data: None,
        }))
        .expect("error");
        assert_eq!(
            error,
            json!({ "type": "error", "error": { "code": -32006, "message": "x", "data": null } })
        );
    }

    #[test]
    fn dispatcher_reports_injected_services() {
        let bare = Dispatcher::new();
        assert!(bare.clock().is_none() && bare.ids().is_none() && bare.events().is_none());
        assert_eq!(
            format!("{bare:?}"),
            "Dispatcher { clock: false, ids: false, events: false }"
        );
    }
}
