use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, AtomicUsize};
use std::time::Duration;

use hbot_core::{
    BotId, ClipboardOp, ClipboardValue, Clock, DeviceBackend, DeviceCapability,
    DeviceCapabilityReport, DeviceError, DeviceTarget, IdGenerator, InputAction, OcrRequest,
    OcrText, ProjectId, Screenshot, ScreenshotRequest, SystemClock, Timestamp, WindowInfo,
};
use hbot_store::{Bot, Project};

use super::policy::{host_ceiling_allows, names, normalize_apps};
use super::*;
use crate::app::device::agent_backend::SessionScopedBackend;
use crate::app::events::EventBus;
use crate::app::ids::{ManualClock, UuidIds};
use crate::dto::Event;

/// 每个测试自己的临时目录（与 `crates/hbot-rpc/tests` 的做法一致，不引 dev-dependency）。
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hbot-device-registry-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// 一组测具：临时目录（含已 seed 的 bot 与清单）+ 登记表 + 手动时钟。
struct Fixture {
    dir: TempDir,
    registry: Arc<DeviceRegistry>,
    clock: Arc<ManualClock>,
    events: Arc<EventBus>,
    /// 与登记表里同一个 `Arc<Store>`：审计断言要直接读表（登记表不暴露 store）。
    store: Arc<Store>,
    bot_id: BotId,
}

impl Fixture {
    /// `enabled` 与子能力由调用方指定（每个测试要的闸门状态不同）。
    fn new(label: &str, enabled: bool, capabilities: &[DeviceCapability]) -> Self {
        let dir = TempDir::new(label);
        let data_dir = dir.path.join("data");
        std::fs::create_dir_all(&data_dir).expect("建 data_dir");
        let store = Arc::new(Store::open(data_dir.join("hbot.db")).expect("开库"));
        let clock = Arc::new(ManualClock::new(Timestamp::from_unix_millis(1_000_000)));
        let events = Arc::new(EventBus::new());
        let registry = Arc::new(DeviceRegistry::new(
            data_dir.clone(),
            Arc::clone(&store),
            Arc::clone(&clock) as Arc<dyn Clock>,
            Arc::clone(&events),
        ));

        let settings = DeviceSettings {
            enabled,
            capabilities: capabilities.iter().copied().collect(),
            ..DeviceSettings::default()
        };
        registry.replace_settings(settings.clone());
        DeviceSettings::save(&data_dir, &settings).expect("写设置");

        let project_dir = dir.path.join("project");
        std::fs::create_dir_all(project_dir.join("src")).expect("建项目目录");
        // 清单校验要求 entry 指向的文件真的存在（`src/main.ts` 是默认入口）。
        std::fs::write(project_dir.join("src").join("main.ts"), "export {};\n")
            .expect("写入口文件");
        std::fs::write(
                project_dir.join("hbot.json"),
                r#"{"name":"device-test","platform":{"kind":"local"},"permissions":{"http":[],"device":{"sub":["screen","ocr","input","window","clipboard"],"apps":["game.exe","notepad.exe","anything.exe","other.exe"]}}}"#,
            )
            .expect("写清单");
        registry.note_project_root(Some(project_dir.clone()));

        let project_id = ProjectId::from_uuid(uuid::Uuid::from_u128(0x1234));
        store
            .insert_project(&Project {
                id: project_id,
                name: "device".to_owned(),
                path: project_dir.display().to_string(),
                created_at: 0,
            })
            .expect("insert_project");
        let bot_id = BotId::from_uuid(uuid::Uuid::from_u128(0x5678));
        store
            .insert_bot(&Bot {
                id: bot_id,
                project_id,
                name: "device-bot".to_owned(),
                platform: "local".to_owned(),
                config_json: "{}".to_owned(),
                enabled: true,
                created_at: 0,
            })
            .expect("insert_bot");

        Self {
            dir,
            registry,
            clock,
            events,
            store,
            bot_id,
        }
    }
}

fn caps(capabilities: &[DeviceCapability]) -> BTreeSet<DeviceCapability> {
    capabilities.iter().copied().collect()
}

fn invalid_message(error: &hbot_core::HbotError) -> &str {
    match error {
        hbot_core::HbotError::Invalid { message } => message,
        other => panic!("期望 -32002 Invalid，实际：{other:?}"),
    }
}

#[test]
fn status_without_a_session_is_none_and_uses_the_configured_apps() {
    let fixture = Fixture::new("status-none", true, &[DeviceCapability::Screen]);
    let status = fixture.registry.status(&fixture.bot_id);
    assert_eq!(status.state, "none");
    assert!(status.sub.is_empty());
    assert_eq!(status.allowed_apps, Vec::<String>::new());
    assert!(status.session_id.is_none());
    assert!(status.remaining_ms.is_none());
}

