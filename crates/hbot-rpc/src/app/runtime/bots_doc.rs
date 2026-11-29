//! `bots.json` 的**写入**面：新建 / 更新 / 删除条目，以及每 Bot 的 `profile` 块。
//!
//! 读取面仍在 [`super::config`]：`read_bot_config` 是“启动这一个 Bot”的严格读取，
//! `declared_bots` 是展示用的宽松读取。本模块只负责“把用户编辑落到文件里”，
//! 所以它**操作 `serde_json::Value`**而不是重写整个 typed 结构 —— 这样未知字段
//! （用户手写的注释性字段之类）不会在保存时被静默丢掉。
//!
//! 纪律：
//! - 先校验再返回新文档；调用方用 workspace 的原子写 + `baseHash` 落盘；
//! - 密钥字段只从 [`BotConnectionInput`] 进，读模型永远不回显；
//! - 平台未知、OneBot 缺 `url`、QQ 缺 `appId`/`clientSecret` 都是 -32002，
//!   不静默降档成 OneBot。

use std::path::Path;

use hbot_bot::sanitize_endpoint;
use hbot_core::{BotId, HbotError};
use serde_json::{Map, Value, json};

use crate::app::runtime::config::bots_file;
use crate::app::runtime::{
    custom, dingtalk, discord, feishu, local, onebot, qq, telegram, webhook_adapter, wecom,
};
use crate::dto::{
    BotConnectionInput, BotConnectionView, BotKnowledgeRef, BotPersona, BotProfileConfig,
};

/// 一个空的 `bots.json` 文档（文件不存在时的起点）。
pub fn empty_doc() -> Value {
    json!({ "bots": [] })
}

