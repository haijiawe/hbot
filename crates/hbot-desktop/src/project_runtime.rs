//! 项目 runtime 进程管理器（A 路线 P2）。
//!
//! 桌面壳不再是“窗口 + 进程内 AppState”。它只保留应用级数据目录、项目进程表和
//! 当前项目指针；每个项目是一个 `hbot serve --project <root>` 子进程：
//!
//! ```text
//! 桌面壳 ── spawn ──> hbot serve --project A ── 打开 <A>/.hbot/hbot.db
//!    │                    │
//!    │                    └── WebSocket（127.0.0.1:0 + token）── 命令 / 事件
//!    └── 同一时刻可持有多个项目 runtime；切项目只换 active，不杀旧进程
//! ```
//!
//! ## 不代理 host API
//!
//! 每个 runtime 在自己的进程里直接执行 `ctx.kv` / `ctx.sql` / `ctx.ai` / `ctx.send`；
//! 桌面只做项目进程的启停、命令转发、事件汇聚和 UI。跨项目共享的只有插件/能力包，
//! 不是运行数据。
//!
//! ## 认证与就绪
//!
//! token 经环境变量 `HBOT_TOKEN` 传给子进程，不出现在命令行参数里；stdout 只读
//! [`READY_JSON`] 那一行，stderr 逐行转进 tracing。认证帧与 `hbot serve` 的协议一致：
//! 第一帧必须是 `{"jsonrpc":"2.0","id":1,"method":"auth","params":{"token":"…"}}`。

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use hbot_core::HbotError;
use hbot_rpc::{ApiError, Command, Event, Response};
use serde_json::{Value, json};
use sysinfo::{Pid, System};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::process::{Child, Command as ProcessCommand};
use tokio::sync::{Mutex, broadcast, mpsc, oneshot};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};

use crate::remote_store::RemoteCredentialStore;

/// 子进程写出的就绪行类型。
pub(crate) const READY_JSON: &str = "ready";

/// 等待 ready 行的上限。`hbot serve` 正常在几百毫秒内就绪；超过这个时间说明
/// 子进程卡在迁移/端口/配置上，继续等只会让 UI 永远转圈。
const READY_TIMEOUT: Duration = Duration::from_secs(20);

/// 单条 RPC 的等待上限。子进程崩溃/断线时请求必须失败，不能永远挂住 UI。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

/// 在飞 RPC：id → 等待该响应的 oneshot。
type PendingReplies = Arc<std::sync::Mutex<HashMap<u64, oneshot::Sender<Result<Value, ApiError>>>>>;

/// 项目 runtime 进程表 + 项目事件汇聚。
pub(crate) struct ProjectSupervisor {
    /// 应用级数据目录；只放 `project-create/` 这类宿主临时状态，不放项目业务库。
    data_dir: PathBuf,
    /// 远程连接凭据；token 加密落盘，用于应用重启后重连。
    remote_credentials: RemoteCredentialStore,
    /// 当前在跑的项目 runtime；key 是规范化后的项目根。
    projects: Mutex<HashMap<PathBuf, Arc<ProjectRuntime>>>,
    /// 所有项目的事件汇聚。事件带项目根，桌面按 active 过滤后再推给窗口。
    events: broadcast::Sender<(PathBuf, Event)>,
    /// 可执行文件路径（`HBOT_RUNTIME_BIN` 覆盖，默认当前 exe 同目录的 `hbot`）。
    runtime_bin: PathBuf,
    /// 项目进程指标采样器；只用于 UI 的 PID/CPU/内存，不参与业务读写。
    metrics: std::sync::Mutex<System>,
    /// 宿主生命周期绑定：宿主被强杀时由内核收掉所有项目 runtime，避免孤儿占着库。
    /// `None` = 当前平台创建失败；此时拒绝启动任何项目 runtime（fail-closed）。
    runtime_job: Option<crate::runtime_job::RuntimeJob>,
}

impl ProjectSupervisor {
    /// 用应用级数据目录构造；不打开任何数据库。
    pub(crate) fn new(data_dir: PathBuf) -> Self {
        let (events, _) = broadcast::channel(2048);
        let remote_credentials = RemoteCredentialStore::load(&data_dir);
        Self {
            data_dir,
            remote_credentials,
            projects: Mutex::new(HashMap::new()),
            events,
            runtime_bin: runtime_binary(),
            metrics: std::sync::Mutex::new(System::new()),
            runtime_job: Self::create_runtime_job(),
        }
    }

    /// 测试专用：显式指定 runtime 可执行文件，避免依赖 `target/debug` 的同级布局。
    #[cfg(test)]
    pub(crate) fn with_runtime_bin(data_dir: PathBuf, runtime_bin: PathBuf) -> Self {
        let (events, _) = broadcast::channel(2048);
        let remote_credentials = RemoteCredentialStore::load(&data_dir);
        Self {
            data_dir,
            remote_credentials,
            projects: Mutex::new(HashMap::new()),
            events,
            runtime_bin,
            metrics: std::sync::Mutex::new(System::new()),
            runtime_job: Self::create_runtime_job(),
        }
    }

    fn create_runtime_job() -> Option<crate::runtime_job::RuntimeJob> {
        match crate::runtime_job::RuntimeJob::create() {
            Ok(job) => Some(job),
            Err(error) => {
                // 不 panic：窗口/设置仍可用；但打开项目会 fail-closed（见 ensure_project）。
                tracing::error!(%error, "创建项目 runtime 的宿主生命周期 Job 失败");
                None
            }
        }
    }

