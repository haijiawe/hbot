//! 宿主设置的只读状态：`settings_get`。
//!
//! 这里**只读**：不写 `agent.json`、不改设备设置、不触发 Agent 回合。命令的职责是把
//! [`ProviderConfig`] 与 [`SandboxConfig`] 的解析结果折成 UI 能画的一张状态表；真正的
//! 配置写入仍由用户直接改 `agent.json`，避免在设置页造出第二份配置真源。
//!
//! 密钥只报告“存在 / 不存在”（`apiKeySet`），永远不把值放进 DTO、日志或错误。

use std::path::Path;

use crate::app::AppState;
use crate::app::agent::config::{ProviderConfig, SandboxConfig};
use crate::dto::{Command, Response, SettingsStatus};

/// `settings_get` 路由入口。
pub async fn handle(state: &AppState, command: Command) -> Response {
    match command {
        Command::SettingsGet => get(state).await,
        other => super::unimplemented(other.kind()),
    }
}

/// `settings_get`：读一次宿主配置快照。
///
/// 读盘是同步 IO，走 [`AppState::blocking`]；配置不完整不是命令失败，诊断放在
/// `modelError` / `sandboxError` 里，页面仍然能展示路径和已填字段。
pub async fn get(state: &AppState) -> Response {
    let data_dir = state.data_dir().to_path_buf();
    match state.blocking(move || Ok(settings_status(&data_dir))).await {
        Ok(status) => super::ok_data(&status),
        Err(error) => super::failed(error),
    }
}

/// 纯函数：把两份配置解析结果折成 wire DTO。
fn settings_status(data_dir: &Path) -> SettingsStatus {
    let provider = ProviderConfig::status(data_dir);
    let sandbox = SandboxConfig::resolve(data_dir);

    let (sandbox_mode, allowed_programs, sandbox_error) = match sandbox {
        Ok(config) => (
            Some(config.mode()),
            config.allowed_programs().to_vec(),
            None,
        ),
        Err(error) => (None, Vec::new(), Some(error.to_string())),
    };

    SettingsStatus {
        data_dir: data_dir.display().to_string(),
        config_path: provider.config_path.display().to_string(),
        config_file_exists: provider.file_exists,
        model_configured: provider.configured,
        provider: provider.provider,
        base_url: provider.base_url,
        model: provider.model,
        max_steps: provider.max_steps,
        api_key_set: provider.api_key_set,
        env_overrides: provider.env_overrides,
        model_error: provider.error,
        sandbox_mode,
        allowed_programs,
        sandbox_error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::app::test_support::temp_state;
    use crate::dto::SettingsStatus;
    use hbot_core::SandboxMode;
    use serde_json::json;

    fn response_data(response: Response) -> SettingsStatus {
        let Response::Ok { data } = response else {
            panic!("settings_get 必须成功，实际 {response:?}");
        };
        serde_json::from_value(data.expect("settings_get 必须带 data"))
            .expect("data 应是 SettingsStatus")
    }

    #[tokio::test]
    async fn missing_config_is_a_successful_diagnostic_not_a_command_error() {
        let (_dir, state) = temp_state();
        let status = response_data(get(&state).await);

        assert!(!status.model_configured);
        assert!(!status.config_file_exists);
        assert!(!status.api_key_set);
        assert_eq!(status.provider, "openai");
        assert_eq!(status.max_steps, Some(hbot_agent::DEFAULT_MAX_STEPS));
        assert!(status.base_url.is_none());
        assert!(status.model.is_none());
        assert!(
            status
                .model_error
                .as_deref()
                .is_some_and(|message| message.contains("未配置模型")),
            "设置页要能展示缺配置原因：{status:?}"
        );
        assert_eq!(status.sandbox_mode, Some(SandboxMode::WorkspaceWrite));
        assert!(status.allowed_programs.is_empty());
        assert!(status.sandbox_error.is_none());
    }

    #[tokio::test]
    async fn file_config_reports_the_key_presence_without_ever_serializing_it() {
        let (_dir, state) = temp_state();
        std::fs::write(
            state.data_dir().join("agent.json"),
            r#"{
                "provider": "openai",
                "baseUrl": "http://127.0.0.1:9/v1",
                "model": "local-model",
                "maxSteps": 7,
                "apiKey": "sk-settings-secret-never-print",
                "sandbox": "danger",
                "allowedPrograms": ["cargo"]
            }"#,
        )
        .expect("写 agent.json");

        let response = get(&state).await;
        let value = serde_json::to_string(&response).expect("序列化响应");
        assert!(
            !value.contains("sk-settings-secret-never-print"),
            "settings_get 响应不能泄漏 API Key：{value}"
        );

        let status = response_data(response);
        assert!(status.model_configured);
        assert!(status.config_file_exists);
        assert!(status.api_key_set);
        assert_eq!(status.provider, "openai");
        assert_eq!(status.base_url.as_deref(), Some("http://127.0.0.1:9/v1"));
        assert_eq!(status.model.as_deref(), Some("local-model"));
        assert_eq!(status.max_steps, Some(7));
        assert!(status.model_error.is_none());
        assert_eq!(status.sandbox_mode, Some(SandboxMode::Danger));
        assert_eq!(status.allowed_programs, vec!["cargo".to_owned()]);
        assert!(status.sandbox_error.is_none());
    }

    #[tokio::test]
    async fn broken_sandbox_config_keeps_the_rest_of_the_page_drawable() {
        let (_dir, state) = temp_state();
        std::fs::write(
            state.data_dir().join("agent.json"),
            r#"{
                "baseUrl": "http://127.0.0.1:9/v1",
                "model": "m",
                "sandbox": "danger",
                "allowedPrograms": ["cmd"]
            }"#,
        )
        .expect("写 agent.json");

        let status = response_data(get(&state).await);
        assert!(status.model_configured, "模型配置不应被沙箱错误连带判坏");
        assert!(status.sandbox_mode.is_none());
        assert!(status.allowed_programs.is_empty());
        assert!(
            status
                .sandbox_error
                .as_deref()
                .is_some_and(|message| message.contains("cmd")),
            "沙箱诊断要说明被拒的程序：{status:?}"
        );
    }

    #[tokio::test]
    async fn wire_shape_is_camel_case_and_has_no_extra_secret_fields() {
        let (_dir, state) = temp_state();
        let response = get(&state).await;
        let Response::Ok { data } = response else {
            panic!("settings_get 必须成功");
        };
        let value = data.expect("settings_get 有 data");
        let object = value.as_object().expect("SettingsStatus 必须是对象");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "allowedPrograms",
                "apiKeySet",
                "baseUrl",
                "configFileExists",
                "configPath",
                "dataDir",
                "envOverrides",
                "maxSteps",
                "model",
                "modelConfigured",
                "modelError",
                "provider",
                "sandboxError",
                "sandboxMode",
            ],
            "SettingsStatus 的键集是契约，不能多出密钥字段"
        );
        assert_eq!(value["provider"], json!("openai"));
        assert_eq!(value["sandboxMode"], json!("workspace_write"));
    }
}