#[test]
fn grant_then_status_is_active_with_the_intersection() {
    let fixture = Fixture::new(
        "grant",
        true,
        &[DeviceCapability::Screen, DeviceCapability::Input],
    );
    let session_id = UuidIds.session_id().to_string();
    let status = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[
                DeviceCapability::Screen,
                DeviceCapability::Input,
                // ocr 没在清单里也没在设置里：必须被求交集丢掉。
                DeviceCapability::Ocr,
            ]),
            vec!["Game.exe".to_owned()],
            Some(2),
            session_id.clone(),
        )
        .expect("grant");
    assert_eq!(status.state, "active");
    assert_eq!(status.session_id.as_deref(), Some(session_id.as_str()));
    assert_eq!(status.sub, vec!["screen".to_owned(), "input".to_owned()]);
    assert_eq!(status.allowed_apps, vec!["game.exe".to_owned()]);
    assert_eq!(status.remaining_ms, Some(120_000));
}

#[test]
fn grant_is_refused_when_the_host_switch_is_off() {
    let fixture = Fixture::new("grant-off", false, &[DeviceCapability::Screen]);
    let error = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            None,
            "s1".to_owned(),
        )
        .expect_err("关着的时候不能开");
    assert_eq!(error.code(), -32002);
    assert!(
        invalid_message(&error).contains("device.enabled"),
        "文案要点出该改哪个开关，实际：{}",
        invalid_message(&error)
    );
}

#[test]
fn grant_is_refused_when_the_intersection_is_empty() {
    // 清单声明了 screen，但宿主设置一个都没开 → 交集为空。
    let fixture = Fixture::new("grant-empty", true, &[]);
    let error = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            None,
            "s1".to_owned(),
        )
        .expect_err("空交集必须拒绝");
    assert_eq!(error.code(), -32002);
    assert!(
        invalid_message(&error).contains("device.capabilities"),
        "文案要点出是宿主设置那边空，实际：{}",
        invalid_message(&error)
    );
}

#[test]
fn grant_is_refused_when_the_manifest_declares_nothing() {
    let fixture = Fixture::new("grant-undeclared", true, &[DeviceCapability::Screen]);
    // 把项目根指到一个没有 hbot.json 的目录 → 当没声明。
    fixture
        .registry
        .note_project_root(Some(fixture.dir.path.join("no-manifest")));
    let error = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            None,
            "s1".to_owned(),
        )
        .expect_err("没声明就不能开");
    assert_eq!(error.code(), -32002);
    assert!(
        invalid_message(&error).contains("HBOT_DEVICE_NOT_DECLARED"),
        "要说是「清单没声明」，实际：{}",
        invalid_message(&error)
    );
}

#[test]
fn minutes_over_the_cap_are_clamped_to_the_settings_maximum() {
    let fixture = Fixture::new("clamp", true, &[DeviceCapability::Screen]);
    let status = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            Some(999),
            "s1".to_owned(),
        )
        .expect("grant");
    assert_eq!(status.remaining_ms, Some(30 * 60_000));
}

#[test]
fn authorize_walks_the_gates_in_order() {
    // 设置里只点名 `screen` + `input`；`window` 在清单里声明了但宿主没开。
    let fixture = Fixture::new(
        "authorize",
        true,
        &[DeviceCapability::Screen, DeviceCapability::Input],
    );

    // 没有会话 → NotGranted。
    let error = fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Screen,
            &DeviceTarget::None,
        )
        .expect_err("没会话");
    assert!(matches!(error, DeviceError::NotGranted { .. }), "{error:?}");

    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            Some(1),
            "s1".to_owned(),
        )
        .expect("grant");

    // 成功：screen + None 目标合法，计数 +1。
    fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Screen,
            &DeviceTarget::None,
        )
        .expect("screen + None 合法");

    // 清单声明了、但宿主设置没点名 → NotEnabled{device.capabilities}。
    // 这一闸在会话闸之前：没被宿主打开的能力，连"这次会话里有没有"都不必问。
    let error = fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Window,
            &DeviceTarget::Window {
                process: "game.exe".to_owned(),
            },
        )
        .expect_err("window 没在设置里打开");
    assert_eq!(error.toggle(), Some("device.capabilities"), "{error:?}");

    // 会话里没这个子能力 → NotGranted。
    let error = fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Input,
            &DeviceTarget::Window {
                process: "game.exe".to_owned(),
            },
        )
        .expect_err("input 没授予");
    assert!(matches!(error, DeviceError::NotGranted { .. }), "{error:?}");
}