    /// 订阅所有项目的事件；调用方按项目根过滤。
    pub(crate) fn subscribe(&self) -> broadcast::Receiver<(PathBuf, Event)> {
        self.events.subscribe()
    }

    /// 项目 runtime 的可执行文件路径（测试/诊断用）。
    pub(crate) fn runtime_bin(&self) -> &Path {
        &self.runtime_bin
    }

    /// 确保项目 runtime 在跑；已存在且活着就直接复用。
    ///
    /// 项目目录必须是已存在的目录：不在这里 `create_dir_all`，否则打错路径会
    /// 悄悄变成一个空项目（与 CLI `--project` 同一条判据）。
    pub(crate) async fn ensure_project(
        &self,
        project: &Path,
    ) -> Result<Arc<ProjectRuntime>, HbotError> {
        if !project.is_dir() {
            return Err(HbotError::invalid(format!(
                "项目目录不存在或不是目录：{}",
                project.display()
            )));
        }
        let root = std::fs::canonicalize(project).map_err(|error| {
            HbotError::internal(format!("规范化项目根 {} 失败：{error}", project.display()))
        })?;

        let mut projects = self.projects.lock().await;
        if let Some(runtime) = projects.get(&root) {
            if runtime.is_alive() {
                return Ok(Arc::clone(runtime));
            }
            // 崩溃残留：先移除旧句柄，再重新拉起。新进程沿用项目自己的库，
            // SQLite 的 WAL 会在启动时恢复。
            warn!(project = %root.display(), "项目 runtime 已退出，重新拉起");
            projects.remove(&root);
        }

        let job = self.runtime_job.as_ref().ok_or_else(|| {
            HbotError::internal(
                "宿主生命周期 Job 不可用：拒绝启动项目 runtime（宿主被强杀会留下孤儿写者）",
            )
        })?;
        let runtime = Arc::new(
            ProjectRuntime::spawn(
                root.clone(),
                self.runtime_bin.clone(),
                self.events.clone(),
                job,
            )
            .await
            .map_err(|error| HbotError::internal(error.to_string()))?,
        );
        projects.insert(root, Arc::clone(&runtime));
        Ok(runtime)
    }

    /// 只在跑的项目快照（测试用；UI 走 `known` 以显示崩溃后的 degraded 行）。
    #[cfg(test)]
    pub(crate) async fn running(&self) -> Vec<ProjectRuntimeInfo> {
        let mut infos = self.known().await;
        infos.retain(|runtime| runtime.alive);
        infos
    }

    /// 进程表里的全部项目（含已崩溃、等待重启的 degraded 条目）。
    ///
    /// 崩溃条目必须留给 UI 显示“已退出 + 原因 + 重启”，不能在 `ensure_project`
    /// 被下一次命令调用之前悄悄消失。真正停掉项目（`stop_project`）仍从表里删除。
    pub(crate) async fn known(&self) -> Vec<ProjectRuntimeInfo> {
        let mut infos: Vec<ProjectRuntimeInfo> = {
            let projects = self.projects.lock().await;
            projects.values().map(|runtime| runtime.info()).collect()
        };

        // 已保存但当前没有连接的远程项目也要出现在 UI 里，否则桌面重启后用户只能
        // 从“最近项目”碰运气；这里把它们标成 saved，打开时走 reconnect_remote。
        for url in self.remote_credentials.urls() {
            let key = remote_key(&url);
            if infos.iter().any(|info| info.root == key) {
                continue;
            }
            infos.push(ProjectRuntimeInfo {
                root: key,
                pid: 0,
                addr: SocketAddr::from(([0, 0, 0, 0], 0)),
                alive: false,
                last_error: Some("已保存远程连接；打开时自动重连".to_owned()),
                cpu_percent: 0.0,
                memory_bytes: 0,
                remote_url: Some(url),
                saved: true,
            });
        }

        // 采样失败不影响“项目在跑”这个事实：CPU/内存回 0，UI 显示 — 而不是隐藏行。
        match self.metrics.lock() {
            Ok(mut system) => {
                system.refresh_processes();
                for info in &mut infos {
                    // 远程连接没有本地 PID：不能拿 pid 0 去采样 "System Idle Process"
                    // 并把它的 CPU/内存挂到远程项目上。
                    if !info.alive || info.pid == 0 {
                        continue;
                    }
                    if let Some(process) = system.process(Pid::from_u32(info.pid)) {
                        info.cpu_percent = process.cpu_usage();
                        info.memory_bytes = process.memory();
                    }
                }
            }
            Err(error) => warn!(%error, "项目进程指标采样器锁已损坏"),
        }

        infos.sort_by(|left, right| left.root.cmp(&right.root));
        infos
    }

    /// 创建一个新项目。
    ///
    /// 新项目目录还不存在，不能直接 `serve --project`（CLI 会拒绝）。这里临时起一个
    /// **不带项目**的 runtime，用同一套 `project_create` 命令写脚手架，成功后立刻
    /// 收掉临时进程；随后由调用方 `ensure_project` 拉起真正的项目 runtime。
    pub(crate) async fn create_project(
        &self,
        path: &str,
        name: &str,
        template: Option<String>,
        preset: Option<String>,
    ) -> Result<hbot_rpc::ProjectSummary, HbotError> {
        let temp_dir = self
            .data_dir
            .join("project-create")
            .join(format!("{}", uuid::Uuid::new_v4().simple()));
        let job = self.runtime_job.as_ref().ok_or_else(|| {
            HbotError::internal(
                "宿主生命周期 Job 不可用：拒绝启动临时 runtime（宿主被强杀会留下孤儿）",
            )
        })?;
        let runtime = ProjectRuntime::spawn_for_create(
            temp_dir.clone(),
            self.runtime_bin.clone(),
            self.events.clone(),
            job,
        )
        .await
        .map_err(|error| HbotError::internal(error.to_string()))?;

        let result = runtime
            .client()
            .request(&Command::ProjectCreate {
                path: path.to_owned(),
                name: name.to_owned(),
                template,
                preset,
            })
            .await;

        runtime.shutdown().await;
        if temp_dir.exists()
            && let Err(error) = tokio::fs::remove_dir_all(&temp_dir).await
        {
            warn!(dir = %temp_dir.display(), %error, "清理 project-create 临时目录失败");
        }

        let value = result.map_err(|error| HbotError::internal(error.message))?;
        let summary: hbot_rpc::ProjectSummary = serde_json::from_value(value).map_err(|error| {
            HbotError::internal(format!("project_create 返回的项目摘要无法解析：{error}"))
        })?;
        Ok(summary)
    }

