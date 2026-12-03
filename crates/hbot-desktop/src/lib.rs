//! Tauri 桌面宿主：窗口、托盘、单实例、自启与项目 runtime 进程管理。
//!
//! 职责边界（`docs/02-architecture.md` §2）：本 crate 只做**窗口、启动装配、传输
//! 与项目进程管理**。业务命令一律在 [`hbot_rpc::Dispatcher`] 后面：壳层只本地处理
//! `app_info` / `project_open` / `project_create`，其余命令转发到 active 项目的
//! `hbot serve --project` 子进程。
//!
//! 每个项目由一个 [`project_runtime::ProjectSupervisor`] 拉起的子进程承载；宿主不
//! 打开任何 `hbot.db`，也不跑 adapter/sandbox。
//!
//! # 启动顺序
//!
//! 1. Tauri 按 `tauri.conf.json` 建窗口（`frontendDist` 指向 `apps/web/dist`）；
//! 2. `setup` 里确定应用级数据目录（[`tauri::Manager::path`] → `app_data_dir()`），
//!    创建 [`DesktopHost`] / [`ProjectSupervisor`] 并交给 Tauri 管理；
//! 3. `project_open` 按需拉起 `hbot serve --project`，成功后切 active；切项目不杀
//!    旧项目；
//! 4. 每个窗口一条事件泵：订阅 supervisor 的项目事件，按 active 过滤后 `emit`
//!    到 [`EVENT_CHANNEL`]。
//!
//! # 事件通道
//!
//! 通道名固定为 [`EVENT_CHANNEL`]，payload 是 [`hbot_rpc::Event`] 的 JSON
//! （`{"type":"agent.delta",…}`）。改名等于协议变更（`docs/02-architecture.md` §9.2），
//! web 侧（`apps/web/src/lib/ipc-tauri.ts`）的常量必须一起改。

pub mod autostart;
pub mod cli;
pub mod crash;
pub mod dpi;
pub mod project_runtime;
mod remote_store;
mod runtime_job;
pub mod settings;
pub mod shell;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use hbot_rpc::dto::ProjectOpenResult;
use hbot_rpc::{ApiError, AppInfo, Command, Response};
use serde_json::json;
use tauri::{AppHandle, Emitter, Listener, Manager, Runtime};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::broadcast;
use tracing_subscriber::EnvFilter;

use project_runtime::{ProjectSupervisor, response_from_result};

/// 启动分段计时（`HBOT_STARTUP_TRACE=1` 时开启，默认零开销）。
///
/// `hbot-store` 里有同一份（rpc 侧用它记库内阶段）。桌面壳不能依赖 `hbot-store`
/// （`xtask/src/deps.rs` 的依赖白名单只有 `hbot-core` / `hbot-rpc`），所以这里内联
/// 一份最小实现：所有事件都从 [`run`] 入口的同一个 `Instant` 起算，输出
/// `hbot-startup ev=<event> t_ms=<f64> unix_ms=<u64> [k=v ...]` 到 stderr。
mod startup_trace {
    use std::sync::OnceLock;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    static ENABLED: OnceLock<bool> = OnceLock::new();
    static ORIGIN: OnceLock<Instant> = OnceLock::new();

    /// 是否开启启动计时：只有 `HBOT_STARTUP_TRACE=1` 才开启。
    pub fn enabled() -> bool {
        *ENABLED.get_or_init(|| std::env::var("HBOT_STARTUP_TRACE").as_deref() == Ok("1"))
    }

    fn origin() -> &'static Instant {
        ORIGIN.get_or_init(Instant::now)
    }

    /// 打一个时间点事件（相对 [`run`] 入口的毫秒数）。
    pub fn point(event: &str, detail: &str) {
        if !enabled() {
            return;
        }
        let t_ms = origin().elapsed().as_secs_f64() * 1000.0;
        let unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
            });
        if detail.is_empty() {
            eprintln!("hbot-startup ev={event} t_ms={t_ms:.3} unix_ms={unix_ms}");
        } else {
            eprintln!("hbot-startup ev={event} t_ms={t_ms:.3} unix_ms={unix_ms} {detail}");
        }
    }

    /// 计时开启时返回当前 `Instant`，供需要算时长的调用点使用。
    pub fn now() -> Option<Instant> {
        enabled().then(Instant::now)
    }
}

/// 只在 `HBOT_STARTUP_TRACE=1` 时注入页面的首帧标记脚本（不进入前端产物）。
///
/// 页面加载完成后读取 Navigation Timing 与 paint timing，再等两个 `requestAnimationFrame`
/// 把标记经 `plugin:event|emit` 送回 Rust 侧（事件名 [`STARTUP_MARK_EVENT`]）。
/// 测量专用：失败（例如 ACL 拒绝）只影响本脚本，不影响页面。
const STARTUP_MARK_SCRIPT: &str = r#"
(function () {
  var report = function (phase) {
    try {
      var nav = performance.getEntriesByType('navigation')[0];
      var paints = performance.getEntriesByType('paint') || [];
      var paintOf = function (name) {
        for (var i = 0; i < paints.length; i += 1) {
          if (paints[i].name === name) { return paints[i].startTime; }
        }
        return null;
      };
      var firstPaint = paintOf('first-paint');
      var payload = {
        phase: phase,
        time_origin: performance.timeOrigin,
        nav_start: nav ? nav.startTime : null,
        dom_interactive: nav ? nav.domInteractive : null,
        load_end: nav ? nav.loadEventEnd : null,
        first_paint: firstPaint,
        fcp: paintOf('first-contentful-paint'),
        now: performance.now()
      };
      // 外部探针的兜底信号（不依赖 IPC 权限）：窗口标题里带 first-paint 的绝对时间
      // （epoch 毫秒，= timeOrigin + 相对毫秒），探针可直接换算到进程启动基准。
      // 只在 `HBOT_STARTUP_TRACE=1` 时注入，正常启动不会执行这段脚本。
      document.title = 'hbot-frame@' + Math.round(performance.timeOrigin + (firstPaint === null ? performance.now() : firstPaint));
      var internals = window.__TAURI_INTERNALS__;
      if (internals && internals.invoke) {
        // 走应用命令（不是 plugin:），不受 ACL 影响。
        internals.invoke('startup_mark', { payload: payload }).then(function () {}, function () {});
      }
    } catch (error) {
      // 测量脚本，任何失败都不该影响页面。
    }
  };
  report('eval');
  var sent = false;
  var send = function () {
    if (sent) { return; }
    sent = true;
    report('frame');
  };
  if (window.requestAnimationFrame) {
    requestAnimationFrame(function () {
      requestAnimationFrame(send);
    });
  }
  // 窗口不可见时 rAF 可能不跑，300ms 后兜底再报一次（只报一次）。
  setTimeout(send, 300);
})();
"#;

/// 前端首帧标记使用的事件名（只给 [`STARTUP_MARK_SCRIPT`] 与监听端共用）。
const STARTUP_MARK_EVENT: &str = "hbot://startup-mark";

/// 前几条命令的序号从 1 开始，用于把"首个 RPC"和它的响应配成一对。
static DISPATCH_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

/// web 侧订阅的事件通道名（`apps/web/src/lib/ipc-tauri.ts` 里的 `EVENT_CHANNEL`）。
///
/// 一进程一窗口的情况下它就是 `window.emit` 的事件名；协议常量，改名要同步 web 侧。
pub const EVENT_CHANNEL: &str = "hbot://event";

/// 核心未就绪时的错误码：`-32006` 内部错误（`docs/02-architecture.md` §9.4）。
///
/// 注意与"功能未实现"区分：后者由 `hbot-rpc` 产生，`message` 以 `尚未实现：` 开头；
/// 这里的 `message` 以 `桌面核心未就绪：` 开头，UI 应把它当普通错误展示。
const NOT_READY_CODE: i32 = -32006;

/// Tauri 管理的桌面宿主状态。
///
/// A 路线（`docs/14-per-bot-process.md`）：宿主**不再**持有 `AppState`，也不打开
/// `<data_dir>/hbot.db`。它只做三件事：
///
/// 1. 记住应用级数据目录（设置、崩溃报告、项目创建临时目录）；
/// 2. 通过 [`ProjectSupervisor`] 启停每个项目的 `hbot serve --project` 子进程；
/// 3. 记住当前项目根，把普通命令转发到那个项目的 WS，把事件按 active 过滤后推给窗口。
pub struct DesktopHost {
    /// 应用级数据目录；**不是**任何项目的业务库。
    data_dir: PathBuf,
    /// 项目进程表。
    supervisor: ProjectSupervisor,
    /// 当前项目根（规范化后的）。`None` = 还没打开项目。
    active: Mutex<Option<PathBuf>>,
}

