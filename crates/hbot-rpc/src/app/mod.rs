//! 应用状态：一个进程里所有命令共享的那一份东西。
//!
//! ## 为什么需要它
//!
//! M0 的 [`crate::Dispatcher`] 只持有可能为空的时钟 / ID / 事件出口，所以除
//! `AppInfo` 外全部返回 `-32006`。接上真实能力后，命令需要同一份 store、同一个
//! 打开的项目、同一个事件出口——把它们塞进 `Dispatcher` 的字段会让每个命令都能
//! 随手 new 一个数据库连接。这里是**唯一**装配点（`docs/02-architecture.md`
//! §2：`hbot-rpc` 是唯一编排层）。
//!
//! ## 持有的东西
//!
//! | 字段 | 谁用 | 生命周期 |
//! |---|---|---|
//! | `store` | 所有持久化命令 | 进程级（单 writer 线程在 `Store` 内部） |
//! | `workspace` | 文件 / 搜索 / 编译 / 诊断 | 随 `project_open` 更换 |
//! | `events` | 所有要推事件的能力 | 进程级（广播，无订阅者时丢弃） |
//! | `searches` | `search_start` / `search_cancel` | 逐次搜索（登记表里只有正在跑的） |
//! | `agent` | `agent_send` / `agent_cancel` / `agent_approve` | 进程级（会话表在它内部） |
//! | `adapter_factory` | `bot_start` | 进程级；测试换成假适配器，生产是 `PlatformRouter`（按平台选 OneBot / QQ 官方） |
//! | `clock` / `ids` | 需要"现在"和关联键的命令 | 进程级，测试可注入固定值 |
//!
//! ## 不持有的东西
//!
//! * 正在跑的 bot supervisor（在 [`crate::app::bots`]，按 `BotId` 索引，可启停）；
//! * Agent 会话表 / 待审编辑 / 审批通道（在 [`crate::app::agent`]，按会话索引）；
//! * UI 连接（在 [`crate::ws`]，它从 `events` 订阅）。
//!
//! ## 阻塞约定
//!
//! `Store` 与 `Workspace` 都是**同步** API（`rusqlite` / `std::fs` 没有 async 版本），
//! 在 `async fn` 里必须走 [`spawn_blocking`]，否则会占住 tokio worker
//! （`crates/hbot-store/src/lib.rs` 的调用约定）。本模块提供
//! [`AppState::blocking`] 把这个包装成一句，避免每个命令各写一遍。

pub mod agent;
pub mod ai;
pub mod bot_chat;
pub mod bot_session;
pub mod bots;
pub mod debug;
pub mod device;
pub mod events;
pub mod files;
pub mod handlers;
pub mod ids;
pub mod inspection;
mod metrics;
pub mod roleplay;
pub mod runtime;
pub mod search;
pub mod services;
pub mod state;
pub mod studio_state;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use hbot_core::{BotId, Clock, HbotError, IdGenerator};
use hbot_store::Store;
use hbot_workspace::Workspace;

pub use events::EventBus;
pub use files::ActiveFiles;

