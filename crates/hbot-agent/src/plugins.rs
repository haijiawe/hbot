//! 运行时插件 v1：**声明式工具包**，不是可下载的任意代码。
//!
//! 一个插件是项目里的 `.hbot/plugins/<id>/plugin.json`，声明若干工具；每个工具
//! 有三种传输：
//!
//! * `command`：在项目根执行一个**白名单内**的程序，参数由清单固定，Agent 的
//!   JSON 参数作为最后一个 `argv` 追加（不经 shell）；
//! * `http`：POST 一次 HTTPS（或回环 HTTP）请求，响应体作为工具结果；
//! * `node`：显式声明后，经 `CommandRunner` 启动**用户环境里的 `node`** 执行
//!   `.mjs` 插件入口。宿主自身不链接、不捆绑 Node，也不把 Node 放进产品运行时；
//!   `agent.json` 的 `pluginNode`（或 `HBOT_PLUGIN_NODE`）未设置时直接拒绝。
//!
//! Node 传输是**可选兼容层**，不是默认执行面：它有完整 Node 文件/网络能力，
//! 不是 QuickJS 那种安全沙箱，所以最低沙箱档是 `danger`，审批提示按完整动作走。
//! `command` / `http` 插件仍不需要 Node，宿主也不因它们多一个运行时依赖。
//!
//! 插件的风险仍按**完整动作**审批：工具名带插件 id，参数原样进审批键；命令插件
//! 的程序必须在项目 `.hbot/agent.json` 的 `allowedPrograms` 里，HTTP 插件必须
//! 声明 `network` 权限，Node 插件必须同时声明 `command` 权限。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hbot_core::command::{CommandSpec, CommandStatus};
use hbot_core::{CommandRunner, HbotError, SandboxMode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::tools::{Risk, Tool, ToolCtx, ToolOutput};

/// 插件清单格式。
pub const PLUGIN_SCHEMA_VERSION: &str = "hbot.plugin/v1";
/// 项目内已安装插件目录。
pub const PLUGIN_DIR: &str = ".hbot/plugins";
/// 项目内可安装目录（用户把插件文件夹放这里，再点安装）。
pub const PLUGIN_CATALOG_DIR: &str = ".hbot/plugin-catalog";
/// 单个清单文件上限。
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// 单个插件目录拷贝上限。
pub const MAX_PLUGIN_BYTES: u64 = 8 * 1024 * 1024;
/// 单个插件目录文件数上限。
pub const MAX_PLUGIN_FILES: usize = 200;
/// 每个插件最多工具数。
pub const MAX_TOOLS: usize = 32;
/// 工具输出上限（UI 与 Agent 共用；网关另有 64 KiB 截断）。
pub const MAX_CALL_OUTPUT_BYTES: usize = 64 * 1024;

/// 外部 Node 插件的**一次性调用适配器**。它只负责把 BotDeck 风格的
/// `export function activate(ctx)` 插件加载起来、调用指定工具并打印结果；
/// 宿主不把这段脚本解释成宿主能力，也不在进程内保留 JS 引擎。
const NODE_PLUGIN_ADAPTER: &str = r#"
const { pathToFileURL } = await import('node:url');
const { readFileSync, existsSync } = await import('node:fs');
const { resolve, relative, isAbsolute } = await import('node:path');
const dir = process.env.HBOT_PLUGIN_DIR || '';
const entry = process.env.HBOT_PLUGIN_ENTRY || '';
const toolId = process.env.HBOT_PLUGIN_TOOL || '';
const raw = process.env.HBOT_PLUGIN_ARGS || '{}';
const network = process.env.HBOT_PLUGIN_NETWORK === '1';
const tools = new Map();
const pluginLog = (level, message, meta = {}) => {
  process.stderr.write(`[plugin:${level}] ${String(message)} ${JSON.stringify(meta)}\n`);
};
const ctx = {
  registerTool(def, handler) {
    const id = String(def && def.id || '').trim();
    if (!id) throw new Error('registerTool 缺少工具 id');
    if (typeof handler !== 'function') throw new Error(`工具 ${id} 缺少 handler`);
    tools.set(id, { def, handler });
  },
  onMessage() {},
  log: pluginLog,
  getConfig() { return {}; },
  readPluginFile(relativePath) {
    const rel = String(relativePath || '');
    const target = resolve(dir, rel);
    if (isAbsolute(rel) || relative(dir, target).startsWith('..')) {
      throw new Error('只能读取插件目录内的文件');
    }
    if (!existsSync(target)) throw new Error(`文件不存在：${rel}`);
    return readFileSync(target, 'utf8').slice(0, 64 * 1024);
  },
  writePluginFile() {
    throw new Error('Node 插件写文件未开放：请改用项目工具或 command 传输');
  },
  fetch: network ? globalThis.fetch : undefined,
};
const printResult = (result) => {
  if (result === undefined) return;
  let text;
  try {
    text = typeof result === 'string' ? result : JSON.stringify(result, null, 2);
  } catch {
    text = String(result);
  }
  process.stdout.write(String(text));
};
try {
  const mod = await import(pathToFileURL(entry).href);
  const activate = mod.activate || (typeof mod.default === 'function' ? mod.default : undefined);
  if (typeof activate === 'function') {
    await activate(ctx);
  } else if (typeof mod.run === 'function') {
    const result = await mod.run(JSON.parse(raw), ctx);
    printResult(result);
    process.exit(0);
  } else {
    throw new Error('Node 插件必须导出 activate(ctx) 或 run(args, ctx)');
  }
  const tool = tools.get(toolId);
  if (!tool) throw new Error(`插件没有注册工具：${toolId}`);
  const result = await tool.handler(JSON.parse(raw), { config: ctx.getConfig(), log: pluginLog });
  printResult(result);
} catch (error) {
  process.stderr.write(`${error && (error.stack || error.message) || String(error)}\n`);
  process.exit(1);
}
"#;

/// 插件工具在 Agent 工具表里的名字前缀；`plugin__<plugin>__<tool>`。
pub const PLUGIN_ID_PREFIX: &str = "plugin__";

/// 插件工具的风险类别；决定审批提示与最低沙箱档。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManifestRisk {
    /// 只读。
    Read,
    /// 写项目文件。
    Write,
    /// 起子进程。
    Command,
    /// 访问网络。
    Network,
    /// 外部系统。
    External,
}

