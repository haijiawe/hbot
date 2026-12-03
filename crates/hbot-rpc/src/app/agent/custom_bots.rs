//! 产品内 Agent 的自定义 Bot 工具面。
//!
//! 这一层只做六件事：把 Agent 的结构化参数变成项目文件与 `bots.json` 条目、
//! 启停运行时、用 `node --check` 校验脚本、删除条目与目录，并把结果压成一行 JSON
//! 回给模型。它**不复制**自定义运行时、适配器或 supervisor 的任何判据：
//!
//! - 清单格式与路径/命令校验由 [`manifest`] 负责；
//! - `bots.json` 写入/删除由 [`bots_doc`] 与现有 `bot_delete` 负责（平台白名单、
//!   连接字段、重名与进程模式都在那）；
//! - 启动/停止走现有的 [`crate::app::handlers::bots::start_bot`] / `stop_with_reason`，
//!   因而与 UI、自动启动、巡检是同一条链路。
//!
//! 工具本身不做审批：`ToolGateway` 统一按 `Risk` 审批，`custom_bot_create/update`
//! 是写、`custom_bot_start/stop/validate/delete` 是命令，都必须由用户放行。工具也不
//! 判断沙箱档，网关先判。
//!
//! ## 为什么端口里是 `Weak<AppState>`
//!
//! `AgentManager` 住在 `AppState` 里；工具要调 `bot_start` 就必须拿到 `AppState`。
//! 用 `Weak` 断掉“AppState 拥有 AgentManager、AgentManager 又拥有 AppState”的环，
//! 组合根在 `Arc::new(AppState)` 之后显式接线（[`crate::AppState::wire_agent_custom_bots`]）。
//! 未接线的进程里这些工具**不存在**，而不是存在但一调就报“没装配”——后者会让模型
//! 在测试/旧宿主上看见一堆永远失败的工具。

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Weak};
use std::time::Instant;

use async_trait::async_trait;
use hbot_agent::{Risk, Tool, ToolCtx, ToolOutput, ToolRegistry};
use hbot_bot::{BotAdapter, ConversationRef, OutboundEnvelope};
use hbot_core::{BotId, ConversationKind, HbotError};
use hbot_workspace::Workspace;
use serde_json::{Value, json};

use crate::app::AppState;
use crate::app::runtime::bots_doc;
use crate::app::runtime::config::BOTS_FILE;
use crate::app::runtime::custom::{CustomBotAdapter, manifest};
use crate::dto::BotConnectionInput;

/// 自动生成的脚本缺省文件名。
const DEFAULT_SCRIPT_NAME: &str = "bot.mjs";
/// 工具接受的脚本正文上限（防止把整个上下文塞进清单目录）。
const MAX_SCRIPT_BYTES: usize = 96 * 1024;
/// 创建/更新工具的超时：写盘不该超过默认 30 秒。
const WRITE_TIMEOUT_MS: u64 = 30_000;
/// 启停工具的超时：要等外部进程 `ready`，清单上限 30 秒，再留启动/停机的余量。
const LIFECYCLE_TIMEOUT_MS: u64 = 60_000;
/// 语法校验只跑 `node --check`，不执行脚本；给足大文件解析时间。
const VALIDATE_TIMEOUT_MS: u64 = 30_000;
/// 协议探测文本上限：探针只验证通道，不承载业务正文。
const MAX_PROBE_TEXT_CHARS: usize = 200;
/// Node 语法错误的回填上限；错误文本可能带整段源码，不能无限塞回模型。
const MAX_NODE_ERROR_BYTES: usize = 8 * 1024;

/// 一次创建请求。
#[derive(Debug, Clone)]
pub(crate) struct CreateRequest {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) script: String,
    pub(crate) script_name: String,
    pub(crate) env: BTreeMap<String, String>,
    pub(crate) ready_timeout_ms: u64,
    pub(crate) send_timeout_ms: u64,
}

/// 一次更新请求；`None` 表示不改。
#[derive(Debug, Clone)]
pub(crate) struct UpdateRequest {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) script: Option<String>,
    pub(crate) env: Option<BTreeMap<String, String>>,
    pub(crate) ready_timeout_ms: Option<u64>,
    pub(crate) send_timeout_ms: Option<u64>,
}

/// 创建结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateResult {
    pub(crate) bot_id: String,
    pub(crate) custom_bot: String,
    pub(crate) directory: String,
    pub(crate) script: String,
}

/// 更新结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateResult {
    pub(crate) bot_id: String,
    pub(crate) custom_bot: String,
    pub(crate) restart_required: bool,
}

/// 启动结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartResult {
    pub(crate) bot_id: String,
    pub(crate) custom_bot: String,
    pub(crate) already_running: bool,
}

/// 停止结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StopResult {
    pub(crate) bot_id: String,
    pub(crate) custom_bot: String,
    pub(crate) was_running: bool,
}

/// 语法校验结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ValidateResult {
    pub(crate) bot_id: String,
    pub(crate) custom_bot: String,
    pub(crate) directory: String,
    pub(crate) script: String,
    pub(crate) syntax_ok: bool,
    pub(crate) stderr: String,
}

/// 删除结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeleteResult {
    pub(crate) bot_id: String,
    pub(crate) custom_bot: String,
    pub(crate) was_running: bool,
    pub(crate) directory_removed: bool,
}

/// 协议探测结果：只证明宿主与脚本能完成一次真实握手和一次出站回执。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProbeResult {
    pub(crate) bot_id: String,
    pub(crate) custom_bot: String,
    pub(crate) ready: bool,
    pub(crate) outbound_ack: bool,
    pub(crate) inbound_observed: bool,
    pub(crate) latency_ms: u64,
    pub(crate) text: String,
}

/// 自定义 Bot 控制端口（工具只认它，不认 `AppState`）。
#[async_trait]
pub(crate) trait CustomBotControl: Send + Sync {
    async fn create(&self, request: CreateRequest) -> Result<CreateResult, HbotError>;
    async fn update(&self, request: UpdateRequest) -> Result<UpdateResult, HbotError>;
    async fn start(&self, reference: &str) -> Result<StartResult, HbotError>;
    async fn stop(&self, reference: &str) -> Result<StopResult, HbotError>;
    async fn validate(&self, reference: &str) -> Result<ValidateResult, HbotError>;
    async fn delete(&self, reference: &str) -> Result<DeleteResult, HbotError>;
    async fn probe(&self, reference: &str, text: String) -> Result<ProbeResult, HbotError>;
}

/// 生产实现：把动作交回 `AppState` 的现有链路。
pub(crate) struct StateCustomBotControl {
    state: Weak<AppState>,
}

impl StateCustomBotControl {
    pub(crate) fn new(state: Weak<AppState>) -> Self {
        Self { state }
    }

    fn state(&self) -> Result<Arc<AppState>, HbotError> {
        self.state
            .upgrade()
            .ok_or_else(|| HbotError::internal("宿主已经关闭：自定义 Bot 操作无法继续"))
    }

