//! 项目内自定义 Bot 清单（`.hbot/custom-bots/<id>/bot.json`）。
//!
//! 这份清单是**用户项目的一部分**，不是宿主配置：产品内 Agent 可以写它，用户也可以手改。
//! 运行时只接受一种执行形态：用 `agent.json` 里已经显式授权的 `pluginNode` 启动清单指定的
//! 项目内 Node 脚本；不接受任意 shell 命令、不接受项目外的脚本、不继承宿主环境变量。
//!
//! 为什么复用 `pluginNode`：它本来就是"这台宿主允许运行项目内 Node 代码"的唯一显式开关
//! （`docs/16-runtime-plugins-process-and-deploy.md`）。自定义 Bot 是同一类代码，只是进程
//! 常驻而不是每次调用起一次；再发明一个开关只会让用户以为它更安全。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hbot_core::HbotError;

/// 清单文件名。
pub const MANIFEST_FILE: &str = "bot.json";

/// 清单 schema 版本；不匹配直接拒绝，不猜兼容。
pub const SCHEMA_VERSION: &str = "hbot.custom-bot/v1";

/// 项目内自定义 Bot 目录（相对项目根）。
pub const DIR: &str = ".hbot/custom-bots";

/// 一份已验证的自定义 Bot 清单。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomBotManifest {
    /// 清单 id，必须与目录名一致。
    pub id: String,
    /// 展示名；空时用 id。
    pub name: String,
    /// 启动命令；必须与 `agent.json` 的 `pluginNode` 完全相同。
    pub command: String,
    /// 命令参数；第一项必须是项目内相对脚本路径（`.mjs` / `.js` / `.cjs`）。
    pub args: Vec<String>,
    /// 追加给子进程的环境变量；不继承宿主其余变量。
    pub env: BTreeMap<String, String>,
    /// 等子进程发 `ready` 的上限（毫秒）。
    pub ready_timeout_ms: u64,
    /// 等单条出站 `outbound_result` 的上限（毫秒）。
    pub send_timeout_ms: u64,
}

/// 清单 + 已经规范化过的 Bot 目录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedCustomBot {
    /// 清单内容。
    pub manifest: CustomBotManifest,
    /// Bot 目录的 canonical 路径。
    pub dir: PathBuf,
}

/// `bot.json` 的 serde 形态。`deny_unknown_fields` 是刻意的：清单是运行时输入，
/// 拼错一个字段就该报错，而不是让 Bot 用默认值跑起来。
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ManifestFile {
    schema_version: String,
    id: String,
    #[serde(default)]
    name: String,
    command: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default = "default_ready_timeout_ms")]
    ready_timeout_ms: u64,
    #[serde(default = "default_send_timeout_ms")]
    send_timeout_ms: u64,
}

fn default_ready_timeout_ms() -> u64 {
    5_000
}

fn default_send_timeout_ms() -> u64 {
    5_000
}

/// 校验 id：小写字母开头，后面只允许小写字母、数字和 `-`，总长 2..=40。
///
/// id 同时是目录名与 `bots.json` 的 `customBot` 值，所以不能有路径分隔符、空格或大写。
pub fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    let len = id.chars().count();
    (2..=40).contains(&len)
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

