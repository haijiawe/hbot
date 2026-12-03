//! `hbot serve`：拉起 [`hbot_rpc::ws::WsServer`] 并等信号收尾。
//!
//! 契约（`docs/02-architecture.md` §9.3）：
//!
//! - 只监听本机（默认 `127.0.0.1:0`），跑之前先有 token；
//! - stdout 只打一行就绪 JSON `{"type":"ready","addr":"…","pid":N}`，
//!   **token 与 token 来源只走 stderr 日志**；
//! - Ctrl-C / SIGTERM 走同一条收尾路径（[`hbot_rpc::ws::WsHandle::shutdown`]）。

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context as _;
use hbot_core::EventSink;
use hbot_rpc::ws::{WsConfig, WsServer};
use hbot_rpc::{Dispatcher, Event, EventBus};
use tokio::sync::broadcast;
use tracing::{info, warn};

use crate::cli::ServeArgs;

/// token 从哪来（只用于日志，**绝不打印 token 本身**）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenSource {
    /// `--token` 显式给。
    Args(String),
    /// 环境变量 `HBOT_TOKEN`。
    Env(String),
    /// 随机生成（32 字节）。
    Generated(String),
}

impl TokenSource {
    /// token 本身（交给 `WsConfig`，不落日志）。
    pub fn token(&self) -> &str {
        match self {
            Self::Args(token) | Self::Env(token) | Self::Generated(token) => token,
        }
    }

    /// 日志里能写的描述。
    pub fn describe(&self) -> &'static str {
        match self {
            Self::Args(_) => "from-arg",
            Self::Env(_) => "from-env",
            Self::Generated(_) => "generated (32 bytes)",
        }
    }
}

/// 生成 32 字节 token：两段 UUIDv4 的 32 位十六进制拼成 64 个 hex 字符。
///
/// 不引 `rand`/`getrandom`：`uuid` 已经是工作区依赖，v4 自带 CSPRNG。
pub fn generate_token() -> String {
    let mut token = String::with_capacity(64);
    token.push_str(&uuid::Uuid::new_v4().simple().to_string());
    token.push_str(&uuid::Uuid::new_v4().simple().to_string());
    token
}

/// 决定 token 的来源：参数 > 环境变量 > 随机生成。空字符串视作"没给"。
pub fn resolve_token(from_args: Option<String>, from_env: Option<String>) -> TokenSource {
    match (from_args, from_env) {
        (Some(token), _) if !token.is_empty() => TokenSource::Args(token),
        (_, Some(token)) if !token.is_empty() => TokenSource::Env(token),
        _ => TokenSource::Generated(generate_token()),
    }
}

/// 从环境变量读 `HBOT_TOKEN`。
fn token_from_env() -> Option<String> {
    match std::env::var("HBOT_TOKEN") {
        Ok(token) => Some(token),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            warn!("HBOT_TOKEN 不是合法 UTF-8，忽略");
            None
        }
    }
}

/// 解析后的启动计划（纯数据，便于测试）。
#[derive(Clone, Debug)]
pub struct ServePlan {
    /// 监听地址。
    pub bind: SocketAddr,
    /// token 来源。
    pub token: TokenSource,
    /// 数据目录；`None` 时按 `project` 推导（见 [`ServePlan::resolve_data_dir`]）。
    pub data_dir: Option<PathBuf>,
    /// 启动时打开的项目根；`None` 表示只起 RPC。
    pub project: Option<PathBuf>,
    /// 宿主请求优雅退出的信号文件（桌面壳用；CLI 交互不需要）。
    pub stop_file: Option<PathBuf>,
    /// `Origin` 白名单。
    pub origins: Vec<String>,
    /// 用户是否确认「TLS 由前置反向代理终结」。
    pub allow_remote: bool,
}

impl ServePlan {
    /// 从命令行参数解析（会读环境变量 `HBOT_TOKEN`）。
    pub fn from_args(args: ServeArgs) -> Self {
        Self {
            bind: args.bind,
            token: resolve_token(args.token, token_from_env()),
            data_dir: args.data_dir,
            project: args.project,
            stop_file: args.stop_file,
            origins: args.origins,
            allow_remote: args.allow_remote,
        }
    }