impl ManifestRisk {
    fn tool_risk(self) -> Risk {
        match self {
            Self::Read => Risk::Read,
            Self::Write => Risk::Write,
            Self::Command => Risk::Command,
            Self::Network => Risk::Network,
            Self::External => Risk::External,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Command => "command",
            Self::Network => "network",
            Self::External => "external",
        }
    }
}

/// 一个插件的清单（`plugin.json`）。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    /// 格式版本；固定 [`PLUGIN_SCHEMA_VERSION`]。
    pub schema_version: String,
    /// 插件 id；必须与目录名一致。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 语义化版本 `x.y.z`。
    pub version: String,
    /// 一句话说明。
    #[serde(default)]
    pub description: String,
    /// 是否启用；停用后 Agent 表里不出现，UI 仍能看到。
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    /// 声明权限；`command` / `network`。
    #[serde(default)]
    pub permissions: Vec<String>,
    /// 工具声明。
    #[serde(default)]
    pub tools: Vec<PluginToolDef>,
}

const fn enabled_by_default() -> bool {
    true
}

/// 一个工具声明。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginToolDef {
    /// 工具 id；插件内唯一。
    pub id: String,
    /// 展示名。
    #[serde(default)]
    pub label: String,
    /// 给模型看的说明。
    #[serde(default)]
    pub description: String,
    /// 风险类别；决定审批与最低沙箱档。
    pub risk: ManifestRisk,
    /// 执行传输。
    pub transport: PluginTransport,
    /// 单次超时（毫秒），1000–30000。
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// 参数 JSON Schema；缺省是宽松对象。
    #[serde(default)]
    pub input_schema: Option<Value>,
}

const fn default_timeout_ms() -> u64 {
    30_000
}

impl PluginToolDef {
    /// 风险标签（给 UI/审计读的稳定字符串）。
    #[must_use]
    pub fn risk_label(&self) -> &'static str {
        self.risk.as_str()
    }

    /// 传输标签。
    #[must_use]
    pub fn transport_label(&self) -> &'static str {
        match self.transport {
            PluginTransport::Command { .. } => "command",
            PluginTransport::Http { .. } => "http",
            PluginTransport::Node { .. } => "node",
        }
    }
}

/// 工具的两条受控传输。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PluginTransport {
    /// argv 数组；不经 shell。`program` 还必须在项目命令白名单里。
    Command {
        /// 可执行程序（裸名或绝对路径）。
        program: String,
        /// 固定参数；Agent 的 JSON 参数会作为最后一个 `argv` 追加。
        #[serde(default)]
        args: Vec<String>,
    },
    /// POST 一次 HTTP 请求；必须是 HTTPS，回环地址可用 HTTP。
    Http {
        /// 目标 URL。
        url: String,
        /// 固定请求头（不允许换行）。
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
    /// 显式启用外部 `node` 进程执行 `.mjs` 入口；宿主不链接 Node。
    Node {
        /// 插件目录内的入口文件，例如 `./index.mjs`。
        #[serde(default)]
        entry: String,
    },
}

/// 已安装 / 目录里的一个插件。
#[derive(Clone, Debug)]
pub struct PluginEntry {
    /// 插件 id。
    pub id: String,
    /// 插件目录。
    pub dir: PathBuf,
    /// 解析成功的清单；失败为 `None`。
    pub manifest: Option<PluginManifest>,
    /// 读取/校验错误；成功为 `None`。
    pub error: Option<String>,
}

impl PluginEntry {
    /// 清单合法且没有读取错误。
    #[must_use]
    pub fn valid(&self) -> bool {
        self.manifest.is_some() && self.error.is_none()
    }

    /// 清单合法且 `enabled` 为真。
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.manifest
            .as_ref()
            .is_some_and(|manifest| manifest.enabled)
    }
}

/// 目录里可安装的一项。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    /// 插件 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 版本。
    pub version: String,
    /// 说明。
    pub description: String,
    /// 是否已安装到 `.hbot/plugins`。
    pub installed: bool,
    /// 目录里的清单错误；成功为 `None`。
    pub error: Option<String>,
}

/// 一次插件工具调用结果（Agent 工具与 UI 试跑共用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginCall {
    /// 工具输出（已按 64 KiB 截断）。
    pub output: String,
    /// 是否失败（非零退出、HTTP 非 2xx、超时）。
    pub is_error: bool,
    /// 墙钟耗时。
    pub duration_ms: u64,
}

/// 列出已安装插件；坏清单也列出来，但不执行。
#[must_use]
pub fn discover(root: &Path) -> Vec<PluginEntry> {
    read_dir_entries(&root.join(PLUGIN_DIR), false)
}

/// 列出可安装目录；`installed` 按 `.hbot/plugins` 当前状态算。
#[must_use]
pub fn catalog(root: &Path) -> Vec<CatalogEntry> {
    let installed = discover(root);
    read_dir_entries(&root.join(PLUGIN_CATALOG_DIR), true)
        .into_iter()
        .map(|entry| {
            let is_installed = installed.iter().any(|item| item.id == entry.id);
            let (name, version, description, error) = match entry.manifest {
                Some(manifest) => (
                    manifest.name,
                    manifest.version,
                    manifest.description,
                    entry.error,
                ),
                None => (entry.id.clone(), String::new(), String::new(), entry.error),
            };
            CatalogEntry {
                id: entry.id,
                name,
                version,
                description,
                installed: is_installed,
                error,
            }
        })
        .collect()
}

/// 读一个已安装插件；不存在返回 `-32001`。
pub fn load(root: &Path, plugin_id: &str) -> Result<PluginEntry, HbotError> {
    validate_plugin_id(plugin_id)?;
    let dir = root.join(PLUGIN_DIR).join(plugin_id);
    if !dir.is_dir() {
        return Err(HbotError::not_found("plugin", plugin_id.to_owned()));
    }
    Ok(read_entry(dir, false))
}

