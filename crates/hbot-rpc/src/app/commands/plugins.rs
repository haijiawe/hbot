//! `plugin_*` 命令：运行时插件的安装、启停、试跑。
//!
//! 这里不定义插件语义——清单/工具/调用都在 [`hbot_agent::plugins`]；本模块只把
//! 项目根落到命令层，并把结果投影成 UI DTO。UI 的试跑是用户本地显式动作，不走
//! Agent 审批，所以命令插件按 `danger` 执行，程序仍必须在 `hbot.json` 的白名单里。

use hbot_agent::plugins::{self, PluginEntry};
use hbot_core::{HbotError, SandboxMode};
use serde_json::Value;

use super::failed;
use crate::app::AppState;
use crate::dto::{
    Command, PluginCatalogEntryView, PluginInvokeResult, PluginToolView, PluginView, Response,
};

/// 分派六条插件命令。
pub async fn handle(state: &AppState, command: Command) -> Response {
    match command {
        Command::PluginList => list(state).await,
        Command::PluginCatalog => catalog(state).await,
        Command::PluginInstall { plugin_id } => install(state, plugin_id).await,
        Command::PluginUninstall { plugin_id } => uninstall(state, plugin_id).await,
        Command::PluginSetEnabled { plugin_id, enabled } => {
            set_enabled(state, plugin_id, enabled).await
        }
        Command::PluginInvokeTool {
            plugin_id,
            tool_id,
            args,
        } => invoke(state, plugin_id, tool_id, args).await,
        _ => failed(HbotError::internal("plugin 命令分派到了错误的处理器")),
    }
}

fn require_root(state: &AppState) -> Result<std::path::PathBuf, HbotError> {
    state
        .project_root()
        .ok_or_else(|| HbotError::invalid("没有打开的项目：插件目录在项目根的 .hbot 下"))
}

