//! 产品内 Agent 的 Bot 管理工具面（任意平台）。
//!
//! 三张工具面的分工：
//!
//! - [`super::bot_dev`]：诊断、会话、注入、运行态、日志、试聊；
//! - [`super::custom_bots`]：`.hbot/custom-bots/<id>/bot.json` 清单与 Node 脚本；
//! - 本模块：项目里有哪些 Bot、加一个、改名/改连接、起停、删掉。
//!
//! 每个动作都转调现有 handler（`bot_list` / `bot_create` / `bot_update` /
//! `start_bot` / `stop_with_reason` / `bot_delete`），不另建写盘或启动路径：
//! `bots.json` 的校验、`baseHash` 冲突和事件推送因此与 UI 完全一致。
//!
//! `platform = custom` 一律指回 `custom_bot_*`：通用工具建不出清单目录与脚本，
//! 建出来只会得到一个指向不存在文件的 Bot。

use std::sync::{Arc, Weak};

use async_trait::async_trait;
use hbot_agent::{Risk, Tool, ToolCtx, ToolOutput, ToolRegistry};
use hbot_core::{BotId, HbotError};
use serde_json::{Map, Value, json};

use super::bot_dev::response_value;
use crate::app::AppState;
use crate::app::runtime::bots_doc;
use crate::dto::BotConnectionInput;

/// 列表与建改删的超时：一次 `bots.json` 读 → 改 → 原子写，外加一次索引查询。
const ADMIN_TIMEOUT_MS: u64 = 30_000;
/// 起停的超时：启动要编译项目、装配隔离，和生命周期命令同一档。
const LIFECYCLE_TIMEOUT_MS: u64 = 60_000;

/// 新建一条 Bot 的入参（已从工具参数解析成契约类型）。
pub(crate) struct CreateRequest {
    pub(crate) name: String,
    pub(crate) platform: String,
    pub(crate) connection: BotConnectionInput,
}

/// 更新一条 Bot 的入参；`None` 表示不改这一项。
pub(crate) struct UpdateRequest {
    pub(crate) bot_id: BotId,
    pub(crate) name: Option<String>,
    pub(crate) platform: Option<String>,
    pub(crate) connection: Option<BotConnectionInput>,
}

/// Bot 管理工具的控制端口；工具只认它，不直接碰 `AppState`。
#[async_trait]
pub(crate) trait BotAdminControl: Send + Sync {
    async fn list(&self) -> Result<Value, HbotError>;
    async fn create(&self, request: CreateRequest) -> Result<Value, HbotError>;
    async fn update(&self, request: UpdateRequest) -> Result<Value, HbotError>;
    async fn start(&self, bot_id: BotId) -> Result<Value, HbotError>;
    async fn stop(&self, bot_id: BotId) -> Result<Value, HbotError>;
    async fn delete(&self, bot_id: BotId) -> Result<Value, HbotError>;
}

/// 生产实现：动作全部交回现有 handler。
pub(crate) struct StateBotAdminControl {
    state: Weak<AppState>,
}

impl StateBotAdminControl {
    pub(crate) fn new(state: Weak<AppState>) -> Self {
        Self { state }
    }

    fn state(&self) -> Result<Arc<AppState>, HbotError> {
        self.state
            .upgrade()
            .ok_or_else(|| HbotError::internal("宿主已经关闭：Bot 管理工具无法继续"))
    }

    /// 读 `bots.json`，返回这个 Bot 的 custom 清单 id（不是自定义 Bot 时为 `None`）。
    ///
    /// 每次动作都现读，不缓存：`bots.json` 可能刚被 UI 或上一个工具改过。
    async fn custom_id_of(
        &self,
        state: &Arc<AppState>,
        bot_id: BotId,
    ) -> Result<Option<String>, HbotError> {
        let Some(root) = state.project_root() else {
            return Err(HbotError::invalid(
                "没有打开的项目：Bot 管理只作用于当前项目的 bots.json",
            ));
        };
        state
            .blocking(move || bots_doc::read_doc(&root))
            .await
            .map(|doc| bots_doc::custom_bot_of(&doc, bot_id).map(str::to_owned))
    }
}