/// 从 `.hbot/plugin-catalog/<id>` 安装到 `.hbot/plugins/<id>`。
///
/// 只拷贝常规文件，不跟随符号链接；目标已存在返回 `-32003`（不静默覆盖用户装好的版本）。
pub fn install(root: &Path, plugin_id: &str) -> Result<PluginEntry, HbotError> {
    validate_plugin_id(plugin_id)?;
    let source = root.join(PLUGIN_CATALOG_DIR).join(plugin_id);
    if !source.is_dir() {
        return Err(HbotError::not_found(
            "plugin-catalog 里的插件",
            plugin_id.to_owned(),
        ));
    }
    let source_entry = read_entry(source.clone(), true);
    if !source_entry.valid() {
        return Err(HbotError::invalid(format!(
            "插件 {plugin_id} 清单不合法：{}",
            source_entry.error.unwrap_or_else(|| "未知错误".to_owned())
        )));
    }
    let target = root.join(PLUGIN_DIR).join(plugin_id);
    if target.exists() {
        return Err(HbotError::conflict(format!(
            "插件 {plugin_id} 已安装：先卸载或换一个 id"
        )));
    }
    copy_plugin_dir(&source, &target).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&target);
    })?;
    let entry = read_entry(target, false);
    if !entry.valid() {
        let _ = std::fs::remove_dir_all(root.join(PLUGIN_DIR).join(plugin_id));
        return Err(HbotError::invalid(format!(
            "插件 {plugin_id} 安装后清单不合法：{}",
            entry.error.unwrap_or_else(|| "未知错误".to_owned())
        )));
    }
    Ok(entry)
}

/// 卸载插件：只删 `.hbot/plugins/<id>` 这一棵目录。
pub fn uninstall(root: &Path, plugin_id: &str) -> Result<(), HbotError> {
    validate_plugin_id(plugin_id)?;
    let dir = root.join(PLUGIN_DIR).join(plugin_id);
    if !dir.is_dir() {
        return Err(HbotError::not_found("plugin", plugin_id.to_owned()));
    }
    remove_dir_checked(&dir)
}

/// 启停插件：只改 `plugin.json` 的 `enabled`，保留未知字段；原子写。
pub fn set_enabled(root: &Path, plugin_id: &str, enabled: bool) -> Result<PluginEntry, HbotError> {
    validate_plugin_id(plugin_id)?;
    let dir = root.join(PLUGIN_DIR).join(plugin_id);
    let path = dir.join("plugin.json");
    if !path.is_file() {
        return Err(HbotError::not_found("plugin", plugin_id.to_owned()));
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| HbotError::internal(format!("读取插件清单失败：{error}")))?;
    let mut value: Value = serde_json::from_str(&raw)
        .map_err(|error| HbotError::invalid(format!("插件清单不是合法 JSON：{error}")))?;
    let Some(object) = value.as_object_mut() else {
        return Err(HbotError::invalid("插件清单最外层必须是对象"));
    };
    object.insert("enabled".to_owned(), Value::Bool(enabled));
    let text = serde_json::to_string_pretty(&value)
        .map(|text| text + "\n")
        .map_err(|error| HbotError::internal(format!("序列化插件清单失败：{error}")))?;
    let tmp = dir.join(format!(
        ".plugin.json.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default()
    ));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|error| {
            let _ = std::fs::remove_file(&tmp);
            HbotError::internal(format!("写入插件清单失败：{error}"))
        })?;
    Ok(read_entry(dir, false))
}

/// 生成可注册到 Agent 工具表的插件工具；坏清单 / 停用插件不进表。
#[must_use]
pub fn agent_tools(
    root: &Path,
    allowed_programs: &[String],
    node_program: Option<&str>,
) -> Vec<Arc<dyn Tool>> {
    let mut out: Vec<Arc<dyn Tool>> = Vec::new();
    for entry in discover(root) {
        let Some(manifest) = entry.manifest else {
            continue;
        };
        if !manifest.enabled || entry.error.is_some() {
            continue;
        }
        for def in manifest.tools {
            let name = format!(
                "{PLUGIN_ID_PREFIX}{}__{}",
                sanitize(&manifest.id),
                sanitize(&def.id)
            );
            out.push(Arc::new(PluginTool {
                plugin_id: manifest.id.clone(),
                name,
                tool: def,
                allowed_programs: allowed_programs.to_vec().into(),
                node_program: node_program.map(ToOwned::to_owned),
            }));
        }
    }
    out
}

/// 调一个已安装插件的工具（UI 试跑与 Agent 工具共用）。
///
/// `sandbox` 决定命令插件能不能起进程：runner 在 `read-only` / `workspace-write`
/// 一律拒（`docs/adr/0003`）。UI 试跑传 `danger`，因为它没有 Agent 的网关审批。
/// `call_tool` 的执行选项。把白名单 / Node 程序 / 沙箱 / runner 收成一个结构，
/// 避免 `call_tool` 自身超过 clippy 的 7 参数上限；两条授权面在这里仍然分开：
/// `allowed_programs` 只给 `command`，`node_program` 只给 `node`。
pub struct PluginCallOptions<'a> {
    /// `command` 插件的程序白名单；**不**用于 `node` 传输。
    pub allowed_programs: &'a [String],
    /// `node` 传输的 Node 程序；来自项目 `.hbot/agent.json` 的 `pluginNode`。
    pub node_program: Option<&'a str>,
    /// 调用方要求的沙箱档；插件自己的 `min_sandbox` 仍会在工具层再取一次最大值。
    pub sandbox: SandboxMode,
    /// 命令执行器；`command` / `node` 传输必需，纯 `http` 可为 `None`。
    pub runner: Option<Arc<dyn CommandRunner>>,
}

/// 调用一个已安装插件工具。`options` 把两条授权面分开：`allowed_programs` 只给
/// `command`，`node_program` 只给 `node`。
pub async fn call_tool(
    root: &Path,
    plugin_id: &str,
    tool_id: &str,
    args: &Value,
    options: PluginCallOptions<'_>,
) -> Result<PluginCall, HbotError> {
    let entry = load(root, plugin_id)?;
    let Some(manifest) = entry.manifest else {
        return Err(HbotError::invalid(format!(
            "插件 {plugin_id} 清单不合法：{}",
            entry.error.unwrap_or_else(|| "未知错误".to_owned())
        )));
    };
    if !manifest.enabled {
        return Err(HbotError::denied(format!("插件 {plugin_id} 已停用")));
    }
    let Some(def) = manifest
        .tools
        .iter()
        .find(|item| item.id == tool_id)
        .cloned()
    else {
        return Err(HbotError::not_found(
            "plugin tool",
            format!("{plugin_id}/{tool_id}"),
        ));
    };
    let network = manifest
        .permissions
        .iter()
        .any(|permission| permission == "network");
    let ctx = InvokeContext {
        root,
        plugin_id,
        allowed_programs: options.allowed_programs,
        node_program: options.node_program,
        sandbox: options.sandbox,
        runner: options.runner,
        network,
    };
    invoke_def(&ctx, &def, args).await
}