/// 从项目根读取并验证一个自定义 Bot。
///
/// # Errors
///
/// 清单缺失/坏 JSON/字段非法/脚本不在 Bot 目录内/`node_program` 未配置 —— 都是 -32002，
/// 错误消息只给清单的相对位置，不泄漏项目根的绝对路径。
pub fn load(
    root: &Path,
    id: &str,
    node_program: Option<&str>,
) -> Result<LoadedCustomBot, HbotError> {
    if !valid_id(id) {
        return Err(HbotError::invalid(format!(
            "自定义 Bot id `{id}` 不合法：只能用小写字母、数字和 `-`，以字母开头，长度 2..=40"
        )));
    }
    let node = node_program
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            HbotError::invalid(
                "自定义 Bot 需要外部 Node：先在 `.hbot/agent.json`（或 HBOT_PLUGIN_NODE）配置 \
             `pluginNode`，它是“允许运行项目内 Node 代码”的显式开关",
            )
        })?;

    let bots_dir = root.join(DIR);
    let dir = bots_dir.join(id);
    let dir = std::fs::canonicalize(&dir).map_err(|error| {
        HbotError::invalid(format!(
            "自定义 Bot `{id}` 不存在：读不到 `{DIR}/{id}/`（{error}）"
        ))
    })?;
    let base = std::fs::canonicalize(&bots_dir).map_err(|error| {
        HbotError::invalid(format!("读不到自定义 Bot 目录 `{DIR}/`（{error}）"))
    })?;
    if !dir.starts_with(&base) {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的目录不在 `{DIR}/` 内；符号链接指向项目外一律拒绝"
        )));
    }

    let path = dir.join(MANIFEST_FILE);
    let metadata = std::fs::metadata(&path).map_err(|error| {
        HbotError::invalid(format!(
            "自定义 Bot `{id}` 缺少清单 `{DIR}/{id}/{MANIFEST_FILE}`（{error}）"
        ))
    })?;
    if metadata.len() > 64 * 1024 {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的清单超过 64 KiB；清单只放启动参数，不放脚本正文"
        )));
    }
    let raw = std::fs::read_to_string(&path).map_err(|error| {
        HbotError::invalid(format!("读取自定义 Bot `{id}` 的清单失败（{error}）"))
    })?;
    let file: ManifestFile = serde_json::from_str(&raw).map_err(|error| {
        HbotError::invalid(format!(
            "自定义 Bot `{id}` 的清单不是合法 JSON 或字段不认识：{error}"
        ))
    })?;

    if file.schema_version != SCHEMA_VERSION {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的 schemaVersion 是 `{}`，只接受 `{SCHEMA_VERSION}`",
            file.schema_version
        )));
    }
    if file.id != id {
        return Err(HbotError::invalid(format!(
            "自定义 Bot 目录名 `{id}` 与清单 id `{}` 不一致；两者必须相同",
            file.id
        )));
    }
    let name = file.name.trim();
    if name.chars().count() > 80 {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的 name 超过 80 个字符"
        )));
    }
    let command = file.command.trim();
    if command != node {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的 command 必须是 `pluginNode` 指定的程序 `{node}`，收到 `{command}`；\
             不允许借清单启动任意宿主程序"
        )));
    }
    if file.args.is_empty() {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 必须给 args，第一项是 Bot 目录内的 Node 脚本（.mjs/.js/.cjs）"
        )));
    }
    if file.args.len() > 32 {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的 args 最多 32 项，收到 {}",
            file.args.len()
        )));
    }
    for arg in &file.args {
        if arg.is_empty() || arg.contains('\0') || arg.chars().count() > 512 {
            return Err(HbotError::invalid(format!(
                "自定义 Bot `{id}` 的 args 每项必须非空、无 NUL、不超过 512 字符"
            )));
        }
        if arg.starts_with('-') {
            return Err(HbotError::invalid(format!(
                "自定义 Bot `{id}` 的 args 不允许 Node 选项（收到 `{arg}`）；第一项必须是脚本路径"
            )));
        }
    }
    let script = &file.args[0];
    if !(script.ends_with(".mjs") || script.ends_with(".js") || script.ends_with(".cjs")) {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的脚本必须是 .mjs / .js / .cjs，收到 `{script}`"
        )));
    }
    if Path::new(script).is_absolute() {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的脚本必须是 Bot 目录内的相对路径，不能是绝对路径 `{script}`"
        )));
    }
    let script_path = dir.join(script);
    let script_path = std::fs::canonicalize(&script_path).map_err(|error| {
        HbotError::invalid(format!(
            "自定义 Bot `{id}` 的脚本 `{script}` 不存在（{error}）"
        ))
    })?;
    if !script_path.starts_with(&dir) {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的脚本 `{script}` 经符号链接指向 Bot 目录外；拒绝启动"
        )));
    }
    if !script_path.is_file() {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的脚本 `{script}` 不是文件"
        )));
    }
    if file.env.len() > 32 {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的 env 最多 32 项，收到 {}",
            file.env.len()
        )));
    }
    for (key, value) in &file.env {
        if !valid_env_key(key) {
            return Err(HbotError::invalid(format!(
                "自定义 Bot `{id}` 的 env 键 `{key}` 不合法：只允许字母、数字、下划线，且不能以数字开头"
            )));
        }
        if value.contains('\0') || value.chars().count() > 1024 {
            return Err(HbotError::invalid(format!(
                "自定义 Bot `{id}` 的 env `{key}` 超过 1024 字符或包含 NUL"
            )));
        }
    }
    if !(1_000..=30_000).contains(&file.ready_timeout_ms) {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的 readyTimeoutMs 必须在 1000..=30000，收到 {}",
            file.ready_timeout_ms
        )));
    }
    if !(1_000..=30_000).contains(&file.send_timeout_ms) {
        return Err(HbotError::invalid(format!(
            "自定义 Bot `{id}` 的 sendTimeoutMs 必须在 1000..=30000，收到 {}",
            file.send_timeout_ms
        )));
    }

    Ok(LoadedCustomBot {
        manifest: CustomBotManifest {
            id: id.to_owned(),
            name: if name.is_empty() {
                id.to_owned()
            } else {
                name.to_owned()
            },
            command: command.to_owned(),
            args: file.args,
            env: file.env,
            ready_timeout_ms: file.ready_timeout_ms,
            send_timeout_ms: file.send_timeout_ms,
        },
        dir,
    })
}