#[test]
fn authorize_denies_window_targets_outside_the_whitelist() {
    let fixture = Fixture::new("authorize-app", true, &[DeviceCapability::Input]);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Input]),
            vec!["game.exe".to_owned()],
            Some(1),
            "s1".to_owned(),
        )
        .expect("grant");
    let error = fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Input,
            &DeviceTarget::Window {
                process: "other.exe".to_owned(),
            },
        )
        .expect_err("不在白名单");
    assert!(
        matches!(&error, DeviceError::AppNotAllowed { process } if process == "other.exe"),
        "{error:?}"
    );

    // input 不带窗口目标同样拒（宁可拒）。
    let error = fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Input,
            &DeviceTarget::None,
        )
        .expect_err("input 必须有窗口目标");
    assert!(
        matches!(error, DeviceError::AppNotAllowed { .. }),
        "{error:?}"
    );
}

#[test]
fn authorize_stops_at_the_action_limit() {
    let fixture = Fixture::new("authorize-limit", true, &[DeviceCapability::Screen]);
    let mut settings = fixture.registry.settings();
    settings.max_actions_per_session = 1;
    fixture.registry.replace_settings(settings);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            Some(1),
            "s1".to_owned(),
        )
        .expect("grant");
    fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Screen,
            &DeviceTarget::None,
        )
        .expect("第 1 次");
    let error = fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Screen,
            &DeviceTarget::None,
        )
        .expect_err("第 2 次超限");
    assert!(
        matches!(&error, DeviceError::HostLimit { detail } if detail == "每会话动作数上限"),
        "{error:?}"
    );
}

#[test]
fn authorize_settles_an_overdue_session_as_expired_first() {
    let fixture = Fixture::new("authorize-expire", true, &[DeviceCapability::Screen]);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            Some(1),
            "s1".to_owned(),
        )
        .expect("grant");
    let mut receiver = fixture.events.subscribe();
    fixture.clock.advance(61_000);
    let error = fixture
        .registry
        .authorize(
            &fixture.bot_id,
            DeviceCapability::Screen,
            &DeviceTarget::None,
        )
        .expect_err("过期了");
    assert!(matches!(error, DeviceError::Expired), "{error:?}");
    assert_eq!(fixture.registry.status(&fixture.bot_id).state, "expired");
    let event = receiver.try_recv().expect("应该有 device.status 事件");
    assert!(matches!(event, Event::DeviceStatus { .. }), "{event:?}");
}

#[test]
fn sweep_expired_reports_the_number_it_settled() {
    let fixture = Fixture::new("sweep", true, &[DeviceCapability::Screen]);
    assert_eq!(fixture.registry.sweep_expired().expect("空扫"), 0);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            Some(1),
            "s1".to_owned(),
        )
        .expect("grant");
    assert_eq!(fixture.registry.sweep_expired().expect("还没到期"), 0);
    fixture.clock.advance(60_000);
    assert_eq!(fixture.registry.sweep_expired().expect("到期"), 1);
    assert_eq!(fixture.registry.sweep_expired().expect("幂等"), 0);
    assert_eq!(fixture.registry.status(&fixture.bot_id).state, "expired");
}

#[test]
fn revoke_keeps_the_latest_session_queryable() {
    let fixture = Fixture::new("revoke", true, &[DeviceCapability::Screen]);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Screen]),
            Vec::new(),
            Some(1),
            "s1".to_owned(),
        )
        .expect("grant");
    let status = fixture.registry.revoke(&fixture.bot_id).expect("撤销");
    assert_eq!(status.state, "revoked");
    assert!(status.session_id.is_some(), "要保留一条可查询的最近会话");
    assert!(status.remaining_ms.is_none(), "结束的会话没有剩余时长");
    // 幂等。
    let again = fixture.registry.revoke(&fixture.bot_id).expect("再撤一次");
    assert_eq!(again.state, "revoked");
}

#[test]
fn gate_refuses_after_the_registry_is_gone() {
    let fixture = Fixture::new("gate", true, &[DeviceCapability::Screen]);
    let gate = fixture.registry.gate();
    let bot_id = fixture.bot_id;
    let error = gate
        .authorize(&bot_id, DeviceCapability::Screen, &DeviceTarget::None)
        .expect_err("没会话");
    assert!(matches!(error, DeviceError::NotGranted { .. }), "{error:?}");
    drop(fixture);
    let error = gate
        .authorize(&bot_id, DeviceCapability::Screen, &DeviceTarget::None)
        .expect_err("登记表没了必须拒");
    assert!(matches!(error, DeviceError::Failed { .. }), "{error:?}");
}