struct InvokeContext<'a> {
    root: &'a Path,
    plugin_id: &'a str,
    allowed_programs: &'a [String],
    /// `agent.json` 的 `pluginNode`（或 `HBOT_PLUGIN_NODE`）。与上面的命令白名单分开：
    /// 放行 Node 插件不等于放行 `run_command node -e`。
    node_program: Option<&'a str>,
    sandbox: SandboxMode,
    runner: Option<Arc<dyn CommandRunner>>,
    network: bool,
}

async fn invoke_def(
    ctx: &InvokeContext<'_>,
    def: &PluginToolDef,
    args: &Value,
) -> Result<PluginCall, HbotError> {
    if !args.is_object() {
        return Err(HbotError::invalid("插件工具的参数必须是 JSON 对象"));
    }
    let started = Instant::now();
    let result = match &def.transport {
        PluginTransport::Command { .. } => {
            invoke_command(
                ctx.root,
                def,
                args,
                ctx.allowed_programs,
                ctx.sandbox,
                ctx.runner.clone(),
            )
            .await
        }
        PluginTransport::Http { url, headers } => invoke_http(def, url, headers, args).await,
        PluginTransport::Node { entry } => invoke_node(ctx, def, entry, args).await,
    };
    result.map(|mut call| {
        call.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        call
    })
}

async fn invoke_command(
    root: &Path,
    def: &PluginToolDef,
    args: &Value,
    allowed_programs: &[String],
    sandbox: SandboxMode,
    runner: Option<Arc<dyn CommandRunner>>,
) -> Result<PluginCall, HbotError> {
    let PluginTransport::Command {
        program,
        args: fixed,
    } = &def.transport
    else {
        return Err(HbotError::internal("invoke_command 收到了非 command 传输"));
    };
    if !program_allowed(program, allowed_programs) {
        return Err(HbotError::denied(format!(
            "插件工具 {} 的程序 `{program}` 不在项目 .hbot/agent.json 的 allowedPrograms 里",
            def.id
        )));
    }
    let Some(runner) = runner else {
        return Err(HbotError::denied("没有装配命令执行器（CommandRunner）"));
    };
    let payload = serde_json::to_string(args)
        .map_err(|error| HbotError::invalid(format!("插件参数无法序列化：{error}")))?;
    if payload.len() > 64 * 1024 {
        return Err(HbotError::invalid("插件参数超过 64 KiB"));
    }
    let timeout = Duration::from_millis(def.timeout_ms.clamp(1_000, 30_000));
    let root = root.to_path_buf();
    let mut argv = fixed.to_vec();
    argv.push(payload);
    let program = program.to_owned();
    let allowed = vec![program.clone()];
    let call = tokio::task::spawn_blocking(move || {
        let mut spec = CommandSpec::new(program, &root);
        spec.args = argv;
        spec.timeout = timeout;
        spec.max_output_bytes = MAX_CALL_OUTPUT_BYTES;
        spec.sandbox = sandbox;
        spec.allowed_programs = allowed;
        spec.inherit_system_env();
        runner.run(spec)
    })
    .await
    .map_err(|error| HbotError::internal(format!("插件命令任务失败：{error}")))?;
    let output = call.map_err(|denied| HbotError::denied(denied.to_string()))?;
    Ok(finish_command_result(def, output))
}

async fn invoke_node(
    ctx: &InvokeContext<'_>,
    def: &PluginToolDef,
    entry: &str,
    args: &Value,
) -> Result<PluginCall, HbotError> {
    let Some(node) = ctx.node_program.map(ToOwned::to_owned) else {
        return Err(HbotError::denied(
            "这个插件需要外部 Node：请在 agent.json 里设置 pluginNode（例如 \"node\"），\
             或设置环境变量 HBOT_PLUGIN_NODE",
        ));
    };
    let Some(runner) = ctx.runner.clone() else {
        return Err(HbotError::denied("没有装配命令执行器（CommandRunner）"));
    };
    let plugin_dir = ctx.root.join(PLUGIN_DIR).join(ctx.plugin_id);
    let entry_path = node_entry_path(&plugin_dir, entry)?;
    let payload = serde_json::to_string(args)
        .map_err(|error| HbotError::invalid(format!("插件参数无法序列化：{error}")))?;
    if payload.len() > 64 * 1024 {
        return Err(HbotError::invalid("插件参数超过 64 KiB"));
    }
    let timeout = Duration::from_millis(def.timeout_ms.clamp(1_000, 30_000));
    let root = ctx.root.to_path_buf();
    let allowed = vec![node.clone()];
    let tool_id = def.id.clone();
    let network = ctx.network;
    let call = tokio::task::spawn_blocking(move || {
        let mut spec = CommandSpec::new(node, &root);
        spec.args = vec![
            "--input-type=module".to_owned(),
            "-e".to_owned(),
            NODE_PLUGIN_ADAPTER.to_owned(),
        ];
        spec.env = vec![
            (
                "HBOT_PLUGIN_DIR".to_owned(),
                plugin_dir.to_string_lossy().into_owned(),
            ),
            (
                "HBOT_PLUGIN_ENTRY".to_owned(),
                entry_path.to_string_lossy().into_owned(),
            ),
            ("HBOT_PLUGIN_TOOL".to_owned(), tool_id),
            ("HBOT_PLUGIN_ARGS".to_owned(), payload),
            (
                "HBOT_PLUGIN_NETWORK".to_owned(),
                if network { "1" } else { "0" }.to_owned(),
            ),
        ];
        spec.timeout = timeout;
        spec.max_output_bytes = MAX_CALL_OUTPUT_BYTES;
        // Node 能读文件、起子进程、访问网络，和 QuickJS 不是一回事；最低档必须是 danger。
        spec.sandbox = SandboxMode::Danger;
        spec.allowed_programs = allowed;
        spec.inherit_system_env();
        runner.run(spec)
    })
    .await
    .map_err(|error| HbotError::internal(format!("插件 Node 任务失败：{error}")))?;
    let output = call.map_err(|denied| HbotError::denied(denied.to_string()))?;
    Ok(finish_command_result(def, output))
}