#[async_trait]
impl BotAdminControl for StateBotAdminControl {
    async fn list(&self) -> Result<Value, HbotError> {
        let state = self.state()?;
        // 复用 `bot_list` 的 typed 版本：库里没有行、但 `bots.json` 已声明的 Bot
        // 也会出现（status = stopped），这正是 Agent 建完还没启动时需要看到的。
        let summaries = crate::app::handlers::bots::collect_summaries(&state).await?;
        serde_json::to_value(summaries)
            .map_err(|error| HbotError::internal(format!("序列化 Bot 列表失败：{error}")))
    }

    async fn create(&self, request: CreateRequest) -> Result<Value, HbotError> {
        let state = self.state()?;
        if request.platform == "custom" {
            return Err(HbotError::invalid(
                "platform=custom 要用 custom_bot_create：它会同时建清单目录与脚本；\
                 通用 bot_create 只写 bots.json，不建清单",
            ));
        }
        let view = response_value(
            crate::app::handlers::bots::config::bot_create(
                &state,
                request.name,
                Some(request.platform),
                None,
                Some(request.connection),
                None,
            )
            .await,
        )?;
        Ok(json!({
            "botId": view.get("botId").cloned().unwrap_or(Value::Null),
            "name": view.get("name").cloned().unwrap_or(Value::Null),
            "platform": view.get("platform").cloned().unwrap_or(Value::Null),
            "status": view.get("status").cloned().unwrap_or(Value::Null),
            "next": "用 bot_start 启动；local 平台启动后先 bot_conversations 拿会话，再 bot_inject 试跑",
        }))
    }

    async fn update(&self, request: UpdateRequest) -> Result<Value, HbotError> {
        let state = self.state()?;
        if request.platform.as_deref() == Some("custom") {
            return Err(HbotError::invalid(
                "不能把普通 Bot 改成 platform=custom：自定义 Bot 要 custom_bot_create 建清单",
            ));
        }
        if let Some(custom) = self.custom_id_of(&state, request.bot_id).await? {
            return Err(HbotError::invalid(format!(
                "bot {} 是自定义 Bot `{custom}`：清单改动走 custom_bot_update",
                request.bot_id
            )));
        }
        // 运行中的进程不会因为清单变了就换脚本：先取样，再在返回里明确要求重启。
        let restart_required = state.bots().is_running(&request.bot_id);
        let view = response_value(
            crate::app::handlers::bots::config::bot_update(
                &state,
                request.bot_id,
                request.name,
                request.platform,
                None,
                request.connection,
                None,
            )
            .await,
        )?;
        let next = if restart_required {
            "配置已更新，但旧进程仍在跑旧配置；bot_stop 再 bot_start 才会生效"
        } else {
            "用 bot_start 启动新配置"
        };
        Ok(json!({
            "botId": view.get("botId").cloned().unwrap_or(Value::Null),
            "name": view.get("name").cloned().unwrap_or(Value::Null),
            "platform": view.get("platform").cloned().unwrap_or(Value::Null),
            "restartRequired": restart_required,
            "next": next,
        }))
    }

    async fn start(&self, bot_id: BotId) -> Result<Value, HbotError> {
        let state = self.state()?;
        if let Some(custom) = self.custom_id_of(&state, bot_id).await? {
            return Err(HbotError::invalid(format!(
                "bot {bot_id} 是自定义 Bot `{custom}`：用 custom_bot_start（它会先校验清单与 pluginNode）"
            )));
        }
        if state.bots().is_running(&bot_id) {
            return Ok(json!({
                "botId": bot_id.to_string(),
                "alreadyRunning": true,
                "next": "已经在跑；要换配置先 bot_stop，再用 bot_start",
            }));
        }
        start_with_logs(&state, bot_id).await?;
        Ok(json!({
            "botId": bot_id.to_string(),
            "started": true,
            "next": "用 bot_runtime 看启动步骤，bot_logs 看出站与错误",
        }))
    }