#[test]
fn expiry_tick_shuts_down_when_the_registry_is_dropped() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("起运行时");
    let _guard = runtime.enter();
    let (registry, gate) = {
        let fixture = Fixture::new("tick", true, &[DeviceCapability::Screen]);
        fixture.registry.spawn_expiry_tick();
        (Arc::clone(&fixture.registry), fixture.registry.gate())
    };
    // 登记表被丢下后，闸门必须开始拒绝（tick 那边也是同一判据：Weak 失效即退出）。
    drop(registry);
    let bot_id = BotId::from_uuid(uuid::Uuid::from_u128(0x9999));
    let error = runtime.block_on(async {
        // 不盲等固定 20ms：tick 看到 Weak 失效的时机由调度器决定，这里轮询闸门
        // 直到它真的开始拒绝；超时才说明登记表没被释放。
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            match gate.authorize(&bot_id, DeviceCapability::Screen, &DeviceTarget::None) {
                Err(error) => break error,
                Ok(_) if tokio::time::Instant::now() > deadline => {
                    panic!("登记表释放后 2 秒内闸门仍放行")
                }
                Ok(_) => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    });
    assert!(matches!(error, DeviceError::Failed { .. }), "{error:?}");
}

#[test]
fn a_registry_built_with_the_system_clock_defaults_to_deny_all() {
    let dir = TempDir::new("system-clock");
    let store = Arc::new(Store::open(dir.path.join("hbot.db")).expect("开库"));
    let registry = DeviceRegistry::new(
        dir.path.clone(),
        store,
        Arc::new(SystemClock),
        Arc::new(EventBus::new()),
    );
    assert!(!registry.settings().enabled, "没有设置文件 → 默认关");
    assert!(
        registry.declared_capabilities().is_empty(),
        "没有项目 → 没声明"
    );
    assert_eq!(registry.sweep_expired().expect("空扫"), 0);
}

#[test]
fn names_joins_capability_names_for_error_messages() {
    assert_eq!(
        names([DeviceCapability::Screen, DeviceCapability::Input].into_iter()),
        "screen, input"
    );
    assert_eq!(names(std::iter::empty()), "");
}

#[test]
fn normalize_apps_trims_lowercases_and_dedupes() {
    assert_eq!(
        normalize_apps(vec![
            " Game.exe ".to_owned(),
            "game.exe".to_owned(),
            String::new(),
            "Tool.EXE".to_owned()
        ]),
        vec!["game.exe".to_owned(), "tool.exe".to_owned()]
    );
}

// ---- 宿主级应用上限（`device.allowedApps`）----
//
// 三条测试钉住的是"设置里那列 allowedApps 到底有没有用"。在它们之前，那一列只被
// `device_status` 拿去显示，闸门完全不看——于是"宿主说只许这两个应用"是一句空话。
// 空集的语义与 `capabilities` 相反（见 `DeviceSettings::allowed_apps` 的文档），
// 所以第四条钉住"空表不设限"。

#[test]
fn grant_intersects_the_request_with_the_host_ceiling() {
    let fixture = Fixture::new("ceiling-grant", true, &[DeviceCapability::Input]);
    let mut settings = fixture.registry.settings();
    settings.allowed_apps = vec!["game.exe".to_owned(), "notepad.exe".to_owned()];
    fixture.registry.replace_settings(settings);

    let status = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Input]),
            vec!["Game.exe".to_owned(), "other.exe".to_owned()],
            Some(1),
            "s-ceiling".to_owned(),
        )
        .expect("grant");
    assert_eq!(
        status.allowed_apps,
        vec!["game.exe".to_owned()],
        "只在请求里、不在上限里的 other.exe 必须被丢掉"
    );
}

#[test]
fn grant_is_refused_when_the_host_ceiling_excludes_everything() {
    let fixture = Fixture::new("ceiling-empty", true, &[DeviceCapability::Input]);
    let mut settings = fixture.registry.settings();
    settings.allowed_apps = vec!["game.exe".to_owned()];
    fixture.registry.replace_settings(settings);

    let error = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Input]),
            vec!["other.exe".to_owned()],
            Some(1),
            "s-none".to_owned(),
        )
        .expect_err("交集为空必须拒绝");
    let message = invalid_message(&error);
    assert!(message.contains("allowedApps"), "{message}");
    // 拒绝之后不能留下一份"看起来生效"的会话。
    assert_eq!(fixture.registry.status(&fixture.bot_id).state, "none");
}

