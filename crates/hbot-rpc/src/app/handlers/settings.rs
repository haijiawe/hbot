//! `settings_get` / `settings_set` 的命令层：只做参数分派与阻塞包装。
//!
//! 校验、文件保留与安全投影都在 [`crate::app::services::settings`]；这里不重复规则。

use hbot_core::HbotError;

use crate::app::AppState;
use crate::app::services::settings;
use crate::dto::{Command, HostSettingsPatch, HostSettingsView, Response};

use super::failed;

/// 分派 `settings_get` / `settings_set`。
pub async fn handle(state: &AppState, command: Command) -> Response {
    match command {
        Command::SettingsGet => settings_get(state).await,
        Command::SettingsSet { settings } => settings_set(state, settings).await,
        other => failed(HbotError::internal(format!(
            "settings 命令层收到不认识的命令：{other:?}"
        ))),
    }
}

async fn settings_get(state: &AppState) -> Response {
    let data_dir = state.data_dir().to_path_buf();
    match state.blocking(move || settings::read(&data_dir)).await {
        Ok(view) => with_view(&view),
        Err(error) => failed(error),
    }
}

async fn settings_set(state: &AppState, patch: HostSettingsPatch) -> Response {
    let data_dir = state.data_dir().to_path_buf();
    match state
        .blocking(move || settings::write(&data_dir, &patch))
        .await
    {
        Ok(view) => with_view(&view),
        Err(error) => failed(error),
    }
}

fn with_view(view: &HostSettingsView) -> Response {
    match serde_json::to_value(view) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!("settings 序列化失败：{error}"))),
    }
}