/// 一个进程的唯一共享状态。
///
/// 构造在组合根（`hbot-cli serve` / `hbot-desktop`），之后只以 `Arc<AppState>` 传递。
pub struct AppState {
    data_dir: PathBuf,
    /// 宿主设置端口。生产是 `<data_dir>/agent.json` 的落盘实现；测试可注入假实现。
    settings: Arc<dyn services::settings::SettingsStore>,
    /// 知识检索/评测端口。生产直接读项目内文本文件；测试可注入固定命中。
    knowledge: Arc<dyn services::knowledge::KnowledgeService>,
    /// 远端部署端口。生产走 HTTPS；测试可注入假投递。
    deploy: Arc<dyn services::deploy::DeployService>,
    /// 本地发布版本库端口。生产读写 `<data_dir>/releases/`；测试可注入假实现。
    releases: Arc<dyn services::releases::ReleaseService>,
    /// 启动时显式绑定的项目根（`hbot serve --project` 设置）。
    ///
    /// `None` 表示未绑定，`project_open` 可以自由切换（桌面壳就是这种形态：切项目
    /// 会起一个新的 runtime）。一旦绑定，`store` / `bot_sql` 就固定在这个项目的
    /// `.hbot/` 下，再切到别的目录只会让两个项目的数据混进同一个库 —— 所以拒绝。
    bound_project: RwLock<Option<PathBuf>>,
    store: Arc<Store>,
    workspace: RwLock<Option<Arc<Workspace>>>,
    files: RwLock<ActiveFiles>,
    events: Arc<EventBus>,
    searches: search::SearchRegistry,
    bots: bots::BotRegistry,
    agent: Arc<agent::AgentManager>,
    device: Arc<device::DeviceRegistry>,
    /// 运行中的 bot → 它的沙箱执行器（webhook 的派发入口，见 [`crate::webhook`]）。
    ///
    /// 与 [`Self::bots`] 分开：登记表存 supervisor（消息链路要它），webhook 要的是执行器
    /// 本身 —— 它不走 supervisor（没有会话、没有队列、没有去重）。`bot_stop` 时两边一起清。
    webhooks: Arc<crate::webhook::WebhookRegistry>,
    /// 每 bot 一个库文件的 SQL schema 集（`C2.sql`）。
    ///
    /// 进程级共享一份：它内部按 bot 分文件与连接，所以不需要每 bot 一个实例。
    bot_sql: Arc<hbot_store::BotSqlSchemas>,
    adapter_factory: Arc<dyn runtime::AdapterFactory>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
    /// 巡检自动恢复的内存事件计数；历史尝试仍以 `inspection_recoveries` 为准。
    recovery_memos: std::sync::Mutex<std::collections::HashMap<BotId, inspection::RecoveryMemo>>,
    /// 巡检常驻 tick；项目打开时启动，shutdown/切项目时停止。
    inspection_loop: inspection::InspectionLoop,
}

/// 项目内 `.hbot/` 放数据库、日志、`agent.json`、DPAPI 的 `agent.key` 与会话文件。
/// 根仓库的 `.gitignore` 只保护仓库根，对“任意 Git 项目作为工作区”不生效；这里给
/// 数据目录自己写一份 ignore，保证它不会被顺手提交（也覆盖密钥/会话文件）。
/// 失败只告警，不阻断启动。
fn ensure_data_dir_gitignored(data_dir: &std::path::Path) {
    const MARKER: &str = "# hbot runtime data";
    const BLOCK: &str =
        "# hbot runtime data\n# secrets / sqlite / logs must never be committed\n*\n!.gitignore\n";
    let path = data_dir.join(".gitignore");
    match std::fs::read_to_string(&path) {
        Ok(existing) if existing.contains(MARKER) => {}
        Ok(mut existing) => {
            if !existing.ends_with('\n') {
                existing.push('\n');
            }
            existing.push('\n');
            existing.push_str(BLOCK);
            if let Err(error) = std::fs::write(&path, existing) {
                tracing::warn!(path = %path.display(), %error, "写 .hbot/.gitignore 失败");
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Err(error) = std::fs::write(&path, BLOCK) {
                tracing::warn!(path = %path.display(), %error, "写 .hbot/.gitignore 失败");
            }
        }
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "读 .hbot/.gitignore 失败");
        }
    }
}

/// 存储层错误 → 领域错误。
///
/// `hbot-store` 不认识 `hbot-core`（依赖方向只允许 store → core 的单向），所以
/// 映射放在使用方。只有"调用方给错了值"这一类保留可纠正语义（`invalid` /
/// `conflict`）；其余（SQLite 失败、迁移失败、writer 线程退出）一律 `internal`
/// ——它们是 bug 或环境故障，不该让 UI 提示用户"改个参数再试"。
pub fn store_failed(error: hbot_store::StoreError) -> HbotError {
    use hbot_store::StoreError as E;

    match error {
        E::Invalid {
            field,
            value,
            allowed,
        } => HbotError::invalid(format!("{field}={value:?} 不接受（允许：{allowed:?}）")),
        E::IdCollision { table, id } => {
            HbotError::conflict(format!("{table} 里 id={id} 已属于另一行"))
        }
        E::SchemaTooNew { found, supported } => HbotError::internal(format!(
            "数据库 schema {found} 比本版本支持的 {supported} 新：请升级 hbot，勿降级运行"
        )),
        other => HbotError::internal(other.to_string()),
    }
}