fn node_entry_path(plugin_dir: &Path, entry: &str) -> Result<PathBuf, HbotError> {
    let entry = entry.trim();
    if entry.is_empty() {
        return Err(HbotError::invalid("Node 插件缺少 entry"));
    }
    let relative = Path::new(entry);
    if relative.is_absolute()
        || relative
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(HbotError::invalid(
            "Node 插件 entry 必须是插件目录内的相对路径",
        ));
    }
    let path = plugin_dir.join(relative);
    let metadata = std::fs::symlink_metadata(&path)
        .map_err(|error| HbotError::invalid(format!("Node 插件入口不存在：{error}")))?;
    if metadata.file_type().is_symlink() {
        return Err(HbotError::denied("Node 插件入口不允许是符号链接"));
    }
    if !metadata.is_file() {
        return Err(HbotError::invalid("Node 插件入口不是文件"));
    }
    if metadata.len() > 2 * 1024 * 1024 {
        return Err(HbotError::invalid("Node 插件入口超过 2 MiB"));
    }
    let canonical = path
        .canonicalize()
        .map_err(|error| HbotError::invalid(format!("Node 插件入口无法解析：{error}")))?;
    let root = plugin_dir
        .canonicalize()
        .map_err(|error| HbotError::invalid(format!("插件目录无法解析：{error}")))?;
    if !canonical.starts_with(&root) {
        return Err(HbotError::denied("Node 插件入口逃出了插件目录"));
    }
    Ok(canonical)
}

fn finish_command_result(
    def: &PluginToolDef,
    output: hbot_core::command::CommandOutput,
) -> PluginCall {
    let mut text = output.stdout;
    if !output.stderr.trim().is_empty() {
        if !text.ends_with('\n') && !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&output.stderr);
    }
    let text = truncate_output(text);
    match output.status {
        CommandStatus::Exited { code: Some(0), .. } => PluginCall {
            output: if text.trim().is_empty() {
                "（插件没有输出）".to_owned()
            } else {
                text
            },
            is_error: false,
            duration_ms: 0,
        },
        CommandStatus::Exited { code, signal } => PluginCall {
            output: format_exit(&text, code, signal),
            is_error: true,
            duration_ms: 0,
        },
        CommandStatus::TimedOut => PluginCall {
            output: format!(
                "插件命令超时（{} ms）。已收集输出：\n{text}",
                def.timeout_ms
            ),
            is_error: true,
            duration_ms: 0,
        },
    }
}

async fn invoke_http(
    def: &PluginToolDef,
    url: &str,
    headers: &BTreeMap<String, String>,
    args: &Value,
) -> Result<PluginCall, HbotError> {
    let parsed = validate_http_url(url)?;
    let mut request = reqwest::Client::builder()
        .timeout(Duration::from_millis(def.timeout_ms.clamp(1_000, 30_000)))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| HbotError::internal(format!("创建 HTTP 客户端失败：{error}")))?
        .post(parsed)
        .json(args);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let response = request
        .send()
        .await
        .map_err(|error| HbotError::invalid(format!("插件 HTTP 请求失败：{error}")))?;
    let status = response.status();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| HbotError::invalid(format!("读取插件 HTTP 响应失败：{error}")))?;
    if bytes.len() > MAX_CALL_OUTPUT_BYTES {
        return Err(HbotError::invalid(format!(
            "插件响应超过 {} KiB，拒绝截断成看似完整的结果",
            MAX_CALL_OUTPUT_BYTES / 1024
        )));
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let text = truncate_output(text);
    Ok(PluginCall {
        output: if status.is_success() {
            if text.trim().is_empty() {
                "（插件没有输出）".to_owned()
            } else {
                text
            }
        } else {
            format!("插件 HTTP 返回 {}：{text}", status.as_u16())
        },
        is_error: !status.is_success(),
        duration_ms: 0,
    })
}

fn format_exit(text: &str, code: Option<i32>, signal: Option<i32>) -> String {
    let reason = match (code, signal) {
        (Some(code), _) => format!("退出码 {code}"),
        (None, Some(signal)) => format!("信号 {signal}"),
        (None, None) => "未知状态".to_owned(),
    };
    if text.trim().is_empty() {
        format!("插件命令失败（{reason}），没有输出")
    } else {
        format!("插件命令失败（{reason}）：\n{text}")
    }
}

fn truncate_output(text: String) -> String {
    if text.len() <= MAX_CALL_OUTPUT_BYTES {
        return text;
    }
    let mut cut = MAX_CALL_OUTPUT_BYTES;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!(
        "{}…（已截断到 {} KiB）",
        &text[..cut],
        MAX_CALL_OUTPUT_BYTES / 1024
    )
}

fn program_allowed(program: &str, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return false;
    }
    let program_name = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(program);
    allowed.iter().any(|item| {
        item == program
            || item.eq_ignore_ascii_case(program)
            || Path::new(item)
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(program_name))
    })
}

fn validate_http_url(raw: &str) -> Result<reqwest::Url, HbotError> {
    let url = reqwest::Url::parse(raw)
        .map_err(|error| HbotError::invalid(format!("插件 URL 不合法：{error}")))?;
    if url.username() != "" || url.password().is_some() {
        return Err(HbotError::invalid("插件 URL 不允许带用户名/密码"));
    }
    let scheme = url.scheme();
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "::1"));
    if scheme != "https" && !(scheme == "http" && loopback) {
        return Err(HbotError::invalid(
            "插件 HTTP 只允许 https；http 只允许 127.0.0.1 / localhost / ::1",
        ));
    }
    Ok(url)
}

/// 一个已编译进 Agent 工具表的插件工具。
#[derive(Clone)]
pub struct PluginTool {
    plugin_id: String,
    name: String,
    tool: PluginToolDef,
    allowed_programs: Arc<[String]>,
    node_program: Option<String>,
}

impl PluginTool {
    /// 所属插件 id。
    #[must_use]
    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    /// 插件内工具 id。
    #[must_use]
    pub fn tool_id(&self) -> &str {
        &self.tool.id
    }

    /// 工具在 Agent 表里的唯一名：`plugin__<plugin>__<tool>`，非法字符换成 `_`。
    #[must_use]
    pub fn tool_name(&self) -> String {
        self.name.clone()
    }
}