/// 读 `bots.json` 为 JSON 文档；文件不存在时返回空文档，坏 JSON 报 -32002。
pub fn read_doc(root: &Path) -> Result<Value, HbotError> {
    let path = bots_file(root);
    match std::fs::read_to_string(&path) {
        Ok(raw) => parse_doc(&raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(empty_doc()),
        Err(error) => Err(HbotError::invalid(format!(
            "读不到 bots.json（{error}）；请检查项目根的 bots.json"
        ))),
    }
}

fn parse_doc(raw: &str) -> Result<Value, HbotError> {
    let doc: Value = serde_json::from_str(raw)
        .map_err(|error| HbotError::invalid(format!("bots.json 不是合法 JSON：{error}")))?;
    if !doc.is_object() {
        return Err(HbotError::invalid("bots.json 最外层必须是对象"));
    }
    if let Some(bots) = doc.get("bots")
        && !bots.is_array()
    {
        return Err(HbotError::invalid("bots.json 的 `bots` 必须是数组"));
    }
    Ok(doc)
}

/// 把文档序列化成落盘文本（末尾带换行；调用方负责原子写）。
pub fn serialize_doc(doc: &Value) -> Result<String, HbotError> {
    serde_json::to_string_pretty(doc)
        .map(|text| text + "\n")
        .map_err(|error| HbotError::internal(format!("序列化 bots.json 失败：{error}")))
}

/// 某个 Bot 条目是否存在（不管有没有 `profile`）。
pub fn contains(doc: &Value, bot_id: BotId) -> bool {
    find_entry(doc, bot_id).is_some()
}

/// 某条 `platform = custom` 的 Bot 绑定的自定义清单 id。
pub fn custom_bot_of(doc: &Value, bot_id: BotId) -> Option<&str> {
    let entry = find_entry(doc, bot_id)?;
    if entry.get("platform").and_then(Value::as_str)? != "custom" {
        return None;
    }
    entry
        .get("customBot")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// 按自定义清单 id 找 `platform = custom` 的 Bot 条目。
///
/// `bots.json` 是手写文件，同一份清单被两个 Bot 引用是可能的；这里只返回第一条，
/// 写入面（`custom_bot_create`）会先拒绝重复登记，手动重复不在这里猜意图。
pub fn bot_for_custom_bot(doc: &Value, custom_bot: &str) -> Option<BotId> {
    doc.get("bots")?.as_array()?.iter().find_map(|entry| {
        if entry.get("platform").and_then(Value::as_str)? != "custom" {
            return None;
        }
        if entry.get("customBot").and_then(Value::as_str)?.trim() != custom_bot {
            return None;
        }
        entry_id(entry)
    })
}

/// 读某个 Bot 的 `profile`；条目不存在或没有 `profile` 都返回 `None`。
pub fn profile_of(doc: &Value, bot_id: BotId) -> Result<Option<BotProfileConfig>, HbotError> {
    let Some(entry) = find_entry(doc, bot_id) else {
        return Ok(None);
    };
    let Some(profile) = entry.get("profile") else {
        return Ok(None);
    };
    if profile.is_null() {
        return Ok(None);
    }
    serde_json::from_value(profile.clone())
        .map(Some)
        .map_err(|error| {
            HbotError::invalid(format!(
                "bots.json 里 bot {bot_id} 的 profile 无法解析：{error}"
            ))
        })
}

/// `bots.json` 的进程模式：`project`（默认，一个项目 runtime 进程可含多个 Bot）或
/// `bot`（项目只允许一个 Bot，该进程即这个 Bot 独占）。
pub const PROCESS_MODE_PROJECT: &str = "project";
/// 每 Bot 独占进程模式；要求项目里恰好一个 Bot。
pub const PROCESS_MODE_BOT: &str = "bot";

/// 读文档里的 `processMode`；缺省是 `project`，未知值报 -32002（不静默降档）。
pub fn process_mode(doc: &Value) -> Result<&'static str, HbotError> {
    match doc.get("processMode").and_then(Value::as_str) {
        None => Ok(PROCESS_MODE_PROJECT),
        Some(PROCESS_MODE_PROJECT) => Ok(PROCESS_MODE_PROJECT),
        Some(PROCESS_MODE_BOT) => Ok(PROCESS_MODE_BOT),
        Some(other) => Err(HbotError::invalid(format!(
            "bots.json 的 processMode 只能是 project / bot，收到 `{other}`"
        ))),
    }
}

/// 写 `processMode`，保留文档里的其它字段；`bot` 模式要求项目恰好一个 Bot。
pub fn set_process_mode(doc: &mut Value, mode: &str) -> Result<(), HbotError> {
    let mode = match mode.trim() {
        PROCESS_MODE_PROJECT => PROCESS_MODE_PROJECT,
        PROCESS_MODE_BOT => PROCESS_MODE_BOT,
        other => {
            return Err(HbotError::invalid(format!(
                "processMode 只能是 project / bot，收到 `{other}`"
            )));
        }
    };
    let count = bot_count(doc);
    if mode == PROCESS_MODE_BOT && count != 1 {
        return Err(HbotError::invalid(format!(
            "processMode=bot 要求项目里恰好一个 Bot，当前 {count} 个；先删到只剩一个再切"
        )));
    }
    let object = doc
        .as_object_mut()
        .ok_or_else(|| HbotError::invalid("bots.json 最外层必须是对象"))?;
    object.insert("processMode".to_owned(), json!(mode));
    Ok(())
}

/// 文档里的 Bot 条数。
pub fn bot_count(doc: &Value) -> usize {
    doc.get("bots")
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

/// `name` 是否已被另一条占用；`except` 用于改名时排除自己。
///
/// 名字是 UI 上唯一的辨认手段（`bot_id` 36 位没人读），重名会让
/// 「删哪一个 / 启哪一个」变成猜谜，所以在写入面直接拒绝。
fn name_taken(doc: &Value, name: &str, except: Option<BotId>) -> bool {
    doc.get("bots")
        .and_then(Value::as_array)
        .is_some_and(|bots| {
            bots.iter().any(|entry| {
                entry.get("name").and_then(Value::as_str) == Some(name) && entry_id(entry) != except
            })
        })
}

/// 新建一条 Bot；id 已存在返回 -32003。
pub fn create(
    doc: &mut Value,
    bot_id: BotId,
    name: &str,
    platform: Option<&str>,
    profile: Option<&BotProfileConfig>,
    connection: Option<&BotConnectionInput>,
) -> Result<(), HbotError> {
    let name = validate_name(name)?;
    let platform = normalized_platform(platform)?;
    if let Some(profile) = profile {
        validate_profile(profile)?;
    }
    if find_entry(doc, bot_id).is_some() {
        return Err(HbotError::conflict(format!(
            "bots.json 里已经有 id = {bot_id} 的条目"
        )));
    }
    if name_taken(doc, &name, None) {
        return Err(HbotError::conflict(format!(
            "bots.json 里已经有名为 `{name}` 的 Bot：改一个能区分的名字，或先给旧 bot 改名"
        )));
    }
    if process_mode(doc)? == PROCESS_MODE_BOT {
        return Err(HbotError::invalid(
            "当前是 processMode=bot：项目只允许一个 Bot，先切回 project 再添加",
        ));
    }
    let connection = connection_map(
        &platform,
        connection.unwrap_or(&BotConnectionInput::default()),
        None,
    )?;

    let mut entry = Map::new();
    entry.insert("id".to_owned(), json!(bot_id.to_string()));
    entry.insert("name".to_owned(), json!(name));
    entry.insert("platform".to_owned(), json!(platform));
    for (key, value) in connection {
        entry.insert(key, value);
    }
    if let Some(profile) = profile {
        entry.insert(
            "profile".to_owned(),
            serde_json::to_value(profile)
                .map_err(|error| HbotError::internal(format!("序列化 profile 失败：{error}")))?,
        );
    }
    bots_mut(doc)?.push(Value::Object(entry));
    Ok(())
}

/// 更新一条 Bot；`None` 字段表示不改。条目不存在返回 -32001。
pub fn update(
    doc: &mut Value,
    bot_id: BotId,
    name: Option<&str>,
    platform: Option<&str>,
    profile: Option<&BotProfileConfig>,
    connection: Option<&BotConnectionInput>,
) -> Result<(), HbotError> {
    let name = name.map(validate_name).transpose()?;
    if let Some(profile) = profile {
        validate_profile(profile)?;
    }
    if find_entry(doc, bot_id).is_none() {
        return Err(HbotError::not_found("bot", bot_id.to_string()));
    }
    if let Some(new_name) = name.as_deref()
        && name_taken(doc, new_name, Some(bot_id))
    {
        return Err(HbotError::conflict(format!(
            "bots.json 里已经有名为 `{new_name}` 的 Bot：改一个能区分的名字"
        )));
    }
    let Some(entry) = find_entry_mut(doc, bot_id) else {
        return Err(HbotError::not_found("bot", bot_id.to_string()));
    };
    if let Some(name) = name {
        entry.insert("name".to_owned(), json!(name));
    }
    let effective_platform = match platform {
        Some(value) => normalized_platform(Some(value))?,
        None => entry
            .get("platform")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| onebot::PLATFORM.to_owned()),
    };
    if platform.is_some() {
        entry.insert("platform".to_owned(), json!(effective_platform));
    }
    if let Some(profile) = profile {
        if *profile == BotProfileConfig::default() {
            entry.remove("profile");
        } else {
            entry.insert(
                "profile".to_owned(),
                serde_json::to_value(profile).map_err(|error| {
                    HbotError::internal(format!("序列化 profile 失败：{error}"))
                })?,
            );
        }
    }
    if let Some(connection) = connection {
        let existing = existing_connection(&Value::Object(entry.clone()));
        let merged = connection_map(&effective_platform, connection, Some(&existing))?;
        for (key, value) in merged {
            entry.insert(key, value);
        }
    } else {
        // 即使没改连接，也要按最终平台复核一次：单独改 platform 不能留下
        // “qq_official 却没有 appId”这种半条配置。
        validate_existing_connection(&effective_platform, entry)?;
    }
    Ok(())
}

/// 删除一条 Bot；不存在也成功（幂等）。返回是否真的删掉了一行。
pub fn delete(doc: &mut Value, bot_id: BotId) -> Result<bool, HbotError> {
    let bots = bots_mut(doc)?;
    let before = bots.len();
    bots.retain(|entry| entry_id(entry) != Some(bot_id));
    Ok(bots.len() != before)
}

/// 写盘前把每 Bot 覆盖项里的字符串去掉首尾空白；空串归一为 `None`。
///
/// `baseUrl` 不做归一化之外的改写，实际合法性仍由 [`validate_profile`] 判断；这样
/// `bots.json` 里不会留下 `" baseUrl": " https://... "` 这种看不出问题的脏值。
pub fn normalize_profile(mut profile: BotProfileConfig) -> BotProfileConfig {
    let normalized = |value: Option<String>| {
        value
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    profile.model.provider = normalized(profile.model.provider);
    profile.model.model = normalized(profile.model.model);
    profile.model.base_url = normalized(profile.model.base_url);
    profile
}

/// 每 Bot profile 的校验；错误文本直接面向用户。
pub fn validate_profile(profile: &BotProfileConfig) -> Result<(), HbotError> {
    if let Some(persona) = &profile.persona {
        let manifest = persona_to_manifest(persona);
        if let Err(message) = hbot_code::validate_persona(&manifest) {
            return Err(HbotError::invalid(message));
        }
    }
    let prompt = profile.system_prompt.trim();
    if prompt.chars().count() > 8000 {
        return Err(HbotError::invalid(format!(
            "profile.systemPrompt 最多 8000 个字符，收到 {}",
            prompt.chars().count()
        )));
    }
    if let Some(value) = profile.model.provider.as_deref() {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            check_len("profile.model.provider", trimmed, 120)?;
            hbot_agent::provider::LlmProvider::from_name(trimmed).map_err(|raw| {
                HbotError::invalid(format!(
                    "profile.model.provider 只能是 {}，当前是 `{raw}`",
                    hbot_agent::provider::LlmProvider::allowed_names()
                ))
            })?;
        }
    }
    if let Some(value) = profile.model.model.as_deref() {
        check_len("profile.model.model", value.trim(), 120)?;
    }
    if let Some(temperature) = profile.model.temperature
        && (!temperature.is_finite() || !(0.0..=2.0).contains(&temperature))
    {
        return Err(HbotError::invalid(format!(
            "profile.model.temperature 必须在 0..=2 之间，收到 {temperature}"
        )));
    }
    if let Some(value) = profile.model.base_url.as_deref() {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            check_len("profile.model.baseUrl", trimmed, 512)?;
            crate::app::agent::normalize_base_url(trimmed)
                .map_err(|error| HbotError::invalid(format!("{error}（写回时请修正或清空）")))?;
        }
    }
    if profile.knowledge.len() > 24 {
        return Err(HbotError::invalid("profile.knowledge 最多 24 项"));
    }
    let mut ids = std::collections::BTreeSet::new();
    for (index, item) in profile.knowledge.iter().enumerate() {
        let label = format!("profile.knowledge[{index}]");
        check_knowledge(item, &label)?;
        if !ids.insert(item.id.trim().to_owned()) {
            return Err(HbotError::invalid(format!(
                "{label}.id 与前面重复：{}",
                item.id.trim()
            )));
        }
    }
    check_names("profile.tools", &profile.tools, 64)?;
    check_names("profile.permissions.allow", &profile.permissions.allow, 64)?;
    check_names("profile.permissions.deny", &profile.permissions.deny, 64)?;
    Ok(())
}