    /// 停掉一个项目 runtime；没在跑也算成功（幂等）。
    ///
    /// 与 `ensure_project` 用同一个规范化根做 key；不会碰项目磁盘上的任何数据。
    pub(crate) async fn stop_project(&self, project: &Path) -> Result<bool, HbotError> {
        let root = if let Some(remote) = remote_url_of_key(project) {
            // 远程项目没有本地目录：key 已经是 `remote://…`，不能做 canonicalize。
            let _ = remote;
            project.to_path_buf()
        } else {
            std::fs::canonicalize(project).map_err(|error| {
                HbotError::invalid(format!("规范化项目根 {} 失败：{error}", project.display()))
            })?
        };
        let runtime = self.projects.lock().await.remove(&root);
        // 用户显式停止远程项目 = 断开并忘记凭据，避免下次点最近项目又悄悄连回去。
        let forgot = match remote_url_of_key(&root) {
            Some(url) => match self.remote_credentials.forget(&url) {
                Ok(forgot) => forgot,
                Err(error) => {
                    warn!(remote = %url, %error, "断开远程项目时清除凭据失败");
                    false
                }
            },
            None => false,
        };
        match runtime {
            Some(runtime) => {
                runtime.shutdown().await;
                Ok(true)
            }
            None => Ok(forgot),
        }
    }

    /// 连接一个已经在跑的服务端 runtime（不 spawn、不读本地项目目录）。
    ///
    /// key 是 `remote://<url>`：它同时是项目表里的身份、事件过滤用的项目根，
    /// 以及 UI 里 `project_runtimes` 的快照字段。同一个 URL 重复连接会复用现有连接。
    pub(crate) async fn connect_remote(
        &self,
        url: &str,
        token: &str,
    ) -> Result<Arc<ProjectRuntime>, HbotError> {
        let url = normalize_remote_url(url)?;
        if token.trim().is_empty() {
            return Err(HbotError::invalid("连接远程 runtime 失败：token 不能为空"));
        }
        let key = remote_key(&url);
        let mut projects = self.projects.lock().await;
        if let Some(runtime) = projects.get(&key) {
            if runtime.is_alive() {
                return Ok(Arc::clone(runtime));
            }
            warn!(remote = %url, "远程项目 runtime 连接已断开，重新连接");
            projects.remove(&key);
        }
        let runtime = Arc::new(
            ProjectRuntime::connect_remote(url.clone(), token.to_owned(), self.events.clone())
                .await
                .map_err(|error| HbotError::internal(error.to_string()))?,
        );
        projects.insert(key, Arc::clone(&runtime));
        // 连接成功才保存；加密/写盘失败不影响本次连接，只少一次重启后的自动恢复。
        if let Err(error) = self.remote_credentials.remember(&url, token) {
            warn!(remote = %url, %error, "远程连接成功，但凭据保存失败");
        }
        Ok(runtime)
    }

    /// 按连接键查找一个远程 runtime（普通命令转发用；不重新连接）。
    pub(crate) async fn remote_runtime(&self, key: &Path) -> Option<Arc<ProjectRuntime>> {
        let projects = self.projects.lock().await;
        projects
            .get(key)
            .filter(|runtime| runtime.is_alive())
            .cloned()
    }

    /// 远程断线重连（同一进程内）与桌面重启后的首次重连。
    ///
    /// 进程内优先复用 `ProjectRuntime` 里的 URL/token；如果项目表里没有这条连接
    /// （应用刚重启），再从加密凭据文件按 `remote://` key 取回。并发调用由
    /// `connect_remote` 的 projects 锁串行化：第一个成功插入后，后到的调用直接复用。
    pub(crate) async fn reconnect_remote(&self, key: &Path) -> Option<Arc<ProjectRuntime>> {
        let (url, token) = {
            let projects = self.projects.lock().await;
            if let Some(runtime) = projects.get(key) {
                (runtime.remote_url.clone()?, runtime.remote_token.clone()?)
            } else {
                let url = remote_url_of_key(key)?;
                let token = self.remote_credentials.token(&url)?;
                (url, token)
            }
        };
        match self.connect_remote(&url, &token).await {
            Ok(runtime) => {
                info!(remote = %url, "远程项目断线后已自动重连");
                Some(runtime)
            }
            Err(error) => {
                warn!(remote = %url, %error, "远程项目自动重连失败");
                None
            }
        }
    }

    /// 停掉所有项目 runtime（应用退出路径；正常 Tauri 退出时 `Drop` 也会兜底）。
    pub(crate) async fn shutdown_all(&self) {
        let runtimes: Vec<Arc<ProjectRuntime>> = {
            let mut projects = self.projects.lock().await;
            projects.drain().map(|(_, runtime)| runtime).collect()
        };
        for runtime in runtimes {
            runtime.shutdown().await;
        }
    }
}