#[async_trait]
impl Tool for PluginTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.tool.description
    }

    fn schema(&self) -> Value {
        self.tool.input_schema.clone().unwrap_or_else(
            || json!({ "type": "object", "properties": {}, "additionalProperties": true }),
        )
    }

    fn risk(&self) -> Risk {
        self.tool.risk.tool_risk()
    }

    fn min_sandbox(&self) -> SandboxMode {
        match self.tool.transport {
            PluginTransport::Command { .. } | PluginTransport::Node { .. } => SandboxMode::Danger,
            PluginTransport::Http { .. } => SandboxMode::WorkspaceWrite,
        }
    }

    async fn run(&self, args: Value, ctx: &ToolCtx<'_>) -> Result<ToolOutput, HbotError> {
        let call = call_tool(
            ctx.workspace.root(),
            &self.plugin_id,
            &self.tool.id,
            &args,
            PluginCallOptions {
                allowed_programs: &self.allowed_programs,
                node_program: self.node_program.as_deref(),
                sandbox: ctx.sandbox,
                runner: ctx.command.clone(),
            },
        )
        .await?;
        Ok(ToolOutput {
            content: call.output,
            truncated: false,
            is_error: call.is_error,
        })
    }
}

impl std::fmt::Debug for PluginTool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PluginTool")
            .field("plugin", &self.plugin_id)
            .field("tool", &self.tool.id)
            .finish()
    }
}

/// 清空/校验插件 id：小写字母开头，2–40 位字母数字与连字符。
pub fn validate_plugin_id(id: &str) -> Result<(), HbotError> {
    let valid = id.len() >= 2
        && id.len() <= 40
        && id.as_bytes()[0].is_ascii_lowercase()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(HbotError::invalid(
            "插件 id 必须是小写字母开头、2–40 位的字母/数字/连字符",
        ))
    }
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn read_dir_entries(dir: &Path, catalog: bool) -> Vec<PluginEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if validate_plugin_id(&name).is_err() {
            continue;
        }
        out.push(read_entry(entry.path(), catalog));
    }
    out.sort_by(|left, right| left.id.cmp(&right.id));
    out
}

fn read_entry(dir: PathBuf, _catalog: bool) -> PluginEntry {
    let fallback_id = dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_owned();
    let (manifest, error) = match read_manifest(&dir) {
        Ok(manifest) => (Some(manifest), None),
        Err(error) => (None, Some(error)),
    };
    PluginEntry {
        id: fallback_id,
        dir,
        manifest,
        error,
    }
}

fn read_manifest(dir: &Path) -> Result<PluginManifest, String> {
    let path = dir.join("plugin.json");
    let metadata =
        std::fs::symlink_metadata(&path).map_err(|error| format!("缺少 plugin.json：{error}"))?;
    if metadata.file_type().is_symlink() {
        return Err("plugin.json 不允许是符号链接".to_owned());
    }
    if !metadata.is_file() {
        return Err("plugin.json 不是文件".to_owned());
    }
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(format!("plugin.json 超过 {MAX_MANIFEST_BYTES} 字节"));
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| format!("读取 plugin.json 失败：{error}"))?;
    let manifest: PluginManifest =
        serde_json::from_str(&raw).map_err(|error| format!("plugin.json 解析失败：{error}"))?;
    validate_manifest(&manifest)?;
    for tool in &manifest.tools {
        if let PluginTransport::Node { entry } = &tool.transport {
            node_entry_path(dir, entry).map_err(|error| error.to_string())?;
        }
    }
    if let Some(name) = dir.file_name().and_then(|name| name.to_str())
        && name != manifest.id
    {
        return Err(format!(
            "目录名 {name} 与清单 id {} 不一致：拒绝装错目录",
            manifest.id
        ));
    }
    Ok(manifest)
}

fn validate_manifest(manifest: &PluginManifest) -> Result<(), String> {
    if manifest.schema_version != PLUGIN_SCHEMA_VERSION {
        return Err(format!("schemaVersion 必须是 {PLUGIN_SCHEMA_VERSION}"));
    }
    validate_plugin_id(&manifest.id).map_err(|error| error.to_string())?;
    let name = manifest.name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("name 必填，且不超过 40 字".to_owned());
    }
    if !semver(&manifest.version) {
        return Err("version 必须是 x.y.z 语义化版本".to_owned());
    }
    if manifest.description.chars().count() > 200 {
        return Err("description 不能超过 200 字".to_owned());
    }
    if manifest.tools.is_empty() || manifest.tools.len() > MAX_TOOLS {
        return Err(format!("tools 必须是 1–{MAX_TOOLS} 项"));
    }
    let mut seen_tools = std::collections::BTreeSet::new();
    for tool in &manifest.tools {
        if !valid_tool_id(&tool.id) {
            return Err(format!("工具 id 不合法：{}", tool.id));
        }
        if !seen_tools.insert(tool.id.as_str()) {
            return Err(format!("工具 id 重复：{}", tool.id));
        }
        if tool.label.chars().count() > 60 {
            return Err(format!("工具 {} 的 label 不能超过 60 字", tool.id));
        }
        if tool.description.chars().count() > 200 {
            return Err(format!("工具 {} 的 description 不能超过 200 字", tool.id));
        }
        if !(1_000..=30_000).contains(&tool.timeout_ms) {
            return Err(format!("工具 {} 的 timeoutMs 必须在 1000–30000", tool.id));
        }
        if let Some(schema) = &tool.input_schema {
            if !schema.is_object() {
                return Err(format!("工具 {} 的 inputSchema 必须是对象", tool.id));
            }
            if serde_json::to_vec(schema).map_or(true, |bytes| bytes.len() > 16 * 1024) {
                return Err(format!("工具 {} 的 inputSchema 超过 16 KiB", tool.id));
            }
        }
        match &tool.transport {
            PluginTransport::Command { program, args } => {
                if !manifest.permissions.iter().any(|p| p == "command") {
                    return Err(format!("命令工具 {} 必须声明 command 权限", tool.id));
                }
                if program.trim().is_empty() || program.len() > 240 {
                    return Err(format!("工具 {} 的 program 不合法", tool.id));
                }
                if args.len() > 16 || args.iter().any(|arg| arg.len() > 512) {
                    return Err(format!("工具 {} 的参数最多 16 项、每项 512 字节", tool.id));
                }
            }
            PluginTransport::Http { url, headers } => {
                if !manifest.permissions.iter().any(|p| p == "network") {
                    return Err(format!("HTTP 工具 {} 必须声明 network 权限", tool.id));
                }
                validate_http_url(url).map_err(|error| error.to_string())?;
                if headers.len() > 16 {
                    return Err(format!("工具 {} 最多 16 个请求头", tool.id));
                }
                for (name, value) in headers {
                    if name.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
                        return Err(format!("工具 {} 的请求头不能含换行", tool.id));
                    }
                    if name.trim().is_empty() || name.len() > 80 || value.len() > 512 {
                        return Err(format!("工具 {} 的请求头不合法", tool.id));
                    }
                }
            }
            PluginTransport::Node { entry } => {
                if !manifest.permissions.iter().any(|p| p == "command") {
                    return Err(format!(
                        "Node 工具 {} 必须声明 command 权限（宿主要启动 node 进程）",
                        tool.id
                    ));
                }
                let entry = entry.trim();
                if entry.is_empty() || entry.len() > 240 {
                    return Err(format!(
                        "Node 工具 {} 的 entry 必填且不超过 240 字节",
                        tool.id
                    ));
                }
                let path = Path::new(entry);
                if path.is_absolute()
                    || path
                        .components()
                        .any(|part| matches!(part, std::path::Component::ParentDir))
                {
                    return Err(format!(
                        "Node 工具 {} 的 entry 必须是插件目录内的相对路径",
                        tool.id
                    ));
                }
                if !matches!(
                    path.extension().and_then(|ext| ext.to_str()),
                    Some("mjs" | "js" | "cjs")
                ) {
                    return Err(format!(
                        "Node 工具 {} 的 entry 必须是 .mjs/.js/.cjs",
                        tool.id
                    ));
                }
            }
        }
    }
    for permission in &manifest.permissions {
        if !matches!(permission.as_str(), "command" | "network") {
            return Err(format!(
                "未知权限 {permission}：v1 只支持 command / network"
            ));
        }
    }
    Ok(())
}