impl DesktopHost {
    /// 用应用级数据目录构造宿主；不打开任何数据库。
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            supervisor: ProjectSupervisor::new(data_dir.clone()),
            data_dir,
            active: Mutex::new(None),
        }
    }

    /// 测试专用：指定项目 runtime 可执行文件。
    #[cfg(test)]
    fn with_runtime_binary(data_dir: PathBuf, runtime_bin: PathBuf) -> Self {
        Self {
            supervisor: ProjectSupervisor::with_runtime_bin(data_dir.clone(), runtime_bin),
            data_dir,
            active: Mutex::new(None),
        }
    }

    /// 应用级数据目录（设置 / 崩溃报告 / 临时目录；不是项目库）。
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// 当前项目根；没有打开项目时 `None`。
    pub fn active_project(&self) -> Option<PathBuf> {
        self.active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 事件是否属于当前项目。
    fn is_active(&self, project: &Path) -> bool {
        self.active_project().as_deref() == Some(project)
    }

    /// 停掉一个后台项目 runtime；active 项目被停后清空 active（UI 必须重新打开）。
    pub(crate) async fn stop_project(&self, project: &Path) -> Result<bool, ApiError> {
        let stopped = self
            .supervisor
            .stop_project(project)
            .await
            .map_err(ApiError::from)?;
        if stopped {
            let root = if project_runtime::remote_url_of_key(project).is_some() {
                Some(project.to_path_buf())
            } else {
                std::fs::canonicalize(project).ok()
            };
            let mut active = self
                .active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if root.is_some() && active.as_deref() == root.as_deref() {
                *active = None;
            }
        }
        Ok(stopped)
    }

    /// 停掉所有项目 runtime（应用退出路径）。
    pub(crate) async fn shutdown_all(&self) {
        self.supervisor.shutdown_all().await;
    }

    /// 当前在跑的项目 runtime 快照（测试用；启动台走 `project_snapshots` 看 degraded）。
    #[cfg(test)]
    pub(crate) async fn running_projects(&self) -> Vec<project_runtime::ProjectRuntimeInfo> {
        self.supervisor.running().await
    }

    /// 进程表快照（含崩溃后等待重启的 degraded 条目；启动台用这个）。
    pub(crate) async fn project_snapshots(&self) -> Vec<project_runtime::ProjectRuntimeInfo> {
        self.supervisor.known().await
    }

    /// 项目 runtime 可执行文件路径（诊断用）。
    pub(crate) fn runtime_bin(&self) -> &Path {
        self.supervisor.runtime_bin()
    }

    /// 打开项目：确保 runtime 起来，然后切 active；**不杀旧项目**。
    ///
    /// 远程连接键 `remote://…` 只切 active，不 spawn；连接已断开时用当前进程内
    /// 保存的 URL/token 自动重连一次，失败才让用户重新走「连接远程 runtime」。
    async fn open_project(&self, path: &str) -> Response {
        let root = if project_runtime::remote_url_of_key(Path::new(path)).is_some() {
            let key = PathBuf::from(path);
            let runtime = match self.supervisor.remote_runtime(&key).await {
                Some(runtime) => Some(runtime),
                None => self.supervisor.reconnect_remote(&key).await,
            };
            match runtime {
                Some(_) => key,
                None => {
                    return Response::error(ApiError {
                        code: -32002,
                        message: "远程项目连接已断开，自动重连也失败：请重新连接远程 runtime"
                            .to_owned(),
                        data: None,
                    });
                }
            }
        } else {
            match self.supervisor.ensure_project(Path::new(path)).await {
                Ok(runtime) => runtime.root().to_path_buf(),
                Err(error) => return Response::error(ApiError::from(error)),
            }
        };
        *self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(root.clone());
        Response::with_data(json!(ProjectOpenResult {
            path: root.to_string_lossy().into_owned(),
        }))
    }

    /// 连接一个已在运行的远程 runtime，并把它切为 active。
    ///
    /// 与 `open_project` 的区别：不要求本地目录存在，也不 spawn；连接键是
    /// `remote://<url>`，后续普通命令直接转发到这条 WS。
    async fn connect_remote(&self, url: &str, token: &str) -> Response {
        let runtime = match self.supervisor.connect_remote(url, token).await {
            Ok(runtime) => runtime,
            Err(error) => return Response::error(ApiError::from(error)),
        };
        let root = runtime.root().to_path_buf();
        *self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(root.clone());
        Response::with_data(json!(ProjectOpenResult {
            path: root.to_string_lossy().into_owned(),
        }))
    }

    /// 创建项目：临时 runtime 写脚手架 → 收掉 → 拉起真正的项目 runtime。
    async fn create_project(
        &self,
        path: String,
        name: String,
        template: Option<String>,
        preset: Option<String>,
    ) -> Response {
        let summary = match self
            .supervisor
            .create_project(&path, &name, template, preset)
            .await
        {
            Ok(summary) => summary,
            Err(error) => return Response::error(ApiError::from(error)),
        };

        // 脚手架已经落地；现在让新项目拥有自己的 `.hbot/hbot.db` 和 runtime。
        let root = match self
            .supervisor
            .ensure_project(Path::new(&summary.path))
            .await
        {
            Ok(runtime) => runtime.root().to_path_buf(),
            Err(error) => {
                return Response::error(ApiError {
                    code: error.code(),
                    message: format!(
                        "项目已创建在 {}，但启动项目 runtime 失败：{error}",
                        summary.path
                    ),
                    data: None,
                });
            }
        };
        *self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(root);
        Response::with_data(
            serde_json::to_value(summary)
                .unwrap_or_else(|error| json!({ "path": path, "error": error.to_string() })),
        )
    }

    /// 把普通命令转发给当前项目的 runtime。
    async fn dispatch_project(&self, command: Command) -> Response {
        let Some(root) = self.active_project() else {
            return Response::error(ApiError {
                code: -32002,
                message: "没有打开的项目：先发 project_open".to_owned(),
                data: None,
            });
        };
        let runtime = if project_runtime::remote_url_of_key(&root).is_some() {
            match self.supervisor.remote_runtime(&root).await {
                Some(runtime) => runtime,
                None => match self.supervisor.reconnect_remote(&root).await {
                    Some(runtime) => runtime,
                    None => {
                        return Response::error(ApiError {
                            code: -32006,
                            message: "远程项目连接已断开，自动重连失败：请重新执行 project_connect_remote"
                                .to_owned(),
                            data: None,
                        });
                    }
                },
            }
        } else {
            match self.supervisor.ensure_project(&root).await {
                Ok(runtime) => runtime,
                Err(error) => return Response::error(ApiError::from(error)),
            }
        };
        response_from_result(runtime.client().request(&command).await)
    }
}

/// 命令层入口：项目进程管理在壳层，其余命令原样转发给 active 项目的 WS。
///
/// 只有三条命令由宿主处理：
///
/// - `app_info`：壳自己的版本/平台/数据目录，不需要项目 runtime；
/// - `project_open`：确保项目 runtime 起来并切 active（**不再先 shutdown 旧项目**）；
/// - `project_create`：先起临时 runtime 写脚手架，再拉起新项目。
///
/// 其余命令（文件、Agent、Bot、日志……）全部进项目 runtime 的同一个 `dispatch`，
/// 壳层**不实现任何命令分支**。
pub async fn dispatch_on(host: &DesktopHost, command: Command) -> Response {
    match command {
        Command::AppInfo => Response::with_data(json!(AppInfo {
            name: "hbot".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            build: option_env!("HBOT_BUILD_ID")
                .unwrap_or(env!("CARGO_PKG_VERSION"))
                .to_owned(),
            license: "Apache-2.0".to_owned(),
            platform: std::env::consts::OS.to_owned(),
            data_dir: host.data_dir.to_string_lossy().into_owned(),
        })),
        Command::ProjectOpen { path } => host.open_project(&path).await,
        Command::ProjectCreate {
            path,
            name,
            template,
            preset,
        } => host.create_project(path, name, template, preset).await,
        Command::ProjectConnectRemote { url, token } => host.connect_remote(&url, &token).await,
        other => host.dispatch_project(other).await,
    }
}

/// web 侧调用的唯一命令：`invoke('dispatch', { command })`。
///
/// 返回 [`Response`] 而不是 `Result<_, _>`：错误只有一条通道（§9.1），Tauri 的
/// `Err` 只留给传输层自身故障。
///
/// 刻意**不写 `pub`**：`#[tauri::command]` 对 `pub` 函数生成的宏带 `#[macro_export]`
/// （见 tauri-macros 的 `command/wrapper.rs`），而本文件就是 crate root —— 那会在
/// crate root 重绑一次同名宏，直接 E0255「`__cmd__dispatch` is defined multiple
/// times」。非 `pub` 不导出宏，`generate_handler![dispatch]` 在 crate 内照样解析得到。
#[tauri::command]
async fn dispatch(app: AppHandle, command: Command) -> Response {
    let sequence = DISPATCH_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;
    let started = startup_trace::now();
    let kind = command.kind();
    if sequence <= 8 && startup_trace::enabled() {
        startup_trace::point("dispatch_in", &format!("n={sequence} cmd={kind}"));
    }

    let response = match app.try_state::<Arc<DesktopHost>>() {
        Some(host) => {
            // 先把 `Arc` 取出来，避免把 `State` 的借用带进 await。
            let host = Arc::clone(host.inner());
            dispatch_on(&host, command).await
        }
        // `setup` 一定 manage 了它；真到这里说明装配代码被改坏了，明确报错而不是 panic。
        None => Response::error(ApiError {
            code: NOT_READY_CODE,
            message: "桌面核心未装配：setup 没有注册 DesktopHost".to_owned(),
            data: None,
        }),
    };

    if let Some(started) = started
        && sequence <= 8
    {
        startup_trace::point(
            "dispatch_out",
            &format!(
                "n={sequence} cmd={kind} dur_ms={:.3} ok={}",
                started.elapsed().as_secs_f64() * 1000.0,
                matches!(response, Response::Ok { .. })
            ),
        );
    }

    response
}

/// 测量专用：接收页面脚本送来的首帧标记（`HBOT_STARTUP_TRACE=1` 时才会被调用）。
///
/// 走应用命令而不是 `plugin:event|emit`：应用命令不经过 capabilities ACL，页面脚本
/// 无需任何额外权限；关闭 trace 时函数体只剩一次 `enabled()`（OnceLock 读取）。
#[tauri::command]
fn startup_mark(payload: serde_json::Value) {
    if startup_trace::enabled() {
        eprintln!("hbot-startup ev=frontend_mark payload={payload}");
    }
}

/// 项目进程快照：启动台用它显示 PID、地址、运行中/已退出（degraded）与重启入口。
///
/// 这是宿主级只读命令，不经过 active 项目的业务 WS：项目还没打开时也能看到
/// 后台仍在跑的其他项目，以及崩溃后等待重启的条目。
#[tauri::command]
async fn project_runtimes(app: AppHandle) -> serde_json::Value {
    let Some(host) = app.try_state::<Arc<DesktopHost>>() else {
        return json!({ "projects": [], "error": "桌面宿主未装配" });
    };
    let host = Arc::clone(host.inner());
    json!({
        "runtimeBin": host.runtime_bin().to_string_lossy(),
        "projects": host.project_snapshots().await,
    })
}

/// 停止一个后台项目 runtime（宿主级命令，不经过项目业务 WS）。
///
/// `stopped: false` 表示它本来就没在跑，不是错误。
#[tauri::command]
async fn project_stop(app: AppHandle, path: String) -> serde_json::Value {
    let Some(host) = app.try_state::<Arc<DesktopHost>>() else {
        return json!({ "stopped": false, "error": "桌面宿主未装配" });
    };
    let host = Arc::clone(host.inner());
    match host.stop_project(Path::new(&path)).await {
        Ok(stopped) => json!({ "stopped": stopped }),
        Err(error) => json!({ "stopped": false, "error": error.message }),
    }
}