impl AppState {
    /// 在 `data_dir` 下打开（必要时创建）数据库，装配出一个还没有项目的状态。
    ///
    /// `data_dir` 只放应用数据（`hbot.db`、日志）；项目代码在项目自己的目录里
    /// （`docs/02-architecture.md` §6.1），两者不混。
    pub fn open(
        data_dir: impl AsRef<Path>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGenerator>,
    ) -> Result<Self, HbotError> {
        let total = hbot_store::startup_trace::Phase::start("appstate_open_total");
        let data_dir = data_dir.as_ref().to_path_buf();
        let phase = hbot_store::startup_trace::Phase::start("app_create_data_dir");
        std::fs::create_dir_all(&data_dir).map_err(|err| {
            HbotError::internal(format!(
                "cannot create data dir `{}`: {err}",
                data_dir.display()
            ))
        })?;
        phase.done();
        ensure_data_dir_gitignored(&data_dir);
        services::settings::migrate_legacy_api_key(&data_dir);
        let phase = hbot_store::startup_trace::Phase::start("app_store_open");
        let store = Arc::new(Store::open(data_dir.join("hbot.db")).map_err(store_failed)?);
        phase.done();

        // 作业恢复：上次进程崩在一次执行中间时，库里会留下 `running` 行，没有任何东西
        // 能证明那次跑完了。退回 `pending`（`next_at = now`）= 承认"它可能跑过一半"，
        // 由作业体自己的幂等兜住重复执行 —— 这是"至少一次"里 running 那一半的落地。
        // 放在建 store 之后、任何 bot 起来之前：此刻谁都没在跑，跨 bot 全量退回是安全的。
        let phase = hbot_store::startup_trace::Phase::start("app_resume_jobs");
        match store.resume_interrupted_jobs(clock.now().unix_millis()) {
            Ok(0) => {}
            Ok(resumed) => {
                tracing::info!(resumed, "启动时把中断的作业退回待跑");
            }
            Err(error) => {
                // 不阻断启动：库暂时读不到不该让整个应用起不来，但必须留痕。
                tracing::error!(error = %store_failed(error), "恢复中断作业失败");
            }
        }
        phase.done();

        // 事件出口与 ID/时钟先建好再共享：`agent` 也要用同一份（否则 UI 收不到
        // agent.delta，且 EditId 会与别处撞号）。
        let phase = hbot_store::startup_trace::Phase::start("app_agent_manager");
        let events = Arc::new(EventBus::new());

        // 设备能力：设置 + live 会话 + 闸门 + 1 秒到期结算（见 [`device::DeviceRegistry`]）。
        //
        // 建在 `agent` **之前**：Agent 侧设备后端要用它做第四层判据
        // （`device::agent_backend::SessionScopedBackend`，撤销/到期立刻停住 `read_screen`）。
        let device = Arc::new(device::DeviceRegistry::new(
            data_dir.clone(),
            Arc::clone(&store),
            Arc::clone(&clock),
            Arc::clone(&events),
        ));
        device.spawn_expiry_tick();

        // Agent 日志不属于任何 bot：`StoreRunLogSink` 写 `bot_id = NULL`、`source = 'agent'`。
        let run_log = Arc::new(agent::StoreRunLogSink::new(
            Arc::clone(&store),
            Arc::clone(&clock),
        ));
        let agent = Arc::new(
            agent::AgentManager::new(
                data_dir.clone(),
                Arc::clone(&events),
                Arc::clone(&ids),
                Arc::clone(&clock),
                run_log,
                Some(Arc::new(metrics::MetricSink::new(
                    Arc::clone(&store),
                    Arc::clone(&clock),
                ))),
            )
            .with_device_registry(Arc::clone(&device)),
        );
        phase.done();

        // SQL 库文件放在数据目录下：与 `hbot.db` 同处一地，备份/搬家时不会漏。
        let bot_sql = Arc::new(
            hbot_store::BotSqlSchemas::open(data_dir.join("bot_sql"))
                .map_err(|error| HbotError::internal(format!("无法创建 SQL 库目录：{error}")))?,
        );

        let settings: Arc<dyn services::settings::SettingsStore> =
            Arc::new(services::settings::FileSettingsStore::new(data_dir.clone()));

        let state = Self {
            data_dir,
            settings,
            knowledge: Arc::new(services::knowledge::FileKnowledgeService),
            deploy: Arc::new(services::deploy::HttpDeployService),
            releases: Arc::new(services::releases::FileReleaseService),
            bound_project: RwLock::new(None),
            store,
            workspace: RwLock::new(None),
            files: RwLock::new(ActiveFiles::default()),
            events,
            searches: search::SearchRegistry::new(),
            bots: bots::BotRegistry::new(),
            agent,
            device,
            webhooks: Arc::new(crate::webhook::WebhookRegistry::new()),
            bot_sql,
            // 生产工厂是路由：按 bots.platform 选 OneBot 或 QQ 官方（见 runtime::PlatformRouter）。
            adapter_factory: Arc::new(runtime::PlatformRouter),
            clock,
            ids,
            recovery_memos: std::sync::Mutex::new(std::collections::HashMap::new()),
            inspection_loop: inspection::InspectionLoop::new(),
        };
        total.done();
        Ok(state)
    }