impl Drop for ProjectSupervisor {
    fn drop(&mut self) {
        // `Drop` 不能 await：只发 kill 信号，交给 `kill_on_drop(true)` 与操作系统收尾。
        // 正常应用退出会先走 `shutdown_all()`，这是进程被强杀/异常退出时的兜底。
        if let Ok(projects) = self.projects.try_lock() {
            for runtime in projects.values() {
                runtime.kill_now();
            }
        }
    }
}

/// 项目 runtime 的只读快照（P3 的启动台/项目列表数据源）。
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(crate) struct ProjectRuntimeInfo {
    /// 规范化后的项目根。
    pub root: PathBuf,
    /// 子进程 PID（`hbot serve` 就绪行里的值）。
    pub pid: u32,
    /// TCP 监听地址。
    pub addr: SocketAddr,
    /// 是否还活着。
    pub alive: bool,
    /// 进程退出原因（`alive == false` 时给 UI 显示；正常停止的项目会从表里移除）。
    pub last_error: Option<String>,
    /// 进程 CPU 百分比（sysinfo 语义：单核 100% = 一个核跑满）。
    pub cpu_percent: f32,
    /// resident memory（字节）。
    pub memory_bytes: u64,
    /// 非空 = 这是一个远程 runtime，值是操作者填的 `ws(s)://` 地址。
    pub remote_url: Option<String>,
    /// `true` = 只有保存的凭据，当前没有活的进程/连接；打开时会自动重连。
    pub saved: bool,
}

/// 一个正在跑的项目 runtime。
pub(crate) struct ProjectRuntime {
    root: PathBuf,
    pid: u32,
    addr: SocketAddr,
    client: WsClient,
    child: Arc<std::sync::Mutex<Option<Child>>>,
    alive: Arc<AtomicBool>,
    /// 崩溃/被动退出的原因；正常 `shutdown` 不写，因为它会由调用方从表里移除。
    exit_reason: Arc<std::sync::Mutex<Option<String>>>,
    /// 停止文件：创建它 = 请求 runtime 走 Ctrl-C 同一条优雅收尾路径。
    /// 远程 runtime 为 `None`（不能写对端的文件系统）。
    stop_file: Option<PathBuf>,
    /// 非空 = 远程 runtime 的地址；本地子进程为 `None`。
    remote_url: Option<String>,
    /// 远程 runtime 的认证 token；只在当前进程内保存，不落盘。
    remote_token: Option<String>,
}