fn check_knowledge(item: &BotKnowledgeRef, label: &str) -> Result<(), HbotError> {
    check_len(&format!("{label}.id"), item.id.trim(), 64)?;
    if item.id.trim().is_empty() {
        return Err(HbotError::invalid(format!("{label}.id 不能为空")));
    }
    let path = item.path.trim();
    if path.is_empty() {
        return Err(HbotError::invalid(format!("{label}.path 不能为空")));
    }
    check_len(&format!("{label}.path"), path, 240)?;
    if path.starts_with('/') || path.starts_with('\\') || path.contains("..") {
        return Err(HbotError::invalid(format!(
            "{label}.path 必须是项目内相对路径（不允许绝对路径或 `..`）：{path}"
        )));
    }
    check_len(
        &format!("{label}.description"),
        item.description.trim(),
        400,
    )?;
    Ok(())
}

fn check_names(label: &str, values: &[String], max: usize) -> Result<(), HbotError> {
    if values.len() > max {
        return Err(HbotError::invalid(format!(
            "{label} 最多 {max} 项，收到 {}",
            values.len()
        )));
    }
    for value in values {
        let value = value.trim();
        if value.is_empty() {
            return Err(HbotError::invalid(format!("{label} 不允许空项")));
        }
        check_len(label, value, 64)?;
    }
    Ok(())
}

fn check_len(label: &str, value: &str, max: usize) -> Result<(), HbotError> {
    if value.chars().count() > max {
        return Err(HbotError::invalid(format!(
            "{label} 最多 {max} 个字符，收到 {}",
            value.chars().count()
        )));
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<String, HbotError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(HbotError::invalid("Bot 名称不能为空"));
    }
    check_len("name", name, 64)?;
    Ok(name.to_owned())
}

/// 平台标识：不写等价于 `onebot11`，未知值直接拒绝。
pub fn normalized_platform(platform: Option<&str>) -> Result<String, HbotError> {
    let platform = platform.map(str::trim).filter(|value| !value.is_empty());
    let platform = platform.unwrap_or(onebot::PLATFORM);
    if crate::app::runtime::PLATFORMS.contains(&platform) {
        return Ok(platform.to_owned());
    }
    Err(HbotError::invalid(format!(
        "未知平台 `{platform}`；允许的取值是 {}（不写等价于 `{}`）",
        crate::app::runtime::platform_list(),
        onebot::PLATFORM
    )))
}

fn connection_map(
    platform: &str,
    input: &BotConnectionInput,
    existing: Option<&Map<String, Value>>,
) -> Result<Map<String, Value>, HbotError> {
    let mut connection = existing.cloned().unwrap_or_default();
    apply_connection(&mut connection, input);
    validate_connection(platform, &connection)?;
    Ok(connection)
}