    /// 接线自定义 Bot 工具面。
    ///
    /// 必须在 `Arc<AppState>` 存在之后调用：工具端口持有 `Weak<AppState>`，
    /// 由它回调 `bot_start` / `bot_stop`；这样 `AppState` 与 `AgentManager` 之间
    /// 不会出现强引用环。生产组合根（`hbot serve`）在 `Arc::new` 后调用一次。
    ///
    /// 不调用时 Agent 看不到七个 `custom_bot_*` 工具；这是**显式**装配决定，
    /// 不是“工具存在但永远报没装配”。
    pub fn wire_agent_custom_bots(self: &Arc<Self>) {
        let control = Arc::new(agent::custom_bots::StateCustomBotControl::new(
            Arc::downgrade(self),
        ));
        self.agent.set_custom_bots(control);
    }

    /// 接线 Bot 开发/诊断工具面（`bot_diagnostics` / `bot_conversations` /
    /// `bot_inject` / `bot_runtime` / `bot_logs`）。
    ///
    /// 与自定义 Bot 工具面同一原则：端口持有 `Weak<AppState>`，只在 `Arc::new` 之后
    /// 由组合根显式接线；不接线时这七个工具不注册。
    pub fn wire_agent_bot_dev(self: &Arc<Self>) {
        let control = Arc::new(agent::bot_dev::StateBotDevControl::new(Arc::downgrade(
            self,
        )));
        self.agent.set_bot_dev(control);
    }

    /// 接线 Bot 管理工具面（`bot_list` / `bot_create` / `bot_update` /
    /// `bot_start` / `bot_stop` / `bot_delete`）。
    ///
    /// 与另外两张工具面同一原则：端口持有 `Weak<AppState>`，只在 `Arc::new` 之后
    /// 由组合根显式接线；不接线时这六个工具不注册。
    pub fn wire_agent_bot_admin(self: &Arc<Self>) {
        let control = Arc::new(agent::bot_admin::StateBotAdminControl::new(Arc::downgrade(
            self,
        )));
        self.agent.set_bot_admin(control);
    }

    /// 接线项目创建工具面（`project_create`）。
    ///
    /// 只生成、登记，不切 workspace：切换会绕过前端的未保存缓冲区门闩，
    /// 由用户在「打开项目」里显式打开。不接线时这个工具不注册。
    pub fn wire_agent_project(self: &Arc<Self>) {
        let control = Arc::new(agent::project::StateProjectControl::new(Arc::downgrade(
            self,
        )));
        self.agent.set_project(control);
    }