    /// 清单 id 或 `botId` → (`BotId`, 清单 id)。
    async fn resolve(&self, reference: &str) -> Result<(BotId, String), HbotError> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Err(HbotError::invalid("自定义 Bot 的 id 不能为空"));
        }
        let state = self.state()?;
        let root = state.project_root().ok_or_else(|| {
            HbotError::invalid("没有打开的项目：自定义 Bot 的条目在项目根的 bots.json 里")
        })?;
        let reference = reference.to_owned();
        state
            .blocking(move || {
                let doc = bots_doc::read_doc(&root)?;
                if let Ok(uuid) = reference.parse::<uuid::Uuid>() {
                    let id = BotId::from_uuid(uuid);
                    let custom = bots_doc::custom_bot_of(&doc, id).ok_or_else(|| {
                        HbotError::not_found(
                            "custom_bot",
                            format!("bots.json 里没有 platform=custom 的 botId `{reference}`"),
                        )
                    })?;
                    return Ok((id, custom.to_owned()));
                }
                if !manifest::valid_id(&reference) {
                    return Err(HbotError::invalid(format!(
                        "`{reference}` 既不是合法 botId，也不是自定义清单 id（小写字母、数字、-，2..=40）"
                    )));
                }
                let id = bots_doc::bot_for_custom_bot(&doc, &reference).ok_or_else(|| {
                    HbotError::not_found(
                        "custom_bot",
                        format!("bots.json 里没有引用清单 `{reference}` 的 custom Bot"),
                    )
                })?;
                Ok((id, reference))
            })
            .await
    }
}

#[async_trait]
impl CustomBotControl for StateCustomBotControl {
    async fn create(&self, request: CreateRequest) -> Result<CreateResult, HbotError> {
        validate_create(&request)?;
        let state = self.state()?;
        let root = state.project_root().ok_or_else(|| {
            HbotError::invalid("没有打开的项目：自定义 Bot 要写进当前项目的 .hbot/custom-bots/")
        })?;
        let node = plugin_node(&state)?;
        let bot_id = state.ids().bot_id();
        let workspace = state.workspace()?;
        let request = request.clone();
        let custom_id = request.id.clone();
        let root_for_task = root.clone();
        let created = state
            .blocking(move || {
                create_in_project(&root_for_task, &workspace, bot_id, &node, &request)
            })
            .await?;
        Ok(CreateResult {
            bot_id: bot_id.to_string(),
            custom_bot: custom_id,
            directory: created.directory,
            script: created.script,
        })
    }

    async fn update(&self, request: UpdateRequest) -> Result<UpdateResult, HbotError> {
        validate_update(&request)?;
        let state = self.state()?;
        let root = state.project_root().ok_or_else(|| {
            HbotError::invalid("没有打开的项目：自定义 Bot 要写进当前项目的 .hbot/custom-bots/")
        })?;
        let node = plugin_node(&state)?;
        let (bot_id, custom_id) = self.resolve(&request.id).await?;
        let restart_required = state.bots().is_running(&bot_id);
        if !manifest::valid_id(&custom_id) {
            return Err(HbotError::invalid(format!(
                "bots.json 里的 customBot `{custom_id}` 不合法：只能用小写字母、数字和 `-`"
            )));
        }
        let workspace = state.workspace()?;
        let request = request.clone();
        let custom_for_task = custom_id.clone();
        let root_for_task = root.clone();
        state
            .blocking(move || {
                update_in_project(
                    &root_for_task,
                    &workspace,
                    bot_id,
                    &custom_for_task,
                    &node,
                    &request,
                )
            })
            .await?;
        Ok(UpdateResult {
            bot_id: bot_id.to_string(),
            custom_bot: custom_id,
            restart_required,
        })
    }

    async fn start(&self, reference: &str) -> Result<StartResult, HbotError> {
        let state = self.state()?;
        let (bot_id, custom_id) = self.resolve(reference).await?;
        if state.bots().is_running(&bot_id) {
            return Ok(StartResult {
                bot_id: bot_id.to_string(),
                custom_bot: custom_id,
                already_running: true,
            });
        }
        // 先复核清单能读：缺 `pluginNode` / 缺脚本时报 -32002，而不是把错误留到
        // supervisor 启动一半再回滚。
        let root = state.project_root().ok_or_else(|| {
            HbotError::invalid("没有打开的项目：自定义 Bot 的清单在项目根的 .hbot/custom-bots/")
        })?;
        let node = plugin_node(&state)?;
        let custom_for_task = custom_id.clone();
        state
            .blocking(move || manifest::load(&root, &custom_for_task, Some(&node)).map(|_| ()))
            .await?;
        if let Err(error) = crate::app::handlers::bots::start_bot(&state, bot_id).await {
            // 启动失败补最近日志 / 保留适配器自带的 stderr 尾巴；与 bot_start 同一套包装。
            return Err(super::bot_admin::decorate_start_error(&state, bot_id, error).await);
        }
        Ok(StartResult {
            bot_id: bot_id.to_string(),
            custom_bot: custom_id,
            already_running: false,
        })
    }

    async fn stop(&self, reference: &str) -> Result<StopResult, HbotError> {
        let state = self.state()?;
        let (bot_id, custom_id) = self.resolve(reference).await?;
        let was_running = stop_if_running(&state, bot_id, &custom_id).await?;
        Ok(StopResult {
            bot_id: bot_id.to_string(),
            custom_bot: custom_id,
            was_running,
        })
    }

    async fn validate(&self, reference: &str) -> Result<ValidateResult, HbotError> {
        let state = self.state()?;
        let (bot_id, custom_id) = self.resolve(reference).await?;
        let root = state.project_root().ok_or_else(|| {
            HbotError::invalid("没有打开的项目：自定义 Bot 的清单在项目根的 .hbot/custom-bots/")
        })?;
        let node = plugin_node(&state)?;
        let custom_for_task = custom_id.clone();
        let loaded = state
            .blocking(move || manifest::load(&root, &custom_for_task, Some(&node)))
            .await?;
        let script = loaded
            .manifest
            .args
            .first()
            .cloned()
            .ok_or_else(|| HbotError::invalid("清单缺少 args[0] 脚本路径"))?;
        let node_program = loaded.manifest.command.clone();
        let script_path = loaded.dir.join(&script);
        let (syntax_ok, stderr) = state
            .blocking(move || check_node_syntax(&node_program, &script_path))
            .await?;
        Ok(ValidateResult {
            bot_id: bot_id.to_string(),
            custom_bot: custom_id.clone(),
            directory: format!("{}/{}", manifest::DIR, custom_id),
            script,
            syntax_ok,
            stderr,
        })
    }