/// 在系统文件管理器里打开 active 项目文件夹。
///
/// 只接受宿主自己的 active 项目，不让前端传任意路径；这是“查看文件”，不切换项目、
/// 不停 runtime。浏览器 dev 没有桌面壳，前端会拿到 `opened: false`。
#[tauri::command]
fn project_reveal(app: AppHandle) -> serde_json::Value {
    let Some(host) = app.try_state::<Arc<DesktopHost>>() else {
        return json!({ "opened": false, "error": "桌面宿主未装配" });
    };
    let Some(root) = host.active_project() else {
        return json!({ "opened": false, "error": "还没有打开项目" });
    };
    if project_runtime::remote_url_of_key(&root).is_some() {
        return json!({ "opened": false, "error": "远程 runtime 没有本机项目文件夹可打开" });
    }
    if !root.is_dir() {
        return json!({ "opened": false, "error": "项目文件夹不存在" });
    }
    let mut command = reveal_command(&root);
    match command.spawn() {
        Ok(_) => json!({ "opened": true }),
        Err(error) => json!({ "opened": false, "error": error.to_string() }),
    }
}

fn reveal_command(path: &Path) -> std::process::Command {
    #[cfg(target_os = "windows")]
    {
        let mut command = std::process::Command::new("explorer");
        command.arg(path);
        command
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = std::process::Command::new("open");
        command.arg(path);
        command
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(path);
        command
    }
}

/// 角色卡/世界书外部文件的上限。角色卡通常是几十 KB，PNG 卡也很少超过几 MB；
/// 32 MiB 足够挡住误选视频/镜像，同时不让 runtime 读一个无界文件。
const ROLEPLAY_TRANSFER_MAX_BYTES: u64 = 32 * 1024 * 1024;
const ROLEPLAY_IMPORT_DIR: &str = "imports";

/// 原生导入：选一个项目外文件，复制进 `<project>/imports/`，返回项目内相对路径。
///
/// 真正的角色卡解析仍由 runtime 的 `bot_roleplay_import` 做；这里只负责“把文件拿进
/// 项目”，不解析内容，也不把任意绝对路径交给业务命令。
#[tauri::command]
async fn roleplay_pick_import(app: AppHandle, kind: String) -> serde_json::Value {
    let Some(host) = app.try_state::<Arc<DesktopHost>>() else {
        return json!({ "canceled": false, "error": "桌面宿主未装配" });
    };
    let Some(root) = host.active_project() else {
        return json!({ "canceled": false, "error": "还没有打开项目" });
    };
    if project_runtime::remote_url_of_key(&root).is_some() {
        return json!({
            "canceled": false,
            "error": "远程 runtime 只能用服务器内的相对路径；本机文件选择器不可用"
        });
    }
    let (label, extensions) = match kind.as_str() {
        "card" => ("角色卡（JSON / PNG）", vec!["json", "png"]),
        "world" => ("世界书（JSON）", vec!["json"]),
        _ => return json!({ "canceled": false, "error": "未知的导入类型" }),
    };
    // 必须用异步回调 API：`blocking_pick_file` / `blocking_save_file` 在 Tauri
    // 同步命令（主线程）里会和对话框自己的消息循环互相等待，实机表现是点击后
    // 一直停在“选择中…/另存中…”。oneshot 把用户选择送回 async 命令。
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("选择要导入的文件")
        .add_filter(label, &extensions)
        .pick_file(move |file| {
            let _ = sender.send(file);
        });
    let Some(selected) = receiver.await.ok().flatten() else {
        return json!({ "canceled": true });
    };
    let source = match selected.into_path() {
        Ok(path) => path,
        Err(error) => {
            return json!({ "canceled": false, "error": format!("无法读取所选文件：{error}") });
        }
    };
    match stage_roleplay_import(&root, &kind, &source) {
        Ok((relative, bytes)) => json!({
            "canceled": false,
            "path": relative,
            "bytes": bytes,
            "source": source.display().to_string()
        }),
        Err(error) => json!({ "canceled": false, "error": error }),
    }
}

/// 把用户选中的外部文件复制进项目，返回 `/` 分隔的项目内相对路径。
fn stage_roleplay_import(root: &Path, kind: &str, source: &Path) -> Result<(String, u64), String> {
    let metadata =
        std::fs::metadata(source).map_err(|error| format!("无法读取所选文件：{error}"))?;
    if !metadata.is_file() {
        return Err("所选路径不是文件".to_owned());
    }
    if metadata.len() > ROLEPLAY_TRANSFER_MAX_BYTES {
        return Err(format!(
            "文件超过 {} MiB 上限",
            ROLEPLAY_TRANSFER_MAX_BYTES / 1024 / 1024
        ));
    }
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !match kind {
        "card" => matches!(extension.as_str(), "json" | "png"),
        "world" => extension == "json",
        _ => false,
    } {
        return Err("文件类型与导入目标不匹配".to_owned());
    }
    let directory = root.join(ROLEPLAY_IMPORT_DIR);
    std::fs::create_dir_all(&directory).map_err(|error| format!("无法创建导入目录：{error}"))?;
    let unique = uuid::Uuid::new_v4().simple().to_string();
    let name = format!("import-{}.{}", &unique[..12], extension);
    let target = directory.join(&name);
    std::fs::copy(source, &target).map_err(|error| format!("复制导入文件失败：{error}"))?;
    Ok((format!("{ROLEPLAY_IMPORT_DIR}/{name}"), metadata.len()))
}

/// 原生另存为：把 runtime 刚导出的 staging 文件复制到用户选的位置。
///
/// `source` 必须是当前项目 `exports/` 下的相对路径；宿主只读这一处，避免把命令变成
/// 任意文件复制器。目标由系统保存对话框给出，允许覆盖（Windows 自己会二次确认）。
#[tauri::command]
async fn roleplay_save_export(
    app: AppHandle,
    source: String,
    suggested_name: String,
) -> serde_json::Value {
    let Some(host) = app.try_state::<Arc<DesktopHost>>() else {
        return json!({ "canceled": false, "error": "桌面宿主未装配" });
    };
    let Some(root) = host.active_project() else {
        return json!({ "canceled": false, "error": "还没有打开项目" });
    };
    if project_runtime::remote_url_of_key(&root).is_some() {
        return json!({
            "canceled": false,
            "error": "远程 runtime 只能用服务器内的相对路径；本机保存对话框不可用"
        });
    }
    let source_path = match resolve_roleplay_export(&root, &source) {
        Ok(path) => path,
        Err(error) => return json!({ "canceled": false, "error": error }),
    };
    let metadata = match std::fs::metadata(&source_path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return json!({ "canceled": false, "error": format!("无法读取导出文件：{error}") });
        }
    };
    if !metadata.is_file() {
        return json!({ "canceled": false, "error": "导出路径不是文件" });
    }
    if metadata.len() > ROLEPLAY_TRANSFER_MAX_BYTES {
        return json!({ "canceled": false, "error": "导出文件超过 32 MiB 上限" });
    }
    let suggested = sanitize_suggested_name(&suggested_name);
    let extension = source_path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("json")
        .to_ascii_lowercase();
    let label = if extension == "png" {
        "PNG 角色卡"
    } else {
        "JSON 文件"
    };
    // 同导入：异步回调，不阻塞主线程消息循环。
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("导出到")
        // 默认落在项目 `exports/`：这是用户本来就在操作的项目目录，避免 Windows
        // 把默认目录设成 `C:\Users\Default\Documents` 这类当前账户不可写的位置。
        .set_directory(root.join("exports"))
        .set_file_name(&suggested)
        .add_filter(label, &[extension.as_str()])
        .save_file(move |file| {
            let _ = sender.send(file);
        });
    let Some(selected) = receiver.await.ok().flatten() else {
        cleanup_staging(&source_path);
        return json!({ "canceled": true });
    };
    let destination = match selected.into_path() {
        Ok(path) => path,
        Err(error) => {
            return json!({ "canceled": false, "error": format!("无法读取保存位置：{error}") });
        }
    };
    let same_file = std::fs::canonicalize(&source_path)
        .ok()
        .zip(std::fs::canonicalize(&destination).ok())
        .is_some_and(|(source, destination)| source == destination);
    if same_file {
        return json!({ "canceled": false, "error": "保存位置不能是导出暂存文件本身" });
    }
    match std::fs::copy(&source_path, &destination) {
        Ok(bytes) => {
            cleanup_staging(&source_path);
            json!({
                "canceled": false,
                "saved": true,
                "path": destination.display().to_string(),
                "bytes": bytes
            })
        }
        Err(error) => json!({ "canceled": false, "error": format!("保存失败：{error}") }),
    }
}

/// 只允许 `exports/` 下的项目内相对路径，并解析符号链接后仍须落在项目内。
fn resolve_roleplay_export(root: &Path, source: &str) -> Result<std::path::PathBuf, String> {
    let relative = Path::new(source);
    if relative.is_absolute() {
        return Err("导出源必须是项目内相对路径".to_owned());
    }
    let mut components = relative.components();
    let first_is_exports = matches!(
        components.next(),
        Some(std::path::Component::Normal(value)) if value == std::ffi::OsStr::new("exports")
    );
    if !first_is_exports {
        return Err("导出源必须位于项目 exports/ 下".to_owned());
    }
    for component in relative.components() {
        if !matches!(
            component,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        ) {
            return Err("导出源包含非法路径段".to_owned());
        }
    }
    let canonical_root =
        std::fs::canonicalize(root).map_err(|error| format!("无法解析项目根：{error}"))?;
    let canonical_source = std::fs::canonicalize(root.join(relative))
        .map_err(|error| format!("导出文件不存在：{error}"))?;
    if !canonical_source.starts_with(&canonical_root) {
        return Err("导出源越出项目目录".to_owned());
    }
    Ok(canonical_source)
}

fn cleanup_staging(path: &Path) {
    let staging = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str());
    let under_staging = path
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .is_some_and(|value| value == "exports")
        && staging == Some(".staging");
    if under_staging {
        let _ = std::fs::remove_file(path);
    }
}