    /// 换掉适配器工厂。
    ///
    /// 生产装配不调用它（缺省就是 `runtime::PlatformRouter`，按平台选 OneBot / QQ 官方）；
    /// 测试用它注入假适配器，从而在不连真 socket
    /// 的前提下跑通 store → 队列 → 沙箱 → outbox 的**同一条**链路。
    pub fn with_adapter_factory(mut self, factory: Arc<dyn runtime::AdapterFactory>) -> Self {
        self.adapter_factory = factory;
        self
    }

    /// 换掉 Agent 装配层。
    ///
    /// 生产装配不调用它（缺省读环境变量 / `agent.json`）；测试用它注入固定配置与假
    /// provider，从而在无网络的前提下把 `agent_send` → `run_turn` 的整条链跑通。
    #[cfg(test)]
    pub(crate) fn with_agent(mut self, agent: Arc<agent::AgentManager>) -> Self {
        self.agent = agent;
        self
    }

    /// 适配器工厂（`bot_start` 用它按平台造 `BotAdapter`）。
    pub fn adapter_factory(&self) -> &Arc<dyn runtime::AdapterFactory> {
        &self.adapter_factory
    }

    /// 应用数据目录（`hbot.db` 所在）。
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// 宿主设置端口（`settings_get` / `settings_set` 的唯一读写入口）。
    pub(crate) fn settings(&self) -> Arc<dyn services::settings::SettingsStore> {
        Arc::clone(&self.settings)
    }

    /// 换掉宿主设置端口（仅测试装配使用）。
    ///
    /// 生产装配不调用它（缺省是 `<data_dir>/agent.json` 的落盘实现）；测试用它注入
    /// 内存实现，验证命令层只依赖端口、不直接碰文件。
    #[cfg(test)]
    pub(crate) fn with_settings(
        mut self,
        settings: Arc<dyn services::settings::SettingsStore>,
    ) -> Self {
        self.settings = settings;
        self
    }

    /// 知识检索/评测端口。
    pub(crate) fn knowledge(&self) -> Arc<dyn services::knowledge::KnowledgeService> {
        Arc::clone(&self.knowledge)
    }

    /// 换掉知识检索/评测端口（仅测试装配使用）。
    #[cfg(test)]
    pub(crate) fn with_knowledge(
        mut self,
        knowledge: Arc<dyn services::knowledge::KnowledgeService>,
    ) -> Self {
        self.knowledge = knowledge;
        self
    }

    /// 远端部署端口。
    pub(crate) fn deploy(&self) -> Arc<dyn services::deploy::DeployService> {
        Arc::clone(&self.deploy)
    }

    /// 本地发布版本库端口（`release_publish` / `release_list` / `release_rollback`）。
    pub(crate) fn releases(&self) -> Arc<dyn services::releases::ReleaseService> {
        Arc::clone(&self.releases)
    }

    /// 换掉本地发布版本库端口（仅测试装配使用）。
    #[cfg(test)]
    pub(crate) fn with_releases(
        mut self,
        releases: Arc<dyn services::releases::ReleaseService>,
    ) -> Self {
        self.releases = releases;
        self
    }

    /// 换掉远端部署端口（仅测试装配使用）。
    #[cfg(test)]
    pub(crate) fn with_deploy(mut self, deploy: Arc<dyn services::deploy::DeployService>) -> Self {
        self.deploy = deploy;
        self
    }