#[test]
fn the_host_ceiling_is_rechecked_on_every_call() {
    let fixture = Fixture::new("ceiling-live", true, &[DeviceCapability::Input]);
    // 先不含上限地授权（空表 = 不设限），会话里允许 game.exe。
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Input]),
            vec!["game.exe".to_owned()],
            Some(5),
            "s-live".to_owned(),
        )
        .expect("grant");
    let target = DeviceTarget::Window {
        process: "game.exe".to_owned(),
    };
    fixture
        .registry
        .authorize(&fixture.bot_id, DeviceCapability::Input, &target)
        .expect("没有上限时放行");

    // 会话中途把上限改窄：旧会话必须立刻跟着收紧（这正是"每次调用都再查一遍"的意义）。
    let mut settings = fixture.registry.settings();
    settings.allowed_apps = vec!["notepad.exe".to_owned()];
    fixture.registry.replace_settings(settings);
    let error = fixture
        .registry
        .authorize(&fixture.bot_id, DeviceCapability::Input, &target)
        .expect_err("上限收紧后必须拒");
    assert!(
        matches!(&error, DeviceError::AppNotAllowed { process } if process == "game.exe"),
        "{error:?}"
    );
}

#[test]
fn grant_is_refused_when_the_manifest_does_not_declare_the_app() {
    let fixture = Fixture::new("apps-undeclared", true, &[DeviceCapability::Input]);
    let error = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Input]),
            vec!["never-declared.exe".to_owned()],
            Some(1),
            "s-undeclared".to_owned(),
        )
        .expect_err("清单没提议的应用不能生效");
    let message = invalid_message(&error);
    assert!(message.contains("清单声明"), "{message}");
    assert_eq!(fixture.registry.status(&fixture.bot_id).state, "none");
}

#[test]
fn an_empty_host_ceiling_means_no_ceiling_not_deny_all() {
    let fixture = Fixture::new("ceiling-absent", true, &[DeviceCapability::Input]);
    assert!(
        fixture.registry.settings().allowed_apps.is_empty(),
        "夹具默认不写上限"
    );
    let status = fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Input]),
            vec!["anything.exe".to_owned()],
            Some(1),
            "s-absent".to_owned(),
        )
        .expect("没有上限时不该拒绝");
    assert_eq!(status.allowed_apps, vec!["anything.exe".to_owned()]);
    assert!(host_ceiling_allows(&[], "anything.exe"));
    assert!(!host_ceiling_allows(
        &["game.exe".to_owned()],
        "anything.exe"
    ));
    assert!(host_ceiling_allows(&["GAME.exe".to_owned()], "game.exe"));
}
// ---- Agent 工具路径的会话判据（`agent_backend::SessionScopedBackend`） ----
//
// 这组测试存在的理由：`ToolGateway` 的 `Capability` 步只判"清单声明了没有"，
// 那是"代码有没有资格要"。撤销/到期必须也能停住 IDE 里的 Agent，
// 否则"限时会话 + 一键撤销"只对 bot 代码那一半消费者有效。

/// 数调用次数的假后端（只关心"判据之前/之后有没有被碰到"）。
#[derive(Default)]
struct CountingBackend {
    calls: AtomicUsize,
}

impl CountingBackend {
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl DeviceBackend for CountingBackend {
    fn capabilities(&self) -> DeviceCapabilityReport {
        DeviceCapabilityReport {
            ocr: true,
            ..DeviceCapabilityReport::default()
        }
    }

    fn screenshot(&self, _request: &ScreenshotRequest) -> Result<Screenshot, DeviceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(DeviceError::Failed {
            message: "fake".to_owned(),
        })
    }

    fn ocr(&self, _request: &OcrRequest) -> Result<OcrText, DeviceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(OcrText {
            text: "fake".to_owned(),
            truncated: false,
        })
    }

    fn input(&self, _action: &InputAction, _apps: &[String]) -> Result<(), DeviceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, DeviceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Vec::new())
    }

    fn clipboard(&self, _op: &ClipboardOp) -> Result<ClipboardValue, DeviceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(DeviceError::Failed {
            message: "fake".to_owned(),
        })
    }
}

fn ocr_request() -> OcrRequest {
    OcrRequest {
        target: DeviceTarget::None,
        max_chars: 100,
    }
}

#[test]
fn an_agent_tool_call_without_a_live_session_never_reaches_the_backend() {
    let fixture = Fixture::new("agent-no-session", true, &[DeviceCapability::Ocr]);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);

    let error = backend
        .ocr(&ocr_request())
        .expect_err("没有生效会话必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_NOT_GRANTED");
    assert_eq!(counting.calls(), 0, "判据在装饰器里，后端不能被碰到");
}