    async fn stop(&self, bot_id: BotId) -> Result<Value, HbotError> {
        let state = self.state()?;
        if let Some(custom) = self.custom_id_of(&state, bot_id).await? {
            return Err(HbotError::invalid(format!(
                "bot {bot_id} 是自定义 Bot `{custom}`：用 custom_bot_stop（它会按清单 id 收尾外部进程）"
            )));
        }
        let was_running = state.bots().is_running(&bot_id);
        response_value(
            crate::app::handlers::bots::stop_with_reason(
                &state,
                bot_id,
                hbot_core::StopReason::User,
            )
            .await,
        )?;
        Ok(json!({
            "botId": bot_id.to_string(),
            "wasRunning": was_running,
            "next": "停止是幂等的；要重启直接 bot_start",
        }))
    }

    async fn delete(&self, bot_id: BotId) -> Result<Value, HbotError> {
        let state = self.state()?;
        if let Some(custom) = self.custom_id_of(&state, bot_id).await? {
            return Err(HbotError::invalid(format!(
                "bot {bot_id} 是自定义 Bot `{custom}`：用 custom_bot_delete（它还会清清单目录与 key 文件）"
            )));
        }
        if state.bots().is_reserved(&bot_id) {
            return Err(HbotError::conflict(format!(
                "bot {bot_id} 正在启动：等启动完成（或失败）再删"
            )));
        }
        let was_running = state.bots().is_running(&bot_id);
        if was_running {
            response_value(
                crate::app::handlers::bots::stop_with_reason(
                    &state,
                    bot_id,
                    hbot_core::StopReason::User,
                )
                .await,
            )?;
        }
        response_value(crate::app::handlers::bots::config::bot_delete(&state, bot_id, None).await)?;
        Ok(json!({
            "botId": bot_id.to_string(),
            "wasRunning": was_running,
            "deleted": true,
        }))
    }
}

/// 启动一个 Bot；失败时把最近日志接到错误正文里。
pub(crate) async fn start_with_logs(state: &Arc<AppState>, bot_id: BotId) -> Result<(), HbotError> {
    match crate::app::handlers::bots::start_bot(state, bot_id).await {
        Ok(()) => Ok(()),
        Err(error) => Err(decorate_start_error(state, bot_id, error).await),
    }
}

/// 给启动错误补最近日志。
///
/// 只对 `Invalid` / `Internal` 补：`Conflict`（已在跑）和 `NotFound` 的原因
/// 不在日志里，补上只会把第一现场冲淡。适配器握手错误自带 stderr 尾巴，不重复拼。
///
/// 自定义 Bot 的启动有额外的清单预检，走这条同一个装饰器，避免两套失败提示。
pub(crate) async fn decorate_start_error(
    state: &Arc<AppState>,
    bot_id: BotId,
    error: HbotError,
) -> HbotError {
    if !matches!(
        error,
        HbotError::Invalid { .. } | HbotError::Internal { .. }
    ) || error.to_string().contains("stderr")
    {
        return error;
    }
    let response = crate::app::handlers::bots::logs_tail(state, Some(bot_id), 20).await;
    let Ok(Some(Value::Array(rows))) = response.into_result() else {
        return error;
    };
    let mut detail = String::new();
    for row in &rows {
        let line = row
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| row.to_string());
        if !detail.is_empty() {
            detail.push('\n');
        }
        detail.push_str(&line);
    }
    let detail: String = detail.chars().take(4_000).collect();
    if detail.is_empty() {
        return error;
    }
    match error {
        HbotError::Invalid { message } => {
            HbotError::invalid(format!("{message}\n最近日志（最多 20 条）：\n{detail}"))
        }
        HbotError::Internal { message } => {
            HbotError::internal(format!("{message}\n最近日志（最多 20 条）：\n{detail}"))
        }
        other => other,
    }
}

// ---------------------------------------------------------------------------
// 参数解析
// ---------------------------------------------------------------------------

fn required_string(args: &Value, key: &str) -> Result<String, HbotError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| HbotError::invalid(format!("缺少字符串参数 `{key}`")))
}

fn optional_string(object: &Map<String, Value>, key: &str) -> Result<Option<String>, HbotError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => {
            let value = value.trim();
            Ok((!value.is_empty()).then(|| value.to_owned()))
        }
        Some(_) => Err(HbotError::invalid(format!(
            "`connection.{key}` 必须是字符串"
        ))),
    }
}