    /// 存储层。
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// 往 `logs` 表追加一行。
    ///
    /// ## 为什么要有这个入口
    ///
    /// 桌面壳（`hbot-desktop`）要在下次启动时把「上次异常退出」写进日志表，
    /// 否则那句话只在文件里躺着、用户永远看不到。它本来可以直接调
    /// `store.append_log(hbot_store::NewLog { … })` —— 但那样它就得依赖
    /// `hbot-store` 来构造 `NewLog`，而依赖规则是**壳只许依赖 `hbot-core` + `hbot-rpc`**
    /// （见 `docs/03-directory.md` 的依赖硬规则与 `xtask deps` 的闸门）。
    ///
    /// 把「构造 `NewLog`」这件小事留在本层，壳就只需要说「给这个 bot 记一条 error」。
    /// 时间是这里取的，调用方不用自己编。
    ///
    /// **这是阻塞调用**（`Store::append_log` 走单写线程并等回执），
    /// 在 async 上下文里必须包 `spawn_blocking`。
    pub fn append_log(
        &self,
        bot_id: BotId,
        level: &str,
        line: impl Into<String>,
    ) -> Result<(), HbotError> {
        let entry = hbot_store::NewLog {
            bot_id,
            level: level.to_string(),
            line: line.into(),
            at: self.clock.now().unix_millis(),
        };
        self.store.append_log(entry).map_err(store_failed)
    }

    /// 事件出口（`EventSink<Event>` 的实现，见 [`EventBus`]）。
    pub fn events(&self) -> &Arc<EventBus> {
        &self.events
    }

    /// 巡检自动恢复的内存计数表；只由 `app::inspection::run_tick` 读写。
    pub(crate) fn recovery_memos(
        &self,
    ) -> &std::sync::Mutex<std::collections::HashMap<BotId, inspection::RecoveryMemo>> {
        &self.recovery_memos
    }

    /// 巡检常驻 tick 的生命周期器。
    pub fn inspection_loop(&self) -> &inspection::InspectionLoop {
        &self.inspection_loop
    }

    /// 测试/诊断用：立即跑一轮自动恢复 tick，不等 10 秒周期。
    ///
    /// 生产路径仍由 `InspectionLoop` 启动；这个入口只暴露给 `test-support`，
    /// 让“停掉 Bot → 开自动恢复 → tick 拉起”能被真实集成测试闭环。
    #[cfg(any(test, feature = "test-support"))]
    pub async fn run_inspection_tick_once(self: &Arc<Self>) {
        inspection::run_tick(self).await;
    }

    /// 正在跑的搜索登记表（`search_cancel` 用它把取消落到搜索线程上）。
    pub fn searches(&self) -> &search::SearchRegistry {
        &self.searches
    }

    /// 时钟。
    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    /// ID 生成器。
    pub fn ids(&self) -> &Arc<dyn IdGenerator> {
        &self.ids
    }

    /// 正在跑的 bot（启停入口）。
    pub fn bots(&self) -> &bots::BotRegistry {
        &self.bots
    }

    /// 某会话是否正在跑一轮（只读诊断；外部不需要拿到 AgentManager）。
    pub fn agent_is_busy(&self, session_id: hbot_core::SessionId) -> bool {
        self.agent.is_busy(session_id)
    }

    /// Agent 装配层（会话表、待审编辑、审批通道、provider 工厂）。
    pub(crate) fn agent(&self) -> &Arc<agent::AgentManager> {
        &self.agent
    }

    /// 调试登记表（断点 + 暂停中的等待者，见 `debug::DebugRegistry`）。
    ///
    /// 返回 `Arc` 而不是 `&`：它现在是进程级单例（`debug::registry` 里有原因说明——
    /// `SandboxHandlerConfig` 那条装配缝由别的单元持有，本单元塞不进字段）。
    /// 等那条缝能改之后，这里改成 `&Arc<debug::DebugRegistry>`（`AppState` 自己持有），
    /// 调用方一行都不用动。
    pub fn debug(&self) -> Arc<debug::DebugRegistry> {
        debug::registry()
    }

    /// 设备能力登记表（宿主设置 + live 会话 + 闸门 + 到期结算）。
    ///
    /// 设备闸门的消费方（`runtime::sandbox_handler`）用 `device::DeviceRegistry::gate` 拿
    /// `Arc<dyn DeviceGate>` 注入沙箱 —— 它持 `Weak`，不会延长登记表的寿命。
    pub fn device(&self) -> &Arc<device::DeviceRegistry> {
        &self.device
    }