#[test]
fn an_agent_tool_call_uses_a_live_session_and_revocation_stops_the_next_one() {
    let fixture = Fixture::new("agent-live", true, &[DeviceCapability::Ocr]);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Ocr]),
            Vec::new(),
            Some(5),
            "s-agent".to_owned(),
        )
        .expect("grant");

    let text = backend.ocr(&ocr_request()).expect("有会话应放行");
    assert_eq!(text.text, "fake");
    assert_eq!(counting.calls(), 1);

    // 撤销之后**同一个装饰器实例**的下一次调用就必须拒绝（不快照授权）。
    fixture.registry.revoke(&fixture.bot_id).expect("撤销");
    let error = backend.ocr(&ocr_request()).expect_err("撤销后必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_NOT_GRANTED");
    assert_eq!(counting.calls(), 1, "撤销后后端一次都不能多调");
}

#[test]
fn agent_tool_calls_also_consume_the_session_action_quota() {
    // `maxActionsPerSession` 是用户点头买下的量，Agent 与 bot 代码共用同一次会话
    // 就该共用同一个计数：否则一个循环里的 Agent 能一直读到会话到期。
    let fixture = Fixture::new("agent-actions", true, &[DeviceCapability::Ocr]);
    let mut settings = fixture.registry.settings();
    settings.max_actions_per_session = 1;
    fixture.registry.replace_settings(settings);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Ocr]),
            Vec::new(),
            Some(5),
            "s-actions".to_owned(),
        )
        .expect("grant");

    assert!(backend.ocr(&ocr_request()).is_ok(), "第一发在配额内");
    let error = backend
        .ocr(&ocr_request())
        .expect_err("第二发必须被动作上限拦住");
    assert_eq!(error.code(), "HBOT_DEVICE_HOST_LIMIT");
    assert_eq!(counting.calls(), 1, "被拦下的那发不许碰到真后端");
}

#[test]
fn agent_tool_calls_are_rate_limited_on_the_agent_side_window() {
    // Agent 侧有自己的窗口：bot 代码狂调设备不该吃掉 Agent 的配额，这里只验证
    // Agent 这一份（bot 侧那份由 `hbot-code` 的 `s3_device` 用例钉住）。
    let fixture = Fixture::new("agent-rate", true, &[DeviceCapability::Ocr]);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Ocr]),
            Vec::new(),
            Some(5),
            "s-rate".to_owned(),
        )
        .expect("grant");

    // 默认帧配额 2 次/秒：前两次过，第三次被限速。
    assert!(backend.ocr(&ocr_request()).is_ok(), "第一次应放行");
    assert!(backend.ocr(&ocr_request()).is_ok(), "第二次应放行");
    let error = backend.ocr(&ocr_request()).expect_err("第三次必须被限速");
    assert_eq!(error.code(), "HBOT_DEVICE_RATE_LIMITED");
    assert_eq!(counting.calls(), 2, "被限速的那次不许碰到真后端");
}

#[test]
fn an_agent_tool_call_is_refused_after_the_session_expires() {
    let fixture = Fixture::new("agent-expired", true, &[DeviceCapability::Ocr]);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Ocr]),
            Vec::new(),
            Some(1),
            "s-exp".to_owned(),
        )
        .expect("grant");
    assert!(backend.ocr(&ocr_request()).is_ok());

    // 手动时钟往前推过 1 分钟：到期结算还没被 tick 扫到，判据也必须已经收紧。
    fixture.clock.advance(61_000);
    let error = backend.ocr(&ocr_request()).expect_err("到期后必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_NOT_GRANTED");
    assert_eq!(counting.calls(), 1);
}

#[test]
fn an_agent_tool_call_needs_the_capability_switched_on_in_the_host_settings() {
    // 会话里有 ocr，但宿主设置没开这个子能力：`grant` 都批不下来，
    // 这里直接断言判据本身也拒（顺序：总开关 → 清单 → 设置 → 会话）。
    let fixture = Fixture::new("agent-settings", true, &[DeviceCapability::Screen]);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    let error = backend.ocr(&ocr_request()).expect_err("设置没开必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_NOT_ENABLED", "{}", error);
    assert_eq!(counting.calls(), 0);
}