impl ProjectRuntime {
    /// 为已有项目起 `hbot serve --project <root>`。
    async fn spawn(
        root: PathBuf,
        runtime_bin: PathBuf,
        events: broadcast::Sender<(PathBuf, Event)>,
        job: &crate::runtime_job::RuntimeJob,
    ) -> anyhow::Result<Self> {
        let token = new_token();
        let stop_file = root.join(".hbot").join("desktop.stop");
        // 上一次异常退出可能留下停止文件；不清掉会让新进程一起来就退出。
        match std::fs::remove_file(&stop_file) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(path = %stop_file.display(), %error, "清理旧停止文件失败"),
        }
        let mut command = ProcessCommand::new(&runtime_bin);
        command
            .arg("serve")
            .arg("--bind")
            .arg("127.0.0.1:0")
            .arg("--project")
            .arg(&root)
            .arg("--stop-file")
            .arg(&stop_file)
            // token 只走环境变量：命令行参数会被同机其他进程看到。
            .env("HBOT_TOKEN", &token)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        Self::finish_spawn(command, root, events, token, stop_file, job).await
    }

    /// 为一个**尚未创建**的项目起临时 runtime（只用于 `project_create`）。
    async fn spawn_for_create(
        data_dir: PathBuf,
        runtime_bin: PathBuf,
        events: broadcast::Sender<(PathBuf, Event)>,
        job: &crate::runtime_job::RuntimeJob,
    ) -> anyhow::Result<Self> {
        let token = new_token();
        let stop_file = data_dir.join("project-create.stop");
        let _ = std::fs::remove_file(&stop_file);
        let mut command = ProcessCommand::new(&runtime_bin);
        command
            .arg("serve")
            .arg("--bind")
            .arg("127.0.0.1:0")
            .arg("--data-dir")
            .arg(&data_dir)
            .arg("--stop-file")
            .arg(&stop_file)
            .env("HBOT_TOKEN", &token)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // 临时 runtime 没有项目根；事件归属用临时目录，不会推给 active 项目。
        Self::finish_spawn(command, data_dir, events, token, stop_file, job).await
    }

    async fn finish_spawn(
        mut command: ProcessCommand,
        event_root: PathBuf,
        events: broadcast::Sender<(PathBuf, Event)>,
        token: String,
        stop_file: PathBuf,
        job: &crate::runtime_job::RuntimeJob,
    ) -> anyhow::Result<Self> {
        let mut child = command.spawn().map_err(|error| {
            anyhow::anyhow!(
                "启动项目 runtime 失败（{}）：{error}",
                command.as_std().get_program().to_string_lossy()
            )
        })?;

        // 必须赶在 ready 之前进 job：否则“已就绪但宿主恰好被强杀”仍会留孤儿。
        if let Err(error) = job.assign(&child) {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(anyhow::anyhow!(
                "把项目 runtime 加入宿主 Job 失败，拒绝启动（防止孤儿写库）：{error}"
            ));
        }

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("项目 runtime 没有 stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow::anyhow!("项目 runtime 没有 stderr"))?;

        let project_for_log = event_root.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                debug!(project = %project_for_log.display(), line, "项目 runtime stderr");
            }
        });

        let (addr, pid) = match read_ready(stdout).await {
            Ok(ready) => ready,
            Err(error) => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                return Err(error);
            }
        };

        let client = match WsClient::connect(addr, &token, event_root.clone(), events).await {
            Ok(client) => client,
            Err(error) => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                return Err(anyhow::anyhow!("连接项目 runtime 的 WS 失败：{error}"));
            }
        };

        let child = Arc::new(std::sync::Mutex::new(Some(child)));
        let alive = Arc::new(AtomicBool::new(true));
        let exit_reason = Arc::new(std::sync::Mutex::new(None));
        let monitor_child = Arc::clone(&child);
        let monitor_alive = Arc::clone(&alive);
        let monitor_reason = Arc::clone(&exit_reason);
        let monitor_root = event_root.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let status = {
                    let mut child = match monitor_child.lock() {
                        Ok(child) => child,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    match child.as_mut() {
                        Some(child) => child.try_wait(),
                        None => break,
                    }
                };
                match status {
                    Ok(Some(status)) => {
                        monitor_alive.store(false, Ordering::SeqCst);
                        set_exit_reason(
                            &monitor_reason,
                            format!("项目 runtime 进程已退出（{status}）"),
                        );
                        warn!(project = %monitor_root.display(), ?status, "项目 runtime 已退出");
                        break;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        monitor_alive.store(false, Ordering::SeqCst);
                        set_exit_reason(
                            &monitor_reason,
                            format!("检查项目 runtime 进程状态失败：{error}"),
                        );
                        warn!(project = %monitor_root.display(), %error, "检查项目 runtime 状态失败");
                        break;
                    }
                }
            }
        });

        info!(project = %event_root.display(), pid, %addr, "项目 runtime 已就绪");
        Ok(Self {
            root: event_root,
            pid,
            addr,
            client,
            child,
            alive,
            exit_reason,
            stop_file: Some(stop_file),
            remote_url: None,
            remote_token: None,
        })
    }

    /// 连接一个已在运行的 `hbot serve`，不持有子进程。
    async fn connect_remote(
        url: String,
        token: String,
        events: broadcast::Sender<(PathBuf, Event)>,
    ) -> anyhow::Result<Self> {
        let root = remote_key(&url);
        let client = WsClient::connect_url(&url, &token, root.clone(), events).await?;
        info!(remote = %url, "远程项目 runtime 已连接");
        Ok(Self {
            root,
            pid: 0,
            addr: SocketAddr::from(([0, 0, 0, 0], 0)),
            client,
            child: Arc::new(std::sync::Mutex::new(None)),
            alive: Arc::new(AtomicBool::new(true)),
            exit_reason: Arc::new(std::sync::Mutex::new(None)),
            stop_file: None,
            remote_url: Some(url),
            remote_token: Some(token),
        })
    }

    /// 规范化后的项目根。
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// WS 客户端。
    pub(crate) fn client(&self) -> &WsClient {
        &self.client
    }

    /// 是否还活着。
    pub(crate) fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst) && !self.client.is_closed()
    }

    /// 快照。
    pub(crate) fn info(&self) -> ProjectRuntimeInfo {
        let last_error = self
            .exit_reason
            .lock()
            .map(|reason| reason.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone());
        ProjectRuntimeInfo {
            root: self.root.clone(),
            pid: self.pid,
            addr: self.addr,
            alive: self.is_alive(),
            last_error,
            cpu_percent: 0.0,
            memory_bytes: 0,
            remote_url: self.remote_url.clone(),
            saved: false,
        }
    }

    /// 收掉这个 runtime：先写停止文件让 `hbot serve` 走 Ctrl-C 同一条优雅收尾，
    /// 超时才强杀（临时 runtime 的创建流程也走这里）。
    pub(crate) async fn shutdown(&self) {
        self.alive.store(false, Ordering::SeqCst);

        // 远程连接只断开本端；对端 `hbot serve` 的生命周期由服务器操作者管理。
        let Some(stop_file) = self.stop_file.as_ref() else {
            return;
        };

        if let Err(error) = std::fs::write(stop_file, b"stop") {
            tracing::warn!(path = %stop_file.display(), %error, "写停止文件失败，将强杀");
        }

        let deadline = tokio::time::Instant::now() + SHUTDOWN_TIMEOUT;
        loop {
            let status = {
                let mut child = match self.child.lock() {
                    Ok(child) => child,
                    Err(poisoned) => poisoned.into_inner(),
                };
                match child.as_mut() {
                    Some(child) => child.try_wait(),
                    None => break,
                }
            };
            match status {
                Ok(Some(_)) => break,
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, "等待项目 runtime 退出失败，将强杀");
                    break;
                }
            }
            if tokio::time::Instant::now() >= deadline {
                tracing::warn!(
                    "项目 runtime 未在 {}s 内优雅退出，强杀",
                    SHUTDOWN_TIMEOUT.as_secs()
                );
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }

        let child = {
            let mut child = match self.child.lock() {
                Ok(child) => child,
                Err(poisoned) => poisoned.into_inner(),
            };
            child.take()
        };
        if let Some(mut child) = child {
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
        if let Some(stop_file) = self.stop_file.as_ref() {
            let _ = std::fs::remove_file(stop_file);
        }
    }

    /// 同步发 kill（`Drop`/进程退出兜底）。
    fn kill_now(&self) {
        self.alive.store(false, Ordering::SeqCst);
        if let Ok(mut child) = self.child.lock()
            && let Some(child) = child.as_mut()
        {
            let _ = child.start_kill();
        }
    }

    /// 测试专用：模拟运行时崩溃（强杀子进程，不写停止文件）。
    #[cfg(test)]
    pub(crate) fn kill_for_test(&self) {
        self.kill_now();
    }
}