    /// 实际使用的数据目录。
    ///
    /// 优先级：`--data-dir` > `<project>/.hbot` > 应用默认数据目录。
    /// 第二条是“项目自包含”：项目库、`bot_sql/`、日志都跟着项目文件夹走，
    /// 不落到全局 `<data_dir>/hbot.db` 里和别的项目混在一起。
    pub fn resolve_data_dir(&self) -> PathBuf {
        if let Some(path) = &self.data_dir {
            return path.clone();
        }
        if let Some(project) = &self.project {
            return project.join(".hbot");
        }
        default_data_dir()
    }

    /// 转成传输层配置。
    pub fn ws_config(&self) -> WsConfig {
        WsConfig {
            bind: self.bind,
            token: self.token.token().to_owned(),
            allowed_origins: self.origins.clone(),
            ..WsConfig::default()
        }
    }
}

/// 绑定地址的判据：非回环必须显式确认「TLS 在前面」。
///
/// 本服务**没有** TLS 实现（`docs/08` §6：无头宿主要么被反代保护、要么只绑本机）。
/// 于是这里只有两条路：绑回环，或者用户明确承认自己在前置代理后面。没有第三条
/// 「先跑起来再说」—— 把 token 明文发到公网是那种"出事才发现"的错误。
pub fn ensure_bind_allowed(bind: SocketAddr, allow_remote: bool) -> anyhow::Result<()> {
    if bind.ip().is_loopback() || allow_remote {
        return Ok(());
    }

    anyhow::bail!(
        "拒绝绑定非回环地址 {bind}：本服务不提供 TLS，直接暴露等于把 token 明文发出去。\n确实由前置反向代理终结 TLS 时，加 --allow-remote 显式确认。"
    )
}

/// 就绪行（单行 JSON，写 stdout）。
pub fn ready_line(addr: SocketAddr, pid: u32) -> String {
    serde_json::json!({
        "type": "ready",
        "addr": addr.to_string(),
        "pid": pid,
    })
    .to_string()
}

