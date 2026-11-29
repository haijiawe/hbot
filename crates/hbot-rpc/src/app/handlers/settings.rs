//! `settings_get` / `settings_set` 的命令层：只做参数分派与阻塞包装。
//!
//! 校验、文件保留与安全投影都在 [`crate::app::services::settings`]；这里不重复规则。

use hbot_core::HbotError;

use crate::app::AppState;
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
    let settings = state.settings();
    match state.blocking(move || settings.read()).await {
        Ok(view) => with_view(&view),
        Err(error) => failed(error),
    }
}

async fn settings_set(state: &AppState, patch: HostSettingsPatch) -> Response {
    let settings = state.settings();
    match state.blocking(move || settings.write(&patch)).await {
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::app::services::settings::{self, SettingsStore};
    use crate::app::test_support::temp_state;
    use crate::dto::{HostSettingsPatch, HostSettingsView};

    struct FakeStore {
        view: HostSettingsView,
        writes: AtomicUsize,
    }

    impl SettingsStore for FakeStore {
        fn read(&self) -> Result<HostSettingsView, hbot_core::HbotError> {
            Ok(self.view.clone())
        }

        fn write(
            &self,
            _patch: &HostSettingsPatch,
        ) -> Result<HostSettingsView, hbot_core::HbotError> {
            self.writes.fetch_add(1, Ordering::SeqCst);
            Ok(self.view.clone())
        }
    }

    /// 命令层只依赖注入的端口：写入必须落到假实现，而不是 `data_dir` 下的文件。
    #[tokio::test]
    async fn settings_set_uses_the_injected_store() {
        let (_dir, state) = temp_state();
        let store = Arc::new(FakeStore {
            view: settings::read(state.data_dir()).expect("读默认设置"),
            writes: AtomicUsize::new(0),
        });
        let state = state.with_settings(store.clone());

        let patch = HostSettingsPatch {
            base_url: None,
            model: None,
            provider: None,
            max_steps: None,
            prompt_price_per_million: None,
            completion_price_per_million: None,
            sandbox: None,
            allowed_programs: None,
            api_key: None,
        };
        let _ = super::settings_set(&state, patch).await;
        assert_eq!(store.writes.load(Ordering::SeqCst), 1);
    }
}