fn parse_bot_id(args: &Value) -> Result<BotId, HbotError> {
    required_string(args, "botId")?
        .parse::<uuid::Uuid>()
        .map(BotId::from_uuid)
        .map_err(|_| HbotError::invalid("`botId` 必须是 UUID"))
}

/// 解析 `connection` 对象；缺省或空对象表示“没有给连接参数”。
///
/// 只做形状校验：哪个平台必须给哪些字段由 `bots_doc` 的 `validate_connection`
/// 判断，工具层不复制一份平台矩阵。
fn parse_connection(args: &Value) -> Result<Option<BotConnectionInput>, HbotError> {
    let Some(value) = args.get("connection") else {
        return Ok(None);
    };
    let object = value
        .as_object()
        .ok_or_else(|| HbotError::invalid("`connection` 必须是对象"))?;
    if object.is_empty() {
        return Ok(None);
    }
    let mut input = BotConnectionInput {
        url: optional_string(object, "url")?,
        token: optional_string(object, "token")?,
        app_id: optional_string(object, "appId")?,
        client_secret: optional_string(object, "clientSecret")?,
        account: optional_string(object, "account")?,
        agent_id: optional_string(object, "agentId")?,
        encrypt_key: optional_string(object, "encryptKey")?,
        api_base: optional_string(object, "apiBase")?,
        custom_bot: optional_string(object, "customBot")?,
        ..BotConnectionInput::default()
    };
    input.self_id = match object.get("selfId") {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => Some(
            number
                .as_i64()
                .ok_or_else(|| HbotError::invalid("`connection.selfId` 必须是整数"))?,
        ),
        Some(_) => return Err(HbotError::invalid("`connection.selfId` 必须是整数")),
    };
    input.port = match object.get("port") {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => Some(
            number
                .as_u64()
                .and_then(|value| u16::try_from(value).ok())
                .ok_or_else(|| HbotError::invalid("`connection.port` 必须在 1..=65535"))?,
        ),
        Some(_) => return Err(HbotError::invalid("`connection.port` 必须是整数")),
    };
    input.groups = match object.get("groups") {
        None | Some(Value::Null) => None,
        Some(Value::Array(items)) => {
            let mut groups = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let group = item
                    .as_str()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| {
                        HbotError::invalid(format!("`connection.groups[{index}]` 必须是非空字符串"))
                    })?;
                groups.push(group.to_owned());
            }
            Some(groups)
        }
        Some(_) => return Err(HbotError::invalid("`connection.groups` 必须是字符串数组")),
    };
    Ok(Some(input))
}

fn connection_schema() -> Value {
    json!({
        "type": "object",
        "description": "平台连接参数；只写该平台需要的字段，密钥不会出现在任何读模型里。\
                        local 平台不需要任何字段。",
        "properties": {
            "url": { "type": "string", "description": "OneBot 正向 WebSocket 地址 / Webhook 回调地址" },
            "token": { "type": "string", "description": "OneBot access token 或 Telegram Bot Token（只写）" },
            "appId": { "type": "string", "description": "QQ 官方 / 飞书 / 企业微信 / 钉钉 / Discord 的应用 id" },
            "clientSecret": { "type": "string", "description": "应用密钥（只写）" },
            "selfId": { "type": "integer", "description": "平台侧自身 id（QQ 号）" },
            "account": { "type": "string", "description": "平台账号（展示/分组用）" },
            "port": { "type": "integer", "description": "本地回调监听端口 1..=65535" },
            "groups": {
                "type": "array",
                "items": { "type": "string" },
                "description": "分组/群号清单（展示与筛选用）"
            },
            "agentId": { "type": "string", "description": "企业微信 AgentID" },
            "encryptKey": { "type": "string", "description": "飞书 / 企业微信回调加密 Key（只写）" },
            "apiBase": { "type": "string", "description": "自建 API 根（Telegram / 飞书 / 钉钉 / Discord 可选）" }
        },
        "additionalProperties": false
    })
}

// ---------------------------------------------------------------------------
// 工具
// ---------------------------------------------------------------------------

