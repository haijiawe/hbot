use hbot_agent::provider::LlmProvider;

use crate::app::services::secret;
use crate::app::test_support::TempDir;

use super::super::*;
use super::{empty_env, env_of};

#[test]
fn missing_config_is_invalid_with_the_documented_message() {
    let dir = TempDir::new("agent-config-missing");
    let error =
        ProviderConfig::resolve_with(dir.path(), &empty_env()).expect_err("没有配置必须报错");
    assert_eq!(error.code(), -32002);
    assert_eq!(
        error.to_string(),
        format!("invalid: {MISSING_CONFIG_MESSAGE}")
    );
}

#[test]
fn environment_only_config_resolves() {
    let dir = TempDir::new("agent-config-env");
    let env = env_of(&[
        (ENV_BASE_URL, "https://api.example.com/v1/"),
        (ENV_API_KEY, "sk-test-1234567890"),
        (ENV_MODEL, "gpt-test"),
        (ENV_MAX_STEPS, "7"),
    ]);
    let config = ProviderConfig::resolve_with(dir.path(), &env).expect("env 配置可用");
    assert_eq!(config.base_url(), "https://api.example.com/v1");
    assert_eq!(config.model(), "gpt-test");
    assert_eq!(config.max_steps(), 7);
}

#[test]
fn file_config_is_used_when_environment_is_empty() {
    let dir = TempDir::new("agent-config-file");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"baseUrl":"http://127.0.0.1:8080/v1","apiKey":"sk-file-1234567890","model":"local-model","maxSteps":3}"#,
    )
    .expect("写配置");
    let config = ProviderConfig::resolve_with(dir.path(), &empty_env()).expect("文件配置可用");
    assert_eq!(config.base_url(), "http://127.0.0.1:8080/v1");
    assert_eq!(config.model(), "local-model");
    assert_eq!(config.max_steps(), 3);
    assert_eq!(config.api_key(), "sk-file-1234567890");
}

#[test]
fn environment_overrides_only_what_it_sets() {
    let dir = TempDir::new("agent-config-merge");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"baseUrl":"http://127.0.0.1:8080/v1","model":"file-model"}"#,
    )
    .expect("写配置");
    let env = env_of(&[(ENV_MODEL, "env-model")]);
    let config = ProviderConfig::resolve_with(dir.path(), &env).expect("合并配置可用");
    assert_eq!(config.model(), "env-model");
    // 文件里的 baseUrl 没被环境变量挤掉。
    assert_eq!(config.base_url(), "http://127.0.0.1:8080/v1");
    assert_eq!(config.max_steps(), hbot_agent::DEFAULT_MAX_STEPS);
    assert!(config.api_key().is_empty());
}

#[cfg(windows)]
#[test]
fn secret_file_api_key_wins_over_legacy_plaintext() {
    let dir = TempDir::new("agent-config-secret");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"baseUrl":"http://127.0.0.1:8080/v1","apiKey":"legacy-plaintext","model":"local-model"}"#,
    )
    .expect("写配置");
    secret::write_api_key(dir.path(), "sk-sealed-123").expect("写密钥文件");

    let config = ProviderConfig::resolve_with(dir.path(), &empty_env()).expect("密钥配置可用");
    assert_eq!(config.api_key(), "sk-sealed-123");
    assert_eq!(config.model(), "local-model");
}

#[test]
fn environment_key_wins_over_secret_file() {
    let dir = TempDir::new("agent-config-env-key");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"baseUrl":"http://127.0.0.1:8080/v1","model":"local-model"}"#,
    )
    .expect("写配置");
    secret::write_api_key(dir.path(), "sk-sealed-123").expect("写密钥文件");
    let env = env_of(&[(ENV_API_KEY, "sk-env-456")]);

    let config = ProviderConfig::resolve_with(dir.path(), &env).expect("环境变量配置可用");
    assert_eq!(config.api_key(), "sk-env-456");
}

#[test]
fn secret_file_that_cannot_be_unsealed_is_an_error_not_a_silent_fallback() {
    let dir = TempDir::new("agent-config-secret-broken");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"baseUrl":"http://127.0.0.1:8080/v1","apiKey":"legacy-plaintext","model":"local-model"}"#,
    )
    .expect("写配置");
    let path = secret::api_key_path(dir.path());
    std::fs::create_dir_all(path.parent().expect("有父目录")).expect("建目录");
    std::fs::write(&path, b"not-a-dpapi-blob").expect("写坏密钥");

    let error = ProviderConfig::resolve_with(dir.path(), &empty_env()).expect_err("坏密钥必须报错");
    assert!(
        error.to_string().contains("agent.key")
            || error.to_string().contains("解密")
            || error.to_string().contains("DPAPI"),
        "错误必须指向 agent.key/解密，不能退回明文：{error}"
    );
}