    /// 每 bot 一个库文件的 SQL schema 集（`C2.sql`）。
    ///
    /// 库文件在 `<data_dir>/bot_sql/<bot_id>.db`；一个 bot 一个文件的目的是让跨 bot 越权
    /// 在物理上不可能 —— 别的 bot 的表根本不在这个连接的命名空间里。
    pub fn bot_sql(&self) -> &Arc<hbot_store::BotSqlSchemas> {
        &self.bot_sql
    }

    /// 运行中的 bot → 沙箱执行器（webhook 的派发入口，见 [`crate::webhook`]）。
    ///
    /// `start_bot` 登记、`bot_stop` 注销：没有登记时就等于「这个 bot 没有 webhook」，
    /// 请求回 404 而不是 503 —— 调用方看到的是「路径不对」，与「bot 没起来」区分得开。
    pub fn webhooks(&self) -> &Arc<crate::webhook::WebhookRegistry> {
        &self.webhooks
    }

    /// 进程退出（或切项目）时的统一收尾：逐个停 bot，`onStop` 收到 `shutdown`。
    ///
    /// 为什么不是一个裸的 `bots().stop_all()`：那样会跳过 `onStop` 钩子，
    /// 用户写好的「存档 / 关连接 / 写最后一行日志」在正常关机的路径上就不会跑，
    /// 而"Ctrl-C 之后什么都没保存"正是最难解释的一类现象。走命令层的
    /// `stop_with_reason` 还能顺带注销 webhook、取消未完成作业与等待。
    pub async fn shutdown(&self) {
        self.inspection_loop.stop();
        crate::app::handlers::bots::stop_all_with_reason(self, hbot_core::StopReason::Shutdown)
            .await;
    }

    /// 已打开的项目根；没打开项目时 `None`。
    pub fn project_root(&self) -> Option<PathBuf> {
        self.workspace
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map(|workspace| workspace.root().to_path_buf())
    }

    /// 把当前 runtime 绑定到这个项目根（只能绑一次，重复绑定同一路径是幂等的）。
    ///
    /// `hbot serve --project <p>` 在 `open_project` 之后调用。绑定之后
    /// [`Self::open_project`] 只接受同一路径 —— 否则 `store`（已固定指向
    /// `<p>/.hbot/hbot.db`）会把另一个项目的 bot / 会话 / 历史写进 `<p>` 的库。
    /// 桌面壳**不调用**它：桌面切项目会起新的 runtime，不存在同一进程换库。
    pub fn bind_project(&self, path: impl AsRef<Path>) -> Result<PathBuf, HbotError> {
        let root = std::fs::canonicalize(path.as_ref()).map_err(|error| {
            HbotError::invalid(format!(
                "无法绑定项目 `{}`：{error}",
                path.as_ref().display()
            ))
        })?;
        *self
            .bound_project
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(root.clone());
        Ok(root)
    }