fn sanitize_suggested_name(value: &str) -> String {
    let candidate = Path::new(value)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("export.json");
    let cleaned: String = candidate
        .chars()
        .map(|character| {
            if matches!(
                character,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            ) || character.is_control()
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "export.json".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// 给一个窗口起一条事件泵：项目 runtime 事件 → 窗口 [`EVENT_CHANNEL`]。
/// 每个窗口一条独立订阅（`broadcast::Receiver`），窗口关掉后接收端随任务结束释放。
/// 事件带项目根，只有**当前项目**的事件会推给窗口：切到 B 之后 A 的后台事件不会
/// 把 B 的 run 面板串成另一个项目的数据。
fn spawn_event_pump<R: Runtime>(window: tauri::WebviewWindow<R>, host: Arc<DesktopHost>) {
    let label = window.label().to_owned();
    tauri::async_runtime::spawn(async move {
        let mut receiver = host.supervisor.subscribe();

        loop {
            match receiver.recv().await {
                Ok((project, event)) => {
                    if !host.is_active(&project) {
                        continue;
                    }
                    if let Err(error) = window.emit(EVENT_CHANNEL, &event) {
                        // 窗口正在关闭时 emit 会失败，属于预期；只记日志，不中断其他窗口。
                        tracing::warn!(window = %label, %error, "推送事件失败");
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    // 订阅落后于生产速度：广播丢的是旧事件，不补发（§9.2 的流式语义）。
                    tracing::warn!(window = %label, skipped, "事件订阅落后，旧事件已丢弃");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }

        tracing::debug!(window = %label, "事件泵结束");
    });
}

/// 给当前所有窗口挂上事件泵。
///
/// Tauri 会先按 `tauri.conf.json` 建窗口再跑 `setup` 钩子，所以这里能拿到主窗口；
/// 运行时新建的窗口（M1 的多窗口/托盘菜单）需要自己调用这个组合。
fn attach_event_pumps<R: Runtime>(app: &AppHandle<R>, host: Arc<DesktopHost>) {
    let windows = app.webview_windows();

    if windows.is_empty() {
        tracing::warn!("没有窗口可推送事件：项目事件不会到 UI");
        return;
    }

    for window in windows.into_values() {
        spawn_event_pump(window, Arc::clone(&host));
    }
}

/// 启动期致命错误：先用系统对话框告诉用户，再写日志/stderr。
///
/// 不用 `tauri-plugin-dialog`：桌面壳不该为了失败路径多背一个插件依赖，而且
/// 对话框必须在"还没窗口/还不能开窗口"的时候也能弹出来。
fn report_fatal(message: &str) {
    tracing::error!(%message, "桌面壳启动失败");
    eprintln!("hbot 启动失败：{message}");
    show_error_dialog("hbot 无法启动", message);
}

/// Windows：`MessageBoxW`（无父窗口，阻塞到用户点"确定"）。
#[cfg(windows)]
pub(crate) fn show_error_dialog(title: &str, message: &str) {
    use std::os::windows::ffi::OsStrExt;

    // SAFETY: `MessageBoxW` 的声明与 user32 ABI 一致；调用时两个缓冲区都以 NUL 结尾、
    // 且在本函数内保持存活，`window` 传 NULL 表示无父窗口。
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            window: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }

    /// 红色错误图标。
    const MB_ICONERROR: u32 = 0x10;

    fn wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    let text = wide(message);
    let caption = wide(title);

    // SAFETY: 两个指针都指向 `wide` 生成的、以 NUL 结尾的 UTF-16 缓冲区，且在调用
    // 期间生存；`MessageBoxW` 只读这两个缓冲，句柄传 null 表示无父窗口，返回码忽略。
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_ICONERROR,
        );
    }
}

/// 非 Windows：没有跨平台对话框，靠 stderr 与日志（终端启动时可见）。
#[cfg(not(windows))]
pub(crate) fn show_error_dialog(title: &str, message: &str) {
    eprintln!("[{title}] {message}");
}

/// 初始化 stderr 日志。
///
/// 与 `hbot-cli` 的 `init_tracing` 同一套口径：默认 `info`，`RUST_LOG` 可覆盖。
/// 桌面进程平时没有控制台，日志主要在从终端启动（`cargo run -p hbot-desktop`）时可见；
/// 图形下真正要让人看见的失败走 [`report_fatal`] 的系统对话框，不能只靠日志。
fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

/// 仅测试用：启动期主动 panic，验证 `<data_dir>/logs/crash-*.log` 真的落盘。
///
/// 两道闸，保证普通用户（包括 release 用户）误触发不了：
///
/// 1. **编译期**：整个函数体只在 `debug_assertions` 构建里存在。release 下即使
///    环境变量写成 `1` 也不会 panic（这段代码根本不编译进去）。
/// 2. **运行期**：debug 构建里也必须显式设置 `HBOT_TEST_PANIC_ON_START=1`。
///
/// panic 消息里故意带 `api_key=sk-live-test-s6-crash-e2e-7f3a9b2c`，让
/// `scripts/verify-crash-report.ps1` 能断言报告经过了
/// `hbot_core::redact_text`（见 `crash.rs` 的 `render`）。
/// `marker=S6-CRASH-E2E` 是脚本定位这一次 panic 的稳定标记。
fn maybe_trigger_test_panic() {
    #[cfg(debug_assertions)]
    {
        if std::env::var("HBOT_TEST_PANIC_ON_START").as_deref() == Ok("1") {
            panic!(
                "HBOT_TEST_PANIC_ON_START=1：启动期自检 panic（marker=S6-CRASH-E2E；\
                 api_key=sk-live-test-s6-crash-e2e-7f3a9b2c）"
            );
        }
    }
}

/// 启动桌面壳，返回进程退出码。
///
/// 只在最外层返回 `i32`；内部的失败都变成可读错误 + 退出码 1，不做 unwrap/panic。
///
/// 顺序有三处刻意安排：
///
/// 1. **命令行请求先于一切**：`--set-autostart` / `--print-settings` 不建窗口、不开
///    SQLite，所以第一个实例正跑着时也能安全执行（不会被单实例拦下，也不需要拦）。
/// 2. **崩溃 hook 在 `Builder` 之前装**：启动期的 panic 也要留报告。
/// 3. **单实例插件第一个注册**：插件按注册顺序初始化，而插件初始化发生在配置窗口
///    创建之前（`tauri-2.12.5/src/app.rs`：先 `initialize_plugins` 再
///    `WebviewWindowBuilder::from_config`）。第二个实例在插件里就把参数交给第一个实例
///    并以 `0` 退出，**不会**再开一个 WebView、也不会再开一个数据库写入者。
pub fn run() -> i32 {
    startup_trace::point("run_enter", "");

    // 1. 命令行入口（`hbot --set-autostart on` 之类）。
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli::run_headless(&args) {
        return code;
    }
    startup_trace::point("cli_headless_done", "");

    init_tracing();
    startup_trace::point("tracing_ready", "");

    // 1.5 DPI 感知：**必须在任何窗口/WebView 创建之前**（Tauri 的窗口在 `Builder::run`
    //     里才建；`EventLoop::new` 之前还有单实例插件与崩溃 hook）。声明成 Per-Monitor V2
    //     之后 `GetMonitorInfoW` 的 `rcMonitor` 与 `CreateDCW` 抓到的位图都变成物理像素，
    //     截图坐标与 `SendInput` 坐标才在同一个空间里（否则非 100% 缩放下差一个缩放因子，
    //     这就是跨屏点击偏差的根因）。做不到就 warn 继续跑，绝不让应用起不来 ——
    //     完整说明与实测表格见 `src/dpi.rs` 顶部。
    let dpi_declaration = dpi::declare();
    startup_trace::point("dpi_declared", &dpi_declaration.summary());

    // 2. 崩溃上报：只写本机 `<data_dir>/logs/crash-*.log`，下次启动变成一条 error 日志。
    //    数据目录算法只有一份（`hbot_core::data_dir`），这里和 `setup` 用的是同一个。
    //    同时把核心预取要用的绝对路径算出来：没有绝对路径时（极端环境缺 APPDATA）
    //    退到 setup 里再用 Tauri 的 `app_data_dir`，这时不预取。
    let resolved = hbot_core::data_dir();
    let data_dir = resolved.is_absolute().then_some(resolved);
    let early_host = data_dir.clone().map(|dir| Arc::new(DesktopHost::new(dir)));
    crash::install(Some(data_dir.clone().unwrap_or_else(hbot_core::data_dir)));
    // 仅测试用的启动期 panic（debug 构建 + 显式环境变量，见函数文档）。
    maybe_trigger_test_panic();
    startup_trace::point("crash_hook_ready", "");
    startup_trace::point("builder_begin", "");

    let outcome = tauri::Builder::default()
        // 3. 单实例：第二个进程把 argv/cwd 交给第一个，然后自己 exit(0)。
        //    回调里"把已有窗口带到前台"就是用户能感知到的全部效果。
        //    隐藏入口 `--tray-action <id>` 也走这条通道：第二个进程把 argv 交过来，
        //    这里把它翻译成与真实菜单点击完全相同的 `MenuAction` 再派发。
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(raw) = cli::tray_action_from_args(&argv) {
                let id = shell::menu_id_for_cli(&raw);
                shell::dispatch_menu_action(app, shell::handle_menu(&id), "cli", id.0.as_str());
                return;
            }
            tracing::info!("检测到第二次启动，把已有窗口带到前台");
            shell::show_main_window(app);
        }))
        // 原生文件选择器由宿主 Rust 侧调用；WebView 不直接拿 dialog 权限。
        .plugin(tauri_plugin_dialog::init())
        // 项目 runtime 由 `project_open` 按需拉起；启动阶段不再打开任何业务库。
        .invoke_handler(tauri::generate_handler![
            dispatch,
            startup_mark,
            project_runtimes,
            project_stop,
            project_reveal,
            roleplay_pick_import,
            roleplay_save_export
        ])
        .on_menu_event(shell::on_menu_event)
        .on_tray_icon_event(|app, event| shell::on_tray_icon_event(app, &event))
        .on_page_load(|webview, payload| {
            if !startup_trace::enabled() {
                return;
            }
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                startup_trace::point("page_load_finished", "");
                if let Err(error) = webview.eval(STARTUP_MARK_SCRIPT) {
                    eprintln!("hbot-startup ev=page_mark_eval_failed message={error}");
                }
            }
        })
        .setup(move |app| {
            startup_trace::point("setup_enter", "");
            let handle = app.handle().clone();

            // 主窗口已经存在（`tauri.conf.json` 的配置窗口在 `setup` 之前建），这里量一次
            // 窗口级 DPI 作为"声明真的生效了"的证据：`GetDpiForWindow` + 该窗口的 DPI 上下文。
            dpi::log_window_dpi(&handle);

            // 数据目录必须与 `hbot serve` / `hbot replay` 一致，否则同一个产品
            // 的桌面端和后台端会各开一个库（`%APPDATA%\hbot` vs
            // `%APPDATA%\com.hbot.app`）。算法只有一份，在 `hbot_core::paths`。
            let data_dir = match data_dir.clone() {
                Some(dir) => dir,
                None => {
                    // 连 HOME/APPDATA 都读不到的极端环境才走 Tauri 的兜底，
                    // 并明确记日志——这不是正常路径（也不会预取核心）。
                    let resolved = hbot_core::data_dir();
                    tracing::warn!(
                        fallback = %resolved.display(),
                        "环境变量里没有用户目录，改用 Tauri 的应用数据目录"
                    );
                    match handle.path().app_data_dir() {
                        Ok(dir) => {
                            tracing::warn!(data_dir = %dir.display(), "已切换到 Tauri 应用数据目录");
                            dir
                        }
                        Err(error) => {
                            let message = format!("无法确定应用数据目录：{error}");
                            report_fatal(&message);
                            return Err(message.into());
                        }
                    }
                }
            };
            tracing::info!(data_dir = %data_dir.display(), "桌面壳数据目录");
            if startup_trace::enabled() {
                startup_trace::point(
                    "data_dir_resolved",
                    &format!("data_dir={}", data_dir.display()),
                );
            }

            // 测量专用：收前端首帧标记（`STARTUP_MARK_SCRIPT` 通过 plugin:event|emit 发出）。
            // 这条路径只在 `HBOT_STARTUP_TRACE=1` 时执行。
            if startup_trace::enabled() {
                // `AppHandle::listen` 返回 `EventId`（u32）而不是 `Result`；Tauri 2.12
                // 里没有可失败的分支。AppHandle 级监听器随应用存活，不需要 unlisten。
                let _event_id = app.handle().listen(STARTUP_MARK_EVENT, |event| {
                    eprintln!("hbot-startup ev=frontend_mark payload={}", event.payload());
                });
            }

            let host = match early_host {
                Some(host) => host,
                None => Arc::new(DesktopHost::new(data_dir.clone())),
            };
            app.manage(Arc::clone(&host));
            // 壳层“可用”的时刻：项目 runtime 还没起，但命令通道已经能接受
            // `app_info` / `project_open`。保留 `core_ready` 这个探针事件名。
            startup_trace::point("core_ready", "");
            startup_trace::point("host_managed", "");

            // 托盘菜单、关窗到托盘、退出按钮。托盘图标本身由 `tauri.conf.json` 的
            // `app.trayIcon` 在 `Builder::build()` 里建好，这里只挂菜单。
            let prefs = settings::DesktopSettings::load(&data_dir);
            startup_trace::point("settings_loaded", "");
            reconcile_autostart(&prefs, &data_dir);
            startup_trace::point("autostart_reconciled", "");
            if let Err(error) = shell::install(&handle, prefs, data_dir.clone()) {
                // 托盘装不上不该让应用起不来，但这意味着关窗行为可能不对 —— 必须留痕。
                tracing::error!(%error, "托盘/关窗行为安装失败");
            }
            startup_trace::point("shell_installed", "");

            // 事件泵立刻挂上（不需要等 AppState）：项目 runtime 起来后的事件
            // 会经 supervisor 的汇聚通道到这里；active 过滤在泵里做。
            attach_event_pumps(&handle, Arc::clone(&host));
            startup_trace::point("event_pumps_ready", "");

            // 崩溃报告：A 路线下宿主没有全局业务库，崩溃摘要只落 stderr + 文件；
            // 不再写“运行数据共享库”。文件保留，下一次启动会把摘要打出来。
            let report_dir = data_dir;
            tauri::async_runtime::spawn(async move {
                crash::report_pending(report_dir).await;
            });

            startup_trace::point("setup_exit", "");
            Ok(())
        })
        .run(tauri::generate_context!());

    match outcome {
        Ok(()) => 0,
        Err(error) => {
            report_fatal(&format!("桌面运行失败：{error}"));
            1
        }
    }
}