/// 从条目里取出现有连接字段；兼容 `connection: {}` 与旧式顶层字段两种写法。
fn existing_connection(entry: &Value) -> Map<String, Value> {
    let mut connection = entry
        .get("connection")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(object) = entry.as_object() {
        for key in [
            "url",
            "token",
            "appId",
            "clientSecret",
            "selfId",
            "account",
            "port",
            "groups",
            "agentId",
            "encryptKey",
            "apiBase",
            "customBot",
        ] {
            if connection.get(key).is_none()
                && let Some(value) = object.get(key)
            {
                connection.insert(key.to_owned(), value.clone());
            }
        }
    }
    connection
}

fn apply_connection(map: &mut Map<String, Value>, input: &BotConnectionInput) {
    // `None` = 不改；`Some("")` = 显式清空。两者不能混成“删掉”。
    for (key, value) in [
        ("url", input.url.as_deref()),
        ("token", input.token.as_deref()),
        ("appId", input.app_id.as_deref()),
        ("clientSecret", input.client_secret.as_deref()),
        ("agentId", input.agent_id.as_deref()),
        ("encryptKey", input.encrypt_key.as_deref()),
        ("apiBase", input.api_base.as_deref()),
        ("customBot", input.custom_bot.as_deref()),
    ] {
        let Some(value) = value else { continue };
        let value = value.trim();
        if value.is_empty() {
            map.remove(key);
        } else {
            map.insert(key.to_owned(), json!(value));
        }
    }
    if let Some(self_id) = input.self_id {
        map.insert("selfId".to_owned(), json!(self_id));
    }
    if let Some(account) = input.account.as_deref() {
        let trimmed = account.trim();
        if trimmed.is_empty() {
            map.remove("account");
        } else {
            map.insert("account".to_owned(), json!(trimmed));
        }
    }
    if let Some(port) = input.port {
        map.insert("port".to_owned(), json!(port));
    }
    if let Some(groups) = input.groups.as_ref() {
        let mut unique = Vec::new();
        for group in groups {
            let trimmed = group.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !unique.iter().any(|seen: &String| seen == trimmed) {
                unique.push(trimmed.to_owned());
            }
        }
        if unique.is_empty() {
            map.remove("groups");
        } else {
            map.insert("groups".to_owned(), json!(unique));
        }
    }
}

/// 校验并返回脱敏连接投影（账号 / 端口 / 分组 / AppID / selfId）。
pub fn connection_view(entry: &Value) -> Result<BotConnectionView, HbotError> {
    let connection = existing_connection(entry);
    if let Some(port) = connection.get("port") {
        let valid = port
            .as_u64()
            .is_some_and(|value| (1..=u64::from(u16::MAX)).contains(&value));
        if !valid {
            return Err(HbotError::invalid(format!(
                "connection.port 必须是 1..=65535 的整数，收到 `{port}`"
            )));
        }
    }
    let groups = match connection.get("groups") {
        None => Vec::new(),
        Some(Value::Array(items)) => {
            let mut groups = Vec::new();
            for item in items {
                let Some(group) = item.as_str() else {
                    return Err(HbotError::invalid(
                        "connection.groups 的每一项都必须是字符串",
                    ));
                };
                let trimmed = group.trim();
                if trimmed.is_empty() {
                    continue;
                }
                check_len("connection.groups[]", trimmed, 64)?;
                groups.push(trimmed.to_owned());
            }
            if groups.len() > 200 {
                return Err(HbotError::invalid(format!(
                    "connection.groups 最多 200 项，收到 {}",
                    groups.len()
                )));
            }
            groups
        }
        Some(other) => {
            return Err(HbotError::invalid(format!(
                "connection.groups 必须是字符串数组，收到 `{other}`"
            )));
        }
    };
    Ok(BotConnectionView {
        account: connection
            .get("account")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        port: connection
            .get("port")
            .and_then(Value::as_u64)
            .and_then(|value| u16::try_from(value).ok()),
        groups,
        app_id: connection
            .get("appId")
            .and_then(Value::as_str)
            .map(str::to_owned),
        self_id: connection.get("selfId").and_then(Value::as_i64),
        url: connection
            .get("url")
            .and_then(Value::as_str)
            .filter(|url| !url.trim().is_empty())
            .map(|url| sanitize_endpoint(url.trim())),
        agent_id: connection
            .get("agentId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        api_base: connection
            .get("apiBase")
            .and_then(Value::as_str)
            .map(|value| sanitize_endpoint(value.trim())),
        custom_bot: connection
            .get("customBot")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
    })
}

/// 读某个 Bot 的脱敏连接投影；条目不存在返回 `None`。
pub fn connection_of(doc: &Value, bot_id: BotId) -> Result<Option<BotConnectionView>, HbotError> {
    let Some(entry) = find_entry(doc, bot_id) else {
        return Ok(None);
    };
    connection_view(entry).map(Some)
}

/// `bots.json` 顶层 `autostart` 清单（Bot id 字符串）。
const AUTOSTART_KEY: &str = "autostart";

fn autostart_ids(doc: &Value) -> Result<Vec<BotId>, HbotError> {
    match doc.get(AUTOSTART_KEY) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut ids = Vec::new();
            for item in items {
                let Some(raw) = item.as_str() else {
                    return Err(HbotError::invalid(
                        "bots.json 的 autostart 必须是 id 字符串数组",
                    ));
                };
                let id = raw
                    .trim()
                    .parse::<uuid::Uuid>()
                    .map(BotId::from_uuid)
                    .map_err(|_| {
                        HbotError::invalid(format!("autostart 里有非法 Bot id：`{raw}`"))
                    })?;
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            Ok(ids)
        }
        Some(_) => Err(HbotError::invalid(
            "bots.json 的 autostart 必须是 id 字符串数组",
        )),
    }
}

/// 某个 Bot 是否在自动启动清单里；坏清单按空处理（不让一个脏字段拖垮项目打开）。
pub fn autostart(doc: &Value, bot_id: BotId) -> bool {
    autostart_ids(doc).is_ok_and(|ids| ids.contains(&bot_id))
}

