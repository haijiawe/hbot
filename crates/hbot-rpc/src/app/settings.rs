//! 宿主模型/沙箱设置的安全读写（`settings_get` / `settings_set`）。
//!
//! 这一层只碰 `<data_dir>/agent.json`，不碰项目里的 `hbot.json`，也不碰
//! `device.json` / `desktop.json`。三条硬规则：
//!
//! 1. **密钥只写不回显**：`apiKey` 可以写入（空串表示清除），但设置页读到的永远
//!    只有“有/没有”；任何返回值、日志和错误都不带密钥本身。
//! 2. **环境变量只给名字**：`HBOT_LLM_*` / `HBOT_SANDBOX` / `HBOT_COMMAND_ALLOW`
//!    一旦在进程里存在，就会逐字段覆盖文件；设置页必须提示，但不能把值读出来。
//! 3. **写路径校验、不修正**：非法 URL / 空模型 / 非法沙箱档 / 解释器白名单一律
//!    `-32002`，不会“就近取一个合法值”。写之前保留文件里其它字段与 `apiKey`。
//!
//! 读取路径则尽量宽容：坏掉的单个值只进 `warnings`，页面仍能打开并让用户修。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hbot_agent::provider::LlmProvider;
use hbot_core::{HbotError, SandboxMode};
use serde::Deserialize;

use crate::app::agent::config::{
    CONFIG_FILE, ENV_ALLOW_SHELL, ENV_ALLOWED_PROGRAMS, ENV_API_KEY, ENV_BASE_URL, ENV_MAX_STEPS,
    ENV_MODEL, ENV_PROVIDER, ENV_SANDBOX, allow_shell, is_interpreter_program, parse_sandbox_mode,
};
use crate::dto::{HostSettingsPatch, HostSettingsView};

/// 读 `agent.json` 的安全投影。
pub(crate) fn read(data_dir: &Path) -> Result<HostSettingsView, HbotError> {
    let path = config_path(data_dir);
    let raw = read_raw(&path)?;
    let mut warnings = Vec::new();

    let provider = match raw.provider.as_deref() {
        Some(value) => match LlmProvider::from_name(value) {
            Ok(provider) => provider.as_str().to_owned(),
            Err(_) => {
                warnings.push(format!(
                    "provider 只能是 {}，当前文件里是 `{value}`",
                    LlmProvider::allowed_names()
                ));
                value.to_owned()
            }
        },
        None => LlmProvider::default().as_str().to_owned(),
    };

    let sandbox = match raw.sandbox.as_deref() {
        Some(value) => match parse_sandbox_mode(value) {
            Ok(mode) => mode.as_str().to_owned(),
            Err(_) => {
                warnings.push(format!(
                    "sandbox 只能是 read_only / workspace_write / danger，当前文件里是 `{value}`"
                ));
                value.to_owned()
            }
        },
        None => SandboxMode::default().as_str().to_owned(),
    };

    let max_steps = match raw.max_steps {
        Some(0) => {
            warnings.push("maxSteps 必须大于 0；当前文件里是 0".to_owned());
            0
        }
        Some(value) => value,
        None => hbot_agent::DEFAULT_MAX_STEPS,
    };

    if let Some(base_url) = raw.base_url.as_deref() {
        let trimmed = base_url.trim();
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            warnings.push(format!(
                "baseUrl 必须是 http(s) 地址，当前文件里是 `{base_url}`"
            ));
        }
    }

    let env_overrides = env_overrides();
    Ok(HostSettingsView {
        agent_config_path: path.to_string_lossy().into_owned(),
        base_url: raw.base_url,
        model: raw.model,
        provider,
        max_steps,
        sandbox,
        allowed_programs: raw.allowed_programs.unwrap_or_default(),
        api_key_present: raw
            .api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
            || env_present(ENV_API_KEY),
        env_overrides,
        warnings,
    })
}