/// 让"偏好文件"与"系统里的实际自启项"一致。
///
/// 两个方向都用**事实**作准，不做单边覆盖：
///
/// - 系统里开着、偏好说关 → 把偏好改成开（并落盘）。这是升级/重装后最常见的情况：
///   注册表项还在，而 `desktop.json` 是新建的默认值。此时**不删系统项** —— 用户
///   上次明确开过，静默删掉才是更大的意外。
/// - 偏好说开、系统里没有 → 重新写系统项（用户手工清过注册表或换了安装路径）。
///   写失败就把偏好改回关，避免"勾选亮着却不起作用"。
fn reconcile_autostart(prefs: &settings::DesktopSettings, data_dir: &Path) {
    let system = autostart::current();
    match (prefs.autostart, system) {
        (false, autostart::AutostartState::Enabled) => {
            tracing::info!("系统里已有自启项，偏好文件说关；以系统为准改偏好为开");
            let adopted = settings::DesktopSettings {
                autostart: true,
                ..*prefs
            };
            if let Err(error) = adopted.save(data_dir) {
                tracing::warn!(%error, "把自启偏好改成开失败");
            }
        }
        (true, autostart::AutostartState::Disabled) => {
            tracing::info!("偏好说开机自启，但系统里没有；重新写入");
            if let Err(error) = autostart::set_enabled(true) {
                tracing::warn!(%error, "重写自启项失败，偏好改回关");
                let disabled = settings::DesktopSettings {
                    autostart: false,
                    ..*prefs
                };
                if let Err(save_error) = disabled.save(data_dir) {
                    tracing::warn!(%save_error, "把自启偏好改回关也失败了");
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbot_rpc::AppInfo;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// 临时目录：仓库不引 `tempfile`（它不在 workspace 依赖里），照
    /// `crates/hbot-rpc/src/app/test_support.rs` 的写法自己来。
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let seq = SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "hbot-desktop-test-{label}-{}-{seq}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("测试要能建临时目录");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[tokio::test]
    async fn app_info_does_not_open_a_global_database() {
        let dir = TempDir::new("app-info");
        let data_dir = dir.path().join("data");
        let host = DesktopHost::new(data_dir.clone());

        let response = dispatch_on(&host, Command::AppInfo).await;
        let data = match response {
            Response::Ok { data } => data.expect("AppInfo 必须带 data"),
            Response::Error { error } => panic!("AppInfo 不该失败：{error:?}"),
        };

        let info: AppInfo = serde_json::from_value(data).expect("data 应是 AppInfo");
        assert_eq!(info.name, "hbot");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.platform, std::env::consts::OS);
        assert_eq!(
            Path::new(&info.data_dir),
            data_dir,
            "dataDir 是宿主级目录，不是项目库"
        );
        assert!(
            !data_dir.join("hbot.db").exists(),
            "A 路线下桌面壳不能再打开全局业务库"
        );
    }

    /// 没有打开项目时，普通命令必须报 -32002，而不是偷偷造一个全局库。
    #[tokio::test]
    async fn commands_without_a_project_return_32002() {
        let dir = TempDir::new("no-project");
        let host = DesktopHost::new(dir.path().join("data"));

        let command = Command::FileDelete {
            path: "notes.txt".to_string(),
            to_trash: false,
        };

        match dispatch_on(&host, command).await {
            Response::Error { error } => {
                assert_eq!(error.code, -32002);
                assert!(
                    error.message.contains("没有打开的项目"),
                    "错误消息应说明先打开项目，实际 {}",
                    error.message
                );
            }
            other => panic!("没有项目时不能返回成功，否则 UI 会当成空结果：{other:?}"),
        }
    }

    /// 应用级数据目录不可写也不影响 `app_info`：启动不再依赖 SQLite 打开。
    #[tokio::test]
    async fn app_info_works_even_when_the_data_dir_is_not_a_directory() {
        let dir = TempDir::new("not-ready");
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"x").expect("占位文件必须能写");

        let host = DesktopHost::new(blocker);
        match dispatch_on(&host, Command::AppInfo).await {
            Response::Ok { data } => {
                let info: AppInfo =
                    serde_json::from_value(data.expect("AppInfo 必须带 data")).expect("AppInfo");
                assert_eq!(info.name, "hbot");
            }
            other => panic!("AppInfo 不该依赖数据目录可打开，实际 {other:?}"),
        }
    }

    /// 真进程：打开两个项目后必须有两个独立 runtime、两份项目库，
    /// 且宿主数据目录里**没有**全局 `hbot.db`。切项目不能杀掉前一个。
    ///
    /// 依赖 `target/debug/hbot(.exe)`（`cargo test --workspace --tests` 会先构建
    /// `hbot-cli` 的 bin）。单独跑 `-p hbot-desktop` 且没构建过时跳过并说明。
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn opens_two_project_runtimes_without_a_global_database() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest.join("../../target/debug").join(if cfg!(windows) {
            "hbot.exe"
        } else {
            "hbot"
        });
        let Ok(runtime) = std::fs::canonicalize(&runtime) else {
            eprintln!(
                "跳过：没找到 {}，先 cargo build -p hbot-cli",
                runtime.display()
            );
            return;
        };

        let dir = TempDir::new("two-projects");
        let data_dir = dir.path().join("data");
        let project_a = dir.path().join("project-a");
        let project_b = dir.path().join("project-b");
        std::fs::create_dir_all(&project_a).expect("建项目 A");
        std::fs::create_dir_all(&project_b).expect("建项目 B");

        let host = DesktopHost::with_runtime_binary(data_dir.clone(), runtime);

        for project in [&project_a, &project_b] {
            match dispatch_on(
                &host,
                Command::ProjectOpen {
                    path: project.to_string_lossy().into_owned(),
                },
            )
            .await
            {
                Response::Ok { .. } => {}
                other => panic!("打开 {} 失败：{other:?}", project.display()),
            }
            assert!(
                project.join(".hbot").join("hbot.db").is_file(),
                "项目库必须落在项目自己的 .hbot 里：{}",
                project.display()
            );
        }

        // 切到 B 之后 A 仍在跑：两个项目可同时存活。
        let running = host.running_projects().await;
        assert_eq!(running.len(), 2, "切项目不能杀掉前一个 runtime");
        let roots: Vec<_> = running.iter().map(|info| info.root.clone()).collect();
        let canonical_a = std::fs::canonicalize(&project_a).expect("规范化 A");
        let canonical_b = std::fs::canonicalize(&project_b).expect("规范化 B");
        assert!(roots.contains(&canonical_a), "{roots:?}");
        assert!(roots.contains(&canonical_b), "{roots:?}");
        assert!(
            running
                .iter()
                .all(|info| info.pid > 0 && info.memory_bytes > 0),
            "每个 runtime 都要有 PID 与真实内存：{running:?}"
        );
        assert!(
            !data_dir.join("hbot.db").exists(),
            "宿主数据目录不能再出现全局业务库"
        );

        match dispatch_on(&host, Command::BotList).await {
            Response::Ok { data } => {
                let bots: Vec<hbot_rpc::BotSummary> =
                    serde_json::from_value(data.expect("bot_list 必须带 data"))
                        .expect("data 应是 BotSummary 数组");
                assert!(bots.is_empty(), "新项目应为空：{bots:?}");
            }
            other => panic!("bot_list 应转发到 active 项目，实际 {other:?}"),
        }

        // 后台项目可以单独停掉；停 active 会清空 active（UI 必须重新打开）。
        assert!(
            host.stop_project(&project_a).await.expect("停 A"),
            "A 正在跑"
        );
        assert_eq!(host.running_projects().await.len(), 1, "只停 A，B 必须还在");
        assert!(
            host.stop_project(&project_b).await.expect("停 B"),
            "B 正在跑"
        );
        assert!(
            host.running_projects().await.is_empty(),
            "退出后项目进程表必须清空"
        );
        assert_eq!(host.active_project(), None, "停掉 active 后必须清空指针");

        host.shutdown_all().await;
    }

    /// 项目 runtime 崩溃后不能从列表里消失：启动台要看到 degraded + 原因，并能重启。
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn crashed_project_is_reported_as_degraded_and_can_restart() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest.join("../../target/debug").join(if cfg!(windows) {
            "hbot.exe"
        } else {
            "hbot"
        });
        let Ok(runtime) = std::fs::canonicalize(&runtime) else {
            eprintln!(
                "跳过：没找到 {}，先 cargo build -p hbot-cli",
                runtime.display()
            );
            return;
        };

        let dir = TempDir::new("degraded-project");
        let data_dir = dir.path().join("data");
        let project = dir.path().join("project");
        std::fs::create_dir_all(&project).expect("建项目");
        let host = DesktopHost::with_runtime_binary(data_dir, runtime);

        match dispatch_on(
            &host,
            Command::ProjectOpen {
                path: project.to_string_lossy().into_owned(),
            },
        )
        .await
        {
            Response::Ok { .. } => {}
            other => panic!("打开项目失败：{other:?}"),
        }

        let handle = host
            .supervisor
            .ensure_project(&project)
            .await
            .expect("项目 runtime 在跑");
        let old_pid = handle.info().pid;
        handle.kill_for_test();
        drop(handle);

        let mut degraded = None;
        for _ in 0..40 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            if let Some(info) = host
                .project_snapshots()
                .await
                .into_iter()
                .find(|info| !info.alive && info.last_error.is_some())
            {
                degraded = Some(info);
                break;
            }
        }
        let degraded = degraded.expect("崩溃必须留下 degraded 条目");
        assert_eq!(degraded.pid, old_pid);
        assert!(
            degraded
                .last_error
                .as_deref()
                .unwrap_or("")
                .contains("已退出"),
            "degraded 必须带退出原因：{degraded:?}"
        );
        assert!(
            host.running_projects().await.is_empty(),
            "degraded 不算运行中"
        );

        // 重启走同一条 project_open：清理死条目并重新拉起，PID 必须变化。
        match dispatch_on(
            &host,
            Command::ProjectOpen {
                path: project.to_string_lossy().into_owned(),
            },
        )
        .await
        {
            Response::Ok { .. } => {}
            other => panic!("重启项目失败：{other:?}"),
        }
        let restarted = host.project_snapshots().await;
        assert_eq!(restarted.len(), 1, "{restarted:?}");
        assert!(restarted[0].alive, "重启后必须是 running：{restarted:?}");
        assert_ne!(restarted[0].pid, old_pid, "必须是新进程");

        host.shutdown_all().await;
    }

    /// 同时开 8 个项目：验证“七八个项目各自一个 runtime”不是口号。
    ///
    /// 每个项目都要有独立 `.hbot/hbot.db`、独立 PID；宿主 data_dir 不能出现全局库。
    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn eight_project_runtimes_run_together() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest.join("../../target/debug").join(if cfg!(windows) {
            "hbot.exe"
        } else {
            "hbot"
        });
        let Ok(runtime) = std::fs::canonicalize(&runtime) else {
            eprintln!(
                "跳过：没找到 {}，先 cargo build -p hbot-cli",
                runtime.display()
            );
            return;
        };

        let dir = TempDir::new("eight-projects");
        let data_dir = dir.path().join("data");
        let host = DesktopHost::with_runtime_binary(data_dir.clone(), runtime);

        let mut projects = Vec::new();
        for index in 0..8 {
            let project = dir.path().join(format!("project-{index}"));
            std::fs::create_dir_all(&project).expect("建项目目录");
            match dispatch_on(
                &host,
                Command::ProjectOpen {
                    path: project.to_string_lossy().into_owned(),
                },
            )
            .await
            {
                Response::Ok { .. } => {}
                other => panic!("打开第 {index} 个项目失败：{other:?}"),
            }
            assert!(
                project.join(".hbot").join("hbot.db").is_file(),
                "第 {index} 个项目缺自己的库"
            );
            projects.push(project);
        }

        let running = host.running_projects().await;
        assert_eq!(running.len(), 8, "8 个项目必须各有 runtime：{running:?}");
        let pids: std::collections::HashSet<u32> = running.iter().map(|info| info.pid).collect();
        assert_eq!(pids.len(), 8, "PID 必须互不相同：{running:?}");
        assert!(
            running.iter().all(|info| info.memory_bytes > 0),
            "每个 runtime 都要采到真实内存：{running:?}"
        );
        assert!(
            !data_dir.join("hbot.db").exists(),
            "8 个项目跑起来后宿主仍不能出现全局业务库"
        );

        host.shutdown_all().await;
        assert!(host.running_projects().await.is_empty());
        assert_eq!(projects.len(), 8);
    }

    /// 8 个项目长时压测：每个项目一个 `local` bot，持续注入消息，
    /// 检查吞吐、队列深度、内存峰值、崩溃与退出清理。
    ///
    /// 默认 30 秒；`HBOT_SOAK_SECONDS` / `HBOT_SOAK_INTERVAL_MS` 可调。
    /// 必须手动跑：
    /// `cargo test -p hbot-desktop eight_project_runtimes_sustain_message_load -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    #[ignore = "长时压测；默认 30s，手动带 --ignored 运行"]
    async fn eight_project_runtimes_sustain_message_load() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest.join("../../target/debug").join(if cfg!(windows) {
            "hbot.exe"
        } else {
            "hbot"
        });
        let Ok(runtime) = std::fs::canonicalize(&runtime) else {
            eprintln!(
                "跳过：没找到 {}，先 cargo build -p hbot-cli",
                runtime.display()
            );
            return;
        };

        let seconds: u64 = std::env::var("HBOT_SOAK_SECONDS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(30);
        let interval_ms: u64 = std::env::var("HBOT_SOAK_INTERVAL_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(250);
        assert!(seconds > 0, "HBOT_SOAK_SECONDS 必须大于 0");
        assert!(interval_ms >= 50, "HBOT_SOAK_INTERVAL_MS 不能低于 50");
        let estimated_per_project = seconds.saturating_mul(1000).saturating_div(interval_ms);
        assert!(
            estimated_per_project <= 900,
            "logs_tail 单次上限 1000；缩短时长或加大间隔（estimated={estimated_per_project}）"
        );

        let dir = TempDir::new("soak-eight");
        let data_dir = dir.path().join("data");
        let host = DesktopHost::with_runtime_binary(data_dir, runtime);
        let outcome = soak_eight_projects(
            &host,
            dir.path(),
            seconds,
            std::time::Duration::from_millis(interval_ms),
        )
        .await;
        host.shutdown_all().await;

        match outcome {
            Ok(report) => println!(
                "[soak] 8 projects {}s: injected={} replies={} pids={:?} mem_start={:.1}MiB mem_peak={:.1}MiB mem_end={:.1}MiB queue_peak={} cpu_peak={:.1}% db={:?}",
                report.elapsed_sec,
                report.injected,
                report.replies,
                report.pids,
                report.memory_start as f64 / 1_048_576.0,
                report.memory_peak as f64 / 1_048_576.0,
                report.memory_end as f64 / 1_048_576.0,
                report.queue_peak,
                report.cpu_peak,
                report.db_bytes,
            ),
            Err(error) => panic!("8 项目长时压测失败：{error}"),
        }
    }

    /// 长时压测的实现：建 8 个独立项目、各起一个 `local` bot，再按固定间隔注入。
    ///
    /// 返回前会主动停掉所有项目并核对进程表为空；失败路径由调用方 `shutdown_all` 兜底。
    async fn soak_eight_projects(
        host: &DesktopHost,
        parent: &Path,
        seconds: u64,
        interval: std::time::Duration,
    ) -> Result<SoakReport, String> {
        use hbot_core::ConversationId;
        use serde_json::Value;

        let mut projects = Vec::with_capacity(8);
        let mut bot_ids = Vec::with_capacity(8);
        let mut conversation_ids = Vec::with_capacity(8);
        let mut db_bytes = Vec::with_capacity(8);

        for index in 0..8 {
            let (project, bot_id) = write_soak_project(parent, index)?;
            soak_open(host, &project).await?;
            let db = project.join(".hbot").join("hbot.db");
            if !db.is_file() {
                return Err(format!("第 {index} 个项目没有自己的库：{}", db.display()));
            }

            soak_ok(
                host,
                Command::BotStart { bot_id },
                &format!("第 {index} 个项目 bot_start"),
            )
            .await?;

            let data = soak_data(
                host,
                Command::BotConversations { bot_id },
                &format!("第 {index} 个项目 bot_conversations"),
            )
            .await?;
            let conversations = data
                .as_array()
                .ok_or_else(|| format!("第 {index} 个项目 bot_conversations 不是数组：{data}"))?;
            let text = conversations
                .first()
                .and_then(|row| row.get("conversationId"))
                .and_then(Value::as_str)
                .ok_or_else(|| format!("第 {index} 个项目没有 local 试跑会话：{data}"))?;
            conversation_ids.push(
                text.parse::<ConversationId>()
                    .map_err(|error| format!("第 {index} 个项目会话 id 非法：{error}"))?,
            );

            db_bytes.push(soak_db_bytes(&project));
            bot_ids.push(bot_id);
            projects.push(project);
        }

        let initial = host.project_snapshots().await;
        if initial.len() != 8 {
            return Err(format!(
                "应有 8 个项目 runtime，实际 {}：{initial:?}",
                initial.len()
            ));
        }
        if !initial.iter().all(|info| info.alive) {
            return Err(format!("有项目 runtime 启动后不活：{initial:?}"));
        }
        let pids: Vec<u32> = initial.iter().map(|info| info.pid).collect();
        let unique_pids: std::collections::HashSet<u32> = pids.iter().copied().collect();
        if unique_pids.len() != 8 {
            return Err(format!("8 个项目 PID 必须互不相同：{pids:?}"));
        }
        if initial.iter().any(|info| info.memory_bytes == 0) {
            return Err(format!("有项目 runtime 没采到真实内存：{initial:?}"));
        }
        if host.data_dir.join("hbot.db").exists() {
            return Err("宿主数据目录出现了全局业务库".to_owned());
        }

        let memory_start: u64 = initial.iter().map(|info| info.memory_bytes).sum();
        let mut memory_peak = memory_start;
        let mut queue_peak = 0u64;
        let mut cpu_peak = 0f32;
        let mut sent = vec![0u64; 8];
        let mut seq = 0u64;
        let load_started = std::time::Instant::now();
        let mut next_sample = load_started + std::time::Duration::from_secs(2);

        while load_started.elapsed() < std::time::Duration::from_secs(seconds) {
            for (index, project) in projects.iter().enumerate() {
                soak_open(host, project).await?;
                soak_ok(
                    host,
                    Command::BotInject {
                        bot_id: bot_ids[index],
                        conversation_id: conversation_ids[index],
                        text: format!("soak-{index}-{seq}-{}", "x".repeat(40)),
                    },
                    &format!("第 {index} 个项目 bot_inject"),
                )
                .await?;
                sent[index] += 1;
            }
            seq += 1;

            if std::time::Instant::now() >= next_sample {
                let snapshots = host.project_snapshots().await;
                if snapshots.len() != 8 || !snapshots.iter().all(|info| info.alive) {
                    return Err(format!("压测中项目 runtime 掉线：{snapshots:?}"));
                }
                memory_peak = memory_peak.max(snapshots.iter().map(|info| info.memory_bytes).sum());
                cpu_peak = cpu_peak.max(
                    snapshots
                        .iter()
                        .map(|info| info.cpu_percent)
                        .fold(0.0f32, f32::max),
                );

                for (index, project) in projects.iter().enumerate() {
                    soak_open(host, project).await?;
                    let runtime = soak_data(
                        host,
                        Command::BotRuntime {
                            bot_id: bot_ids[index],
                        },
                        &format!("第 {index} 个项目 bot_runtime"),
                    )
                    .await?;
                    let depth = runtime
                        .get("queueDepth")
                        .and_then(Value::as_u64)
                        .ok_or_else(|| format!("第 {index} 个项目缺 queueDepth：{runtime}"))?;
                    queue_peak = queue_peak.max(depth);
                }
                println!(
                    "[soak] t={:.1}s sent={} queue_peak={queue_peak} mem_peak={:.1}MiB",
                    load_started.elapsed().as_secs_f64(),
                    sent.iter().sum::<u64>(),
                    memory_peak as f64 / 1_048_576.0,
                );
                next_sample = std::time::Instant::now() + std::time::Duration::from_secs(2);
            }

            tokio::time::sleep(interval).await;
        }

        // 等队列排空，并核对每个项目的 `[reply]` 行数不少于注入数。
        // 每个项目默认只跑 240 条，远低于 logs_tail 的 1000 上限。
        let drain_started = std::time::Instant::now();
        let mut replies = vec![0usize; 8];
        loop {
            let mut all_done = true;
            for (index, project) in projects.iter().enumerate() {
                soak_open(host, project).await?;
                let logs = soak_data(
                    host,
                    Command::LogsTail {
                        bot_id: Some(bot_ids[index]),
                        limit: 1000,
                    },
                    &format!("第 {index} 个项目 logs_tail"),
                )
                .await?;
                let rows = logs
                    .as_array()
                    .ok_or_else(|| format!("第 {index} 个项目 logs_tail 不是数组：{logs}"))?;
                replies[index] = rows
                    .iter()
                    .filter(|row| {
                        row.get("line")
                            .and_then(Value::as_str)
                            .is_some_and(|line| line.starts_with("[reply] "))
                    })
                    .count();
                if replies[index] < sent[index] as usize {
                    all_done = false;
                }

                let runtime = soak_data(
                    host,
                    Command::BotRuntime {
                        bot_id: bot_ids[index],
                    },
                    &format!("第 {index} 个项目 bot_runtime（收尾）"),
                )
                .await?;
                let depth = runtime
                    .get("queueDepth")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("第 {index} 个项目收尾缺 queueDepth：{runtime}"))?;
                queue_peak = queue_peak.max(depth);
                if depth != 0 {
                    all_done = false;
                }
            }

            if all_done {
                break;
            }
            if drain_started.elapsed() > std::time::Duration::from_secs(30) {
                return Err(format!(
                    "30s 内没有排空：sent={sent:?} replies={replies:?} queue_peak={queue_peak}"
                ));
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }

        let end = host.project_snapshots().await;
        if end.len() != 8 || !end.iter().all(|info| info.alive) {
            return Err(format!("收尾前项目 runtime 不完整：{end:?}"));
        }
        let memory_end: u64 = end.iter().map(|info| info.memory_bytes).sum();

        for (index, project) in projects.iter().enumerate() {
            match host.stop_project(project).await {
                Ok(true) => {}
                Ok(false) => return Err(format!("第 {index} 个项目本来就没在跑，压测期间已退出")),
                Err(error) => {
                    return Err(format!(
                        "停第 {index} 个项目失败：{} ({})",
                        error.message, error.code
                    ));
                }
            }
        }
        if !host.running_projects().await.is_empty() {
            return Err("停完所有项目后 running_projects 仍非空".to_owned());
        }
        if !host.project_snapshots().await.is_empty() {
            return Err("停完所有项目后仍有 degraded 条目".to_owned());
        }
        if host.data_dir.join("hbot.db").exists() {
            return Err("宿主数据目录出现了全局业务库".to_owned());
        }

        Ok(SoakReport {
            pids,
            injected: sent.iter().sum(),
            replies: replies.iter().sum(),
            elapsed_sec: load_started.elapsed().as_secs_f64(),
            memory_start,
            memory_peak,
            memory_end,
            queue_peak,
            cpu_peak,
            db_bytes,
        })
    }

    struct SoakReport {
        pids: Vec<u32>,
        injected: u64,
        replies: usize,
        elapsed_sec: f64,
        memory_start: u64,
        memory_peak: u64,
        memory_end: u64,
        queue_peak: u64,
        cpu_peak: f32,
        db_bytes: Vec<u64>,
    }

    async fn soak_open(host: &DesktopHost, project: &Path) -> Result<(), String> {
        soak_ok(
            host,
            Command::ProjectOpen {
                path: project.to_string_lossy().into_owned(),
            },
            &format!("project_open {}", project.display()),
        )
        .await
    }

    async fn soak_ok(host: &DesktopHost, command: Command, what: &str) -> Result<(), String> {
        match dispatch_on(host, command).await {
            Response::Ok { .. } => Ok(()),
            Response::Error { error } => {
                Err(format!("{what}：{}（{}）", error.message, error.code))
            }
        }
    }

    async fn soak_data(
        host: &DesktopHost,
        command: Command,
        what: &str,
    ) -> Result<serde_json::Value, String> {
        match dispatch_on(host, command).await {
            Response::Ok { data: Some(data) } => Ok(data),
            Response::Ok { data: None } => Err(format!("{what}：缺少 data")),
            Response::Error { error } => {
                Err(format!("{what}：{}（{}）", error.message, error.code))
            }
        }
    }

    /// 项目库当前占用：主库 + WAL + SHM。
    ///
    /// 刚写入时数据往往还在 WAL，只看 `hbot.db` 会把“真有消息”误报成 4 KiB 空库。
    fn soak_db_bytes(project: &Path) -> u64 {
        let hbot = project.join(".hbot");
        ["hbot.db", "hbot.db-wal", "hbot.db-shm"]
            .iter()
            .filter_map(|name| std::fs::metadata(hbot.join(name)).ok())
            .map(|metadata| metadata.len())
            .sum()
    }

    /// 写一个最小可跑的 `local` 项目：清单 + 登记 + 回显 handler。
    fn write_soak_project(
        parent: &Path,
        index: usize,
    ) -> Result<(PathBuf, hbot_core::BotId), String> {
        let project = parent.join(format!("project-{index}"));
        std::fs::create_dir_all(project.join("src"))
            .map_err(|error| format!("建项目 {index} 目录失败：{error}"))?;

        let bot_text = format!("00000000-0000-4000-8000-{index:012}");
        let bot_id = bot_text
            .parse::<hbot_core::BotId>()
            .map_err(|error| format!("bot id 非法：{error}"))?;
        let manifest = serde_json::json!({
            "name": format!("soak-{index}"),
            "entry": "src/main.ts",
            "platform": { "kind": "local" },
            "limits": { "handlerMs": 2000, "heapMb": 32 }
        });
        let bots = serde_json::json!({
            "bots": [{
                "id": bot_text,
                "name": format!("soak-{index}"),
                "platform": "local"
            }]
        });
        std::fs::write(
            project.join("hbot.json"),
            serde_json::to_vec_pretty(&manifest)
                .map_err(|error| format!("序列化 hbot.json 失败：{error}"))?,
        )
        .map_err(|error| format!("写 hbot.json 失败：{error}"))?;
        std::fs::write(
            project.join("bots.json"),
            serde_json::to_vec_pretty(&bots)
                .map_err(|error| format!("序列化 bots.json 失败：{error}"))?,
        )
        .map_err(|error| format!("写 bots.json 失败：{error}"))?;
        std::fs::write(
            project.join("src").join("main.ts"),
            "import { defineBot, reply } from 'hbot';\n\
             export default defineBot({\n\
               async onMessage(ctx) {\n\
                 const text = (ctx.text ?? '').trim();\n\
                 if (text.length === 0) return;\n\
                 reply('ok:' + text);\n\
               },\n\
             });\n",
        )
        .map_err(|error| format!("写 main.ts 失败：{error}"))?;

        Ok((project, bot_id))
    }

    /// 远程 runtime：宿主不是 spawn 本地子进程，而是用 `WsClient` 连已有服务端的
    /// `/ws`，把普通命令（这里用 `bot_list`）原样转发。
    ///
    /// 用真实 `hbot serve` 起在 loopback，读就绪行拿端口；不 mock WS 帧。
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn connects_a_remote_runtime_and_forwards_commands() {
        use tokio::io::{AsyncBufReadExt, BufReader};

        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest.join("../../target/debug").join(if cfg!(windows) {
            "hbot.exe"
        } else {
            "hbot"
        });
        let Ok(runtime) = std::fs::canonicalize(&runtime) else {
            eprintln!(
                "跳过：没找到 {}，先 cargo build -p hbot-cli",
                runtime.display()
            );
            return;
        };

        let dir = TempDir::new("remote-runtime");
        let project = dir.path().join("project");
        std::fs::create_dir_all(&project).expect("建远程项目目录");
        let token = "desktop-remote-loopback-token";

        let mut child = tokio::process::Command::new(&runtime)
            .arg("serve")
            .arg("--bind")
            .arg("127.0.0.1:0")
            .arg("--project")
            .arg(&project)
            .arg("--token")
            .arg(token)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("启动远程 hbot serve");

        let stdout = child.stdout.take().expect("就绪行走 stdout");
        let mut lines = BufReader::new(stdout).lines();
        let ready = tokio::time::timeout(std::time::Duration::from_secs(20), lines.next_line())
            .await
            .expect("20s 内必须拿到就绪行")
            .expect("读就绪行")
            .expect("就绪行不能为空");
        let ready: serde_json::Value = serde_json::from_str(&ready).expect("就绪行是 JSON");
        let addr = ready["addr"]
            .as_str()
            .expect("就绪行必须带 addr")
            .to_owned();

        let host = DesktopHost::new(dir.path().join("data"));
        let url = format!("http://{addr}/ws");
        let response = dispatch_on(
            &host,
            Command::ProjectConnectRemote {
                url: url.clone(),
                token: token.to_owned(),
            },
        )
        .await;
        let root = match response {
            Response::Ok { data } => {
                let result: ProjectOpenResult =
                    serde_json::from_value(data.expect("远程连接必须带 data")).expect("形状");
                PathBuf::from(result.path)
            }
            other => panic!("连接远程 runtime 失败：{other:?}"),
        };
        assert_eq!(
            root,
            project_runtime::remote_key(&format!("ws://{addr}/ws"))
        );
        assert_eq!(
            host.active_project().as_deref(),
            Some(root.as_path()),
            "连接成功后 active 必须是远程连接键"
        );
        let known = host.supervisor.known().await;
        assert_eq!(
            known.len(),
            1,
            "只应有一条远程 runtime，不能偷偷 spawn 本地进程"
        );
        assert_eq!(
            known[0].remote_url.as_deref(),
            Some(format!("ws://{addr}/ws").as_str())
        );
        assert_eq!(known[0].pid, 0, "远程连接没有本地子进程 PID");
        assert!(known[0].alive);

        // “切到”一个已连接的远程项目只切 active，不重连、不 spawn 新进程。
        match dispatch_on(
            &host,
            Command::ProjectOpen {
                path: root.to_string_lossy().into_owned(),
            },
        )
        .await
        {
            Response::Ok { data } => {
                let reopened: ProjectOpenResult =
                    serde_json::from_value(data.expect("切回远程项目必须带 data")).expect("形状");
                assert_eq!(PathBuf::from(reopened.path), root);
            }
            other => panic!("切回已连接的远程项目失败：{other:?}"),
        }

        // 普通命令真的走远程 WS；`bot_list` 在刚建的空项目里应是空数组而不是错误。
        match dispatch_on(&host, Command::BotList).await {
            Response::Ok { data } => {
                let value = data.expect("bot_list 必须带 data");
                assert!(value.is_array(), "bot_list 应回数组，实际 {value}");
            }
            other => panic!("远程命令转发失败：{other:?}"),
        }

        // 由服务端侧断线（不是用户 stop）：保持连接参数，下一次命令自动重连。
        let _ = child.start_kill();
        let _ = child.wait().await;
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;

        let mut restarted = tokio::process::Command::new(&runtime)
            .arg("serve")
            .arg("--bind")
            .arg(&addr)
            .arg("--project")
            .arg(&project)
            .arg("--token")
            .arg(token)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("重启远程 hbot serve");
        let stdout = restarted.stdout.take().expect("重启后 stdout");
        let mut lines = BufReader::new(stdout).lines();
        let ready = tokio::time::timeout(std::time::Duration::from_secs(20), lines.next_line())
            .await
            .expect("重启 20s 内必须就绪")
            .expect("读重启就绪行")
            .expect("重启就绪行不能为空");
        let ready: serde_json::Value = serde_json::from_str(&ready).expect("重启就绪 JSON");
        assert_eq!(ready["addr"].as_str(), Some(addr.as_str()));

        // 模拟桌面重启：新宿主只拿到同一个 data_dir，没有进程内 token；凭据应从
        // 加密文件恢复，project_open 自动重连，而不是要求用户重新填 token。
        let rebooted = DesktopHost::new(dir.path().join("data"));
        let saved = rebooted.project_snapshots().await;
        assert!(
            saved
                .iter()
                .any(|info| info.root == root && info.saved && !info.alive),
            "重启后的宿主应把已保存的远程连接标成 saved：{saved:?}"
        );
        match dispatch_on(
            &rebooted,
            Command::ProjectOpen {
                path: root.to_string_lossy().into_owned(),
            },
        )
        .await
        {
            Response::Ok { data } => {
                let reopened: ProjectOpenResult =
                    serde_json::from_value(data.expect("重启后自动重连必须带 data")).expect("形状");
                assert_eq!(PathBuf::from(reopened.path), root);
            }
            other => panic!("重启后从保存凭据自动重连失败：{other:?}"),
        }
        match dispatch_on(&rebooted, Command::BotList).await {
            Response::Ok { data } => {
                let value = data.expect("重启重连后的 bot_list 必须带 data");
                assert!(
                    value.is_array(),
                    "重启重连后的 bot_list 应回数组，实际 {value}"
                );
            }
            other => panic!("重启重连后的远程命令失败：{other:?}"),
        }
        assert!(
            rebooted
                .stop_project(&root)
                .await
                .expect("停止重启宿主连接")
        );
        let after_forget = DesktopHost::new(dir.path().join("data"));
        assert!(
            after_forget
                .project_snapshots()
                .await
                .iter()
                .all(|info| info.root != root || !info.saved),
            "用户停止远程连接后必须忘记保存的凭据"
        );

        match dispatch_on(&host, Command::BotList).await {
            Response::Ok { data } => {
                let value = data.expect("重连后的 bot_list 必须带 data");
                assert!(value.is_array(), "重连后的 bot_list 应回数组，实际 {value}");
            }
            other => panic!("断线后自动重连失败：{other:?}"),
        }
        assert!(
            host.supervisor
                .remote_runtime(&root)
                .await
                .expect("自动重连后必须仍能找到同一 key")
                .is_alive(),
            "自动重连后的 runtime 必须是活连接"
        );

        // 用户明确 stop 远程连接后，不再自动重连，必须明确报错。
        match host.stop_project(&root).await {
            Ok(true) => {}
            other => panic!("停止远程连接应返回 true：{other:?}"),
        }
        match dispatch_on(&host, Command::BotList).await {
            Response::Error { error } => assert_eq!(error.code, -32002),
            other => panic!("用户停止远程后必须报错而不是自动重连：{other:?}"),
        }

        let _ = restarted.start_kill();
        let _ = restarted.wait().await;
    }

    /// 远程地址只接受 ws/wss（http/https 自动换协议），其余 scheme 明确拒绝而不是
    /// 交给 `tokio-tungstenite` 猜。
    #[test]
    fn remote_urls_are_normalized_to_ws() {
        assert_eq!(
            project_runtime::normalize_remote_url(" https://bot.example.com/ws/ ").expect("https"),
            "wss://bot.example.com/ws"
        );
        assert_eq!(
            project_runtime::normalize_remote_url("ws://127.0.0.1:8787/").expect("ws"),
            "ws://127.0.0.1:8787"
        );
        assert!(project_runtime::normalize_remote_url("ftp://bot.example.com").is_err());
        assert!(project_runtime::normalize_remote_url("   ").is_err());
        assert!(project_runtime::normalize_remote_url("ws://").is_err());
    }

    /// 通道名是协议常量（§9.2 改名 = 协议变更），钉住它防止静默漂移。
    #[test]
    fn event_channel_is_the_documented_protocol_name() {
        assert_eq!(EVENT_CHANNEL, "hbot://event");
    }

    #[test]
    fn stages_an_external_card_into_project_imports() {
        let project = TempDir::new("roleplay-stage");
        let outside = TempDir::new("roleplay-stage-source");
        let source = outside.path().join("英雄卡.PNG");
        std::fs::write(&source, b"\x89PNG\r\n\x1a\nfake").expect("写测试卡");
        let (relative, bytes) =
            stage_roleplay_import(project.path(), "card", &source).expect("PNG 角色卡应能暂存");
        assert!(relative.starts_with("imports/import-"));
        assert!(relative.ends_with(".png"));
        assert_eq!(bytes, 12);
        let staged = project.path().join(&relative);
        assert_eq!(
            std::fs::read(staged).expect("读暂存文件"),
            b"\x89PNG\r\n\x1a\nfake"
        );
    }

    #[test]
    fn rejects_import_extensions_that_do_not_match_the_target() {
        let project = TempDir::new("roleplay-stage-reject");
        let outside = TempDir::new("roleplay-stage-reject-source");
        let source = outside.path().join("world.png");
        std::fs::write(&source, b"not a world book").expect("写测试文件");
        let error = stage_roleplay_import(project.path(), "world", &source)
            .expect_err("世界书不能导入 PNG");
        assert!(error.contains("不匹配"));
    }

    #[test]
    fn export_source_must_stay_under_project_exports() {
        let project = TempDir::new("roleplay-export-scope");
        std::fs::create_dir_all(project.path().join("exports/.staging")).expect("建导出目录");
        std::fs::write(project.path().join("exports/.staging/card.json"), b"{}").expect("写导出");
        std::fs::create_dir_all(project.path().join("other")).expect("建其他目录");
        std::fs::write(project.path().join("other/card.json"), b"{}").expect("写其他文件");

        assert!(resolve_roleplay_export(project.path(), "exports/.staging/card.json").is_ok());
        assert!(resolve_roleplay_export(project.path(), "../outside.json").is_err());
        assert!(resolve_roleplay_export(project.path(), "other/card.json").is_err());
        assert!(resolve_roleplay_export(project.path(), "exports/../../outside.json").is_err());
    }

    #[test]
    fn cleanup_only_removes_files_under_export_staging() {
        let project = TempDir::new("roleplay-cleanup");
        let staging = project.path().join("exports/.staging/card.json");
        std::fs::create_dir_all(staging.parent().expect("staging 目录")).expect("建目录");
        std::fs::write(&staging, b"{}").expect("写文件");
        cleanup_staging(&staging);
        assert!(!staging.exists());

        let kept = project.path().join("exports/card.json");
        std::fs::write(&kept, b"{}").expect("写普通导出");
        cleanup_staging(&kept);
        assert!(kept.exists());
    }
}