/// 列出全部自动启动的 Bot；坏清单返回空并让调用方决定是否告警。
pub fn autostart_bots(doc: &Value) -> Vec<BotId> {
    autostart_ids(doc).unwrap_or_default()
}

/// 写某个 Bot 的自动启动开关，保留清单顺序和未知字段。
pub fn set_autostart(doc: &mut Value, bot_id: BotId, enabled: bool) -> Result<(), HbotError> {
    if find_entry(doc, bot_id).is_none() {
        return Err(HbotError::not_found("bot", bot_id.to_string()));
    }
    let mut ids = autostart_ids(doc)?;
    if enabled {
        if !ids.contains(&bot_id) {
            ids.push(bot_id);
        }
    } else {
        ids.retain(|id| *id != bot_id);
    }
    let object = doc
        .as_object_mut()
        .ok_or_else(|| HbotError::invalid("bots.json 最外层必须是对象"))?;
    if ids.is_empty() {
        object.remove(AUTOSTART_KEY);
    } else {
        let values: Vec<String> = ids.iter().map(ToString::to_string).collect();
        object.insert(AUTOSTART_KEY.to_owned(), json!(values));
    }
    Ok(())
}

fn validate_existing_connection(
    platform: &str,
    entry: &Map<String, Value>,
) -> Result<(), HbotError> {
    validate_connection(
        platform,
        &existing_connection(&Value::Object(entry.clone())),
    )
}

fn validate_connection(platform: &str, connection: &Map<String, Value>) -> Result<(), HbotError> {
    if let Some(account) = connection.get("account").and_then(Value::as_str) {
        check_len("connection.account", account.trim(), 120)?;
    }
    if let Some(port) = connection.get("port") {
        let valid = port
            .as_u64()
            .is_some_and(|value| (1..=u64::from(u16::MAX)).contains(&value));
        if !valid {
            return Err(HbotError::invalid(format!(
                "connection.port 必须是 1..=65535 的整数，收到 `{port}`"
            )));
        }
    }
    if let Some(groups) = connection.get("groups") {
        let Some(items) = groups.as_array() else {
            return Err(HbotError::invalid("connection.groups 必须是字符串数组"));
        };
        if items.len() > 200 {
            return Err(HbotError::invalid(format!(
                "connection.groups 最多 200 项，收到 {}",
                items.len()
            )));
        }
        for item in items {
            let Some(group) = item.as_str() else {
                return Err(HbotError::invalid(
                    "connection.groups 的每一项都必须是字符串",
                ));
            };
            check_len("connection.groups[]", group.trim(), 64)?;
        }
    }
    for (key, max) in [
        ("url", 2048),
        ("agentId", 64),
        ("encryptKey", 128),
        ("apiBase", 2048),
        ("customBot", 40),
    ] {
        if let Some(value) = connection.get(key).and_then(Value::as_str) {
            check_len(&format!("connection.{key}"), value.trim(), max)?;
        }
    }
    match platform {
        onebot::PLATFORM => {
            if !has_text(connection, "url") {
                return Err(HbotError::invalid(
                    "platform = onebot11 时必须给 `url`（OneBot 11 正向 WebSocket 地址）",
                ));
            }
        }
        qq::PLATFORM => {
            if !has_text(connection, "appId") || !has_text(connection, "clientSecret") {
                return Err(HbotError::invalid(
                    "platform = qq_official 时必须同时给 `appId` 与 `clientSecret`",
                ));
            }
        }
        webhook_adapter::PLATFORM => {
            if !has_text(connection, "token") {
                return Err(HbotError::invalid(
                    "platform = webhook 时必须给 `token`（入站/出站 HMAC 密钥）",
                ));
            }
            require_port(connection)?;
        }
        telegram::PLATFORM => {
            if !has_text(connection, "token") {
                return Err(HbotError::invalid(
                    "platform = telegram 时必须给 `token`（BotFather 的 bot token）",
                ));
            }
        }
        feishu::PLATFORM => {
            if !has_text(connection, "appId") || !has_text(connection, "clientSecret") {
                return Err(HbotError::invalid(
                    "platform = feishu 时必须同时给 `appId` 与 `clientSecret`",
                ));
            }
            if !has_text(connection, "token") {
                return Err(HbotError::invalid(
                    "platform = feishu 时必须给 `token`（事件订阅 Verification Token）",
                ));
            }
            require_port(connection)?;
        }
        wecom::PLATFORM => {
            if !has_text(connection, "appId")
                || !has_text(connection, "clientSecret")
                || !has_text(connection, "token")
                || !has_text(connection, "agentId")
                || !has_text(connection, "encryptKey")
            {
                return Err(HbotError::invalid(
                    "platform = wecom 时必须同时给 `appId`（CorpID）、`clientSecret`、`token`、\
                     `agentId` 与 `encryptKey`",
                ));
            }
            if connection
                .get("agentId")
                .and_then(Value::as_str)
                .is_none_or(|id| id.trim().parse::<i64>().is_err())
            {
                return Err(HbotError::invalid("connection.agentId 必须是整数"));
            }
            require_port(connection)?;
        }
        dingtalk::PLATFORM => {
            if !has_text(connection, "appId") || !has_text(connection, "clientSecret") {
                return Err(HbotError::invalid(
                    "platform = dingtalk 时必须同时给 `appId`（ClientID）与 `clientSecret`",
                ));
            }
        }
        discord::PLATFORM => {
            if !has_text(connection, "appId") || !has_text(connection, "token") {
                return Err(HbotError::invalid(
                    "platform = discord 时必须同时给 `appId`（Application ID）与 `token`",
                ));
            }
        }
        local::PLATFORM => {}
        custom::PLATFORM => {
            if !has_text(connection, "customBot") {
                return Err(HbotError::invalid(
                    "platform = custom 时必须给 `customBot`（`.hbot/custom-bots/<id>/bot.json` 的 id）",
                ));
            }
            if !crate::app::runtime::custom::manifest::valid_id(
                connection
                    .get("customBot")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim(),
            ) {
                return Err(HbotError::invalid(
                    "connection.customBot 只能用小写字母、数字和 `-`，以字母开头，长度 2..=40",
                ));
            }
        }
        other => {
            return Err(HbotError::invalid(format!("未知平台 `{other}`")));
        }
    }
    Ok(())
}