    async fn probe(&self, reference: &str, text: String) -> Result<ProbeResult, HbotError> {
        let state = self.state()?;
        let (bot_id, custom_id) = self.resolve(reference).await?;
        if state.bots().is_running(&bot_id) || state.bots().is_reserved(&bot_id) {
            return Err(HbotError::conflict(format!(
                "自定义 Bot `{custom_id}` 正在运行或启动中；先 custom_bot_stop 再 probe，\
                 避免同一清单起第二个进程"
            )));
        }
        let root = state.project_root().ok_or_else(|| {
            HbotError::invalid("没有打开的项目：自定义 Bot 的清单在项目根的 .hbot/custom-bots/")
        })?;
        let node = plugin_node(&state)?;
        let custom_for_task = custom_id.clone();
        let loaded = state
            .blocking(move || manifest::load(&root, &custom_for_task, Some(&node)))
            .await?;
        let text = {
            let text = text.trim();
            if text.is_empty() {
                "probe".to_owned()
            } else if text.chars().count() > MAX_PROBE_TEXT_CHARS {
                return Err(HbotError::invalid(format!(
                    "probe 文本最多 {MAX_PROBE_TEXT_CHARS} 字符"
                )));
            } else {
                text.to_owned()
            }
        };

        let adapter = CustomBotAdapter::new(bot_id, loaded);
        let started = Instant::now();
        let mut subscription = adapter.subscribe().await?;
        let envelope = OutboundEnvelope {
            id: state.ids().outbound_id(),
            bot_id,
            conversation_id: state.ids().conversation_id(),
            conversation: ConversationRef::new("probe:default", ConversationKind::Private),
            text: text.clone(),
            reply_to: None,
            attachment: None,
            keyboard: None,
            attempts: 1,
        };
        if let Err(error) = adapter.send(envelope).await {
            adapter.shutdown().await;
            return Err(error);
        }
        let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        // `subscribe` 已经等到 ready；这里只观察脚本是否顺手发了第一条入站事件，
        // 没发不是失败（有些平台 Bot 只在外部事件到来后才说话）。
        let inbound_observed = matches!(
            tokio::time::timeout(
                std::time::Duration::from_millis(500),
                subscription.events.recv()
            )
            .await,
            Ok(Some(_))
        );
        adapter.shutdown().await;
        Ok(ProbeResult {
            bot_id: bot_id.to_string(),
            custom_bot: custom_id,
            ready: true,
            outbound_ack: true,
            inbound_observed,
            latency_ms,
            text,
        })
    }

    async fn delete(&self, reference: &str) -> Result<DeleteResult, HbotError> {
        let state = self.state()?;
        let (bot_id, custom_id) = self.resolve(reference).await?;
        let was_running = stop_if_running(&state, bot_id, &custom_id).await?;

        let root = state.project_root().ok_or_else(|| {
            HbotError::invalid("没有打开的项目：自定义 Bot 的清单在项目根的 .hbot/custom-bots/")
        })?;
        let dir = root.join(manifest::DIR).join(&custom_id);
        let directory_present = dir.exists();
        if directory_present {
            let root_for_check = root.clone();
            let dir_for_check = dir.clone();
            state
                .blocking(move || ensure_inside_project(&root_for_check, &dir_for_check))
                .await?;
        }

        // `bot_delete` 负责 bots.json、DB 行和 per-Bot key；它拒绝运行中的 Bot，
        // 所以上面必须先停。目录清理放在登记删除之后：清单目录是项目的额外产物，
        // 不能让它影响“这个 Bot 已经从 bots.json 里消失”这个权威结果。
        match crate::app::handlers::bots::config::bot_delete(&state, bot_id, None).await {
            crate::dto::Response::Ok { .. } => {}
            crate::dto::Response::Error { error } => {
                return Err(HbotError::internal(format!(
                    "删除自定义 Bot 的登记失败（{}）：{}",
                    error.code, error.message
                )));
            }
        }

        let directory_removed = if directory_present {
            let dir_for_task = dir.clone();
            let custom_for_message = custom_id.clone();
            state
                .blocking(move || {
                    std::fs::remove_dir_all(&dir_for_task).map_err(|error| {
                        HbotError::internal(format!(
                            "Bot 已从 bots.json 与 DB 删除，但清单目录 `{}/{}` 清理失败：{error}",
                            manifest::DIR,
                            custom_for_message
                        ))
                    })
                })
                .await?;
            true
        } else {
            false
        };

        Ok(DeleteResult {
            bot_id: bot_id.to_string(),
            custom_bot: custom_id,
            was_running,
            directory_removed,
        })
    }
}

/// 停一个已经解析好的 custom Bot；删除和 stop 工具共用。
async fn stop_if_running(
    state: &Arc<AppState>,
    bot_id: BotId,
    custom_id: &str,
) -> Result<bool, HbotError> {
    let was_running = state.bots().is_running(&bot_id);
    if was_running {
        match crate::app::handlers::bots::stop_with_reason(
            state,
            bot_id,
            hbot_core::StopReason::User,
        )
        .await
        {
            crate::dto::Response::Ok { .. } => {}
            crate::dto::Response::Error { error } => {
                return Err(HbotError::internal(format!(
                    "停止自定义 Bot 失败（{}）：{}",
                    error.code, error.message
                )));
            }
        }
    } else if state.bots().is_reserved(&bot_id) {
        return Err(HbotError::conflict(format!(
            "自定义 Bot `{custom_id}` 正在启动；等启动完成再继续"
        )));
    }
    Ok(was_running)
}

fn plugin_node(state: &AppState) -> Result<String, HbotError> {
    state
        .agent()
        .resolve_sandbox_config()?
        .node_program()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            HbotError::invalid(
                "自定义 Bot 需要外部 Node：先在 `.hbot/agent.json`（或 HBOT_PLUGIN_NODE）配置 \
                 `pluginNode`，它是“允许运行项目内 Node 代码”的显式开关",
            )
        })
}

/// 只做语法检查，不执行脚本：`node --check` 对 `.mjs/.js/.cjs` 都会按扩展名解析。
///
/// 返回 `(是否通过, 截断后的 stderr)`。执行失败（找不到 pluginNode）是操作错误，
/// 不是“脚本语法错”，必须分开报。
fn check_node_syntax(node: &str, script: &Path) -> Result<(bool, String), HbotError> {
    let output = std::process::Command::new(node)
        .arg("--check")
        .arg(node_script_arg(script))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| {
            HbotError::internal(format!(
                "执行 Node 语法检查失败（`{node} --check`）：{error}"
            ))
        })?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    Ok((
        output.status.success(),
        truncate_text(stderr.trim(), MAX_NODE_ERROR_BYTES),
    ))
}

/// `node --check` 在 Windows 上不认 `std::fs::canonicalize` 的 `\\?\` 前缀
/// （Node 22 会把它误解析成 `C:`）。传给 Node 前只做这一层去前缀，不改变
/// 文件本身；UNC 路径还原成 `\\server\share\...`。
fn node_script_arg(script: &Path) -> std::ffi::OsString {
    #[cfg(windows)]
    {
        let raw = script.as_os_str().to_string_lossy();
        if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{rest}").into();
        }
        if let Some(rest) = raw.strip_prefix(r"\\?\") {
            return rest.into();
        }
    }
    script.as_os_str().to_os_string()
}