/// 执行 `hbot serve`。
///
/// 启动分段（`HBOT_STARTUP_TRACE=1`，默认零开销）：本函数打 `serve_enter` /
/// `plan_ready` / `serve_dispatcher` / `serve_ws_bind` / `serve_ready_write` /
/// `ready_written` 六个点，配合 `AppState::open` 与 `Store::open` 里已有的埋点，
/// 就能把「进程创建 → ready 行」拆到每一段。`scripts/headless-startup-probe.ps1`
/// 按这个格式解析。
pub async fn run(args: ServeArgs) -> anyhow::Result<()> {
    use hbot_store::startup_trace::{Phase, point};

    point("serve_enter", "");
    let plan = ServePlan::from_args(args);
    ensure_bind_allowed(plan.bind, plan.allow_remote)?;
    if plan.allow_remote && !plan.bind.ip().is_loopback() {
        warn!(
            bind = %plan.bind,
            "监听非回环地址：TLS 与访问控制由前置反向代理负责，本进程只认 token"
        );
    }
    let pid = std::process::id();

    let server = WsServer::new(plan.ws_config());

    // `--project` 的语义是“打开一个已经存在的项目”，不是“顺手创建一个目录”。
    // 如果先让 `AppState::open` 去 create `<project>/.hbot`，不存在的路径会被连同
    // 项目目录一起造出来，后面的 `open_project` 反而会成功——这是静默创建，不是
    // 用户要的。先把存在性钉死。
    if let Some(project) = &plan.project
        && !project.is_dir()
    {
        anyhow::bail!("项目目录不存在或不是目录：{}", project.display());
    }

    // A 路线没有“无项目的全局业务库”这个默认：要么打开一个项目（库在
    // `<project>/.hbot`），要么显式给 `--data-dir`（桌面壳创建项目的临时 runtime
    // 走这条）。两者都不给时拒绝启动，避免又悄悄落进应用级 `hbot.db`。
    if plan.project.is_none() && plan.data_dir.is_none() {
        anyhow::bail!(
            "hbot serve 需要 --project <项目目录> 或显式 --data-dir <目录>：A 路线下没有全局业务库默认路径"
        );
    }

    // 真实应用状态：`hbot serve` 与桌面壳用**同一套** `Dispatcher::with_state`
    // （`docs/02-architecture.md` §2 的"一个组合根"）——后台能做的事，桌面不需要
    // 另写一遍，反之亦然。
    let data_dir = plan.resolve_data_dir();
    // 一库一写者：锁必须早于迁移和 `AppState::open`，否则两个进程可能同时迁移/写库。
    // 锁持有到 `run` 结束；强杀由 OS 释放，不会留下需要手工清理的陈旧锁。
    let runtime_lock = crate::project_lock::acquire(&data_dir)
        .with_context(|| format!("获取 runtime 写者锁失败：{}", data_dir.display()))?;
    info!(lock = %runtime_lock.path().display(), "已获取 runtime 写者锁");
    point("plan_ready", "");

    // P1：项目库第一次出现时，从旧全局库搬这个项目的行。
    //
    // 只读旧库、写新库；目标库已存在就跳过，所以重复启动是幂等的。旧库里
    // `logs.bot_id IS NULL` 的 Agent 行没有项目列，无法判断归属，留在旧库备份里。
    // 迁移失败直接拒绝启动：带着“半个项目”的库跑起来比报错更难查。
    if let Some(project) = &plan.project {
        let legacy = default_data_dir().join("hbot.db");
        let target = data_dir.join("hbot.db");
        if legacy != target {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
                .unwrap_or(0);
            let report = hbot_store::migrate_project_from_legacy(&legacy, &target, project, now)
                .with_context(|| {
                    format!(
                        "从旧全局库 {} 迁移项目 {} 失败",
                        legacy.display(),
                        project.display()
                    )
                })?;
            if let Some(report) = report {
                info!(
                    project = %report.project_id,
                    name = %report.project_name,
                    bots = report.bots,
                    conversations = report.conversations,
                    inbound = report.inbound,
                    outbound = report.outbound,
                    logs = report.logs,
                    device_sessions = report.device_sessions,
                    device_audit = report.device_audit,
                    bot_kv = report.bot_kv,
                    bot_jobs = report.bot_jobs,
                    bot_waits = report.bot_waits,
                    bot_file_usage = report.bot_file_usage,
                    inspection_alerts = report.inspection_alerts,
                    sql_databases = report.sql_databases,
                    skipped_agent_logs = report.skipped_agent_logs,
                    "旧全局库已迁移到项目库"
                );
            }
        }
    }

    let state = hbot_rpc::AppState::open(
        &data_dir,
        Arc::new(hbot_adapters::SystemClock),
        Arc::new(hbot_rpc::UuidIds),
    )
    .context("打开应用状态失败")?;

    // 项目 runtime 进程：库已经落在项目自己的 `.hbot/`，再把工作区切到项目根。
    // 没有 `--project` 时保持旧行为（等客户端 `project_open`）。
    //
    // 切完就**绑定**：`store` 已经固定指向这个项目的 `.hbot/hbot.db`，再允许
    // `project_open` 换成别的目录，只会把另一个项目的 bot/会话/历史写进本项目的库
    // （`audit/A-服务端正确性守门.md` A-01 的实测）。绑定后换路径返回 `-32003`。
    if let Some(project) = &plan.project {
        let root = state
            .open_project(project)
            .await
            .with_context(|| format!("打开项目失败：{}", project.display()))?;
        state
            .bind_project(&root)
            .with_context(|| format!("绑定项目失败：{}", root.display()))?;
    }

    // 留一份 `Arc` 给收尾用：`Dispatcher` 拿走之后还要能调 `AppState::shutdown()`，
    // 否则 Ctrl-C 只能关掉 WS，bot 的 `onStop` 永远不会跑。
    let state = Arc::new(state);
    // 自定义 Bot 工具面：Agent 要能自己在本项目里建/启/停 custom Bot。端口里是
    // `Weak<AppState>`，必须在 `Arc::new` 之后接线；没有这一步，Agent 看不到
    // `custom_bot_*` 工具。
    state.wire_agent_custom_bots();
    // Bot 开发/诊断工具面：同一 `Weak` 模式，未接线时七个工具不注册。
    state.wire_agent_bot_dev();
    // Bot 管理工具面：Agent 要能列/建/改/起停/删普通平台 Bot；未接线时六个工具不注册。
    state.wire_agent_bot_admin();
    // 项目创建工具面：Agent 从一句话生成完整项目；只生成/登记，不切 workspace。
    state.wire_agent_project();

    // 事件桥：业务代码把事件发到 `AppState` 的 `EventBus` 上，而 WS 只认
    // `WsServer::event_sink()`，两边之间必须有人转一趟。桌面壳是每个窗口一条事件泵
    // （`crates/hbot-desktop/src/lib.rs` 的 `spawn_event_pump`），无头宿主就是这一条。
    //
    // 漏掉它的症状不是报错：客户端能连上、能发命令、能拿到命令的 `result`，但
    // **一个事件帧都收不到**；数据与日志都正常落库，所以表现为「面板永远不刷新」。
    // 压测就是这么抓到的：注入 30 条消息、库里 31 行回复，客户端 `run.log` 事件 0 条。
    let sink = server.event_sink();
    let bus = Arc::clone(state.events());
    let pump = tokio::spawn(forward_events(bus, sink));

    let phase = Phase::start("serve_dispatcher");
    let dispatcher = Arc::new(Dispatcher::new().with_state(Arc::clone(&state)));
    phase.done();

    let phase = Phase::start("serve_ws_bind");
    let handle = server
        .bind(dispatcher)
        .await
        .context("启动 WebSocket 服务失败")?;
    phase.done();

    info!(
        addr = %handle.addr(),
        pid,
        token = plan.token.describe(),
        data_dir = data_dir.display().to_string(),
        project = plan
            .project
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "<open-by-client>".to_owned()),
        "hbot serve 已就绪"
    );
    point("serve_log_ready", "");

    // 就绪契约 = 这一行的字节进了 stdout（`write_line` 内部 flush）。
    let phase = Phase::start("serve_ready_write");
    crate::write_line(&ready_line(handle.addr(), pid))?;
    phase.done();
    point("ready_written", "");

    wait_for_shutdown(plan.stop_file.clone()).await;
    info!("收到关闭信号，开始收尾");
    handle.shutdown().await;
    // WS 已经关了，桥没有出口可写；不 abort 会留一个空转任务到进程退出。
    pump.abort();
    // WS 关掉之后才停 bot：信号窗口里正在处理的命令先跑完，否则会在「命令执行到一半」
    // 时拆掉它依赖的执行器。`AppState::shutdown` 会给每个 `onStop` 传 `shutdown`。
    state.shutdown().await;
    info!("hbot serve 已退出");
    Ok(())
}