fn valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    key.chars().count() <= 64 && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_bot(root: &Path, id: &str, manifest: &str, script: &str) -> PathBuf {
        let dir = root.join(DIR).join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MANIFEST_FILE), manifest).unwrap();
        std::fs::write(dir.join("bot.mjs"), script).unwrap();
        dir
    }

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "hbot-custom-manifest-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    const GOOD: &str = r#"{
      "schemaVersion": "hbot.custom-bot/v1",
      "id": "demo",
      "name": "Demo",
      "command": "node",
      "args": ["bot.mjs"]
    }"#;

    #[test]
    fn loads_valid_manifest_and_never_uses_absolute_paths_in_messages() {
        let root = temp_root("good");
        write_bot(&root, "demo", GOOD, "console.log('ok')");
        let loaded = load(&root, "demo", Some("node")).unwrap();
        assert_eq!(loaded.manifest.id, "demo");
        assert_eq!(loaded.manifest.name, "Demo");
        assert_eq!(loaded.manifest.ready_timeout_ms, 5_000);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_non_node_commands_and_node_eval_flags() {
        let root = temp_root("command");
        write_bot(
            &root,
            "demo",
            &GOOD.replace("\"node\"", "\"cmd.exe\""),
            "console.log('ok')",
        );
        let error = load(&root, "demo", Some("node")).unwrap_err();
        assert_eq!(error.code(), -32002);
        assert!(error.to_string().contains("pluginNode"));

        write_bot(
            &root,
            "demo",
            &GOOD.replace("[\"bot.mjs\"]", "[\"-e\", \"process.exit(0)\"]"),
            "console.log('ok')",
        );
        let error = load(&root, "demo", Some("node")).unwrap_err();
        assert!(error.to_string().contains("不允许 Node 选项"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_script_escaping_the_bot_directory() {
        let root = temp_root("escape");
        write_bot(
            &root,
            "demo",
            &GOOD.replace("[\"bot.mjs\"]", "[\"../outside.mjs\"]"),
            "console.log('ok')",
        );
        std::fs::write(root.join("outside.mjs"), "console.log('outside')").unwrap();
        let error = load(&root, "demo", Some("node")).unwrap_err();
        assert!(error.to_string().contains("不存在") || error.to_string().contains("目录外"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_unknown_fields_and_bad_schema() {
        let root = temp_root("schema");
        write_bot(
            &root,
            "demo",
            &GOOD.replace(
                "\"args\": [\"bot.mjs\"]",
                "\"args\": [\"bot.mjs\"], \"surprise\": true",
            ),
            "console.log('ok')",
        );
        let error = load(&root, "demo", Some("node")).unwrap_err();
        assert!(error.to_string().contains("字段不认识"));

        write_bot(
            &root,
            "demo",
            &GOOD.replace(SCHEMA_VERSION, "hbot.custom-bot/v2"),
            "console.log('ok')",
        );
        let error = load(&root, "demo", Some("node")).unwrap_err();
        assert!(error.to_string().contains("schemaVersion"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn id_rules_match_the_directory_contract() {
        assert!(valid_id("demo"));
        assert!(valid_id("mc-2"));
        assert!(!valid_id("Demo"));
        assert!(!valid_id("a"));
        assert!(!valid_id("../x"));
        assert!(!valid_id("mc_bot"));
    }
}