fn truncate_text(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

fn validate_create(request: &CreateRequest) -> Result<(), HbotError> {
    if !manifest::valid_id(&request.id) {
        return Err(HbotError::invalid(format!(
            "自定义 Bot id `{}` 不合法：只能用小写字母、数字和 `-`，以字母开头，长度 2..=40",
            request.id
        )));
    }
    validate_name_and_script(&request.name, &request.script_name, &request.script)?;
    validate_env(&request.env)?;
    validate_timeouts(request.ready_timeout_ms, request.send_timeout_ms)
}

fn validate_update(request: &UpdateRequest) -> Result<(), HbotError> {
    if let Some(name) = &request.name {
        validate_name_and_script(name, DEFAULT_SCRIPT_NAME, "")?;
    }
    if let Some(script) = &request.script {
        validate_script(script)?;
    }
    if let Some(env) = &request.env {
        validate_env(env)?;
    }
    if let Some(value) = request.ready_timeout_ms {
        validate_timeouts(value, value)?;
    }
    if let Some(value) = request.send_timeout_ms {
        validate_timeouts(value, value)?;
    }
    Ok(())
}

fn validate_name_and_script(name: &str, script_name: &str, script: &str) -> Result<(), HbotError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(HbotError::invalid(
            "自定义 Bot 的 name 必须非空且不超过 80 个字符",
        ));
    }
    let script_name = script_name.trim();
    if script_name.is_empty()
        || script_name.contains(['/', '\\'])
        || !(script_name.ends_with(".mjs")
            || script_name.ends_with(".js")
            || script_name.ends_with(".cjs"))
    {
        return Err(HbotError::invalid(
            "scriptName 必须是 Bot 目录内的单层文件名，并以 .mjs / .js / .cjs 结尾",
        ));
    }
    if !script.is_empty() {
        validate_script(script)?;
    }
    Ok(())
}

fn validate_script(script: &str) -> Result<(), HbotError> {
    if script.trim().is_empty() {
        return Err(HbotError::invalid(
            "script 不能为空：外部进程没有可执行的入口",
        ));
    }
    if script.len() > MAX_SCRIPT_BYTES {
        return Err(HbotError::invalid(format!(
            "script 有 {} 字节，超过上限 {MAX_SCRIPT_BYTES}；脚本正文不该塞进工具参数",
            script.len()
        )));
    }
    if script.contains('\0') {
        return Err(HbotError::invalid("script 不能包含 NUL"));
    }
    Ok(())
}

fn validate_env(env: &BTreeMap<String, String>) -> Result<(), HbotError> {
    if env.len() > 32 {
        return Err(HbotError::invalid(format!(
            "env 最多 32 项，收到 {}",
            env.len()
        )));
    }
    for (key, value) in env {
        if !valid_env_key(key) {
            return Err(HbotError::invalid(format!(
                "env 键 `{key}` 不合法：只允许字母、数字、下划线，且不能以数字开头"
            )));
        }
        if value.contains('\0') || value.chars().count() > 1024 {
            return Err(HbotError::invalid(format!(
                "env `{key}` 超过 1024 字符或包含 NUL"
            )));
        }
    }
    Ok(())
}

fn valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    key.chars().count() <= 64 && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn validate_timeouts(ready: u64, send: u64) -> Result<(), HbotError> {
    for (label, value) in [("readyTimeoutMs", ready), ("sendTimeoutMs", send)] {
        if !(1_000..=30_000).contains(&value) {
            return Err(HbotError::invalid(format!(
                "{label} 必须在 1000..=30000，收到 {value}"
            )));
        }
    }
    Ok(())
}

struct Written {
    directory: String,
    script: String,
}