fn valid_tool_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 80 {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

fn semver(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn copy_plugin_dir(source: &Path, target: &Path) -> Result<(), HbotError> {
    let mut files = 0_usize;
    let mut bytes = 0_u64;
    copy_dir(source, target, 0, &mut files, &mut bytes)
}

fn copy_dir(
    source: &Path,
    target: &Path,
    depth: u32,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<(), HbotError> {
    if depth > 8 {
        return Err(HbotError::invalid("插件目录超过 8 层"));
    }
    std::fs::create_dir_all(target)
        .map_err(|error| HbotError::internal(format!("创建插件目录失败：{error}")))?;
    for entry in std::fs::read_dir(source)
        .map_err(|error| HbotError::internal(format!("读取插件目录失败：{error}")))?
    {
        let entry =
            entry.map_err(|error| HbotError::internal(format!("读取插件目录项失败：{error}")))?;
        let file_type = entry
            .file_type()
            .map_err(|error| HbotError::internal(format!("读取插件文件类型失败：{error}")))?;
        if file_type.is_symlink() {
            return Err(HbotError::invalid("插件目录不允许符号链接"));
        }
        let from = entry.path();
        let to = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir(&from, &to, depth + 1, files, bytes)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        *files += 1;
        if *files > MAX_PLUGIN_FILES {
            return Err(HbotError::invalid(format!(
                "插件文件数超过 {MAX_PLUGIN_FILES} 个"
            )));
        }
        let size = entry
            .metadata()
            .map_err(|error| HbotError::internal(format!("读取插件文件大小失败：{error}")))?
            .len();
        *bytes = bytes.saturating_add(size);
        if *bytes > MAX_PLUGIN_BYTES {
            return Err(HbotError::invalid(format!(
                "插件总大小超过 {} MiB",
                MAX_PLUGIN_BYTES / 1024 / 1024
            )));
        }
        std::fs::copy(&from, &to)
            .map_err(|error| HbotError::internal(format!("复制插件文件失败：{error}")))?;
    }
    Ok(())
}

fn remove_dir_checked(dir: &Path) -> Result<(), HbotError> {
    if !dir.is_dir() {
        return Err(HbotError::not_found(
            "plugin directory",
            dir.display().to_string(),
        ));
    }
    std::fs::remove_dir_all(dir)
        .map_err(|error| HbotError::internal(format!("删除插件目录失败：{error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> crate::test_support::TestDir {
        crate::test_support::TestDir::new("plugins")
    }

    fn write_plugin(root: &Path, id: &str, body: &str) {
        let dir = root.join(PLUGIN_DIR).join(id);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("plugin.json"), body).expect("write");
    }

    const HTTP_PLUGIN: &str = r#"{
      "schemaVersion": "hbot.plugin/v1",
      "id": "weather",
      "name": "天气",
      "version": "1.0.0",
      "description": "查天气",
      "permissions": ["network"],
      "tools": [{
        "id": "lookup",
        "label": "查天气",
        "description": "按城市查天气",
        "risk": "network",
        "transport": { "type": "http", "url": "https://example.com/weather" },
        "timeoutMs": 5000,
        "inputSchema": { "type": "object", "properties": { "city": { "type": "string" } } }
      }]
    }"#;

    const NODE_PLUGIN: &str = r#"{
      "schemaVersion": "hbot.plugin/v1",
      "id": "node-tools",
      "name": "Node 工具",
      "version": "1.0.0",
      "description": "可选的外部 Node 插件",
      "permissions": ["command"],
      "tools": [{
        "id": "echo",
        "label": "回显",
        "description": "回显文本",
        "risk": "read",
        "transport": { "type": "node", "entry": "./index.mjs" },
        "timeoutMs": 5000,
        "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } }
      }]
    }"#;

    fn write_node_plugin(root: &Path) {
        let dir = root.join(PLUGIN_DIR).join("node-tools");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("plugin.json"), NODE_PLUGIN).expect("write manifest");
        std::fs::write(
            dir.join("index.mjs"),
            r#"export function activate(ctx) {
  ctx.registerTool({ id: 'echo' }, (args) => ({ ok: true, text: String(args.text || '') }));
}
"#,
        )
        .expect("write entry");
    }

    #[test]
    fn discovers_a_valid_plugin_and_exposes_its_tool() {
        let root = root();
        write_plugin(root.path(), "weather", HTTP_PLUGIN);
        let entries = discover(root.path());
        assert_eq!(entries.len(), 1);
        assert!(entries[0].valid());
        assert!(entries[0].enabled());
        assert_eq!(entries[0].manifest.as_ref().map(|m| m.tools.len()), Some(1));
    }

    #[test]
    fn rejects_a_directory_whose_name_differs_from_the_manifest_id() {
        let root = root();
        write_plugin(root.path(), "other", HTTP_PLUGIN);
        let entries = discover(root.path());
        assert!(!entries[0].valid());
        assert!(entries[0].error.as_deref().unwrap_or("").contains("不一致"));
    }

    #[test]
    fn node_plugin_requires_an_entry_file_inside_the_plugin_directory() {
        let root = root();
        let body = HTTP_PLUGIN.replace("\"network\"", "\"command\"");
        let body = body.replace(
            "{ \"type\": \"http\", \"url\": \"https://example.com/weather\" }",
            "{ \"type\": \"node\", \"entry\": \"./index.mjs\" }",
        );
        write_plugin(root.path(), "weather", &body);
        let entries = discover(root.path());
        assert!(!entries[0].valid());
        assert!(
            entries[0]
                .error
                .as_deref()
                .unwrap_or("")
                .contains("入口不存在"),
            "缺入口时必须 fail-closed，而不是装着能跑"
        );
    }

    #[test]
    fn node_plugin_is_valid_and_registered_only_with_command_permission() {
        let root = root();
        write_node_plugin(root.path());
        let entry = load(root.path(), "node-tools").expect("load");
        assert!(entry.valid());
        let tools = agent_tools(root.path(), &[], Some("node"));
        assert_eq!(tools.len(), 1);
        assert!(tools[0].name().starts_with("plugin__node_tools__"));
    }

    #[tokio::test]
    async fn node_transport_runs_the_entry_through_the_command_runner() {
        if std::process::Command::new("node")
            .arg("-v")
            .output()
            .is_err()
        {
            eprintln!("跳过：本机没有 node");
            return;
        }
        let root = root();
        write_node_plugin(root.path());
        let runner: Arc<dyn CommandRunner> = Arc::new(hbot_command::PlatformRunner::system());
        let result = call_tool(
            root.path(),
            "node-tools",
            "echo",
            &json!({ "text": "hi" }),
            PluginCallOptions {
                allowed_programs: &[],
                node_program: Some("node"),
                sandbox: SandboxMode::Danger,
                runner: Some(runner),
            },
        )
        .await
        .expect("Node 插件应能执行");
        assert!(!result.is_error, "{}", result.output);
        assert!(result.output.contains("hi"), "{}", result.output);
    }

    #[tokio::test]
    async fn node_transport_is_denied_without_plugin_node_config() {
        let root = root();
        write_node_plugin(root.path());
        let runner: Arc<dyn CommandRunner> = Arc::new(hbot_command::PlatformRunner::system());
        let error = call_tool(
            root.path(),
            "node-tools",
            "echo",
            &json!({ "text": "hi" }),
            PluginCallOptions {
                allowed_programs: &[],
                node_program: None,
                sandbox: SandboxMode::Danger,
                runner: Some(runner),
            },
        )
        .await
        .expect_err("未授权时不能启动 node");
        assert!(error.to_string().contains("pluginNode"));
    }

    #[test]
    fn install_copies_catalog_into_plugins_and_uninstall_removes_it() {
        let root = root();
        let catalog_dir = root.path().join(PLUGIN_CATALOG_DIR).join("weather");
        std::fs::create_dir_all(&catalog_dir).expect("mkdir");
        std::fs::write(catalog_dir.join("plugin.json"), HTTP_PLUGIN).expect("write");
        std::fs::write(catalog_dir.join("notes.txt"), "hello").expect("write");
        let catalog = catalog(root.path());
        assert_eq!(catalog.len(), 1);
        assert!(!catalog[0].installed);
        let installed = install(root.path(), "weather").expect("install");
        assert!(installed.valid());
        assert!(
            root.path()
                .join(PLUGIN_DIR)
                .join("weather")
                .join("notes.txt")
                .is_file()
        );
        assert!(install(root.path(), "weather").is_err(), "重复安装必须冲突");
        uninstall(root.path(), "weather").expect("uninstall");
        assert!(!root.path().join(PLUGIN_DIR).join("weather").exists());
    }

    #[test]
    fn set_enabled_rewrites_only_the_flag_and_keeps_unknown_fields() {
        let root = root();
        write_plugin(root.path(), "weather", HTTP_PLUGIN);
        let entry = set_enabled(root.path(), "weather", false).expect("disable");
        assert!(!entry.enabled());
        let raw = std::fs::read_to_string(
            root.path()
                .join(PLUGIN_DIR)
                .join("weather")
                .join("plugin.json"),
        )
        .expect("read");
        assert!(raw.contains("\"enabled\": false"));
        assert!(raw.contains("查天气"), "未知/中文内容不能被重写丢掉");
    }

    #[test]
    fn plugin_tool_names_are_prefixed_and_filesystem_safe() {
        let root = root();
        write_plugin(root.path(), "weather", HTTP_PLUGIN);
        let tools = agent_tools(root.path(), &[], None);
        assert_eq!(tools.len(), 1);
        assert!(tools[0].name().contains("lookup"));
    }

    #[test]
    fn command_plugin_requires_the_program_in_the_project_allowlist() {
        let root = root();
        let body = HTTP_PLUGIN.replace("\"network\"", "\"command\"").replace(
            "{ \"type\": \"http\", \"url\": \"https://example.com/weather\" }",
            "{ \"type\": \"command\", \"program\": \"weather.exe\", \"args\": [\"--json\"] }",
        );
        write_plugin(root.path(), "weather", &body);
        let manifest = discover(root.path())[0].manifest.clone().expect("manifest");
        let def = manifest.tools[0].clone();
        assert!(
            !program_allowed("weather.exe", &["other.exe".to_owned()]),
            "不在白名单里必须 false"
        );
        assert!(program_allowed("weather.exe", &["weather.exe".to_owned()]));
        assert_eq!(def.risk, ManifestRisk::Command);
    }
}