struct BotListTool {
    control: Arc<dyn BotAdminControl>,
}

struct BotCreateTool {
    control: Arc<dyn BotAdminControl>,
}

struct BotUpdateTool {
    control: Arc<dyn BotAdminControl>,
}

struct BotStartTool {
    control: Arc<dyn BotAdminControl>,
}

struct BotStopTool {
    control: Arc<dyn BotAdminControl>,
}

struct BotDeleteTool {
    control: Arc<dyn BotAdminControl>,
}

#[async_trait]
impl Tool for BotListTool {
    fn name(&self) -> &str {
        "bot_list"
    }

    fn description(&self) -> &str {
        "列当前项目的 Bot：botId / name / platform / status。\
         `bots.json` 里声明但还没启动过的 Bot 也会出现（status = stopped）。\
         这是拿 botId 的第一入口；所有按 botId 操作的工具都从这里取 id。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(ADMIN_TIMEOUT_MS)
    }

    async fn run(&self, _args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        match self.control.list().await {
            Ok(value) => Ok(ToolOutput::text(value.to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for BotCreateTool {
    fn name(&self) -> &str {
        "bot_create"
    }

    fn description(&self) -> &str {
        "在当前项目的 bots.json 新建一个 Bot，返回 botId；只写清单，不启动。\
         平台用 platform 指定（onebot11 / qq_official / local / wecom / feishu / dingtalk / \
         telegram / discord / webhook），连接参数放 connection。\
         local 不需要任何连接参数，用来做不连平台的试跑。\
         platform=custom 不在这里：自定义 Bot 用 custom_bot_create。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "展示名；项目内不能重名" },
                "platform": {
                    "type": "string",
                    "description": "平台 id：onebot11 / qq_official / local / wecom / feishu / dingtalk / telegram / discord / webhook；custom 请改用 custom_bot_create"
                },
                "connection": connection_schema()
            },
            "required": ["name", "platform"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(ADMIN_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let request = CreateRequest {
            name: required_string(&args, "name")?,
            platform: required_string(&args, "platform")?,
            connection: parse_connection(&args)?.unwrap_or_default(),
        };
        match self.control.create(request).await {
            Ok(value) => Ok(ToolOutput::text(value.to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for BotUpdateTool {
    fn name(&self) -> &str {
        "bot_update"
    }

    fn description(&self) -> &str {
        "改当前项目一个 Bot 的名称、平台或连接参数；只传要改的字段，其余保持原样。\
         运行中的进程不会自动重启，返回 restartRequired=true 时先 bot_stop 再 bot_start。\
         自定义 Bot 的清单改动走 custom_bot_update。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "botId": { "type": "string", "description": "Bot 的 UUID" },
                "name": { "type": "string", "description": "新的展示名" },
                "platform": { "type": "string", "description": "新的平台 id" },
                "connection": connection_schema()
            },
            "required": ["botId"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(ADMIN_TIMEOUT_MS)
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        ctx.cancel.check()?;
        let request = UpdateRequest {
            bot_id: parse_bot_id(&args)?,
            name: args
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            platform: args
                .get("platform")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            connection: parse_connection(&args)?,
        };
        if request.name.is_none() && request.platform.is_none() && request.connection.is_none() {
            return Ok(ToolOutput::error(
                "没有要改的字段：name / platform / connection 至少给一个",
            ));
        }
        match self.control.update(request).await {
            Ok(value) => Ok(ToolOutput::text(value.to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for BotStartTool {
    fn name(&self) -> &str {
        "bot_start"
    }

    fn description(&self) -> &str {
        "启动当前项目里一个已声明的普通平台 Bot，走真实 bot_start（编译项目、装配隔离、\
         连平台）。已在运行返回 alreadyRunning；失败会附最近日志。\
         自定义 Bot 用 custom_bot_start。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "botId": { "type": "string", "description": "bot_list 返回的 UUID" }
            },
            "required": ["botId"],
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
        let bot_id = parse_bot_id(&args)?;
        match self.control.start(bot_id).await {
            Ok(value) => Ok(ToolOutput::text(value.to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for BotStopTool {
    fn name(&self) -> &str {
        "bot_stop"
    }

    fn description(&self) -> &str {
        "停止一个正在运行或已停止的普通平台 Bot；幂等。\
         会先跑 onStop、注销 webhook、取消未完成作业与等待。\
         自定义 Bot 用 custom_bot_stop。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "botId": { "type": "string", "description": "Bot 的 UUID" }
            },
            "required": ["botId"],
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
        let bot_id = parse_bot_id(&args)?;
        match self.control.stop(bot_id).await {
            Ok(value) => Ok(ToolOutput::text(value.to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

#[async_trait]
impl Tool for BotDeleteTool {
    fn name(&self) -> &str {
        "bot_delete"
    }

    fn description(&self) -> &str {
        "删除一个普通平台 Bot：先停（如果在跑），再删 bots.json 条目、库里的登记和 key 文件。\
         不可恢复。正在启动时拒绝。自定义 Bot 用 custom_bot_delete。"
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "botId": { "type": "string", "description": "Bot 的 UUID" }
            },
            "required": ["botId"],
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
        let bot_id = parse_bot_id(&args)?;
        match self.control.delete(bot_id).await {
            Ok(value) => Ok(ToolOutput::text(value.to_string())),
            Err(error) => Ok(ToolOutput::error(error.to_string())),
        }
    }
}

/// 六个工具的名字，测试与提示词诊断用。
#[cfg(test)]
pub(crate) const TOOL_NAMES: [&str; 6] = [
    "bot_list",
    "bot_create",
    "bot_update",
    "bot_start",
    "bot_stop",
    "bot_delete",
];

/// 把六个工具注册进注册表；未接线时调用方不该调用本函数。
pub(crate) fn register_tools(registry: &mut ToolRegistry, control: Arc<dyn BotAdminControl>) {
    registry.register(Arc::new(BotListTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(BotCreateTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(BotUpdateTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(BotStartTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(BotStopTool {
        control: Arc::clone(&control),
    }));
    registry.register(Arc::new(BotDeleteTool { control }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_are_closed_and_carry_the_right_risk() {
        let control: Arc<dyn BotAdminControl> =
            Arc::new(StateBotAdminControl { state: Weak::new() });
        let mut registry = ToolRegistry::new();
        register_tools(&mut registry, control);
        for name in TOOL_NAMES {
            let tool = registry.get(name).expect("已注册");
            assert_eq!(tool.schema()["type"], "object", "{name}");
            assert_eq!(tool.schema()["additionalProperties"], false, "{name}");
        }
        assert!(
            registry
                .get("bot_list")
                .expect("已注册")
                .schema()
                .get("required")
                .is_none()
        );
        assert_eq!(
            registry.get("bot_create").expect("已注册").schema()["required"],
            json!(["name", "platform"])
        );
        for name in ["bot_update", "bot_start", "bot_stop", "bot_delete"] {
            assert_eq!(
                registry.get(name).expect("已注册").schema()["required"][0],
                "botId",
                "{name}"
            );
        }
        assert_eq!(registry.get("bot_list").expect("已注册").risk(), Risk::Read);
        assert_eq!(
            registry.get("bot_create").expect("已注册").risk(),
            Risk::Write
        );
        assert_eq!(
            registry.get("bot_delete").expect("已注册").risk(),
            Risk::Command
        );
    }

    #[test]
    fn connection_parser_keeps_shapes_and_rejects_bad_values() {
        assert!(parse_connection(&json!({})).expect("缺省").is_none());
        assert!(
            parse_connection(&json!({"connection": {}}))
                .expect("空对象")
                .is_none()
        );
        let input = parse_connection(&json!({
            "connection": {
                "url": " ws://127.0.0.1:3001 ",
                "token": " t ",
                "selfId": 10001,
                "port": 8080,
                "groups": ["1", " 2 "]
            }
        }))
        .expect("合法连接")
        .expect("有值");
        assert_eq!(input.url.as_deref(), Some("ws://127.0.0.1:3001"));
        assert_eq!(input.token.as_deref(), Some("t"));
        assert_eq!(input.self_id, Some(10001));
        assert_eq!(input.port, Some(8080));
        assert_eq!(input.groups, Some(vec!["1".to_owned(), "2".to_owned()]));

        assert!(parse_connection(&json!({"connection": "x"})).is_err());
        assert!(parse_connection(&json!({"connection": {"port": 70000}})).is_err());
        assert!(parse_connection(&json!({"connection": {"selfId": "1"}})).is_err());
        assert!(parse_connection(&json!({"connection": {"groups": [1]}})).is_err());
        assert!(parse_connection(&json!({"connection": {"url": 3}})).is_err());
    }

    #[tokio::test]
    async fn create_list_start_stop_delete_use_the_real_handlers() {
        let (_dir, state) = state_with_project(
            "bot-admin-lifecycle",
            r#"
import { defineBot, reply } from 'hbot';

export default defineBot({
  async onMessage(ctx) {
    reply(`收到：${ctx.text}`);
  },
});
"#,
        )
        .await;
        let workspace = state.workspace().expect("工作区");
        let cancel = hbot_agent::CancellationToken::new();
        let ctx = tool_ctx(workspace, &cancel);
        let control = state.agent().bot_admin().expect("已接线");

        let create = BotCreateTool {
            control: Arc::clone(&control),
        };
        // 平台必填项由 bots_doc 的 validate_connection 判：缺 url 的 onebot11 必须当场拒绝，
        // 不能落一条永远起不来的条目。
        let output = create
            .run(json!({"name": "缺地址", "platform": "onebot11"}), &ctx)
            .await
            .expect("建 onebot11");
        assert!(output.is_error, "{}", output.content);
        assert!(output.content.contains("url"), "{}", output.content);

        let output = create
            .run(json!({"name": "试跑二号", "platform": "local"}), &ctx)
            .await
            .expect("建 Bot");
        assert!(!output.is_error, "{}", output.content);
        let created: Value = serde_json::from_str(&output.content).expect("JSON");
        let bot_id = created["botId"].as_str().expect("botId").to_owned();
        assert_eq!(created["platform"], "local");
        let bot_id = bot_id.parse::<uuid::Uuid>().map(BotId::from_uuid).unwrap();

        let list = BotListTool {
            control: Arc::clone(&control),
        };
        let output = list.run(json!({}), &ctx).await.expect("列 Bot");
        assert!(!output.is_error, "{}", output.content);
        let rows: Value = serde_json::from_str(&output.content).expect("JSON");
        let row = rows
            .as_array()
            .expect("数组")
            .iter()
            .find(|row| row["botId"] == bot_id.to_string())
            .expect("新建的 Bot 必须在列表里");
        assert_eq!(row["name"], "试跑二号");
        assert_eq!(row["status"], "stopped");

        let start = BotStartTool {
            control: Arc::clone(&control),
        };
        let output = start
            .run(json!({"botId": bot_id.to_string()}), &ctx)
            .await
            .expect("启动");
        assert!(!output.is_error, "{}", output.content);
        assert!(state.bots().is_running(&bot_id), "真实 registry 里必须起来");

        let output = start
            .run(json!({"botId": bot_id.to_string()}), &ctx)
            .await
            .expect("重复启动");
        assert!(!output.is_error, "{}", output.content);
        assert_eq!(
            serde_json::from_str::<Value>(&output.content).expect("JSON")["alreadyRunning"],
            true
        );

        let update = BotUpdateTool {
            control: Arc::clone(&control),
        };
        let output = update
            .run(
                json!({"botId": bot_id.to_string(), "name": "试跑三号"}),
                &ctx,
            )
            .await
            .expect("改名");
        assert!(!output.is_error, "{}", output.content);
        assert_eq!(
            serde_json::from_str::<Value>(&output.content).expect("JSON")["restartRequired"],
            true,
            "运行中改清单必须要求重启"
        );

        let stop = BotStopTool {
            control: Arc::clone(&control),
        };
        let output = stop
            .run(json!({"botId": bot_id.to_string()}), &ctx)
            .await
            .expect("停止");
        assert!(!output.is_error, "{}", output.content);
        assert!(
            !state.bots().is_running(&bot_id),
            "停止后 registry 里必须没有"
        );

        let delete = BotDeleteTool {
            control: Arc::clone(&control),
        };
        let output = delete
            .run(json!({"botId": bot_id.to_string()}), &ctx)
            .await
            .expect("删除");
        assert!(!output.is_error, "{}", output.content);

        let output = list.run(json!({}), &ctx).await.expect("再列");
        let rows: Value = serde_json::from_str(&output.content).expect("JSON");
        assert!(
            rows.as_array()
                .expect("数组")
                .iter()
                .all(|row| row["botId"] != bot_id.to_string()),
            "删除后不能还在列表里：{rows}"
        );
    }

    #[tokio::test]
    async fn custom_bots_are_refused_and_pointed_at_custom_tools() {
        let (_dir, state) = state_with_project(
            "bot-admin-custom-guard",
            r#"
import { defineBot } from 'hbot';

export default defineBot({
  async onMessage() {},
});
"#,
        )
        .await;
        let root = state.project_root().expect("项目根");
        std::fs::write(
            root.join("bots.json"),
            r#"{"bots":[{"id":"77777777-7777-4777-8777-777777777777","platform":"custom","name":"自定义","customBot":"demo"}]}"#,
        )
        .expect("bots.json");
        let bot_id = BotId::from_uuid(
            uuid::Uuid::parse_str("77777777-7777-4777-8777-777777777777").unwrap(),
        );
        let workspace = state.workspace().expect("工作区");
        let cancel = hbot_agent::CancellationToken::new();
        let ctx = tool_ctx(workspace, &cancel);
        let control = state.agent().bot_admin().expect("已接线");

        let create = BotCreateTool {
            control: Arc::clone(&control),
        };
        let output = create
            .run(json!({"name": "假自定义", "platform": "custom"}), &ctx)
            .await
            .expect("建 Bot");
        assert!(output.is_error, "{}", output.content);
        assert!(
            output.content.contains("custom_bot_create"),
            "{}",
            output.content
        );

        for (tool, label) in [
            (
                Arc::new(BotUpdateTool {
                    control: Arc::clone(&control),
                }) as Arc<dyn Tool>,
                "custom_bot_update",
            ),
            (
                Arc::new(BotStartTool {
                    control: Arc::clone(&control),
                }),
                "custom_bot_start",
            ),
            (
                Arc::new(BotStopTool {
                    control: Arc::clone(&control),
                }),
                "custom_bot_stop",
            ),
            (
                Arc::new(BotDeleteTool {
                    control: Arc::clone(&control),
                }),
                "custom_bot_delete",
            ),
        ] {
            let output = tool
                .run(json!({"botId": bot_id.to_string(), "name": "x"}), &ctx)
                .await
                .expect("拒绝");
            assert!(output.is_error, "{}", output.content);
            assert!(
                output.content.contains(label),
                "错误必须指向 {label}：{}",
                output.content
            );
        }
    }

    async fn state_with_project(
        label: &str,
        handler: &str,
    ) -> (crate::app::test_support::TempDir, Arc<AppState>) {
        let dir = crate::app::test_support::TempDir::new(label);
        let project = dir.path().join("project");
        std::fs::create_dir_all(project.join("src")).expect("项目目录");
        std::fs::write(project.join("src").join("main.ts"), handler).expect("handler");
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).expect("数据目录");
        let state = Arc::new(
            AppState::open(
                &data,
                Arc::new(hbot_adapters::SystemClock),
                Arc::new(crate::app::ids::UuidIds),
            )
            .expect("打开 AppState"),
        );
        state.open_project(&project).await.expect("打开项目");
        state.wire_agent_bot_admin();
        (dir, state)
    }

    fn tool_ctx<'a>(
        workspace: Arc<hbot_workspace::Workspace>,
        cancel: &'a hbot_agent::CancellationToken,
    ) -> ToolCtx<'a> {
        ToolCtx {
            workspace,
            sandbox: hbot_core::SandboxMode::WorkspaceWrite,
            cancel,
            session_id: hbot_core::SessionId::from_uuid(uuid::Uuid::nil()),
            call_id: "bot-admin-test",
            edits: None,
            command: None,
            device: None,
        }
    }
}