#[test]
fn an_agent_tool_call_is_refused_when_the_manifest_declares_nothing() {
    let fixture = Fixture::new("agent-manifest", true, &[DeviceCapability::Ocr]);
    // 清空项目根：读不到清单 = 没声明（fail-closed，不 panic）。
    fixture.registry.note_project_root(None);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    let error = backend.ocr(&ocr_request()).expect_err("没声明必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_NOT_DECLARED");
    assert_eq!(counting.calls(), 0);
}

#[test]
fn agent_input_needs_one_whitelisted_target_and_windows_stay_closed() {
    // `input` 放开的是"带目标进程"的路径：空目标、多个目标、白名单外的目标
    // 都必须拒绝；窗口枚举仍然不对 Agent 开放。
    let fixture = Fixture::new(
        "agent-input",
        true,
        &[DeviceCapability::Input, DeviceCapability::Window],
    );
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Input, DeviceCapability::Window]),
            vec!["game.exe".to_owned()],
            Some(5),
            "s-input".to_owned(),
        )
        .expect("grant");

    let text = InputAction::Text {
        text: "hi".to_owned(),
    };
    let error = backend.input(&text, &[]).expect_err("没有目标必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_APP_NOT_ALLOWED");

    let error = backend
        .input(&text, &["game.exe".to_owned(), "other.exe".to_owned()])
        .expect_err("多个目标必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_APP_NOT_ALLOWED");

    let error = backend
        .input(&text, &["other.exe".to_owned()])
        .expect_err("白名单外的目标必须拒绝");
    assert_eq!(error.code(), "HBOT_DEVICE_APP_NOT_ALLOWED");

    backend
        .input(&text, &["game.exe".to_owned()])
        .expect("带白名单目标应放行");
    assert_eq!(counting.calls(), 1);

    let error = backend.windows().expect_err("Agent 侧不得枚举窗口");
    assert_eq!(error.code(), "HBOT_DEVICE_APP_NOT_ALLOWED");
    assert_eq!(counting.calls(), 1, "被拒的窗口枚举不许碰到真后端");
}

#[test]
fn an_agent_tool_call_audits_which_bot_granted_it() {
    let fixture = Fixture::new("agent-audit", true, &[DeviceCapability::Ocr]);
    let counting = Arc::new(CountingBackend::default());
    let backend = SessionScopedBackend::new(counting.clone(), &fixture.registry);
    fixture
        .registry
        .grant(
            &fixture.bot_id,
            &caps(&[DeviceCapability::Ocr]),
            Vec::new(),
            Some(5),
            "s-audit".to_owned(),
        )
        .expect("grant");
    backend.ocr(&ocr_request()).expect("应放行");

    let rows = fixture
        .store
        .list_device_audit(&fixture.bot_id, 10)
        .expect("读审计");
    let last = rows.last().expect("应有一条审计");
    assert_eq!(last.actor, "agent_tool");
    assert_eq!(last.action, "ocr");
    assert_eq!(last.outcome, "ok");
}

// ---- 设置 watcher（1 秒轮询比文件字节，不用 `notify`）----

/// `device.json` 被外部改过：判据是文件字节，**一次改动只处理一次**。
#[test]
fn reload_settings_if_changed_picks_up_an_external_write_once() {
    let fixture = Fixture::new("watch-reload", true, &[DeviceCapability::Screen]);
    // 夹具自己 `save` 过一次，内容与内存里那份一致：第一次调用只对齐基线，不报变化。
    assert!(
        fixture.registry.reload_settings_if_changed().is_none(),
        "内容没变就不该报变化"
    );

    let changed = DeviceSettings {
        enabled: false,
        capabilities: BTreeSet::new(),
        allowed_apps: vec!["notepad.exe".to_owned()],
        default_minutes: 3,
        max_minutes: 10,
        max_actions_per_session: 50,
    };
    DeviceSettings::save(fixture.registry.data_dir(), &changed).expect("外部写设置");

    let loaded = fixture
        .registry
        .reload_settings_if_changed()
        .expect("字节变了就要处理");
    assert_eq!(loaded, changed);
    assert_eq!(fixture.registry.settings(), changed, "内存要跟着换");
    assert!(
        fixture.registry.reload_settings_if_changed().is_none(),
        "同一份字节不许重复处理（否则每秒刷一条事件）"
    );
}