fn require_port(connection: &Map<String, Value>) -> Result<(), HbotError> {
    if connection
        .get("port")
        .and_then(Value::as_u64)
        .is_none_or(|port| !(1..=u64::from(u16::MAX)).contains(&port))
    {
        return Err(HbotError::invalid(
            "该平台必须给 `port`（本机回调监听端口，1..=65535）",
        ));
    }
    Ok(())
}

fn has_text(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key)
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
}

fn bots_mut(doc: &mut Value) -> Result<&mut Vec<Value>, HbotError> {
    if !doc.is_object() {
        return Err(HbotError::invalid("bots.json 最外层必须是对象"));
    }
    let object = doc
        .as_object_mut()
        .ok_or_else(|| HbotError::invalid("bots.json 最外层必须是对象"))?;
    let bots = object
        .entry("bots".to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    bots.as_array_mut()
        .ok_or_else(|| HbotError::invalid("bots.json 的 `bots` 必须是数组"))
}

fn find_entry(doc: &Value, bot_id: BotId) -> Option<&Value> {
    doc.get("bots")?
        .as_array()?
        .iter()
        .find(|entry| entry_id(entry) == Some(bot_id))
}

fn find_entry_mut(doc: &mut Value, bot_id: BotId) -> Option<&mut Map<String, Value>> {
    doc.get_mut("bots")?
        .as_array_mut()?
        .iter_mut()
        .find(|entry| entry_id(entry) == Some(bot_id))?
        .as_object_mut()
}

fn entry_id(entry: &Value) -> Option<BotId> {
    let raw = entry.get("id")?.as_str()?.trim();
    raw.parse::<uuid::Uuid>().ok().map(BotId::from_uuid)
}

/// `hbot-code` 的 `Persona` 与 wire DTO 的转换；两处字段必须一一对应。
pub fn persona_to_manifest(persona: &BotPersona) -> hbot_code::manifest::Persona {
    hbot_code::manifest::Persona {
        name: persona.name.trim().to_owned(),
        title: persona.title.trim().to_owned(),
        summary: persona.summary.trim().to_owned(),
        boundaries: persona
            .boundaries
            .iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        channels: persona
            .channels
            .iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        tags: persona
            .tags
            .iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        source: persona
            .source
            .as_deref()
            .map(|value| value.trim().to_owned()),
    }
}

/// 反向转换：项目级 `hbot.json` 的 persona → wire DTO。
pub fn persona_from_manifest(persona: &hbot_code::manifest::Persona) -> BotPersona {
    BotPersona {
        name: persona.name.clone(),
        title: persona.title.clone(),
        summary: persona.summary.clone(),
        boundaries: persona.boundaries.clone(),
        channels: persona.channels.clone(),
        tags: persona.tags.clone(),
        source: persona.source.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot() -> BotId {
        BotId::from_uuid(uuid::Uuid::from_u128(0x1111))
    }

    fn profile() -> BotProfileConfig {
        BotProfileConfig {
            persona: Some(BotPersona {
                name: "售后助手".to_owned(),
                title: "值班".to_owned(),
                ..BotPersona::default()
            }),
            system_prompt: "先查订单再回答。".to_owned(),
            model: crate::dto::BotModelConfig {
                model: Some("doubao".to_owned()),
                temperature: Some(0.4),
                ..crate::dto::BotModelConfig::default()
            },
            knowledge: vec![BotKnowledgeRef {
                id: "faq".to_owned(),
                path: "docs/faq.md".to_owned(),
                description: "常见问题".to_owned(),
            }],
            tools: vec!["read_file".to_owned()],
            permissions: crate::dto::BotToolPolicy {
                allow: vec!["read_file".to_owned()],
                deny: vec!["run_command".to_owned()],
            },
        }
    }

    #[test]
    fn profile_base_url_must_be_http_without_userinfo() {
        let mut candidate = profile();
        candidate.model.base_url = Some("https://api.example.com/v1/".to_owned());
        validate_profile(&candidate).expect("合法端点");

        candidate.model.base_url = Some("http://user:pass@api.example.com".to_owned());
        assert!(validate_profile(&candidate).is_err(), "userinfo 必须拒绝");

        candidate.model.base_url = Some("ftp://api.example.com".to_owned());
        assert!(validate_profile(&candidate).is_err(), "非 http(s) 必须拒绝");

        candidate.model.base_url = Some("   ".to_owned());
        validate_profile(&candidate).expect("空白等价于没配");
    }

    #[test]
    fn profile_provider_must_be_a_known_upstream() {
        let mut candidate = profile();
        candidate.model.provider = Some("openai".to_owned());
        validate_profile(&candidate).expect("合法 provider");
        candidate.model.provider = Some("openai-compatible".to_owned());
        assert!(
            validate_profile(&candidate).is_err(),
            "未知 provider 必须拒绝"
        );
    }

    #[test]
    fn normalize_profile_trims_and_blanks_to_none() {
        let mut candidate = profile();
        candidate.model.provider = Some(" openai ".to_owned());
        candidate.model.model = Some("  doubao  ".to_owned());
        candidate.model.base_url = Some(" https://api.example.com/v1/ ".to_owned());
        let normalized = normalize_profile(candidate);
        assert_eq!(normalized.model.provider.as_deref(), Some("openai"));
        assert_eq!(normalized.model.model.as_deref(), Some("doubao"));
        assert_eq!(
            normalized.model.base_url.as_deref(),
            Some("https://api.example.com/v1/")
        );

        let mut blank = profile();
        blank.model.base_url = Some("   ".to_owned());
        assert_eq!(normalize_profile(blank).model.base_url, None);
    }

    #[test]
    fn missing_file_starts_from_empty_doc() {
        let dir = std::env::temp_dir().join(format!("hbot-bots-doc-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let doc = read_doc(&dir).expect("read");
        assert_eq!(doc, empty_doc());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn connection_metadata_round_trips_without_secrets_and_autostart_is_top_level() {
        let mut doc = empty_doc();
        let input = BotConnectionInput {
            account: Some(" 10001 ".to_owned()),
            port: Some(3001),
            groups: Some(vec![" 123 ".to_owned(), "456".to_owned(), "123".to_owned()]),
            ..BotConnectionInput::default()
        };
        create(
            &mut doc,
            bot(),
            "接入 Bot",
            Some("local"),
            None,
            Some(&input),
        )
        .expect("create");
        let view = connection_of(&doc, bot())
            .expect("read connection")
            .expect("connection view");
        assert_eq!(view.account.as_deref(), Some("10001"));
        assert_eq!(view.port, Some(3001));
        assert_eq!(view.groups, vec!["123".to_owned(), "456".to_owned()]);

        assert!(!autostart(&doc, bot()));
        set_autostart(&mut doc, bot(), true).expect("enable");
        assert!(autostart(&doc, bot()));
        assert_eq!(autostart_bots(&doc), vec![bot()]);
        set_autostart(&mut doc, bot(), false).expect("disable");
        assert!(!autostart(&doc, bot()));
        assert!(doc.get("autostart").is_none(), "空清单不落盘");
    }

    #[test]
    fn invalid_port_and_groups_are_rejected() {
        let mut doc = empty_doc();
        let bad_port = BotConnectionInput {
            port: Some(0),
            ..BotConnectionInput::default()
        };
        assert!(
            create(
                &mut doc,
                bot(),
                "坏端口",
                Some("local"),
                None,
                Some(&bad_port)
            )
            .is_err(),
            "0 端口必须拒绝"
        );
        let bad_groups = BotConnectionInput {
            groups: Some(vec!["x".repeat(65)]),
            ..BotConnectionInput::default()
        };
        assert!(
            create(
                &mut doc,
                bot(),
                "坏分组",
                Some("local"),
                None,
                Some(&bad_groups)
            )
            .is_err(),
            "超长分组必须拒绝"
        );
    }

    #[test]
    fn create_update_delete_round_trip_preserves_unknown_fields() {
        let mut doc: Value = serde_json::from_str(
            r#"{"bots":[{"id":"99999999-9999-4999-8999-999999999999","url":"ws://x","note":"手写"}]}"#,
        )
        .expect("doc");
        create(
            &mut doc,
            bot(),
            "新 Bot",
            Some("local"),
            Some(&profile()),
            Some(&BotConnectionInput::default()),
        )
        .expect("create");
        assert_eq!(doc["bots"].as_array().expect("array").len(), 2);
        assert_eq!(
            doc["bots"][1]["profile"]["systemPrompt"],
            json!("先查订单再回答。")
        );

        update(
            &mut doc,
            bot(),
            Some("改名"),
            None,
            Some(&BotProfileConfig::default()),
            None,
        )
        .expect("update");
        assert_eq!(doc["bots"][1]["name"], json!("改名"));
        assert!(doc["bots"][1].get("profile").is_none());

        delete(&mut doc, bot()).expect("delete");
        assert_eq!(doc["bots"].as_array().expect("array").len(), 1);
        assert_eq!(doc["bots"][0]["note"], json!("手写"));
        // 删除幂等。
        assert!(!delete(&mut doc, bot()).expect("delete again"));
    }

    #[test]
    fn onebot_requires_url_and_qq_requires_both_credentials() {
        let mut doc = empty_doc();
        let err = create(&mut doc, bot(), "bot", None, None, None).expect_err("no url");
        assert!(err.to_string().contains("url"), "{err}");

        let mut doc = empty_doc();
        let err = create(
            &mut doc,
            bot(),
            "bot",
            Some("qq_official"),
            None,
            Some(&BotConnectionInput {
                app_id: Some("102000".to_owned()),
                ..BotConnectionInput::default()
            }),
        )
        .expect_err("no secret");
        assert!(err.to_string().contains("clientSecret"), "{err}");
    }

    #[test]
    fn profile_validation_rejects_absolute_path_and_bad_temperature() {
        let mut bad = profile();
        bad.knowledge[0].path = "../secret.md".to_owned();
        assert!(validate_profile(&bad).is_err());

        let mut bad = profile();
        bad.model.temperature = Some(9.0);
        assert!(validate_profile(&bad).is_err());
    }

    #[test]
    fn profile_of_returns_none_for_missing_or_empty_profile() {
        let mut doc = empty_doc();
        create(
            &mut doc,
            bot(),
            "bot",
            Some("local"),
            None,
            Some(&BotConnectionInput::default()),
        )
        .expect("create");
        assert!(profile_of(&doc, bot()).expect("read").is_none());
        let other = BotId::from_uuid(uuid::Uuid::from_u128(0x2222));
        assert!(profile_of(&doc, other).expect("read").is_none());
    }

    #[test]
    fn process_mode_bot_requires_exactly_one_bot_and_blocks_add() {
        let mut doc = empty_doc();
        assert_eq!(process_mode(&doc).expect("default"), PROCESS_MODE_PROJECT);
        assert!(set_process_mode(&mut doc, PROCESS_MODE_BOT).is_err());
        assert!(set_process_mode(&mut doc, "replicas").is_err());

        create(
            &mut doc,
            bot(),
            "bot",
            Some("local"),
            None,
            Some(&BotConnectionInput::default()),
        )
        .expect("create");
        set_process_mode(&mut doc, PROCESS_MODE_BOT).expect("switch to bot mode");
        assert_eq!(process_mode(&doc).expect("mode"), PROCESS_MODE_BOT);

        let second = BotId::from_uuid(uuid::Uuid::from_u128(0x2222));
        assert!(
            create(
                &mut doc,
                second,
                "second",
                Some("local"),
                None,
                Some(&BotConnectionInput::default()),
            )
            .is_err(),
            "bot 模式不允许第二个 Bot"
        );

        set_process_mode(&mut doc, PROCESS_MODE_PROJECT).expect("switch back");
        create(
            &mut doc,
            second,
            "second",
            Some("local"),
            None,
            Some(&BotConnectionInput::default()),
        )
        .expect("project 模式可以再加一个");
        assert!(set_process_mode(&mut doc, PROCESS_MODE_BOT).is_err());
    }

    #[test]
    fn six_new_platforms_accept_their_required_connection_fields() {
        let cases: Vec<(&str, BotConnectionInput)> = vec![
            (
                "webhook",
                BotConnectionInput {
                    token: Some("secret".to_owned()),
                    port: Some(18080),
                    ..BotConnectionInput::default()
                },
            ),
            (
                "telegram",
                BotConnectionInput {
                    token: Some("123:abc".to_owned()),
                    ..BotConnectionInput::default()
                },
            ),
            (
                "feishu",
                BotConnectionInput {
                    app_id: Some("cli_x".to_owned()),
                    client_secret: Some("s".to_owned()),
                    token: Some("v".to_owned()),
                    port: Some(18081),
                    ..BotConnectionInput::default()
                },
            ),
            (
                "wecom",
                BotConnectionInput {
                    app_id: Some("corp".to_owned()),
                    client_secret: Some("s".to_owned()),
                    token: Some("t".to_owned()),
                    agent_id: Some("1000002".to_owned()),
                    encrypt_key: Some("k".to_owned()),
                    port: Some(18082),
                    ..BotConnectionInput::default()
                },
            ),
            (
                "dingtalk",
                BotConnectionInput {
                    app_id: Some("client".to_owned()),
                    client_secret: Some("s".to_owned()),
                    ..BotConnectionInput::default()
                },
            ),
            (
                "discord",
                BotConnectionInput {
                    app_id: Some("app".to_owned()),
                    token: Some("bot-token".to_owned()),
                    ..BotConnectionInput::default()
                },
            ),
            (
                "custom",
                BotConnectionInput {
                    custom_bot: Some("demo".to_owned()),
                    ..BotConnectionInput::default()
                },
            ),
        ];
        for (index, (platform, connection)) in cases.iter().enumerate() {
            let mut doc = empty_doc();
            let id = BotId::from_uuid(uuid::Uuid::from_u128(index as u128 + 1));
            create(
                &mut doc,
                id,
                &format!("{platform} bot"),
                Some(platform),
                None,
                Some(connection),
            )
            .unwrap_or_else(|error| panic!("{platform} 必填字段应通过：{error}"));
            let view = connection_of(&doc, id)
                .expect("读取投影")
                .expect("条目存在");
            if *platform == "wecom" {
                assert_eq!(view.agent_id.as_deref(), Some("1000002"));
                assert_eq!(view.port, Some(18082));
            }
            if *platform == "webhook" {
                assert_eq!(view.port, Some(18080));
            }
            if *platform == "custom" {
                assert_eq!(view.custom_bot.as_deref(), Some("demo"));
            }
        }
    }

    #[test]
    fn six_new_platforms_reject_missing_required_fields() {
        for (platform, connection) in [
            ("webhook", BotConnectionInput::default()),
            ("telegram", BotConnectionInput::default()),
            ("feishu", BotConnectionInput::default()),
            ("wecom", BotConnectionInput::default()),
            ("dingtalk", BotConnectionInput::default()),
            ("discord", BotConnectionInput::default()),
            ("custom", BotConnectionInput::default()),
        ] {
            let mut doc = empty_doc();
            let error = create(
                &mut doc,
                bot(),
                "缺字段",
                Some(platform),
                None,
                Some(&connection),
            )
            .expect_err(platform);
            assert_eq!(error.code(), -32002, "{platform} 缺必填必须是 invalid");
            assert_eq!(bot_count(&doc), 0, "{platform} 失败不能留下半条");
        }
    }

    #[test]
    fn encrypt_key_is_never_returned_in_the_connection_projection() {
        let mut doc = empty_doc();
        let connection = BotConnectionInput {
            app_id: Some("corp".to_owned()),
            client_secret: Some("secret".to_owned()),
            token: Some("token".to_owned()),
            agent_id: Some("1000002".to_owned()),
            encrypt_key: Some("do-not-leak".to_owned()),
            port: Some(18082),
            ..BotConnectionInput::default()
        };
        create(
            &mut doc,
            bot(),
            "企业微信",
            Some("wecom"),
            None,
            Some(&connection),
        )
        .expect("合法");
        let view = connection_of(&doc, bot()).expect("读取").expect("存在");
        assert!(
            !serde_json::to_string(&view)
                .expect("序列化")
                .contains("do-not-leak"),
            "连接投影绝不能带 encryptKey"
        );
        assert_eq!(view.app_id.as_deref(), Some("corp"));
        assert_eq!(view.agent_id.as_deref(), Some("1000002"));
    }

    #[test]
    fn duplicate_names_are_rejected_on_create_and_rename() {
        let mut doc = empty_doc();
        create(
            &mut doc,
            bot(),
            "值班助手",
            Some("local"),
            None,
            Some(&BotConnectionInput::default()),
        )
        .expect("第一个");
        let second = BotId::from_uuid(uuid::Uuid::from_u128(0x2222));
        let error = create(
            &mut doc,
            second,
            "值班助手",
            Some("local"),
            None,
            Some(&BotConnectionInput::default()),
        )
        .expect_err("同名必须拒绝");
        assert_eq!(error.code(), -32003);
        assert_eq!(bot_count(&doc), 1, "被拒绝的 create 不能留下半条");

        // 改自己的名字（同名）不算冲突；改成别人的名字要拒绝。
        update(&mut doc, bot(), Some("值班助手"), None, None, None).expect("同名改名是幂等");
        create(
            &mut doc,
            second,
            "另一个",
            Some("local"),
            None,
            Some(&BotConnectionInput::default()),
        )
        .expect("不同名可以加");
        let error = update(&mut doc, second, Some("值班助手"), None, None, None)
            .expect_err("重名改名必须拒绝");
        assert_eq!(error.code(), -32003);
    }
}