impl Drop for ProjectRuntime {
    fn drop(&mut self) {
        self.kill_now();
    }
}

/// 等项目 runtime 优雅退出的上限。
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

/// 远程 WS 建连上限；避免服务端不可达时命令一直挂着。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// 读 `hbot serve` 的 ready 行。
async fn read_ready(stdout: tokio::process::ChildStdout) -> anyhow::Result<(SocketAddr, u32)> {
    let mut lines = BufReader::new(stdout).lines();
    let deadline = tokio::time::Instant::now() + READY_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            anyhow::bail!("等待项目 runtime 就绪超时（{}s）", READY_TIMEOUT.as_secs());
        }
        let line = match timeout(remaining, lines.next_line()).await {
            Ok(Ok(Some(line))) => line,
            Ok(Ok(None)) => anyhow::bail!("项目 runtime 在写出 ready 行之前就退出了"),
            Ok(Err(error)) => anyhow::bail!("读取项目 runtime stdout 失败：{error}"),
            Err(_) => anyhow::bail!("等待项目 runtime 就绪超时（{}s）", READY_TIMEOUT.as_secs()),
        };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            debug!(line, "项目 runtime 非 JSON stdout");
            continue;
        };
        if value.get("type").and_then(Value::as_str) != Some(READY_JSON) {
            continue;
        }
        let addr = value
            .get("addr")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow::anyhow!("ready 行缺 addr：{line}"))?;
        let addr: SocketAddr = addr
            .parse()
            .map_err(|error| anyhow::anyhow!("ready 行 addr 非法（{addr}）：{error}"))?;
        let pid = value
            .get("pid")
            .and_then(Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok())
            .unwrap_or_else(std::process::id);
        return Ok((addr, pid));
    }
}

/// 项目 runtime 的 WS 客户端：一条写任务、一条读任务、按 JSON-RPC id 配对响应。
pub(crate) struct WsClient {
    tx: mpsc::Sender<String>,
    pending: PendingReplies,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
}

impl WsClient {
    /// 连接并完成 auth 握手。
    async fn connect(
        addr: SocketAddr,
        token: &str,
        event_root: PathBuf,
        events: broadcast::Sender<(PathBuf, Event)>,
    ) -> anyhow::Result<Self> {
        Self::connect_url(&format!("ws://{addr}"), token, event_root, events).await
    }

    /// 连接任意 `ws://` / `wss://` 地址并完成 auth 握手。
    ///
    /// `wss://` 由 tokio-tungstenite 的 rustls 后端完成证书校验；证书不匹配直接失败，
    /// 没有“跳过校验”的开关。`hbot serve` 自身只监听明文，生产部署应由反向代理终结 TLS。
    async fn connect_url(
        url: &str,
        token: &str,
        event_root: PathBuf,
        events: broadcast::Sender<(PathBuf, Event)>,
    ) -> anyhow::Result<Self> {
        let (mut socket, _response) =
            tokio::time::timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(url))
                .await
                .map_err(|_| anyhow::anyhow!("连接 {url} 超时（{}s）", CONNECT_TIMEOUT.as_secs()))?
                .map_err(|error| anyhow::anyhow!("连接 {url} 失败：{error}"))?;