/// 坏文件：按既有口径退回全拒，但**只处理一次** —— 新字节在处理前就记账了。
#[test]
fn a_corrupt_external_edit_falls_back_to_deny_all_and_is_processed_once() {
    let fixture = Fixture::new("watch-corrupt", true, &[DeviceCapability::Screen]);
    assert!(fixture.registry.reload_settings_if_changed().is_none());
    assert!(fixture.registry.settings().enabled);

    std::fs::write(
        fixture.registry.data_dir().join(settings::SETTINGS_FILE),
        "{ 这不是 JSON",
    )
    .expect("写坏文件");

    let loaded = fixture
        .registry
        .reload_settings_if_changed()
        .expect("坏文件也是一种变化，要处理一次");
    assert_eq!(loaded, DeviceSettings::default(), "坏文件退回全拒的默认值");
    assert!(!fixture.registry.settings().enabled, "内存也要退回全拒");
    assert!(
        fixture.registry.reload_settings_if_changed().is_none(),
        "坏文件不许每秒重放一条 device.settings"
    );
}

/// **同一时间戳刻度内、同长度**的改写也必须被抓到。
///
/// 判据如果只看 mtime，这类改写会被静默吞掉：文件已经换成新内容，内存里还是旧设置，
/// 用户以为"改了没生效"。NTFS 上连写两次实测约 2% 落在同一个时间戳上（CI 负载高时
/// 更容易撞，`a_corrupt_external_edit_…` 就是这么在 CI 上红过一次）。所以这条测试
/// **不去赌 mtime 一定相等**（那不可控），只钉"判据不只看 mtime"：两份文本字节数相同、
/// 内容不同，第二份必须被处理。
#[test]
fn a_same_length_rewrite_is_never_swallowed() {
    let fixture = Fixture::new("watch-same-length", true, &[DeviceCapability::Screen]);
    assert!(fixture.registry.reload_settings_if_changed().is_none());

    let before = DeviceSettings {
        allowed_apps: vec!["aaa.exe".to_owned()],
        ..DeviceSettings::default()
    };
    DeviceSettings::save(fixture.registry.data_dir(), &before).expect("写第一份");
    let path = fixture.registry.data_dir().join(settings::SETTINGS_FILE);
    let first = std::fs::read_to_string(&path).expect("读回第一份");
    assert_eq!(
        fixture.registry.reload_settings_if_changed(),
        Some(before),
        "第一份要生效，基线才算对齐到它"
    );

    // 等长替换：`aaa.exe` → `bbb.exe`，字节数完全一样，只有内容不同。
    let second = first.replace("aaa.exe", "bbb.exe");
    assert_eq!(
        second.len(),
        first.len(),
        "两份文本必须等长，否则测不到同长度改写"
    );
    assert_ne!(second, first, "内容必须真的不同");
    std::fs::write(&path, &second).expect("外部覆盖成第二份");

    let loaded = fixture
        .registry
        .reload_settings_if_changed()
        .expect("同长度改写也是一次变化，必须处理");
    assert_eq!(loaded.allowed_apps, vec!["bbb.exe".to_owned()]);
    assert_eq!(fixture.registry.settings(), loaded, "内存要跟着换");
    assert!(
        fixture.registry.reload_settings_if_changed().is_none(),
        "同一份字节不许重复处理（否则每秒刷一条事件）"
    );
}

/// 1 秒 tick 真的会把外部改动广播出去，而且只广播一次。
#[tokio::test]
async fn the_tick_broadcasts_an_external_settings_change_exactly_once() {
    let fixture = Fixture::new("watch-tick", true, &[DeviceCapability::Screen]);
    let mut events = fixture.events.subscribe();
    fixture.registry.spawn_expiry_tick();

    // 第一轮 tick 只是把基线对齐（内容与内存一致），不会广播；等它跑过一轮。
    tokio::time::sleep(Duration::from_millis(1_300)).await;

    let changed = DeviceSettings {
        enabled: false,
        ..DeviceSettings::default()
    };
    DeviceSettings::save(fixture.registry.data_dir(), &changed).expect("外部写设置");

    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    let event = loop {
        if tokio::time::Instant::now() > deadline {
            panic!("4 秒内没等到 device.settings 事件");
        }
        match events.try_recv() {
            Ok(event) => break event,
            Err(tokio::sync::broadcast::error::TryRecvError::Empty) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(error) => panic!("事件通道异常：{error}"),
        }
    };
    match event {
        Event::DeviceSettings { settings } => {
            assert!(!settings.enabled, "广播的必须是新值");
            assert_eq!(settings.allowed_apps, Vec::<String>::new());
        }
        other => panic!("期望 device.settings，实际：{other:?}"),
    }

    // 再等一轮：文件没再变、内容也没变，不许再推一条同样的设置。
    tokio::time::sleep(Duration::from_millis(1_300)).await;
    while let Ok(event) = events.try_recv() {
        assert!(
            !matches!(event, Event::DeviceSettings { .. }),
            "同一份设置不许重复广播：{event:?}"
        );
    }
}
