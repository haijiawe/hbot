//! Agent 配置解析：provider、sandbox 与会话保留，环境变量优先，其次 `<data_dir>/agent.json`。
//!
//! 子模块按职责拆开：`provider`（模型端点/密钥/步数/协议）、`sandbox`（档位、命令白名单与 RT-05）、
//! `retention`（会话保留）；本文件只留 `agent.json` 的字段模型、加载与公共 re-export。
//!
//! ## 为什么不用默认值兜底
//!
//! 没配模型时必须**明确报错**（`-32002`），不能悄悄退到一个假 provider：那会让 UI
//! 显示"已发送"而实际什么都没发生（`AGENTS.md` §0.8、`docs/00-assessment.md` P0-1）。
//! 缺配置的唯一出口是 [`MISSING_CONFIG_MESSAGE`]。
//!
//! ## 优先级
//!
//! **逐字段**：`HBOT_LLM_*` 给了就用环境变量，没给才读 `agent.json` 的同名字段。
//! 不是"整体二选一"——否则只改 `HBOT_LLM_MODEL` 调试时，会连文件里的 `baseUrl`
//! 一起丢掉，排查成本凭空翻倍。
//!
//! ## 密钥
//!
//! `apiKey` 只留在内存与 provider 请求头里：不打印、不进错误、不进日志。
//! 本类型的 `Debug` 一律显示 `<redacted>`。

use std::path::Path;

use hbot_core::HbotError;

mod provider;
mod retention;
mod sandbox;

pub use provider::{
    ENV_API_KEY, ENV_BASE_URL, ENV_MAX_STEPS, ENV_MODEL, ENV_PROVIDER, ProviderConfig,
};
pub use retention::SessionRetentionConfig;
pub use sandbox::{
    ENV_ALLOW_SHELL, ENV_ALLOWED_PROGRAMS, ENV_PLUGIN_NODE, ENV_SANDBOX, SandboxConfig,
};
pub(crate) use sandbox::{allow_shell, is_interpreter_program, parse_sandbox_mode};

/// `<data_dir>` 下的配置文件名。
pub const CONFIG_FILE: &str = "agent.json";

/// 缺配置时的**唯一**错误文案（UI 与测试都按这一句对齐）。
pub const MISSING_CONFIG_MESSAGE: &str = "未配置模型：设置 HBOT_LLM_* 或 agent.json";

/// `agent.json` 的已知字段（camelCase，与 [`FileConfig`] 的 serde 名一致）。
///
/// 只用来给"你是不是想写 XXX"提建议，**不参与解析**。`agent.json` 是平的（没有嵌套
/// 对象），所以任何层级的未知键都用这一张表。
const AGENT_FILE_FIELDS: &[&str] = &[
    "baseUrl",
    "apiKey",
    "model",
    "maxSteps",
    "maxSessions",
    "maxSessionAgeDays",
    "sandbox",
    "allowedPrograms",
    "pluginNode",
    "provider",
];

/// 建议用的字段表：`agent.json` 只有一层，忽略路径。
fn agent_known_fields(_rendered_path: &str) -> &'static [&'static str] {
    AGENT_FILE_FIELDS
}

/// `agent.json` 的字段（全部可选：只配一半也算配置，缺的那半再报缺失）。
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FileConfig {
    base_url: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
    max_steps: Option<u32>,
    /// 最多保留多少个 Agent 会话文件；与 `maxSessionAgeDays` 至少给一个才启用清理。
    max_sessions: Option<u32>,
    /// 最多保留多少天的 Agent 会话文件；与 `maxSessions` 至少给一个才启用清理。
    max_session_age_days: Option<u32>,
    sandbox: Option<String>,
    allowed_programs: Option<Vec<String>>,
    /// 可选外部 Node 插件程序；只给插件 `node` 传输用，不进 `run_command` 白名单。
    plugin_node: Option<String>,
    /// 上游协议：`openai` / `anthropic`；缺省 `openai`。
    provider: Option<String>,
}

/// 读 `<data_dir>/agent.json`；文件不存在等同于"没配"。
fn read_file_config(data_dir: &Path) -> Result<FileConfig, HbotError> {
    let path = data_dir.join(CONFIG_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(FileConfig::default());
        }
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "读取 `{}` 失败：{error}",
                path.display()
            )));
        }
    };
    if text.trim().is_empty() {
        return Ok(FileConfig::default());
    }
    // 未知字段只告警、不失败：手写的 agent.json 里 `_说明` 这类备注键必须能过，
    // `baseURL` 这类拼写错误则要看得见。机制与判据见 `runtime::config::deserialize_with_warnings`。
    crate::app::runtime::config::deserialize_with_warnings(&path, &text, agent_known_fields)
        .map_err(|error| HbotError::invalid(format!("`{}` 不是合法 JSON：{error}", path.display())))
}

/// 逐字段取值：环境变量（非空）优先，否则用文件里的值。
fn pick(
    get_env: &dyn Fn(&str) -> Option<String>,
    name: &str,
    from_file: Option<String>,
) -> Option<String> {
    match get_env(name) {
        Some(value) if !value.trim().is_empty() => Some(value.trim().to_string()),
        _ => from_file.and_then(|value| {
            let trimmed = value.trim().to_string();
            (!trimmed.is_empty()).then_some(trimmed)
        }),
    }
}

#[cfg(test)]
mod tests;
