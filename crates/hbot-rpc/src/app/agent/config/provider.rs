use std::fmt;
use std::path::Path;

use hbot_agent::provider::LlmProvider;
use hbot_core::HbotError;

use crate::app::services::secret;

use super::{MISSING_CONFIG_MESSAGE, pick, read_file_config};

/// 基础 URL 的环境变量名。
pub const ENV_BASE_URL: &str = "HBOT_LLM_BASE_URL";
/// API key 的环境变量名。
pub const ENV_API_KEY: &str = "HBOT_LLM_API_KEY";
/// 模型名的环境变量名。
pub const ENV_MODEL: &str = "HBOT_LLM_MODEL";
/// 最大步数的环境变量名。
pub const ENV_MAX_STEPS: &str = "HBOT_LLM_MAX_STEPS";
/// 上游协议的环境变量名（`openai` / `anthropic`，缺省 `openai`）。
pub const ENV_PROVIDER: &str = "HBOT_LLM_PROVIDER";

/// 规范化并校验模型端点。
///
/// 只接受 `http://` / `https://`，拒绝空主机、userinfo（`@`）、空白、反斜杠、查询与
/// fragment；允许保留路径前缀（例如 `https://host/v1`），并去掉尾部 `/`。宿主设置、
/// 每 Bot `baseUrl` 与路由装配共用这一条，避免三处判据漂移。
pub fn normalize_base_url(raw: &str) -> Result<String, HbotError> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| {
            HbotError::invalid(format!("baseUrl 必须是 http(s) 地址，当前是 `{trimmed}`"))
        })?;
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('\\')
        || rest.contains('?')
        || rest.contains('#')
        || authority.chars().any(char::is_whitespace)
    {
        return Err(HbotError::invalid(format!(
            "baseUrl 必须是 http(s) 地址且不能带 userinfo/空白/查询/fragment，当前是 `{trimmed}`"
        )));
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

/// 一轮对话可用的 provider 配置（已解析、已校验）。
#[derive(Clone)]
pub struct ProviderConfig {
    base_url: String,
    api_key: String,
    model: String,
    max_steps: u32,
    provider: LlmProvider,
}

impl ProviderConfig {
    /// 从进程环境变量 + `<data_dir>/agent.json` 解析。
    ///
    /// 文件读是同步 IO：调用方在 `async fn` 里应走 [`crate::app::AppState::blocking`]。
    pub fn resolve(data_dir: &Path) -> Result<Self, HbotError> {
        Self::resolve_with(data_dir, &|name| std::env::var(name).ok())
    }

    /// 解析的纯函数版本：环境变量通过 `get_env` 注入（测试不碰进程环境，避免并行串味）。
    pub fn resolve_with(
        data_dir: &Path,
        get_env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, HbotError> {
        let file = read_file_config(data_dir)?;

        let base_url = pick(get_env, ENV_BASE_URL, file.base_url);
        let env_api_key = get_env(ENV_API_KEY)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let api_key = match env_api_key {
            Some(key) => key,
            None if secret::api_key_file_exists(data_dir) => {
                // 文件存在就必须解开；失败不能退回明文（那会把“加密失败”伪装成没配置）。
                secret::read_api_key(data_dir)?.unwrap_or_default()
            }
            None => file.api_key.unwrap_or_default(),
        };
        let model = pick(get_env, ENV_MODEL, file.model);

        let (Some(base_url), Some(model)) = (base_url, model) else {
            return Err(HbotError::invalid(MISSING_CONFIG_MESSAGE));
        };

        let base_url = normalize_base_url(&base_url)?;
        if model.trim().is_empty() {
            return Err(HbotError::invalid(MISSING_CONFIG_MESSAGE));
        }

        let max_steps = match pick(
            get_env,
            ENV_MAX_STEPS,
            file.max_steps.map(|v| v.to_string()),
        ) {
            Some(raw) => raw.trim().parse::<u32>().map_err(|_| {
                HbotError::invalid(format!("maxSteps 必须是正整数，当前是 `{raw}`"))
            })?,
            None => hbot_agent::DEFAULT_MAX_STEPS,
        };
        if max_steps == 0 {
            return Err(HbotError::invalid("maxSteps 必须大于 0"));
        }

        // provider 缺省 openai（向后兼容旧配置）；非法值必须报错，不许静默退回。
        let provider = match pick(get_env, ENV_PROVIDER, file.provider) {
            Some(raw) => LlmProvider::from_name(&raw).map_err(|raw| {
                HbotError::invalid(format!(
                    "provider 只能是 {}，当前是 `{raw}`",
                    LlmProvider::allowed_names()
                ))
            })?,
            None => LlmProvider::default(),
        };

        Ok(Self {
            base_url,
            api_key,
            model: model.trim().to_string(),
            max_steps,
            provider,
        })
    }

    /// 上游协议实现（[`LlmProvider::OpenAi`] / [`LlmProvider::Anthropic`]）。
    pub fn provider(&self) -> LlmProvider {
        self.provider
    }

    /// 基础 URL（已去掉尾部 `/`，不含 `/chat/completions`）。
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// API key；空串表示"不带 Authorization 头"（本地推理常见）。
    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// 模型名。
    pub fn model(&self) -> &str {
        &self.model
    }

    /// 单轮最大步数。
    pub fn max_steps(&self) -> u32 {
        self.max_steps
    }
    /// 从已解析的字段构造一份配置（每 Bot 级路由用）。
    ///
    /// `api_key` 允许为空串（本地推理常见）；`base_url` 与 `model` 必须非空。
    pub(crate) fn from_parts(
        base_url: &str,
        api_key: &str,
        model: &str,
        max_steps: u32,
        provider: LlmProvider,
    ) -> Result<Self, HbotError> {
        let base_url = normalize_base_url(base_url)?;
        let model = model.trim();
        if model.is_empty() {
            return Err(HbotError::invalid(MISSING_CONFIG_MESSAGE));
        }
        if max_steps == 0 {
            return Err(HbotError::invalid("maxSteps 必须大于 0"));
        }
        Ok(Self {
            base_url,
            api_key: api_key.trim().to_owned(),
            model: model.to_owned(),
            max_steps,
            provider,
        })
    }
}

impl fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // 密钥永不出现在任何可打印形态里。
        let key = if self.api_key.is_empty() {
            "<empty>"
        } else {
            "<redacted>"
        };
        f.debug_struct("ProviderConfig")
            .field("base_url", &self.base_url)
            .field("api_key", &key)
            .field("model", &self.model)
            .field("max_steps", &self.max_steps)
            .field("provider", &self.provider.as_str())
            .finish()
    }
}

impl ProviderConfig {
    /// 仅供测试与装配方便：不改环境变量构造一份配置（provider 缺省 `openai`）。
    #[cfg(test)]
    pub fn for_test(base_url: &str, api_key: &str, model: &str, max_steps: u32) -> Self {
        Self::for_test_with_provider(base_url, api_key, model, max_steps, LlmProvider::default())
    }

    /// 仅供测试与装配方便：显式指定 provider 的版本。
    #[cfg(test)]
    pub fn for_test_with_provider(
        base_url: &str,
        api_key: &str,
        model: &str,
        max_steps: u32,
        provider: LlmProvider,
    ) -> Self {
        Self {
            base_url: base_url.to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
            max_steps,
            provider,
        }
    }
}