/// 写 `agent.json` 的允许字段，返回写后的安全投影。
///
/// 先读原文件再改字段：`apiKey`、未知备注键以及别的字段保持原样；不会把整份文件
/// 重写成“设置页认识的那几项”。写盘是 tmp + rename，失败不留半份文件。
pub(crate) fn write(
    data_dir: &Path,
    patch: &HostSettingsPatch,
) -> Result<HostSettingsView, HbotError> {
    let path = config_path(data_dir);
    let mut value = read_value(&path)?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| HbotError::invalid(format!("`{}` 顶层必须是 JSON 对象", path.display())))?;

    if let Some(base_url) = &patch.base_url {
        let trimmed = base_url.trim().trim_end_matches('/');
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return Err(HbotError::invalid(format!(
                "baseUrl 必须是 http(s) 地址，当前是 `{base_url}`"
            )));
        }
        object.insert("baseUrl".to_owned(), serde_json::json!(trimmed));
    }

    if let Some(model) = &patch.model {
        let trimmed = model.trim();
        if trimmed.is_empty() {
            return Err(HbotError::invalid("model 不能为空"));
        }
        object.insert("model".to_owned(), serde_json::json!(trimmed));
    }

    if let Some(provider) = &patch.provider {
        let parsed = LlmProvider::from_name(provider).map_err(|raw| {
            HbotError::invalid(format!(
                "provider 只能是 {}，当前是 `{raw}`",
                LlmProvider::allowed_names()
            ))
        })?;
        object.insert("provider".to_owned(), serde_json::json!(parsed.as_str()));
    }

    if let Some(max_steps) = patch.max_steps {
        if max_steps == 0 {
            return Err(HbotError::invalid("maxSteps 必须大于 0"));
        }
        object.insert("maxSteps".to_owned(), serde_json::json!(max_steps));
    }

    if let Some(sandbox) = &patch.sandbox {
        let mode = parse_sandbox_mode(sandbox)?;
        object.insert("sandbox".to_owned(), serde_json::json!(mode.as_str()));
    }

    if let Some(programs) = &patch.allowed_programs {
        let normalized = normalize_programs(programs);
        let rejected: Vec<String> = normalized
            .iter()
            .filter(|name| is_interpreter_program(name))
            .cloned()
            .collect();
        if !rejected.is_empty() && !allow_shell(&|name| std::env::var(name).ok()) {
            return Err(HbotError::invalid(format!(
                "白名单不能包含解释器/外壳程序：{}；确实需要时显式设置 {ENV_ALLOW_SHELL}=1（会记 warn）",
                rejected.join(", ")
            )));
        }
        object.insert("allowedPrograms".to_owned(), serde_json::json!(normalized));
    }

    // 只写不回显：空串是“清除文件里的 apiKey”，`None` 是“不动”。值不进日志、
    // 不进错误；`read()` 只回 `apiKeyPresent`。
    if let Some(api_key) = &patch.api_key {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            object.remove("apiKey");
        } else {
            object.insert("apiKey".to_owned(), serde_json::json!(trimmed));
        }
    }

    let mut text = serde_json::to_string_pretty(&value)
        .map_err(|error| HbotError::internal(format!("agent.json 序列化失败：{error}")))?;
    text.push('\n');
    write_atomic(&path, &text)?;
    read(data_dir)
}

fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CONFIG_FILE)
}

fn env_present(name: &str) -> bool {
    std::env::var(name)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

fn env_overrides() -> Vec<String> {
    [
        ENV_BASE_URL,
        ENV_API_KEY,
        ENV_MODEL,
        ENV_MAX_STEPS,
        ENV_PROVIDER,
        ENV_SANDBOX,
        ENV_ALLOWED_PROGRAMS,
    ]
    .into_iter()
    .filter(|name| env_present(name))
    .map(str::to_owned)
    .collect()
}

fn normalize_programs(programs: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for item in programs {
        let name = item.trim();
        if name.is_empty() || normalized.iter().any(|existing| existing == name) {
            continue;
        }
        normalized.push(name.to_owned());
    }
    normalized
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawAgentFile {
    base_url: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
    max_steps: Option<u32>,
    sandbox: Option<String>,
    allowed_programs: Option<Vec<String>>,
    provider: Option<String>,
}

fn read_raw(path: &Path) -> Result<RawAgentFile, HbotError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(RawAgentFile::default()),
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "读取 `{}` 失败：{error}",
                path.display()
            )));
        }
    };
    if text.trim().is_empty() {
        return Ok(RawAgentFile::default());
    }
    serde_json::from_str(&text)
        .map_err(|error| HbotError::invalid(format!("`{}` 不是合法 JSON：{error}", path.display())))
}

fn read_value(path: &Path) -> Result<serde_json::Value, HbotError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(serde_json::json!({}));
        }
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "读取 `{}` 失败：{error}",
                path.display()
            )));
        }
    };
    if text.trim().is_empty() {
        return Ok(serde_json::json!({}));
    }
    serde_json::from_str(&text)
        .map_err(|error| HbotError::invalid(format!("`{}` 不是合法 JSON：{error}", path.display())))
}

fn write_atomic(path: &Path, text: &str) -> Result<(), HbotError> {
    let parent = path
        .parent()
        .ok_or_else(|| HbotError::internal(format!("`{}` 没有父目录", path.display())))?;
    fs::create_dir_all(parent).map_err(|error| {
        HbotError::internal(format!("创建 `{}` 失败：{error}", parent.display()))
    })?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, text.as_bytes())
        .map_err(|error| HbotError::internal(format!("写 `{}` 失败：{error}", temp.display())))?;
    match rename_with_retry(&temp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(HbotError::internal(format!(
                "替换 `{}` 失败：{error}",
                path.display()
            )))
        }
    }
}