fn create_in_project(
    root: &Path,
    workspace: &Workspace,
    bot_id: BotId,
    node: &str,
    request: &CreateRequest,
) -> Result<Written, HbotError> {
    let dir = root.join(manifest::DIR).join(&request.id);
    if dir.exists() {
        return Err(HbotError::conflict(format!(
            "自定义 Bot `{}` 的目录已经存在：改 id，或先用 custom_bot_update",
            request.id
        )));
    }
    std::fs::create_dir_all(&dir).map_err(|error| {
        HbotError::internal(format!(
            "创建自定义 Bot 目录 `{}/{}/` 失败：{error}",
            manifest::DIR,
            request.id
        ))
    })?;
    let result = write_new_bot(root, workspace, bot_id, node, request, &dir);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

fn write_new_bot(
    root: &Path,
    workspace: &Workspace,
    bot_id: BotId,
    node: &str,
    request: &CreateRequest,
    dir: &Path,
) -> Result<Written, HbotError> {
    ensure_inside_project(root, dir)?;
    std::fs::write(dir.join(&request.script_name), &request.script).map_err(|error| {
        HbotError::internal(format!("写入脚本 `{}` 失败：{error}", request.script_name))
    })?;
    let manifest = json!({
        "schemaVersion": manifest::SCHEMA_VERSION,
        "id": request.id,
        "name": request.name,
        "command": node,
        "args": [request.script_name],
        "env": request.env,
        "readyTimeoutMs": request.ready_timeout_ms,
        "sendTimeoutMs": request.send_timeout_ms,
    });
    write_json(&dir.join(manifest::MANIFEST_FILE), &manifest)?;
    manifest::load(root, &request.id, Some(node))?;

    let mut doc = bots_doc::read_doc(root)?;
    if let Some(existing) = bots_doc::bot_for_custom_bot(&doc, &request.id) {
        return Err(HbotError::conflict(format!(
            "bots.json 里已经有引用清单 `{}` 的 Bot（botId {existing}）：先删旧条目或换 id",
            request.id
        )));
    }
    bots_doc::create(
        &mut doc,
        bot_id,
        &request.name,
        Some(crate::app::runtime::custom::PLATFORM),
        None,
        Some(&BotConnectionInput {
            custom_bot: Some(request.id.clone()),
            ..BotConnectionInput::default()
        }),
    )?;
    write_bots(workspace, &doc)?;
    Ok(Written {
        directory: format!("{}/{}", manifest::DIR, request.id),
        script: format!("{}/{}/{}", manifest::DIR, request.id, request.script_name),
    })
}

fn update_in_project(
    root: &Path,
    workspace: &Workspace,
    bot_id: BotId,
    custom_id: &str,
    node: &str,
    request: &UpdateRequest,
) -> Result<(), HbotError> {
    let loaded = manifest::load(root, custom_id, Some(node))?;
    let dir = loaded.dir;
    let script_name = loaded
        .manifest
        .args
        .first()
        .cloned()
        .ok_or_else(|| HbotError::invalid("清单缺少 args[0] 脚本路径"))?;
    let old_manifest = std::fs::read(dir.join(manifest::MANIFEST_FILE))
        .map_err(|error| HbotError::internal(format!("读旧清单失败：{error}")))?;
    let old_script = std::fs::read(dir.join(&script_name)).ok();

    let result = (|| {
        if let Some(script) = &request.script {
            std::fs::write(dir.join(&script_name), script).map_err(|error| {
                HbotError::internal(format!("写入脚本 `{script_name}` 失败：{error}"))
            })?;
        }
        let name = request
            .name
            .clone()
            .unwrap_or_else(|| loaded.manifest.name.clone());
        let manifest_value = json!({
            "schemaVersion": manifest::SCHEMA_VERSION,
            "id": custom_id,
            "name": name,
            "command": node,
            "args": loaded.manifest.args,
            "env": request.env.clone().unwrap_or(loaded.manifest.env),
            "readyTimeoutMs": request
                .ready_timeout_ms
                .unwrap_or(loaded.manifest.ready_timeout_ms),
            "sendTimeoutMs": request
                .send_timeout_ms
                .unwrap_or(loaded.manifest.send_timeout_ms),
        });
        write_json(&dir.join(manifest::MANIFEST_FILE), &manifest_value)?;
        manifest::load(root, custom_id, Some(node))?;
        let mut doc = bots_doc::read_doc(root)?;
        bots_doc::update(&mut doc, bot_id, request.name.as_deref(), None, None, None)?;
        write_bots(workspace, &doc)
    })();

    if result.is_err() {
        let _ = std::fs::write(dir.join(manifest::MANIFEST_FILE), old_manifest);
        match old_script {
            Some(old) => {
                let _ = std::fs::write(dir.join(&script_name), old);
            }
            None => {
                let _ = std::fs::remove_file(dir.join(&script_name));
            }
        }
    }
    result
}

fn write_json(path: &Path, value: &Value) -> Result<(), HbotError> {
    let text = serde_json::to_string_pretty(value)
        .map(|text| text + "\n")
        .map_err(|error| HbotError::internal(format!("序列化清单失败：{error}")))?;
    std::fs::write(path, text)
        .map_err(|error| HbotError::internal(format!("写入 `{}` 失败：{error}", path.display())))
}

fn write_bots(workspace: &Workspace, doc: &Value) -> Result<(), HbotError> {
    let text = bots_doc::serialize_doc(doc)?;
    workspace.write_file(Path::new(BOTS_FILE), &text, None)?;
    Ok(())
}

fn ensure_inside_project(root: &Path, dir: &Path) -> Result<(), HbotError> {
    let canonical_root = std::fs::canonicalize(root).map_err(|error| {
        HbotError::internal(format!("项目根不可用，无法创建自定义 Bot：{error}"))
    })?;
    let canonical_dir = std::fs::canonicalize(dir)
        .map_err(|error| HbotError::internal(format!("自定义 Bot 目录不可用：{error}")))?;
    if !canonical_dir.starts_with(&canonical_root) {
        return Err(HbotError::denied(format!(
            "自定义 Bot 目录 `{}` 经符号链接指向项目外；拒绝写入",
            manifest::DIR
        )));
    }
    Ok(())
}

impl CreateResult {
    fn to_value(&self) -> Value {
        json!({
            "botId": self.bot_id,
            "customBot": self.custom_bot,
            "directory": self.directory,
            "script": self.script,
            "next": "用 custom_bot_start 启动；启动前确认 .hbot/agent.json 的 pluginNode",
        })
    }
}

impl UpdateResult {
    fn to_value(&self) -> Value {
        json!({
            "botId": self.bot_id,
            "customBot": self.custom_bot,
            "restartRequired": self.restart_required,
            "next": if self.restart_required {
                "清单已更新，但旧进程仍在跑旧脚本；用 custom_bot_stop 再 custom_bot_start 才会生效"
            } else {
                "用 custom_bot_start 启动新版本；运行中的进程不会自动重启"
            },
        })
    }
}

impl StartResult {
    fn to_value(&self) -> Value {
        json!({
            "botId": self.bot_id,
            "customBot": self.custom_bot,
            "alreadyRunning": self.already_running,
        })
    }
}

impl StopResult {
    fn to_value(&self) -> Value {
        json!({
            "botId": self.bot_id,
            "customBot": self.custom_bot,
            "wasRunning": self.was_running,
        })
    }
}

impl ValidateResult {
    fn to_value(&self) -> Value {
        json!({
            "botId": self.bot_id,
            "customBot": self.custom_bot,
            "directory": self.directory,
            "script": self.script,
            "syntaxOk": self.syntax_ok,
            "stderr": self.stderr,
            "next": if self.syntax_ok {
                "语法通过；可以 custom_bot_start，再用 bot_conversations + bot_inject 验证"
            } else {
                "先按 stderr 修脚本，再重新运行 custom_bot_validate"
            },
        })
    }
}

impl DeleteResult {
    fn to_value(&self) -> Value {
        json!({
            "botId": self.bot_id,
            "customBot": self.custom_bot,
            "wasRunning": self.was_running,
            "directoryRemoved": self.directory_removed,
        })
    }
}

impl ProbeResult {
    fn to_value(&self) -> Value {
        json!({
            "botId": self.bot_id,
            "customBot": self.custom_bot,
            "ready": self.ready,
            "outboundAck": self.outbound_ack,
            "inboundObserved": self.inbound_observed,
            "latencyMs": self.latency_ms,
            "text": self.text,
            "next": "协议通路已通；平台连通性仍要用真实 bot_start + bot_inject 验证",
        })
    }
}

// ---------------------------------------------------------------------------
// 工具
// ---------------------------------------------------------------------------

struct CustomBotCreateTool {
    control: Arc<dyn CustomBotControl>,
}

struct CustomBotUpdateTool {
    control: Arc<dyn CustomBotControl>,
}

struct CustomBotStartTool {
    control: Arc<dyn CustomBotControl>,
}

struct CustomBotStopTool {
    control: Arc<dyn CustomBotControl>,
}

struct CustomBotValidateTool {
    control: Arc<dyn CustomBotControl>,
}

struct CustomBotDeleteTool {
    control: Arc<dyn CustomBotControl>,
}

struct CustomBotProbeTool {
    control: Arc<dyn CustomBotControl>,
}

fn parse_create(args: &Value) -> Result<CreateRequest, HbotError> {
    let id = required_string(args, "id")?;
    let name = optional_string(args, "name").unwrap_or_else(|| id.clone());
    let script = required_string(args, "script")?;
    let script_name =
        optional_string(args, "scriptName").unwrap_or_else(|| DEFAULT_SCRIPT_NAME.to_owned());
    let env = optional_env(args)?;
    let ready = optional_u64(args, "readyTimeoutMs")?.unwrap_or(5_000);
    let send = optional_u64(args, "sendTimeoutMs")?.unwrap_or(5_000);
    Ok(CreateRequest {
        id,
        name,
        script,
        script_name,
        env: env.unwrap_or_default(),
        ready_timeout_ms: ready,
        send_timeout_ms: send,
    })
}

fn parse_update(args: &Value) -> Result<UpdateRequest, HbotError> {
    let id = required_string(args, "id")?;
    let name = optional_nonempty_string(args, "name")?;
    let script = optional_nonempty_string(args, "script")?;
    let env = optional_env(args)?;
    let ready = optional_u64(args, "readyTimeoutMs")?;
    let send = optional_u64(args, "sendTimeoutMs")?;
    Ok(UpdateRequest {
        id,
        name,
        script,
        env,
        ready_timeout_ms: ready,
        send_timeout_ms: send,
    })
}

fn required_string(args: &Value, key: &str) -> Result<String, HbotError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| HbotError::invalid(format!("缺少字符串参数 `{key}`")))
}