/// `EventBus` → WS 事件出口。
///
/// 语义与桌面壳的事件泵一致：广播不补发（订阅之前发生的事件拿不到，客户端连上后
/// 先用快照命令补齐状态）；订阅落后（`Lagged`）只记一条警告并继续，因为 WS 层自己还有
/// 每连接的关键/普通两级队列在决定哪些事件不能丢（见 `crates/hbot-rpc/src/ws.rs` 模块文档）。
async fn forward_events(bus: Arc<EventBus>, sink: Arc<dyn EventSink<Event>>) {
    let mut receiver = bus.subscribe();

    loop {
        match receiver.recv().await {
            Ok(event) => sink.emit(event),
            Err(broadcast::error::RecvError::Lagged(skipped)) => {
                warn!(skipped, "事件订阅落后，旧事件已丢弃");
            }
            // 总线没了（进程收尾时 sender 被释放）：没有出口可写，退出。
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }

    info!("事件桥结束");
}

/// 数据目录：算法只有一份，在 [`hbot_core::paths`]。
///
/// 以前这里抄了一份 `hbot-rpc::dispatch` 的算法（注释还写着"将来会一起改"），
/// 结果桌面壳走 Tauri 的 `app_data_dir()`，三端各有各的库。现在统一到 core。
fn default_data_dir() -> PathBuf {
    hbot_core::data_dir()
}

/// 等 Ctrl-C / SIGTERM / 宿主停止文件。三者走同一条收尾路径。
///
/// 桌面壳在 Windows 上不能给子进程发 Ctrl-C：直接 `TerminateProcess` 会跳过
/// `AppState::shutdown()`，bot 的 `onStop` 与 SQLite 写队列都不会收尾。因此宿主
/// 传 `--stop-file`，收到停止请求时创建该文件；这里轮询到文件出现就退出。
async fn wait_for_shutdown(stop_file: Option<PathBuf>) {
    let stop = async {
        let Some(path) = stop_file else {
            std::future::pending::<()>().await;
            return;
        };
        loop {
            if path.exists() {
                info!(path = %path.display(), "收到宿主停止文件，开始收尾");
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    };

    tokio::select! {
        _ = wait_for_signal() => {}
        _ = stop => {}
    }
}

/// 等 Ctrl-C 或 SIGTERM（Unix）。
async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    result = tokio::signal::ctrl_c() => {
                        if let Err(error) = result {
                            warn!(%error, "等待 Ctrl-C 失败");
                        }
                    }
                    _ = terminate.recv() => {}
                }
            }
            Err(error) => {
                warn!(%error, "无法监听 SIGTERM，只等 Ctrl-C");
                if let Err(error) = tokio::signal::ctrl_c().await {
                    warn!(%error, "等待 Ctrl-C 失败");
                }
            }
        }
    }

    #[cfg(not(unix))]
    {
        if let Err(error) = tokio::signal::ctrl_c().await {
            warn!(%error, "等待 Ctrl-C 失败");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 事件桥：总线上的事件必须真的走到 WS 出口。
    ///
    /// 这条是压测抓到的 bug 的回归（2026-11-21）：[P]hbot serve[P] 以前只装配
    /// [P]Dispatcher::with_state[P]，没有把 [P]EventBus[P] 接到 [P]WsServer::event_sink()[P]，于是客户端
    /// 能连、能发命令、能拿 [P]result[P]，但**一个事件帧都收不到**——库里日志与回复都好好的，
    /// 面板却永远不刷新。漏接不会报错，只能靠这条测试钉住。
    #[tokio::test]
    async fn the_event_bridge_carries_bus_events_to_the_ws_sink() {
        struct Capturing {
            seen: tokio::sync::mpsc::UnboundedSender<Event>,
        }

        impl EventSink<Event> for Capturing {
            fn emit(&self, event: Event) {
                // 桥是同步 [P]emit[P]；测试这边用无界通道收，断言再异步等。
                let _ = self.seen.send(event);
            }
        }

        let bus = Arc::new(EventBus::new());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let sink: Arc<dyn EventSink<Event>> = Arc::new(Capturing { seen: tx });
        let pump = tokio::spawn(forward_events(Arc::clone(&bus), sink));

        // 订阅是桥启动时才建立的（广播不补发，与桌面壳的事件泵同一语义），
        // 所以先让出一拍再发，避免这条测试变成时序碰运气。
        tokio::task::yield_now().await;

        let sent = bus.send(Event::RunLog {
            bot_id: hbot_core::BotId::from_uuid(uuid::Uuid::new_v4()),
            level: hbot_rpc::LogLevel::Info,
            line: "soak-1".to_owned(),
            at: hbot_core::Timestamp::from_unix_millis(1),
        });
        assert_eq!(sent, 1, "桥上应当有一个订阅者");

        let got = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .expect("2 秒内应当收到转发的事件")
            .expect("通道不该关");
        match got {
            Event::RunLog { line, .. } => assert_eq!(line, "soak-1"),
            other => panic!("收到的事件类型不对：{other:?}"),
        }

        pump.abort();
    }

    #[test]
    fn generated_token_is_64_hex_chars() {
        let token = generate_token();
        assert_eq!(token.len(), 64, "token：{token}");
        assert!(
            token.chars().all(|char| char.is_ascii_hexdigit()),
            "token：{token}"
        );
        assert_ne!(token, generate_token(), "两次生成不应相同");
    }

    #[test]
    fn resolve_token_prefers_args_then_env() {
        assert_eq!(
            resolve_token(Some("a".to_owned()), Some("b".to_owned())),
            TokenSource::Args("a".to_owned())
        );
        assert_eq!(
            resolve_token(None, Some("b".to_owned())),
            TokenSource::Env("b".to_owned())
        );
        assert_eq!(
            resolve_token(Some(String::new()), Some("b".to_owned())),
            TokenSource::Env("b".to_owned()),
            "空 token 视作未给"
        );
        assert!(matches!(
            resolve_token(None, None),
            TokenSource::Generated(_)
        ));
    }

    #[test]
    fn token_description_never_contains_secret() {
        let source = TokenSource::Args("super-secret".to_owned());
        assert_eq!(source.describe(), "from-arg");
        assert!(!source.describe().contains("super-secret"));
    }
}