/// Windows 上目标文件被 WebView / 杀软短暂占用时 rename 会 EPERM；重试 5 次。
fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = None;
    for _ in 0..5 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other("rename failed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::TempDir;

    #[test]
    fn read_defaults_without_file() {
        let dir = TempDir::new("settings-defaults");
        let view = read(dir.path()).expect("read defaults");
        assert!(view.base_url.is_none());
        assert!(view.model.is_none());
        assert_eq!(view.provider, LlmProvider::default().as_str());
        assert_eq!(view.sandbox, SandboxMode::default().as_str());
        assert_eq!(view.max_steps, hbot_agent::DEFAULT_MAX_STEPS);
        assert!(!view.api_key_present || env_present(ENV_API_KEY));
    }

    #[test]
    fn write_preserves_api_key_and_unknown_fields() {
        let dir = TempDir::new("settings-preserve");
        fs::write(
            config_path(dir.path()),
            r#"{"apiKey":"secret-value","provider":"anthropic","_note":"keep me"}"#,
        )
        .expect("seed agent.json");

        let patch = HostSettingsPatch {
            base_url: Some("https://api.example.com/".to_owned()),
            model: Some("gpt-test".to_owned()),
            max_steps: Some(9),
            ..HostSettingsPatch::default()
        };
        let view = write(dir.path(), &patch).expect("write settings");
        assert_eq!(view.base_url.as_deref(), Some("https://api.example.com"));
        assert_eq!(view.model.as_deref(), Some("gpt-test"));
        assert_eq!(view.max_steps, 9);
        assert!(view.api_key_present);

        let text = fs::read_to_string(config_path(dir.path())).expect("read back");
        assert!(text.contains("secret-value"));
        assert!(text.contains("_note"));
        assert!(text.contains("anthropic"));
        assert!(!text.contains("apiKey\": null"));
    }

    #[test]
    fn write_api_key_is_write_only_and_can_be_cleared() {
        let dir = TempDir::new("settings-api-key");
        let patch = HostSettingsPatch {
            api_key: Some("  sk-live-secret  ".to_owned()),
            ..HostSettingsPatch::default()
        };
        let view = write(dir.path(), &patch).expect("write key");
        assert!(view.api_key_present, "只回存在性");
        let text = fs::read_to_string(config_path(dir.path())).expect("read back");
        assert!(text.contains("sk-live-secret"), "trim 后写入文件");
        assert!(!text.contains("sk-live-secret  "), "写入前去掉尾部空白");

        let clear = HostSettingsPatch {
            api_key: Some(String::new()),
            ..HostSettingsPatch::default()
        };
        let view = write(dir.path(), &clear).expect("clear key");
        assert!(!view.api_key_present);
        assert!(
            !fs::read_to_string(config_path(dir.path()))
                .expect("read back")
                .contains("sk-live-secret"),
            "空串必须删除 apiKey，而不是写成 null/空串"
        );
    }

    #[test]
    fn write_rejects_bad_values_without_touching_file() {
        let dir = TempDir::new("settings-reject");
        let path = config_path(dir.path());
        fs::write(&path, "{\n  \"model\": \"old\"\n}\n").expect("seed");

        let bad = HostSettingsPatch {
            base_url: Some("ftp://example.com".to_owned()),
            ..HostSettingsPatch::default()
        };
        assert!(write(dir.path(), &bad).is_err());
        assert_eq!(
            fs::read_to_string(&path).expect("unchanged"),
            "{\n  \"model\": \"old\"\n}\n"
        );

        let bad_sandbox = HostSettingsPatch {
            sandbox: Some("open".to_owned()),
            ..HostSettingsPatch::default()
        };
        assert!(write(dir.path(), &bad_sandbox).is_err());

        let bad_program = HostSettingsPatch {
            allowed_programs: Some(vec!["cmd.exe".to_owned()]),
            ..HostSettingsPatch::default()
        };
        assert!(write(dir.path(), &bad_program).is_err());
    }

    #[test]
    fn read_reports_bad_values_as_warnings() {
        let dir = TempDir::new("settings-warn");
        fs::write(
            config_path(dir.path()),
            r#"{"sandbox":"open","provider":"nope","maxSteps":0,"baseUrl":"ftp://x"}"#,
        )
        .expect("seed");
        let view = read(dir.path()).expect("read");
        assert_eq!(view.warnings.len(), 4);
        assert_eq!(view.sandbox, "open");
        assert_eq!(view.provider, "nope");
        assert_eq!(view.max_steps, 0);
    }
}