        let auth = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "auth",
            "params": { "token": token },
        });
        socket
            .send(Message::Text(auth.to_string()))
            .await
            .map_err(|error| anyhow::anyhow!("发送 auth 帧失败：{error}"))?;

        // auth 的响应必须先到；服务端在认证前不会发事件，所以这里直接读一帧。
        let ack = timeout(REQUEST_TIMEOUT, socket.next())
            .await
            .map_err(|_| anyhow::anyhow!("等待 auth 响应超时"))?
            .ok_or_else(|| anyhow::anyhow!("auth 阶段连接已关闭"))?
            .map_err(|error| anyhow::anyhow!("读取 auth 响应失败：{error}"))?;
        let ack_text = match ack {
            Message::Text(text) => text.to_string(),
            Message::Binary(bytes) => String::from_utf8(bytes)
                .map_err(|error| anyhow::anyhow!("auth 响应不是 UTF-8：{error}"))?,
            other => anyhow::bail!("auth 响应帧类型不对：{other:?}"),
        };
        let ack: Value = serde_json::from_str(&ack_text)
            .map_err(|error| anyhow::anyhow!("auth 响应不是 JSON：{error}"))?;
        if let Some(error) = ack.get("error") {
            anyhow::bail!("项目 runtime 拒绝认证：{error}");
        }
        if ack.pointer("/result/ok").and_then(Value::as_bool) != Some(true) {
            anyhow::bail!("项目 runtime auth 响应缺少 result.ok：{ack}");
        }

        let (mut sink, mut stream) = socket.split();
        let (tx, mut rx) = mpsc::channel::<String>(256);
        let pending: PendingReplies = Arc::new(std::sync::Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));

        let writer_closed = Arc::clone(&closed);
        tokio::spawn(async move {
            while let Some(text) = rx.recv().await {
                if let Err(error) = sink.send(Message::Text(text)).await {
                    debug!(%error, "项目 runtime WS 写失败");
                    writer_closed.store(true, Ordering::SeqCst);
                    break;
                }
            }
        });

        let reader_pending = Arc::clone(&pending);
        let reader_closed = Arc::clone(&closed);
        tokio::spawn(async move {
            while let Some(message) = stream.next().await {
                let text = match message {
                    Ok(Message::Text(text)) => text.to_string(),
                    Ok(Message::Binary(bytes)) => match String::from_utf8(bytes) {
                        Ok(text) => text,
                        Err(error) => {
                            warn!(%error, "项目 runtime WS 收到非 UTF-8 二进制帧");
                            continue;
                        }
                    },
                    Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => continue,
                    Ok(Message::Close(frame)) => {
                        debug!(?frame, "项目 runtime WS 已关闭");
                        break;
                    }
                    Err(error) => {
                        warn!(%error, "项目 runtime WS 读取失败");
                        break;
                    }
                };

                let Ok(value) = serde_json::from_str::<Value>(&text) else {
                    warn!(text, "项目 runtime WS 收到非 JSON 帧");
                    continue;
                };

                if value.get("method").and_then(Value::as_str) == Some("event") {
                    match value.get("params").cloned() {
                        Some(params) => match serde_json::from_value::<Event>(params) {
                            Ok(event) => {
                                let _ = events.send((event_root.clone(), event));
                            }
                            Err(error) => warn!(%error, "项目 runtime 事件反序列化失败"),
                        },
                        None => warn!("项目 runtime 事件帧缺 params"),
                    }
                    continue;
                }

                let Some(id) = value.get("id").and_then(Value::as_u64) else {
                    debug!(text, "项目 runtime WS 收到无 id 的非事件帧");
                    continue;
                };
                let sender = match reader_pending.lock() {
                    Ok(mut pending) => pending.remove(&id),
                    Err(poisoned) => poisoned.into_inner().remove(&id),
                };
                if let Some(sender) = sender {
                    let result = response_from_value(value);
                    let _ = sender.send(result);
                }
            }

            // 连接结束：先标记关闭（UI/进程表立刻看到 degraded），再让所有在飞请求失败。
            reader_closed.store(true, Ordering::SeqCst);
            let mut pending = match reader_pending.lock() {
                Ok(pending) => pending,
                Err(poisoned) => poisoned.into_inner(),
            };
            for (_, sender) in pending.drain() {
                let _ = sender.send(Err(ApiError {
                    code: -32006,
                    message: "项目 runtime 连接已关闭".to_owned(),
                    data: None,
                }));
            }
        });

        Ok(Self {
            tx,
            pending,
            next_id: AtomicU64::new(2),
            closed,
        })
    }

    /// 连接是否已经断开（读任务看到 Close/错误，或写任务失败）。
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// 发一条命令并等响应。
    pub(crate) async fn request(&self, command: &Command) -> Result<Value, ApiError> {
        let params = serde_json::to_value(command).map_err(|error| ApiError {
            code: -32006,
            message: format!("命令序列化失败：{error}"),
            data: None,
        })?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        {
            let mut pending = match self.pending.lock() {
                Ok(pending) => pending,
                Err(poisoned) => poisoned.into_inner(),
            };
            pending.insert(id, tx);
        }

        let frame = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "dispatch",
            "params": params,
        })
        .to_string();
        if self.tx.send(frame).await.is_err() {
            if let Ok(mut pending) = self.pending.lock() {
                pending.remove(&id);
            }
            return Err(ApiError {
                code: -32006,
                message: "项目 runtime 连接已关闭".to_owned(),
                data: None,
            });
        }

        match timeout(REQUEST_TIMEOUT, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(ApiError {
                code: -32006,
                message: "项目 runtime 请求通道意外关闭".to_owned(),
                data: None,
            }),
            Err(_) => {
                if let Ok(mut pending) = self.pending.lock() {
                    pending.remove(&id);
                }
                Err(ApiError {
                    code: -32006,
                    message: format!(
                        "项目 runtime 请求超时（{}s）：{}",
                        REQUEST_TIMEOUT.as_secs(),
                        command.kind()
                    ),
                    data: None,
                })
            }
        }
    }
}

/// 把 JSON-RPC 响应拆成 `Result`。
fn response_from_value(value: Value) -> Result<Value, ApiError> {
    if let Some(error) = value.get("error") {
        if let Ok(api_error) = serde_json::from_value::<ApiError>(error.clone()) {
            return Err(api_error);
        }
        return Err(ApiError {
            code: -32006,
            message: format!("项目 runtime 返回无法解析的错误对象：{error}"),
            data: None,
        });
    }
    Ok(value.get("result").cloned().unwrap_or(Value::Null))
}

/// 把 WS 响应转成桌面 `Response`。
pub(crate) fn response_from_result(result: Result<Value, ApiError>) -> Response {
    match result {
        Ok(Value::Null) => Response::ok(),
        Ok(value) => Response::with_data(value),
        Err(error) => Response::error(error),
    }
}

/// 把用户填的地址规范成 `ws(s)://`；`http(s)://` 自动换协议，其他 scheme 明确拒绝。
///
/// 不在这里解析端口/主机：`tokio_tungstenite` 会给出可读的连接错误，提前拆一遍反而
/// 容易把 IPv6 / 带路径的反向代理地址判错。
pub(crate) fn normalize_remote_url(raw: &str) -> Result<String, HbotError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(HbotError::invalid("连接远程 runtime 失败：地址不能为空"));
    }
    let normalized = if let Some(rest) = trimmed.strip_prefix("ws://") {
        format!("ws://{}", rest.trim_end_matches('/'))
    } else if let Some(rest) = trimmed.strip_prefix("wss://") {
        format!("wss://{}", rest.trim_end_matches('/'))
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{}", rest.trim_end_matches('/'))
    } else if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{}", rest.trim_end_matches('/'))
    } else {
        return Err(HbotError::invalid(
            "连接远程 runtime 失败：地址必须以 ws://、wss://、http:// 或 https:// 开头",
        ));
    };
    if normalized.len() <= "ws://".len() {
        return Err(HbotError::invalid("连接远程 runtime 失败：地址缺少主机名"));
    }
    Ok(normalized)
}