async fn list(state: &AppState) -> Response {
    let root = match require_root(state) {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let result = state.blocking(move || Ok::<_, HbotError>(views(&root, plugins::discover(&root))));
    finish(result.await)
}

async fn catalog(state: &AppState) -> Response {
    let root = match require_root(state) {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let result = state.blocking(move || {
        Ok::<_, HbotError>(
            plugins::catalog(&root)
                .into_iter()
                .map(|entry| PluginCatalogEntryView {
                    id: entry.id,
                    name: entry.name,
                    version: entry.version,
                    description: entry.description,
                    installed: entry.installed,
                    error: entry.error,
                })
                .collect::<Vec<_>>(),
        )
    });
    finish(result.await)
}

async fn install(state: &AppState, plugin_id: String) -> Response {
    let root = match require_root(state) {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let id = plugin_id.clone();
    let result =
        state.blocking(move || plugins::install(&root, &id).map(|entry| view(&root, entry)));
    finish(result.await)
}

async fn uninstall(state: &AppState, plugin_id: String) -> Response {
    let root = match require_root(state) {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let result = state.blocking(move || plugins::uninstall(&root, &plugin_id));
    match result.await {
        Ok(()) => Response::ok(),
        Err(error) => failed(error),
    }
}

async fn set_enabled(state: &AppState, plugin_id: String, enabled: bool) -> Response {
    let root = match require_root(state) {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let result = state.blocking(move || {
        plugins::set_enabled(&root, &plugin_id, enabled).map(|entry| view(&root, entry))
    });
    finish(result.await)
}

async fn invoke(
    state: &AppState,
    plugin_id: String,
    tool_id: String,
    args: Option<Value>,
) -> Response {
    let root = match require_root(state) {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let args = args.unwrap_or_else(|| Value::Object(serde_json::Map::new()));
    if !args.is_object() {
        return failed(HbotError::invalid("插件工具的参数必须是 JSON 对象"));
    }
    let sandbox = match state.agent().resolve_sandbox_config() {
        Ok(config) => config,
        Err(error) => return failed(error),
    };
    let allowed = sandbox.allowed_programs().to_vec();
    let runner = std::sync::Arc::new(hbot_command::PlatformRunner::system());
    let call = plugins::call_tool(
        &root,
        &plugin_id,
        &tool_id,
        &args,
        plugins::PluginCallOptions {
            allowed_programs: &allowed,
            node_program: sandbox.node_program(),
            sandbox: SandboxMode::Danger,
            runner: Some(runner),
        },
    )
    .await;
    match call {
        Ok(call) => {
            let result = PluginInvokeResult {
                plugin_id,
                tool_id,
                ok: !call.is_error,
                duration_ms: call.duration_ms,
                output: call.output,
                error: if call.is_error {
                    Some("插件工具返回失败（详见 output）".to_owned())
                } else {
                    None
                },
            };
            super::ok_data(&result)
        }
        Err(error) => failed(error),
    }
}

fn views(root: &std::path::Path, entries: Vec<PluginEntry>) -> Vec<PluginView> {
    entries.into_iter().map(|entry| view(root, entry)).collect()
}

fn view(root: &std::path::Path, entry: PluginEntry) -> PluginView {
    let dir = entry
        .dir
        .strip_prefix(root)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| entry.dir.to_string_lossy().into_owned());
    let Some(manifest) = entry.manifest else {
        return PluginView {
            id: entry.id,
            name: String::new(),
            version: String::new(),
            description: String::new(),
            enabled: false,
            valid: false,
            error: entry.error,
            tools: Vec::new(),
            dir,
        };
    };
    let tools = manifest
        .tools
        .iter()
        .map(|tool| PluginToolView {
            id: tool.id.clone(),
            label: if tool.label.is_empty() {
                tool.id.clone()
            } else {
                tool.label.clone()
            },
            description: tool.description.clone(),
            risk: tool.risk_label().to_owned(),
            transport: tool.transport_label().to_owned(),
            timeout_ms: tool.timeout_ms,
            has_schema: tool.input_schema.is_some(),
        })
        .collect();
    PluginView {
        id: manifest.id,
        name: manifest.name,
        version: manifest.version,
        description: manifest.description,
        enabled: manifest.enabled,
        valid: entry.error.is_none(),
        error: entry.error,
        tools,
        dir,
    }
}

fn finish<T: serde::Serialize>(result: Result<T, HbotError>) -> Response {
    match result {
        Ok(value) => super::ok_data(&value),
        Err(error) => failed(error),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use hbot_agent::plugins::{ManifestRisk, PluginManifest, PluginToolDef, PluginTransport};

    use super::*;

    fn valid_entry() -> PluginEntry {
        PluginEntry {
            id: "kb-answer".to_owned(),
            dir: Path::new("/proj/.hbot/plugins/kb-answer").to_path_buf(),
            manifest: Some(PluginManifest {
                schema_version: "hbot.plugin/v1".to_owned(),
                id: "kb-answer".to_owned(),
                name: "知识回答".to_owned(),
                version: "1.0.0".to_owned(),
                description: "示例".to_owned(),
                enabled: true,
                permissions: vec!["network".to_owned()],
                tools: vec![PluginToolDef {
                    id: "ask".to_owned(),
                    label: "问答".to_owned(),
                    description: "问一个问题".to_owned(),
                    risk: ManifestRisk::Network,
                    transport: PluginTransport::Http {
                        url: "https://example.com/ask".to_owned(),
                        headers: BTreeMap::new(),
                    },
                    timeout_ms: 5000,
                    input_schema: Some(serde_json::json!({"type": "object"})),
                }],
            }),
            error: None,
        }
    }

    #[test]
    fn a_valid_plugin_is_projected_with_transport_and_risk_labels() {
        let view = view(Path::new("/proj"), valid_entry());
        assert!(view.valid);
        assert_eq!(view.dir, ".hbot/plugins/kb-answer");
        assert_eq!(view.tools.len(), 1);
        assert_eq!(view.tools[0].transport, "http");
        assert_eq!(view.tools[0].risk, "network");
        assert!(view.tools[0].has_schema);
    }

    #[test]
    fn a_broken_manifest_is_listed_but_never_valid() {
        let view = view(
            Path::new("/proj"),
            PluginEntry {
                id: "broken".to_owned(),
                dir: Path::new("/proj/.hbot/plugins/broken").to_path_buf(),
                manifest: None,
                error: Some("清单不是合法 JSON".to_owned()),
            },
        );
        assert!(!view.valid);
        assert!(!view.enabled);
        assert_eq!(view.error.as_deref(), Some("清单不是合法 JSON"));
        assert!(view.tools.is_empty());
    }
}