fn optional_string(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// `None` = 没传；传了但为空/非字符串 = 参数错误（更新面不能用空值表达“不改”）。
fn optional_nonempty_string(args: &Value, key: &str) -> Result<Option<String>, HbotError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() => Ok(Some(value.trim().to_owned())),
        Some(_) => Err(HbotError::invalid(format!(
            "`{key}` 传了就必须是非空字符串；不改就省略"
        ))),
    }
}

fn optional_u64(args: &Value, key: &str) -> Result<Option<u64>, HbotError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| HbotError::invalid(format!("`{key}` 必须是整数"))),
    }
}

fn optional_env(args: &Value) -> Result<Option<BTreeMap<String, String>>, HbotError> {
    let Some(value) = args.get("env") else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let object = value
        .as_object()
        .ok_or_else(|| HbotError::invalid("`env` 必须是对象（键 → 字符串）"))?;
    let mut env = BTreeMap::new();
    for (key, value) in object {
        let text = value
            .as_str()
            .ok_or_else(|| HbotError::invalid(format!("`env.{key}` 必须是字符串")))?;
        env.insert(key.clone(), text.to_owned());
    }
    Ok(Some(env))
}

#[async_trait]
impl Tool for CustomBotCreateTool {
    fn name(&self) -> &str {
        "custom_bot_create"
    }