/// 远程 runtime 在项目表里的 key；同时作为事件过滤用的“项目根”。
pub(crate) fn remote_key(url: &str) -> PathBuf {
    PathBuf::from(format!("remote://{url}"))
}

/// 从 key 取回远程 URL；本地路径返回 `None`。
pub(crate) fn remote_url_of_key(key: &Path) -> Option<String> {
    key.to_string_lossy()
        .strip_prefix("remote://")
        .map(str::to_owned)
}

/// runtime 可执行文件：`HBOT_RUNTIME_BIN` > 当前 exe 同目录 `hbot` > Tauri sidecar。
///
/// 开发态是 `target/debug/hbot(.exe)`；安装包把 CLI 作为 Tauri `externalBin`
/// 放在宿主 exe 同目录，文件名带 target triple（如
/// `hbot-x86_64-pc-windows-msvc.exe`）。两者都找不到时仍返回默认路径，让
/// `ProjectSupervisor` 的启动错误说清“找不到 runtime”，而不是假装项目已打开。
fn runtime_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("HBOT_RUNTIME_BIN") {
        return PathBuf::from(path);
    }
    let executable = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("hbot"));
    let dir = executable.parent().unwrap_or_else(|| Path::new("."));
    runtime_binary_in(dir)
}

fn runtime_binary_in(dir: &Path) -> PathBuf {
    let plain = if cfg!(windows) { "hbot.exe" } else { "hbot" };
    let sidecar = sidecar_name();
    let candidates = [
        dir.join(plain),
        dir.join(&sidecar),
        dir.join("resources").join(plain),
        dir.join("resources").join(&sidecar),
    ];
    for candidate in &candidates {
        if candidate.is_file() {
            return candidate.clone();
        }
    }
    dir.join(plain)
}

/// Tauri `externalBin` 在安装包里使用的文件名（与构建 target triple 一致）。
fn sidecar_name() -> String {
    let triple = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "x86_64-pc-windows-msvc"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "aarch64-pc-windows-msvc"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "x86_64-unknown-linux-gnu"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "aarch64-unknown-linux-gnu"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "aarch64-apple-darwin"
    } else {
        "unknown-target"
    };
    if cfg!(windows) {
        format!("hbot-{triple}.exe")
    } else {
        format!("hbot-{triple}")
    }
}

/// 32 字节随机 token（两段 UUIDv4 的 hex）。
fn new_token() -> String {
    let mut token = String::with_capacity(64);
    token.push_str(&uuid::Uuid::new_v4().simple().to_string());
    token.push_str(&uuid::Uuid::new_v4().simple().to_string());
    token
}

/// 记录 `alive == false` 的原因；锁损坏也要留下原因，不能让 UI 看见空白。
fn set_exit_reason(slot: &std::sync::Mutex<Option<String>>, reason: String) {
    match slot.lock() {
        Ok(mut value) => *value = Some(reason),
        Err(poisoned) => *poisoned.into_inner() = Some(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_token_is_64_hex_chars() {
        let token = new_token();
        assert_eq!(token.len(), 64);
        assert!(token.chars().all(|char| char.is_ascii_hexdigit()));
    }

    #[test]
    fn response_from_result_preserves_null_and_data() {
        assert!(matches!(
            response_from_result(Ok(Value::Null)),
            Response::Ok { data: None }
        ));
        assert!(matches!(
            response_from_result(Ok(json!({"ok": true}))),
            Response::Ok { data: Some(_) }
        ));
    }

    #[test]
    fn runtime_binary_finds_a_bundled_sidecar_next_to_the_host() {
        let dir = std::env::temp_dir().join(format!(
            "hbot-sidecar-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let sidecar = dir.join(sidecar_name());
        std::fs::write(&sidecar, b"stub").expect("写 sidecar 占位文件");
        assert_eq!(
            runtime_binary_in(&dir),
            sidecar,
            "安装包里应找到带 target triple 的 externalBin"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_binary_falls_back_to_the_plain_name() {
        let dir = std::env::temp_dir().join(format!(
            "hbot-runtime-missing-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let expected = dir.join(if cfg!(windows) { "hbot.exe" } else { "hbot" });
        assert_eq!(runtime_binary_in(&dir), expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_binary_honours_the_environment_override() {
        // 环境变量是进程级的；这个测试只在没有并行改写它的测试里安全。
        // 用唯一值并还原，避免影响其他用例。
        let previous = std::env::var_os("HBOT_RUNTIME_BIN");
        // SAFETY: 测试内串行改写进程级环境变量，并在结束时还原；没有其他用例并行读写它。
        unsafe { std::env::set_var("HBOT_RUNTIME_BIN", "D:/tmp/hbot-test.exe") };
        assert_eq!(runtime_binary(), PathBuf::from("D:/tmp/hbot-test.exe"));
        match previous {
            // SAFETY: 同上，把测试前的值写回；仍在同一个串行测试内。
            Some(value) => unsafe { std::env::set_var("HBOT_RUNTIME_BIN", value) },
            None => unsafe { std::env::remove_var("HBOT_RUNTIME_BIN") },
        }
    }
}