    /// 当前绑定的项目根；未绑定（或桌面壳）时 `None`。
    pub fn bound_project(&self) -> Option<PathBuf> {
        self.bound_project
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 打开（或切换）项目根。
    ///
    /// 先停掉旧项目在跑的 bot，再打开新的 workspace：两个项目的 bot 同时对着
    /// 各自的 `hbot.db` 读写会让"哪个项目在跑"变得说不清（`docs/06-ide.md` §6）。
    ///
    /// 若 runtime 已绑定项目（`hbot serve --project`），换成别的目录直接 `-32003`：
    /// 数据目录不跟着换，继续放行就是跨项目串库。
    pub async fn open_project(&self, path: impl AsRef<Path>) -> Result<PathBuf, HbotError> {
        let path = path.as_ref().to_path_buf();
        let workspace = Workspace::open(path)?;
        let root = workspace.root().to_path_buf();
        if let Some(bound) = self.bound_project() {
            // `Workspace::open` 已经做过 realpath，直接比规范化路径。
            if root != bound {
                return Err(HbotError::conflict(format!(
                    "该 runtime 已绑定项目 `{}`：不能切换到 `{}`；请为另一个项目启动新的 runtime",
                    bound.display(),
                    root.display()
                )));
            }
        }

        self.shutdown().await;
        // 上一轮的 Agent 回合还在跑（或在等审批）时不能让新项目接手：它会拿着旧项目
        // 的路径继续写。待审编辑同理——旧项目的 Diff 不该落到新项目里。
        self.agent.cancel_all();
        self.agent.clear_edits();
        // 旧搜索扫的是上一个项目的目录，结果推给 UI 只会造成"打开 B 却看到 A 的命中"。
        self.searches.cancel_all();
        *self
            .files
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = ActiveFiles::default();
        *self
            .workspace
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(workspace));
        // 设备闸读的是**当前项目**的 `permissions.device`。不在这里同步，就会出现
        // "刚切到新项目、还没调过任何 device_* 命令"的窗口里，闸还在按上一个项目的清单放行
        // （旧项目声明过、新项目没声明的能力会被多放一次）。
        self.device.note_project_root(Some(root.clone()));
        // 诊断是项目级现场：换项目必须换文件，否则 B 项目同一 BotId 会读到 A 的事件。
        // 放在旧 runtime 已经 stop 之后，停止事件会写进旧项目的文件。
        self.bots
            .attach_persistence(Some(root.join(".hbot").join(bots::DIAGNOSTICS_FILE)));
        Ok(root)
    }

    /// 取已打开的项目；没打开时报 `-32002`（不是 `-32001`：是"状态不对"，不是"东西不存在"）。
    pub fn workspace(&self) -> Result<Arc<Workspace>, HbotError> {
        self.workspace
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .ok_or_else(|| HbotError::invalid("没有打开的项目：先发 project_open"))
    }

    /// 当前编辑器打开过的文件（用于变更检测与关闭时的落盘检查）。
    pub fn files(&self) -> std::sync::RwLockReadGuard<'_, ActiveFiles> {
        self.files
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 改当前打开文件集合。
    pub fn files_mut(&self) -> std::sync::RwLockWriteGuard<'_, ActiveFiles> {
        self.files
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 把一个同步阻塞调用挪到阻塞线程池。
    ///
    /// 只用于 `Store` / `Workspace` 这类真阻塞的调用。`JoinError` 说明阻塞任务
    /// panic 了——那是 bug，映射成 `internal` 而不是静默当成"没数据"。
    pub async fn blocking<T, F>(&self, f: F) -> Result<T, HbotError>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, HbotError> + Send + 'static,
    {
        match tokio::task::spawn_blocking(f).await {
            Ok(result) => result,
            Err(error) => Err(HbotError::internal(format!(
                "blocking task failed: {error}"
            ))),
        }
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("data_dir", &self.data_dir)
            .field("project", &self.project_root())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_gitignore_is_created_idempotent_and_appended() {
        let dir = crate::app::test_support::TempDir::new("gitignore");
        let data_dir = dir.path().join(".hbot");
        std::fs::create_dir_all(&data_dir).expect("建 data_dir");

        ensure_data_dir_gitignored(&data_dir);
        let first = std::fs::read_to_string(data_dir.join(".gitignore")).expect("读 ignore");
        assert!(first.contains("# hbot runtime data"));
        assert!(
            first.contains("*\n!.gitignore\n"),
            "必须忽略运行数据但保留自身"
        );

        ensure_data_dir_gitignored(&data_dir);
        let second = std::fs::read_to_string(data_dir.join(".gitignore")).expect("读 ignore");
        assert_eq!(first, second, "第二次调用不能重复追加");

        // 用户/旧版本已有内容时追加，不覆盖原内容。
        std::fs::write(data_dir.join(".gitignore"), "target/\n").expect("写已有 ignore");
        ensure_data_dir_gitignored(&data_dir);
        let appended = std::fs::read_to_string(data_dir.join(".gitignore")).expect("读 ignore");
        assert!(appended.starts_with("target/\n\n# hbot runtime data"));
        assert!(appended.contains("!.gitignore\n"));
    }
}