    fn description(&self) -> &str {
        "在当前项目创建一个自定义 Bot：写入 `.hbot/custom-bots/<id>/bot.json` 与 Node 脚本，\
         并在 `bots.json` 注册 `platform=custom` 入口。不会自动启动；需要项目已配置 \
         `pluginNode`。同名目录已存在会拒绝，不覆盖。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "清单 id 与目录名；小写字母开头，2..=40" },
                "name": { "type": "string", "description": "展示名；缺省用 id" },
                "script": { "type": "string", "description": "Node 脚本正文（.mjs/.js/.cjs），会写到清单目录" },
                "scriptName": { "type": "string", "description": "脚本文件名，缺省 bot.mjs；只能是单层文件名" },
                "env": { "type": "object", "description": "追加给子进程的环境变量；不继承宿主其余变量" },
                "readyTimeoutMs": { "type": "integer", "minimum": 1000, "maximum": 30000 },
                "sendTimeoutMs": { "type": "integer", "minimum": 1000, "maximum": 30000 }
            },
            "required": ["id", "script"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(WRITE_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let request = parse_create(&args)?;
        match self.control.create(request).await {
            Ok(result) => Ok(ToolOutput::text(result.to_value().to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for CustomBotUpdateTool {
    fn name(&self) -> &str {
        "custom_bot_update"
    }

    fn description(&self) -> &str {
        "更新当前项目已有的自定义 Bot：改清单 name/env/超时，或替换同一脚本文件的内容。\
         不改变 id、脚本文件名与启动命令；运行中的进程不会自动重启，返回 restartRequired=true。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "自定义清单 id 或 botId" },
                "name": { "type": "string" },
                "script": { "type": "string", "description": "替换脚本正文；文件名沿用清单 args[0]" },
                "env": { "type": "object" },
                "readyTimeoutMs": { "type": "integer", "minimum": 1000, "maximum": 30000 },
                "sendTimeoutMs": { "type": "integer", "minimum": 1000, "maximum": 30000 }
            },
            "required": ["id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(WRITE_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let request = parse_update(&args)?;
        match self.control.update(request).await {
            Ok(result) => Ok(ToolOutput::text(result.to_value().to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for CustomBotStartTool {
    fn name(&self) -> &str {
        "custom_bot_start"
    }

    fn description(&self) -> &str {
        "启动当前项目的自定义 Bot：按 `bots.json` 的 custom 条目走真实 `bot_start`，\
         外部 Node 进程连上后 Bot 才开始收消息。已在运行则返回 alreadyRunning；\
         握手失败会把子进程 stderr 尾部带进错误。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "自定义清单 id 或 botId" }
            },
            "required": ["id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Command
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(LIFECYCLE_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let id = required_string(&args, "id")?;
        match self.control.start(&id).await {
            Ok(result) => Ok(ToolOutput::text(result.to_value().to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for CustomBotStopTool {
    fn name(&self) -> &str {
        "custom_bot_stop"
    }

    fn description(&self) -> &str {
        "停止当前项目的自定义 Bot：走 `bot_stop` 的同一套收尾（onStop、取消作业/等待、\
         排空 outbox）。本来没在跑则返回 wasRunning=false。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "自定义清单 id 或 botId" }
            },
            "required": ["id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Command
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(LIFECYCLE_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let id = required_string(&args, "id")?;
        match self.control.stop(&id).await {
            Ok(result) => Ok(ToolOutput::text(result.to_value().to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for CustomBotValidateTool {
    fn name(&self) -> &str {
        "custom_bot_validate"
    }

    fn description(&self) -> &str {
        "校验一个自定义 Bot 的清单与 Node 脚本语法：读取 bot.json 的路径/命令/参数，\
         再执行 `node --check`，不会启动进程。清单错误直接报错；脚本语法错误返回 \
         `syntaxOk=false` 和截断后的 stderr，方便按行修。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "自定义清单 id 或 botId" }
            },
            "required": ["id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Command
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(VALIDATE_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let id = required_string(&args, "id")?;
        match self.control.validate(&id).await {
            Ok(result) => Ok(ToolOutput::text(result.to_value().to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for CustomBotDeleteTool {
    fn name(&self) -> &str {
        "custom_bot_delete"
    }

    fn description(&self) -> &str {
        "删除一个自定义 Bot：运行中先停，再删 bots.json 条目、DB 登记、per-Bot key，\
         最后删 `.hbot/custom-bots/<id>/` 目录。只接受 platform=custom 的 Bot；不可恢复。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "自定义清单 id 或 botId" }
            },
            "required": ["id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Command
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(LIFECYCLE_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let id = required_string(&args, "id")?;
        match self.control.delete(&id).await {
            Ok(result) => Ok(ToolOutput::text(result.to_value().to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for CustomBotProbeTool {
    fn name(&self) -> &str {
        "custom_bot_probe"
    }

    fn description(&self) -> &str {
        "对自定义 Bot 做一次真实协议探测：临时拉起清单里的 Node 子进程，等到 ready，\
         发一条 outbound 并等 outbound_result 回执，随后按 `bot_stop` 同一套收尾停掉。\
         不写 DB、不进 supervisor；只证明 hello/ready/outbound/ack 通路，不代表业务平台已连通。\
         Bot 已在运行或启动中时拒绝，避免起第二个进程。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "自定义清单 id 或 botId" },
                "text": {
                    "type": "string",
                    "maxLength": MAX_PROBE_TEXT_CHARS,
                    "description": "探针 outbound 正文；缺省 probe"
                }
            },
            "required": ["id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Command
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(LIFECYCLE_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let id = required_string(&args, "id")?;
        let text = optional_string(&args, "text").unwrap_or_else(|| "probe".to_owned());
        match self.control.probe(&id, text).await {
            Ok(result) => Ok(ToolOutput::text(result.to_value().to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

/// 七个工具的名字，测试与提示词诊断用。
#[cfg(test)]
pub(crate) const TOOL_NAMES: [&str; 7] = [
    "custom_bot_create",
    "custom_bot_update",
    "custom_bot_start",
    "custom_bot_stop",
    "custom_bot_validate",
    "custom_bot_delete",
    "custom_bot_probe",
];

/// 把七个工具注册进注册表；未接线时调用方不该调用本函数。
pub(crate) fn register_tools(registry: &mut ToolRegistry, control: Arc<dyn CustomBotControl>) {
    registry.register(Arc::new(CustomBotCreateTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(CustomBotUpdateTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(CustomBotStartTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(CustomBotStopTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(CustomBotValidateTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(CustomBotDeleteTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(CustomBotProbeTool { control }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn node_script_arg_strips_windows_verbatim_prefix() {
        assert_eq!(
            node_script_arg(Path::new(r"\\?\C:\project\.hbot\custom-bots\demo\bot.mjs"))
                .to_string_lossy(),
            r"C:\project\.hbot\custom-bots\demo\bot.mjs"
        );
        assert_eq!(
            node_script_arg(Path::new(r"\\?\UNC\server\share\bot.mjs")).to_string_lossy(),
            r"\\server\share\bot.mjs"
        );
    }

    #[test]
    fn tool_schemas_are_closed_and_require_id() {
        let control: Arc<dyn CustomBotControl> =
            Arc::new(StateCustomBotControl { state: Weak::new() });
        let mut registry = ToolRegistry::new();
        register_tools(&mut registry, control);
        for name in TOOL_NAMES {
            let tool = registry.get(name).expect("已注册");
            let schema = tool.schema();
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
            assert_eq!(schema["required"][0], "id", "{name}");
        }
    }

    #[test]
    fn create_parser_rejects_bad_env_and_timeouts() {
        let bad = json!({"id": "demo", "script": "x", "env": {"A": 1}});
        assert!(parse_create(&bad).is_err());
        let bad = json!({"id": "demo", "script": "x", "readyTimeoutMs": 999});
        let request = parse_create(&bad).expect("schema 只管类型；范围交给控制层");
        assert!(validate_create(&request).is_err());
    }

    #[test]
    fn update_parser_rejects_empty_overrides() {
        let bad = json!({"id": "demo", "name": ""});
        assert!(parse_update(&bad).is_err());
        let bad = json!({"id": "demo", "script": "   "});
        assert!(parse_update(&bad).is_err());
        parse_update(&json!({"id": "demo", "name": "新名字"})).expect("省略/非空都合法");
    }

    #[test]
    fn validate_create_rejects_path_like_script_names() {
        let request = CreateRequest {
            id: "demo".to_owned(),
            name: "演示".to_owned(),
            script: "console.log(1)".to_owned(),
            script_name: "../bot.mjs".to_owned(),
            env: BTreeMap::new(),
            ready_timeout_ms: 5_000,
            send_timeout_ms: 5_000,
        };
        assert!(validate_create(&request).is_err());
        let request = CreateRequest {
            script_name: "bot.mjs".to_owned(),
            ..request
        };
        validate_create(&request).expect("合法");
    }

    #[test]
    fn resolve_helpers_only_accept_custom_platform() {
        let doc = json!({"bots": [
            {"id": "33333333-3333-4333-8333-333333333333", "platform": "custom", "customBot": "demo"},
            {"id": "44444444-4444-4444-8444-444444444444", "platform": "onebot11", "customBot": "other"}
        ]});
        let id = BotId::from_uuid(
            uuid::Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap(),
        );
        assert_eq!(bots_doc::custom_bot_of(&doc, id), Some("demo"));
        assert_eq!(bots_doc::bot_for_custom_bot(&doc, "demo"), Some(id));
        assert_eq!(bots_doc::bot_for_custom_bot(&doc, "other"), None);
    }

    #[test]
    fn env_keys_reject_dashes_and_leading_digits() {
        let mut env = BTreeMap::new();
        env.insert("BOT_HOST".to_owned(), "play.example.com".to_owned());
        validate_env(&env).expect("合法");

        env.insert("bad-key".to_owned(), "x".to_owned());
        assert!(validate_env(&env).is_err());
        env.remove("bad-key");
        env.insert("1TOKEN".to_owned(), "x".to_owned());
        assert!(validate_env(&env).is_err());
    }

    fn node_available() -> bool {
        std::process::Command::new("node")
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    #[tokio::test]
    async fn create_start_and_stop_use_the_same_runtime_as_bot_start() {
        if !node_available() {
            eprintln!("跳过：本机没有 node");
            return;
        }
        let dir = crate::app::test_support::TempDir::new("custom-agent-tools");
        let project = dir.path().join("project");
        let data = dir.path().join("data");
        std::fs::create_dir_all(project.join("src")).expect("项目目录");
        std::fs::create_dir_all(&data).expect("数据目录");
        std::fs::write(
            project.join("src").join("main.ts"),
            r#"
import { defineBot, reply } from 'hbot';

export default defineBot({
  async onMessage(ctx) {
    reply(`收到：${ctx.text}`);
  },
});
"#,
        )
        .expect("handler");
        std::fs::write(data.join("agent.json"), r#"{"pluginNode":"node"}"#).expect("agent.json");

        let state = Arc::new(
            AppState::open(
                &data,
                Arc::new(hbot_adapters::SystemClock),
                Arc::new(crate::app::ids::UuidIds),
            )
            .expect("打开 AppState"),
        );
        state.open_project(&project).await.expect("打开项目");
        state.wire_agent_custom_bots();
        let control = state.agent().custom_bots().expect("工具端口已接线");
        let workspace = state.workspace().expect("工作区");
        let cancel = hbot_agent::CancellationToken::new();
        let ctx = ToolCtx {
            workspace,
            sandbox: hbot_core::SandboxMode::WorkspaceWrite,
            cancel: &cancel,
            session_id: hbot_core::SessionId::from_uuid(uuid::Uuid::nil()),
            call_id: "custom-bot-test",
            edits: None,
            command: None,
            device: None,
        };

        let create_tool = CustomBotCreateTool {
            control: Arc::clone(&control),
        };
        let output = create_tool
            .run(
                json!({
                    "id": "demo",
                    "name": "演示 测试",
                    "script": r#"
const readline = require('node:readline');
console.log(JSON.stringify({ type: 'ready', name: 'demo' }));
const rl = readline.createInterface({ input: process.stdin });
rl.on('line', (line) => {
  const message = JSON.parse(line);
  if (message.type === 'stop') process.exit(0);
});
setInterval(() => {}, 1000);
"#,
                    "scriptName": "bot.cjs",
                    "readyTimeoutMs": 5_000,
                    "sendTimeoutMs": 5_000,
                }),
                &ctx,
            )
            .await
            .expect("工具执行");
        assert!(!output.is_error, "{}", output.content);
        let created: Value = serde_json::from_str(&output.content).expect("工具输出 JSON");
        let bot_id = created["botId"].as_str().expect("botId").to_owned();
        assert_eq!(created["customBot"], "demo");
        assert!(
            project.join(".hbot/custom-bots/demo/bot.json").is_file(),
            "清单必须落在项目内"
        );

        let update_tool = CustomBotUpdateTool {
            control: Arc::clone(&control),
        };
        let updated = update_tool
            .run(
                json!({
                    "id": bot_id.clone(),
                    "name": "演示 更新",
                    "script": r#"
const fs = require('node:fs');
const readline = require('node:readline');
fs.writeFileSync('updated.txt', 'updated\n');
console.log(JSON.stringify({ type: 'ready', name: 'demo' }));
const rl = readline.createInterface({ input: process.stdin });
rl.on('line', (line) => {
  const message = JSON.parse(line);
  if (message.type === 'outbound') {
    console.log(JSON.stringify({ type: 'outbound_result', id: message.id, ok: true }));
  }
  if (message.type === 'stop') process.exit(0);
});
setInterval(() => {}, 1000);
"#,
                    "readyTimeoutMs": 6_000,
                }),
                &ctx,
            )
            .await
            .expect("更新工具执行");
        assert!(!updated.is_error, "{}", updated.content);
        let manifest: Value = serde_json::from_str(
            &std::fs::read_to_string(project.join(".hbot/custom-bots/demo/bot.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["name"], "演示 更新");
        assert_eq!(manifest["readyTimeoutMs"], 6_000);

        let validate_tool = CustomBotValidateTool {
            control: Arc::clone(&control),
        };
        let validated = validate_tool
            .run(json!({ "id": bot_id.clone() }), &ctx)
            .await
            .expect("校验工具");
        assert!(!validated.is_error, "{}", validated.content);
        let validated: Value = serde_json::from_str(&validated.content).expect("校验输出 JSON");
        assert_eq!(validated["syntaxOk"], true, "{validated}");

        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(project.join("bots.json")).unwrap())
                .unwrap();
        assert_eq!(
            bots_doc::bot_for_custom_bot(&doc, "demo").map(|id| id.to_string()),
            Some(bot_id.clone())
        );

        let probe_tool = CustomBotProbeTool {
            control: Arc::clone(&control),
        };
        let probed = probe_tool
            .run(json!({ "id": "demo", "text": "探针" }), &ctx)
            .await
            .expect("探测工具");
        assert!(!probed.is_error, "{}", probed.content);
        let probed: Value = serde_json::from_str(&probed.content).expect("探测输出 JSON");
        assert_eq!(probed["ready"], true, "{probed}");
        assert_eq!(probed["outboundAck"], true, "{probed}");
        assert_eq!(probed["inboundObserved"], false, "{probed}");
        assert!(!state.bots().is_running(&bot_id.parse().expect("bot id")));

        let start_tool = CustomBotStartTool {
            control: Arc::clone(&control),
        };
        let started = start_tool
            .run(json!({ "id": "demo" }), &ctx)
            .await
            .expect("启动工具");
        assert!(!started.is_error, "{}", started.content);
        assert!(
            project.join(".hbot/custom-bots/demo/updated.txt").is_file(),
            "custom_bot_update 的脚本必须真的被启动"
        );
        let id: BotId = bot_id.parse().expect("bot id");
        assert!(state.bots().is_running(&id));

        let probe_running = probe_tool
            .run(json!({ "id": bot_id.clone() }), &ctx)
            .await
            .expect("运行中探测");
        assert!(probe_running.is_error, "{}", probe_running.content);
        assert!(
            probe_running.content.contains("先 custom_bot_stop"),
            "运行中必须拒绝起第二个进程：{}",
            probe_running.content
        );

        let running_update = update_tool
            .run(
                json!({ "id": bot_id.clone(), "name": "演示 运行中更新" }),
                &ctx,
            )
            .await
            .expect("运行中更新");
        assert!(!running_update.is_error, "{}", running_update.content);
        let running_update: Value =
            serde_json::from_str(&running_update.content).expect("更新输出 JSON");
        assert_eq!(running_update["restartRequired"], true, "{running_update}");

        let stop_tool = CustomBotStopTool {
            control: Arc::clone(&control),
        };
        let stopped = stop_tool
            .run(json!({ "id": bot_id }), &ctx)
            .await
            .expect("停止工具");
        assert!(!stopped.is_error, "{}", stopped.content);
        assert!(!state.bots().is_running(&id));

        // 停掉之后把脚本改成语法错误：validate 必须只报 syntaxOk=false，不启动进程；
        // delete 必须连目录和 bots.json 条目一起清掉，给下一轮迭代让位。
        let invalid = update_tool
            .run(
                json!({
                    "id": bot_id.clone(),
                    "script": "const = ;",
                }),
                &ctx,
            )
            .await
            .expect("写入坏脚本");
        assert!(!invalid.is_error, "{}", invalid.content);
        let invalid_validate = validate_tool
            .run(json!({ "id": bot_id.clone() }), &ctx)
            .await
            .expect("校验坏脚本");
        assert!(!invalid_validate.is_error, "{}", invalid_validate.content);
        let invalid_validate: Value =
            serde_json::from_str(&invalid_validate.content).expect("校验输出 JSON");
        assert_eq!(invalid_validate["syntaxOk"], false, "{invalid_validate}");
        assert!(
            invalid_validate["stderr"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "语法错误必须带回 stderr：{invalid_validate}"
        );

        let failed_start = start_tool
            .run(json!({ "id": bot_id.clone() }), &ctx)
            .await
            .expect("启动坏脚本");
        assert!(failed_start.is_error, "{}", failed_start.content);
        assert!(
            failed_start.content.contains("stderr") || failed_start.content.contains("ready"),
            "启动失败必须带回子进程 stderr / 握手原因：{}",
            failed_start.content
        );
        assert!(!state.bots().is_running(&id));

        let delete_tool = CustomBotDeleteTool {
            control: Arc::clone(&control),
        };
        let deleted = delete_tool
            .run(json!({ "id": bot_id.clone() }), &ctx)
            .await
            .expect("删除工具");
        assert!(!deleted.is_error, "{}", deleted.content);
        let deleted: Value = serde_json::from_str(&deleted.content).expect("删除输出 JSON");
        assert_eq!(deleted["wasRunning"], false, "{deleted}");
        assert_eq!(deleted["directoryRemoved"], true, "{deleted}");
        assert!(
            !project.join(".hbot/custom-bots/demo").exists(),
            "delete 必须清掉清单目录"
        );
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(project.join("bots.json")).unwrap())
                .unwrap();
        assert_eq!(bots_doc::bot_for_custom_bot(&doc, "demo"), None);
    }
}