#[test]
fn non_http_base_url_is_rejected() {
    let dir = TempDir::new("agent-config-scheme");
    let env = env_of(&[(ENV_BASE_URL, "file:///etc/passwd"), (ENV_MODEL, "m")]);
    let error = ProviderConfig::resolve_with(dir.path(), &env).expect_err("非法 scheme");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("http(s)"));
}

#[test]
fn malformed_max_steps_is_rejected_not_defaulted() {
    let dir = TempDir::new("agent-config-steps");
    let env = env_of(&[
        (ENV_BASE_URL, "https://api.example.com/v1"),
        (ENV_MODEL, "m"),
        (ENV_MAX_STEPS, "many"),
    ]);
    let error = ProviderConfig::resolve_with(dir.path(), &env).expect_err("非法步数");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("maxSteps"));
}

#[test]
fn malformed_json_is_reported_with_the_path() {
    let dir = TempDir::new("agent-config-json");
    std::fs::write(dir.path().join(CONFIG_FILE), "{not json").expect("写配置");
    let error = ProviderConfig::resolve_with(dir.path(), &empty_env()).expect_err("非法 JSON");
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("agent.json"));
}

#[test]
fn debug_never_prints_the_api_key() {
    let config = ProviderConfig::for_test("https://api.example.com", "sk-secret-abcdef", "m", 5);
    let rendered = format!("{config:?}");
    assert!(!rendered.contains("sk-secret-abcdef"));
    assert!(rendered.contains("<redacted>"));
}

#[test]
fn provider_defaults_to_openai_when_unset() {
    // 向后兼容：老配置没有任何 provider 字段，必须还是走 OpenAI 那条。
    let dir = TempDir::new("agent-config-provider-default");
    let env = env_of(&[
        (ENV_BASE_URL, "https://api.example.com/v1"),
        (ENV_MODEL, "m"),
    ]);
    let config = ProviderConfig::resolve_with(dir.path(), &env).expect("默认配置");
    assert_eq!(config.provider(), LlmProvider::OpenAi);
}

#[test]
fn provider_reads_environment_and_file() {
    let dir = TempDir::new("agent-config-provider-env");
    let env = env_of(&[
        (ENV_BASE_URL, "https://z1rry.cyou"),
        (ENV_MODEL, "deepseek-v4.1-flash-1017"),
        (ENV_PROVIDER, "anthropic"),
    ]);
    let config = ProviderConfig::resolve_with(dir.path(), &env).expect("env 指定 provider");
    assert_eq!(config.provider(), LlmProvider::Anthropic);

    // 文件里的 provider 在环境变量没给时生效。
    let dir = TempDir::new("agent-config-provider-file");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"baseUrl":"https://z1rry.cyou","model":"m","provider":"anthropic"}"#,
    )
    .expect("写配置");
    let config = ProviderConfig::resolve_with(dir.path(), &empty_env()).expect("文件 provider");
    assert_eq!(config.provider(), LlmProvider::Anthropic);
}

#[test]
fn provider_environment_overrides_file() {
    let dir = TempDir::new("agent-config-provider-merge");
    std::fs::write(
        dir.path().join(CONFIG_FILE),
        r#"{"baseUrl":"https://z1rry.cyou","model":"m","provider":"anthropic"}"#,
    )
    .expect("写配置");
    let env = env_of(&[(ENV_PROVIDER, "openai")]);
    let config = ProviderConfig::resolve_with(dir.path(), &env).expect("env 覆盖文件");
    assert_eq!(config.provider(), LlmProvider::OpenAi);
}

#[test]
fn invalid_provider_is_rejected_with_allowed_values() {
    let dir = TempDir::new("agent-config-provider-bad");
    let env = env_of(&[
        (ENV_BASE_URL, "https://api.example.com"),
        (ENV_MODEL, "m"),
        (ENV_PROVIDER, "gemini"),
    ]);
    let error = ProviderConfig::resolve_with(dir.path(), &env).expect_err("非法 provider");
    assert_eq!(error.code(), -32002, "非法取值必须是 -32002");
    let message = error.to_string();
    assert!(
        message.contains("provider"),
        "错误要说清是 provider：{message}"
    );
    assert!(message.contains("gemini"), "要回显收到的值：{message}");
    // 必须列出允许值，否则用户不知道该填什么。
    assert!(message.contains("openai"), "要列出 openai：{message}");
    assert!(message.contains("anthropic"), "要列出 anthropic：{message}");
}

#[test]
fn debug_includes_the_provider_but_not_the_key() {
    let config = ProviderConfig::for_test_with_provider(
        "https://z1rry.cyou",
        "sk-secret-abcdef",
        "m",
        5,
        LlmProvider::Anthropic,
    );
    let rendered = format!("{config:?}");
    assert!(rendered.contains("anthropic"), "{rendered}");
    assert!(!rendered.contains("sk-secret-abcdef"));
}
