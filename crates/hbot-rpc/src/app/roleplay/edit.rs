//! 角色扮演编辑：带冲突检查的保存、写前快照与恢复。
//!
//! 所有写入都从当前项目根解析；目标文件先核对 UI 读到的哈希，再在
//! `.hbot/backups/roleplay/<botId>/` 留一份文本快照。恢复只允许在 Bot 停止时
//! 由 handler 调用，并且恢复前会再给当前文件留一份快照。

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use hbot_core::{BotId, HbotError, Timestamp};
use hbot_roleplay::{
    DEFAULT_IMPORTANCE, MAX_TEXT_CHARS, VariableStore, WorldEntry, parse_card, parse_entries,
};
use hbot_workspace::Workspace;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::dto::{
    BotRoleplayBackupList, BotRoleplayBackupView, BotRoleplayCardDraft, BotRoleplaySaveResult,
    BotRoleplaySection, BotRoleplayTransferKind, BotRoleplayTransferResult,
};

use super::{
    ensure_same_project, file_hash, load, load_memory, memory_path, read_config,
    save_config_checked, sidecar_path, variables_path, view,
};

/// 备份根目录（相对项目根）。
const BACKUP_ROOT: &str = ".hbot/backups/roleplay";
/// 每个 Bot 保留的最近手工/编辑备份份数；再多由本模块清理。
const BACKUP_KEEP: usize = 20;
/// 每个 Bot 保留的最近逐轮备份份数。逐轮备份不挤掉手工快照。
const TURN_BACKUP_KEEP: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupManifest {
    id: String,
    bot_id: BotId,
    created_at_ms: i64,
    section: String,
    files: Vec<BackupFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupFile {
    path: String,
    hash: String,
}

/// 每轮试聊前给记忆与变量留一份快照。
///
/// 工具和变量宏都可能在下一轮改这两份文件；快照必须在编译/工具执行前做，
/// 这样恢复拿到的是“这轮开始前”的状态。没有文件时返回 `None`，不产生空备份。
pub fn snapshot_turn(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    now: Timestamp,
) -> Result<Option<String>, HbotError> {
    ensure_same_project(workspace, root)?;
    let paths = [memory_path(root, bot_id), variables_path(root, bot_id)];
    snapshot_files(workspace, root, bot_id, "turn", &paths, now)
}

/// 保存一个编辑区，返回新视图与写前快照。
pub fn save_section(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    section: BotRoleplaySection,
    patch: &Value,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<BotRoleplaySaveResult, HbotError> {
    ensure_same_project(workspace, root)?;
    let backup_path = match section {
        BotRoleplaySection::Card => save_card(workspace, root, bot_id, patch, base_hash, now)?,
        BotRoleplaySection::Config => {
            save_config_section(workspace, root, bot_id, patch, base_hash, now)?
        }
        BotRoleplaySection::Variables => {
            save_variables_section(workspace, root, bot_id, patch, base_hash, now)?
        }
        BotRoleplaySection::Memory => {
            save_memory_section(workspace, root, bot_id, patch, base_hash, now)?
        }
        BotRoleplaySection::World => save_world(workspace, root, bot_id, patch, base_hash, now)?,
    };
    Ok(BotRoleplaySaveResult {
        view: view(root, bot_id, now)?,
        backup_path,
    })
}

/// 创建这个 Bot 的第一张角色卡。
///
/// 与 [`save_card`] 的边界相反：这里只做新建，配置里已经有 `character` 或能读
/// 到可用角色卡时直接拒绝，避免向导误覆盖旧卡。卡片写到 `cards/<名字>.json`，
/// 再把 `character` 合并进配置；配置写入失败时删掉刚写的卡，不留孤儿文件。
pub fn create_card(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    draft: &BotRoleplayCardDraft,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<BotRoleplaySaveResult, HbotError> {
    ensure_same_project(workspace, root)?;
    if load(root, bot_id, now)?.is_some() {
        return Err(HbotError::conflict(
            "这个 Bot 已经有可用角色卡，不能让向导覆盖；请直接编辑现有卡",
        ));
    }

    let existing = read_config(root, bot_id)?;
    if let Some(config) = existing.as_ref() {
        if config
            .get("character")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
        {
            return Err(HbotError::conflict(
                "角色扮演配置里已经写了 character；先把旧卡修好或清空这个字段，再创建新卡",
            ));
        }
        if config.get("enabled").and_then(Value::as_bool) == Some(false) {
            return Err(HbotError::conflict(
                "这个 Bot 的角色扮演被显式关闭了（enabled=false）；先启用再创建角色卡",
            ));
        }
    }

    let name = draft.name.trim();
    if name.is_empty() {
        return Err(HbotError::invalid("角色名不能为空"));
    }
    if draft.description.trim().is_empty() && draft.first_mes.trim().is_empty() {
        return Err(HbotError::invalid(
            "角色描述和开场白不能同时为空；至少写一段，才能形成可用的第一张卡",
        ));
    }

    let (relative, path) = next_card_path(root, name)?;
    let card = card_draft_value(draft);
    let text = serde_json::to_string_pretty(&card)
        .map_err(|error| HbotError::internal(format!("序列化角色卡失败：{error}")))?;
    parse_card(text.as_bytes())
        .map_err(|error| HbotError::invalid(format!("生成的角色卡不可用：{error}")))?;

    workspace.write_internal_file(Path::new(&relative), &format!("{text}\n"), None)?;
    let config_result = save_section(
        workspace,
        root,
        bot_id,
        BotRoleplaySection::Config,
        &json!({ "character": relative }),
        base_hash,
        now,
    );
    match config_result {
        Ok(result) => Ok(result),
        Err(error) => {
            if let Err(remove_error) = std::fs::remove_file(&path) {
                tracing::warn!(
                    path = %path.display(),
                    %remove_error,
                    "角色卡创建后配置写入失败，清理孤儿卡片也失败"
                );
            }
            Err(error)
        }
    }
}

fn card_draft_value(draft: &BotRoleplayCardDraft) -> Value {
    let text = |value: &str| value.trim().to_owned();
    let tags: Vec<Value> = draft
        .tags
        .iter()
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty())
        .take(32)
        .map(|tag| Value::String(tag.chars().take(64).collect()))
        .collect();
    json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "data": {
            "name": text(&draft.name),
            "description": text(&draft.description),
            "personality": text(&draft.personality),
            "scenario": text(&draft.scenario),
            "first_mes": text(&draft.first_mes),
            "mes_example": text(&draft.mes_example),
            "system_prompt": text(&draft.system_prompt),
            "post_history_instructions": text(&draft.post_history),
            "creator_notes": text(&draft.creator_notes),
            "tags": tags,
            "alternate_greetings": [],
        }
    })
}

/// 生成一个项目根内唯一、可读的卡片路径；名字里的文件名非法字符直接去掉。
fn next_card_path(root: &Path, name: &str) -> Result<(String, PathBuf), HbotError> {
    let mut stem = String::new();
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            stem.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() {
            stem.push('-');
        }
        if stem.chars().count() >= 40 {
            break;
        }
    }
    let stem = stem.trim_matches('-').trim_matches('_');
    let stem = if stem.is_empty() { "character" } else { stem };
    for suffix in 0..100 {
        let file = if suffix == 0 {
            format!("{stem}.json")
        } else {
            format!("{stem}-{}.json", suffix + 1)
        };
        let relative = format!("cards/{file}");
        let path = root.join("cards").join(&file);
        if !path.exists() {
            return Ok((relative, path));
        }
    }
    Err(HbotError::conflict(
        "cards/ 下同名角色卡太多；换一个角色名再试",
    ))
}

/// 生成一个项目根内唯一、可读的素材路径；`dir` 是 `cards` 或 `worldbooks`。
fn next_unique_path(
    root: &Path,
    dir: &str,
    name: &str,
    extension: &str,
) -> Result<(String, PathBuf), HbotError> {
    let mut stem = String::new();
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            stem.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() {
            stem.push('-');
        }
        if stem.chars().count() >= 40 {
            break;
        }
    }
    let stem = stem.trim_matches('-').trim_matches('_');
    let stem = if stem.is_empty() { "import" } else { stem };
    for suffix in 0..100 {
        let file = if suffix == 0 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem}-{}.{extension}", suffix + 1)
        };
        let relative = format!("{dir}/{file}");
        let path = root.join(dir).join(&file);
        if !path.exists() {
            return Ok((relative, path));
        }
    }
    Err(HbotError::conflict(format!(
        "{dir}/ 下同名素材太多；换一个名字再试"
    )))
}

/// 从项目内文件导入角色卡或世界书，并把它设为当前 Bot 的素材。
///
/// 导入只读取用户点名的项目内文件，复制到 `cards/` 或 `worldbooks/` 的唯一
/// 文件名；随后通过 `save_config_section` 合并 `character` / `world`，因此配置
/// 仍走现有的哈希校验与写前备份。配置写失败时删掉刚复制的素材，避免留下
/// “文件在、配置没指” 的半成品。
pub fn import_transfer(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    kind: BotRoleplayTransferKind,
    source: &str,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<BotRoleplayTransferResult, HbotError> {
    let source_path = super::resolve_in_root(root, source)?;
    let bytes = std::fs::read(&source_path).map_err(|error| {
        HbotError::invalid(format!(
            "导入文件读取失败（{}）：{error}",
            source_path.display()
        ))
    })?;
    let source_stem = source_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("import");

    let (relative, path, patch) = match kind {
        BotRoleplayTransferKind::Card => {
            let card = parse_card(&bytes).map_err(|error| {
                HbotError::invalid(format!(
                    "角色卡解析失败（{}）：{error}",
                    source_path.display()
                ))
            })?;
            let extension = if hbot_roleplay::card::is_png(&bytes) {
                "png"
            } else {
                "json"
            };
            let name = if card.name.trim().is_empty() {
                source_stem
            } else {
                card.name.trim()
            };
            let (relative, path) = next_unique_path(root, "cards", name, extension)?;
            (relative.clone(), path, json!({ "character": relative }))
        }
        BotRoleplayTransferKind::World => {
            let value: Value = serde_json::from_slice(&bytes).map_err(|error| {
                HbotError::invalid(format!(
                    "世界书 JSON 解析失败（{}）：{error}",
                    source_path.display()
                ))
            })?;
            if parse_entries(&value).is_empty() {
                return Err(HbotError::invalid("世界书里没有可导入的 entries"));
            }
            let (relative, path) = next_unique_path(root, "worldbooks", source_stem, "json")?;
            (relative.clone(), path, json!({ "world": relative }))
        }
    };

    let written = workspace.write_bytes(Path::new(&relative), &bytes, None)?;
    let backup = match save_config_section(workspace, root, bot_id, &patch, base_hash, now) {
        Ok(backup) => backup,
        Err(error) => {
            let _ = std::fs::remove_file(&path);
            return Err(error);
        }
    };
    let view = view(root, bot_id, now)?;
    Ok(BotRoleplayTransferResult {
        view,
        path: relative,
        backup_path: backup,
        bytes: written.size,
        hash: written.hash,
    })
}

/// 把当前角色卡或世界书导出到项目内文件。
///
/// 角色卡原样复制（JSON/PNG）。世界书优先复制外挂 JSON；没有外挂时从角色卡
/// 内嵌的 `character_book` 取原始对象，保留未知字段。PNG 卡会先解出原始 JSON，
/// 因此内嵌世界书可以直接导出成 JSON，不需要改写 PNG 本身。
pub fn export_transfer(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    kind: BotRoleplayTransferKind,
    target: &str,
    overwrite: bool,
    now: Timestamp,
) -> Result<BotRoleplayTransferResult, HbotError> {
    let target = target.trim();
    if target.is_empty() {
        return Err(HbotError::invalid("导出路径不能为空"));
    }
    if !overwrite && root.join(target).exists() {
        return Err(HbotError::conflict(format!(
            "导出目标 `{target}` 已存在；勾选覆盖或换一个路径"
        )));
    }

    let bytes = match kind {
        BotRoleplayTransferKind::Card => {
            let runtime = load(root, bot_id, now)?.ok_or_else(|| {
                HbotError::invalid("没有可用角色卡：先配置 character 或 persona.source")
            })?;
            std::fs::read(&runtime.source).map_err(|error| {
                HbotError::invalid(format!(
                    "角色卡读取失败（{}）：{error}",
                    runtime.source.display()
                ))
            })?
        }
        BotRoleplayTransferKind::World => {
            let config = read_config(root, bot_id)?;
            let external = config
                .as_ref()
                .and_then(|config| config.get("world"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            if let Some(external) = external {
                let path = super::resolve_in_root(root, external)?;
                std::fs::read(&path).map_err(|error| {
                    HbotError::invalid(format!("世界书读取失败（{}）：{error}", path.display()))
                })?
            } else {
                let runtime = load(root, bot_id, now)?.ok_or_else(|| {
                    HbotError::invalid("没有可用角色卡：先配置 character 或 persona.source")
                })?;
                let card_bytes = std::fs::read(&runtime.source).map_err(|error| {
                    HbotError::invalid(format!(
                        "角色卡读取失败（{}）：{error}",
                        runtime.source.display()
                    ))
                })?;
                let raw = hbot_roleplay::card::read_card_value(&card_bytes).map_err(|error| {
                    HbotError::invalid(format!(
                        "角色卡无法解析（{}）：{error}",
                        runtime.source.display()
                    ))
                })?;
                let book = raw
                    .pointer("/data/character_book")
                    .or_else(|| raw.get("character_book"))
                    .ok_or_else(|| HbotError::invalid("角色卡里没有 character_book 可导出"))?;
                let mut text = serde_json::to_string_pretty(book)
                    .map_err(|error| HbotError::internal(format!("序列化世界书失败：{error}")))?;
                text.push('\n');
                text.into_bytes()
            }
        }
    };

    let written = workspace.write_bytes(Path::new(target), &bytes, None)?;
    let view = view(root, bot_id, now)?;
    Ok(BotRoleplayTransferResult {
        view,
        path: target.to_owned(),
        backup_path: None,
        bytes: written.size,
        hash: written.hash,
    })
}

fn save_card(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<Option<String>, HbotError> {
    let runtime = load(root, bot_id, now)?
        .ok_or_else(|| HbotError::invalid("没有可用角色卡：先配置 character 或 persona.source"))?;
    let path = runtime.source.clone();
    let bytes = std::fs::read(&path).map_err(|error| {
        HbotError::invalid(format!("角色卡读取失败（{}）：{error}", path.display()))
    })?;
    if hbot_roleplay::card::is_png(&bytes) {
        return Err(HbotError::invalid(
            "PNG 角色卡暂不支持在驾驶舱内编辑；请先用 JSON 角色卡，避免破坏 PNG 内嵌块",
        ));
    }
    check_hash(&path, base_hash)?;
    let mut raw: Value = serde_json::from_slice(&bytes).map_err(|error| {
        HbotError::invalid(format!(
            "角色卡 JSON 无法解析（{}）：{error}",
            path.display()
        ))
    })?;
    if !raw.is_object() {
        return Err(HbotError::invalid("角色卡 JSON 顶层必须是对象"));
    }
    let fields = patch
        .as_object()
        .ok_or_else(|| HbotError::invalid("角色卡编辑必须是 JSON 对象"))?;
    if fields.is_empty() {
        return Err(HbotError::invalid("角色卡编辑至少要给一个字段"));
    }

    let target = card_field_object(&mut raw)?;
    for (key, value) in fields {
        match key.as_str() {
            "name" => set_string(target, "name", value)?,
            "description" => set_string(target, "description", value)?,
            "personality" => set_string(target, "personality", value)?,
            "scenario" => set_string(target, "scenario", value)?,
            "firstMes" => set_string(target, "first_mes", value)?,
            "mesExample" => set_string(target, "mes_example", value)?,
            "systemPrompt" => set_string(target, "system_prompt", value)?,
            "postHistory" => set_string(target, "post_history_instructions", value)?,
            "creatorNotes" => set_string(target, "creator_notes", value)?,
            "tags" => set_string_list(target, "tags", value)?,
            "alternateGreetings" => set_string_list(target, "alternate_greetings", value)?,
            other => {
                return Err(HbotError::invalid(format!(
                    "未知的角色卡字段 `{other}`；允许：name、description、personality、scenario、firstMes、mesExample、systemPrompt、postHistory、creatorNotes、tags、alternateGreetings"
                )));
            }
        }
    }

    let text = serde_json::to_string_pretty(&raw)
        .map_err(|error| HbotError::internal(format!("序列化角色卡失败：{error}")))?;
    parse_card(text.as_bytes())
        .map_err(|error| HbotError::invalid(format!("修改后的角色卡不可用：{error}")))?;
    let relative = relative_path(root, &path)?;
    let backup = snapshot_files(
        workspace,
        root,
        bot_id,
        BotRoleplaySection::Card.as_str(),
        &[path],
        now,
    )?;
    workspace.write_internal_file(Path::new(&relative), &format!("{text}\n"), base_hash)?;
    Ok(backup)
}

fn save_world(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<Option<String>, HbotError> {
    let runtime = load(root, bot_id, now)?
        .ok_or_else(|| HbotError::invalid("没有可用角色卡：先配置 character 或 persona.source"))?;
    let object = patch
        .as_object()
        .ok_or_else(|| HbotError::invalid("世界书保存必须是 {source, entries} JSON 对象"))?;
    let source = object
        .get("source")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    let entries = object
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| HbotError::invalid("世界书保存必须给 entries 数组"))?;

    let (path, relative) = match source {
        "card" => {
            let bytes = std::fs::read(&runtime.source).map_err(|error| {
                HbotError::invalid(format!(
                    "角色卡读取失败（{}）：{error}",
                    runtime.source.display()
                ))
            })?;
            if hbot_roleplay::card::is_png(&bytes) {
                return Err(HbotError::invalid(
                    "PNG 角色卡内嵌世界书暂不支持在驾驶舱内编辑；请使用 JSON 角色卡或外挂世界书",
                ));
            }
            (
                runtime.source.clone(),
                relative_path(root, &runtime.source)?,
            )
        }
        "external" => {
            let world = read_config(root, bot_id)?
                .and_then(|value| value.get("world").cloned())
                .and_then(|value| value.as_str().map(str::to_owned))
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    HbotError::invalid("这个 Bot 没有配置外挂世界书；先在配置里写 world")
                })?;
            let path = super::resolve_in_root(root, &world)?;
            (path.clone(), relative_path(root, &path)?)
        }
        other => {
            return Err(HbotError::invalid(format!(
                "世界书 source 只支持 card / external，收到 `{other}`"
            )));
        }
    };
    check_hash(&path, base_hash)?;

    if source == "card" {
        let bytes = std::fs::read(&path).map_err(|error| {
            HbotError::invalid(format!("角色卡读取失败（{}）：{error}", path.display()))
        })?;
        let mut raw: Value = serde_json::from_slice(&bytes).map_err(|error| {
            HbotError::invalid(format!(
                "角色卡 JSON 无法解析（{}）：{error}",
                path.display()
            ))
        })?;
        let target = card_field_object(&mut raw)?;
        build_world_entries(target, entries)?;
        let text = serde_json::to_string_pretty(&raw)
            .map_err(|error| HbotError::internal(format!("序列化角色卡失败：{error}")))?;
        parse_card(text.as_bytes())
            .map_err(|error| HbotError::invalid(format!("修改后的角色卡不可用：{error}")))?;
        let backup = snapshot_files(
            workspace,
            root,
            bot_id,
            BotRoleplaySection::World.as_str(),
            &[path],
            now,
        )?;
        workspace.write_internal_file(Path::new(&relative), &format!("{text}\n"), base_hash)?;
        Ok(backup)
    } else {
        let bytes = std::fs::read(&path).map_err(|error| {
            HbotError::invalid(format!("世界书读取失败（{}）：{error}", path.display()))
        })?;
        let mut raw: Value = serde_json::from_slice(&bytes).map_err(|error| {
            HbotError::invalid(format!(
                "世界书 JSON 解析失败（{}）：{error}",
                path.display()
            ))
        })?;
        replace_world_entries(&mut raw, entries)?;
        let text = serde_json::to_string_pretty(&raw)
            .map_err(|error| HbotError::internal(format!("序列化世界书失败：{error}")))?;
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|error| HbotError::internal(format!("世界书写回后无法解析：{error}")))?;
        if parse_entries(&parsed).is_empty() && !entries.is_empty() {
            return Err(HbotError::invalid(
                "修改后的世界书没有可解析条目；检查正文和字段类型",
            ));
        }
        let backup = snapshot_files(
            workspace,
            root,
            bot_id,
            BotRoleplaySection::World.as_str(),
            &[path],
            now,
        )?;
        workspace.write_internal_file(Path::new(&relative), &format!("{text}\n"), base_hash)?;
        Ok(backup)
    }
}

/// 把补丁条目写入卡片 `character_book.entries`，返回新数组。
fn build_world_entries(
    target: &mut Map<String, Value>,
    entries: &[Value],
) -> Result<Vec<Value>, HbotError> {
    let book = target
        .entry("character_book")
        .or_insert_with(|| json!({"entries": []}));
    let book = book
        .as_object_mut()
        .ok_or_else(|| HbotError::invalid("角色卡 `character_book` 必须是对象"))?;
    let current = book.get("entries").cloned().unwrap_or_else(|| json!([]));
    let current = current
        .as_array()
        .ok_or_else(|| HbotError::invalid("角色卡 `character_book.entries` 必须是数组"))?;
    let next = merge_world_entries(current, entries)?;
    book.insert("entries".to_owned(), Value::Array(next.clone()));
    Ok(next)
}

/// 把补丁条目写回外挂世界书，保留根对象/数组形状和未知字段。
fn replace_world_entries(raw: &mut Value, entries: &[Value]) -> Result<(), HbotError> {
    if raw.is_array() {
        let current = raw.as_array().cloned().unwrap_or_default();
        *raw = Value::Array(merge_world_entries(&current, entries)?);
        return Ok(());
    }
    let object = raw
        .as_object_mut()
        .ok_or_else(|| HbotError::invalid("外挂世界书顶层必须是数组或 JSON 对象"))?;
    let current = object.get("entries").cloned().unwrap_or_else(|| json!([]));
    let current = current
        .as_array()
        .ok_or_else(|| HbotError::invalid("外挂世界书 `entries` 必须是数组"))?;
    let next = merge_world_entries(current, entries)?;
    object.insert("entries".to_owned(), Value::Array(next));
    Ok(())
}

/// 按补丁顺序重建条目数组；已有条目按 index 取原对象，未知字段保留。
fn merge_world_entries(current: &[Value], entries: &[Value]) -> Result<Vec<Value>, HbotError> {
    let mut seen = std::collections::HashSet::new();
    let mut next = Vec::with_capacity(entries.len());
    for item in entries {
        let object = item
            .as_object()
            .ok_or_else(|| HbotError::invalid("每个世界书条目必须是 JSON 对象"))?;
        let index = match object.get("index") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let index = value
                    .as_u64()
                    .ok_or_else(|| HbotError::invalid("世界书条目 index 必须是非负整数或 null"))?;
                Some(usize::try_from(index).unwrap_or(usize::MAX))
            }
        };
        let base = if let Some(index) = index {
            if index >= current.len() {
                return Err(HbotError::invalid(format!(
                    "世界书条目 index {index} 越界；当前只有 {} 条",
                    current.len()
                )));
            }
            if !seen.insert(index) {
                return Err(HbotError::invalid(format!("世界书条目 index {index} 重复")));
            }
            Some(&current[index])
        } else {
            None
        };
        next.push(world_entry_from_patch(base, object)?);
    }
    Ok(next)
}

fn world_entry_from_patch(
    base: Option<&Value>,
    patch: &Map<String, Value>,
) -> Result<Value, HbotError> {
    let mut entry = match base {
        Some(Value::Object(object)) => object.clone(),
        Some(_) => return Err(HbotError::invalid("原有世界书条目不是 JSON 对象")),
        None => Map::new(),
    };
    let text = |key: &str| -> Result<String, HbotError> {
        patch
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| HbotError::invalid(format!("世界书条目 `{key}` 必须是字符串")))
    };
    let content = text("content")?;
    if content.trim().is_empty() {
        return Err(HbotError::invalid("世界书条目正文不能为空"));
    }
    entry.insert("content".to_owned(), Value::String(content));
    entry.insert("comment".to_owned(), Value::String(text("comment")?));
    set_world_list(&mut entry, "keys", patch.get("keys"))?;
    set_world_list(&mut entry, "secondary_keys", patch.get("secondaryKeys"))?;
    set_world_bool(&mut entry, "enabled", patch.get("enabled"))?;
    set_world_bool(&mut entry, "constant", patch.get("constant"))?;
    set_world_bool(&mut entry, "case_sensitive", patch.get("caseSensitive"))?;
    set_world_bool(
        &mut entry,
        "match_whole_words",
        patch.get("matchWholeWords"),
    )?;
    set_world_bool(&mut entry, "use_regex", patch.get("useRegex"))?;
    entry.insert(
        "selectiveLogic".to_owned(),
        json!(world_integer(
            patch.get("selectiveLogic"),
            "selectiveLogic"
        )?),
    );
    entry.insert(
        "insertion_order".to_owned(),
        json!(world_integer(
            patch.get("insertionOrder"),
            "insertionOrder"
        )?),
    );
    let position = text("position")?;
    let (position_value, default_depth) = match position.as_str() {
        "before_char" => (0, 0),
        "after_char" => (2, 0),
        "at_depth" => (4, 4),
        "example_top" => (5, 0),
        "example_bottom" => (6, 0),
        other => {
            return Err(HbotError::invalid(format!(
                "世界书 position `{other}` 不支持；允许 before_char / after_char / at_depth / example_top / example_bottom"
            )));
        }
    };
    entry.insert("position".to_owned(), json!(position_value));
    entry.insert(
        "depth".to_owned(),
        json!(world_integer_or(
            patch.get("depth"),
            "depth",
            default_depth
        )?),
    );
    match patch.get("scanDepth") {
        None | Some(Value::Null) => {
            entry.remove("scanDepth");
        }
        Some(value) => {
            entry.insert(
                "scanDepth".to_owned(),
                json!(world_optional_integer(value, "scanDepth")?),
            );
        }
    }
    entry.insert(
        "sticky".to_owned(),
        json!(world_integer_or(patch.get("sticky"), "sticky", 0)?),
    );
    entry.insert(
        "cooldown".to_owned(),
        json!(world_integer_or(patch.get("cooldown"), "cooldown", 0)?),
    );
    entry.insert(
        "delay".to_owned(),
        json!(world_integer_or(patch.get("delay"), "delay", 0)?),
    );
    entry.insert("role".to_owned(), Value::String(text("role")?));
    entry.insert(
        "probability".to_owned(),
        json!(world_integer_or(
            patch.get("probability"),
            "probability",
            100
        )?),
    );
    entry.insert("group".to_owned(), Value::String(text("group")?));
    entry.insert(
        "groupWeight".to_owned(),
        json!(world_number_or(
            patch.get("groupWeight"),
            "groupWeight",
            100.0
        )?),
    );
    WorldEntry::from_value(&Value::Object(entry.clone()))
        .ok_or_else(|| HbotError::invalid("世界书条目无法解析；检查正文与字段类型"))?;
    Ok(Value::Object(entry))
}

fn set_world_list(
    target: &mut Map<String, Value>,
    key: &str,
    value: Option<&Value>,
) -> Result<(), HbotError> {
    let values = value
        .and_then(Value::as_array)
        .ok_or_else(|| HbotError::invalid(format!("世界书条目 `{key}` 必须是字符串数组")))?;
    let mut cleaned = Vec::new();
    for item in values {
        let text = item
            .as_str()
            .ok_or_else(|| HbotError::invalid(format!("世界书条目 `{key}` 必须是字符串数组")))?
            .trim();
        if !text.is_empty() {
            cleaned.push(Value::String(text.to_owned()));
        }
    }
    target.insert(key.to_owned(), Value::Array(cleaned));
    Ok(())
}

fn set_world_bool(
    target: &mut Map<String, Value>,
    key: &str,
    value: Option<&Value>,
) -> Result<(), HbotError> {
    let value = value
        .and_then(Value::as_bool)
        .ok_or_else(|| HbotError::invalid(format!("世界书条目 `{key}` 必须是布尔值")))?;
    target.insert(key.to_owned(), Value::Bool(value));
    Ok(())
}

fn world_integer(value: Option<&Value>, label: &str) -> Result<i64, HbotError> {
    value
        .and_then(Value::as_i64)
        .ok_or_else(|| HbotError::invalid(format!("世界书条目 `{label}` 必须是整数")))
}

fn world_integer_or(value: Option<&Value>, label: &str, fallback: i64) -> Result<i64, HbotError> {
    match value {
        None => Ok(fallback),
        Some(value) => world_integer(Some(value), label),
    }
}

fn world_optional_integer(value: &Value, label: &str) -> Result<i64, HbotError> {
    value
        .as_i64()
        .ok_or_else(|| HbotError::invalid(format!("世界书条目 `{label}` 必须是整数")))
}

fn world_number_or(value: Option<&Value>, label: &str, fallback: f64) -> Result<f64, HbotError> {
    match value {
        None => Ok(fallback),
        Some(value) => value
            .as_f64()
            .ok_or_else(|| HbotError::invalid(format!("世界书条目 `{label}` 必须是数字"))),
    }
}

fn save_config_section(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<Option<String>, HbotError> {
    let path = sidecar_path(root, bot_id);
    check_hash(&path, base_hash)?;
    let backup = snapshot_files(
        workspace,
        root,
        bot_id,
        BotRoleplaySection::Config.as_str(),
        &[path],
        now,
    )?;
    save_config_checked(workspace, root, bot_id, patch, base_hash, now)?;
    Ok(backup)
}

fn save_variables_section(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<Option<String>, HbotError> {
    let object = patch
        .as_object()
        .ok_or_else(|| HbotError::invalid("变量保存必须是 {chat, global} JSON 对象"))?;
    let chat = variables_map(object.get("chat"), "chat")?;
    let global = variables_map(object.get("global"), "global")?;
    let variables = VariableStore { chat, global };
    let path = variables_path(root, bot_id);
    check_hash(&path, base_hash)?;
    let backup = snapshot_files(
        workspace,
        root,
        bot_id,
        BotRoleplaySection::Variables.as_str(),
        &[path],
        now,
    )?;
    let text = serde_json::to_string_pretty(&variables)
        .map_err(|error| HbotError::internal(format!("序列化变量失败：{error}")))?;
    let relative = format!(".hbot/roleplay/{bot_id}.vars.json");
    workspace.write_internal_file(Path::new(&relative), &format!("{text}\n"), base_hash)?;
    Ok(backup)
}

fn save_memory_section(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    patch: &Value,
    base_hash: Option<&str>,
    now: Timestamp,
) -> Result<Option<String>, HbotError> {
    let object = patch
        .as_object()
        .ok_or_else(|| HbotError::invalid("记忆保存必须是 JSON 对象"))?;
    let action = object
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    let mut store = load_memory(root, bot_id)?;
    match action {
        "add" => {
            let text = required_text(object.get("text"), "新增记忆必须给 text")?;
            let importance = importance_of(object.get("importance"), DEFAULT_IMPORTANCE)?;
            let tags = tags_of(object.get("tags"))?;
            store
                .add(&text, importance, tags, now.unix_millis())
                .ok_or_else(|| HbotError::invalid("记忆正文不能为空"))?;
        }
        "update" => {
            let id = required_text(object.get("id"), "更新记忆必须给 id")?;
            let text = required_text(object.get("text"), "更新记忆必须给 text")?;
            let importance = importance_of(object.get("importance"), DEFAULT_IMPORTANCE)?;
            let tags = tags_of(object.get("tags"))?;
            let record = store
                .records
                .iter_mut()
                .find(|record| record.id == id)
                .ok_or_else(|| HbotError::invalid(format!("找不到记忆 `{id}`")))?;
            record.text = truncate_chars(text.trim(), MAX_TEXT_CHARS);
            if record.text.is_empty() {
                return Err(HbotError::invalid("记忆正文不能为空"));
            }
            record.importance = importance;
            record.tags = tags;
            record.updated_at_ms = now.unix_millis();
        }
        "delete" => {
            let id = required_text(object.get("id"), "删除记忆必须给 id")?;
            if !store.remove(&id) {
                return Err(HbotError::invalid(format!("找不到记忆 `{id}`")));
            }
        }
        _ => {
            return Err(HbotError::invalid(
                "记忆 action 只支持 add / update / delete",
            ));
        }
    }
    let path = memory_path(root, bot_id);
    check_hash(&path, base_hash)?;
    let backup = snapshot_files(
        workspace,
        root,
        bot_id,
        BotRoleplaySection::Memory.as_str(),
        &[path],
        now,
    )?;
    let text = serde_json::to_string_pretty(&store)
        .map_err(|error| HbotError::internal(format!("序列化记忆失败：{error}")))?;
    let relative = format!(".hbot/roleplay/{bot_id}/memory.json");
    workspace.write_internal_file(Path::new(&relative), &format!("{text}\n"), base_hash)?;
    Ok(backup)
}

/// 列出当前 Bot 的备份；坏清单跳过，不让一份旧备份拖垮整个面板。
pub fn list_backups(root: &Path, bot_id: BotId) -> Result<BotRoleplayBackupList, HbotError> {
    let dir = backup_dir(root, bot_id);
    let mut backups = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(BotRoleplayBackupList {
                backup_root: backup_dir_relative(bot_id),
                backups,
            });
        }
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "读取备份目录失败（{}）：{error}",
                dir.display()
            )));
        }
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let manifest = match read_manifest(&entry.path()) {
            Ok(Some(manifest)) => manifest,
            Ok(None) => continue,
            Err(error) => {
                tracing::warn!(path = %entry.path().display(), %error, "跳过损坏的角色扮演备份");
                continue;
            }
        };
        if manifest.bot_id != bot_id {
            continue;
        }
        backups.push(BotRoleplayBackupView {
            id: manifest.id,
            created_at_ms: manifest.created_at_ms,
            section: manifest.section,
            files: manifest.files.into_iter().map(|file| file.path).collect(),
        });
    }
    backups.sort_by(|left, right| {
        right
            .created_at_ms
            .cmp(&left.created_at_ms)
            .then_with(|| right.id.cmp(&left.id))
    });
    backups.truncate(BACKUP_KEEP + TURN_BACKUP_KEEP);
    Ok(BotRoleplayBackupList {
        backup_root: backup_dir_relative(bot_id),
        backups,
    })
}

/// 恢复一份备份；恢复前先给当前目标文件留快照。
pub fn restore(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    backup_id: &str,
    now: Timestamp,
) -> Result<BotRoleplaySaveResult, HbotError> {
    ensure_same_project(workspace, root)?;
    let id = backup_id.trim();
    if id.is_empty()
        || !id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(HbotError::invalid("backupId 只允许字母、数字、- 和 _"));
    }
    let dir = backup_dir(root, bot_id).join(id);
    let manifest =
        read_manifest(&dir)?.ok_or_else(|| HbotError::invalid(format!("找不到备份 `{id}`")))?;
    if manifest.bot_id != bot_id {
        return Err(HbotError::denied("备份不属于当前 Bot，已拒绝恢复"));
    }
    let mut targets = Vec::new();
    let mut contents = Vec::new();
    for file in &manifest.files {
        validate_relative(&file.path)?;
        let backup_file = dir.join("files").join(&file.path);
        let text = std::fs::read_to_string(&backup_file).map_err(|error| {
            HbotError::invalid(format!(
                "备份文件读取失败（{}）：{error}",
                backup_file.display()
            ))
        })?;
        targets.push(root.join(&file.path));
        contents.push((file.path.clone(), text));
    }
    let current_backup = snapshot_files(workspace, root, bot_id, "restore", &targets, now)?;
    for (relative, text) in contents {
        workspace.write_internal_file(Path::new(&relative), &text, None)?;
    }
    Ok(BotRoleplaySaveResult {
        view: view(root, bot_id, now)?,
        backup_path: current_backup,
    })
}

fn card_field_object(raw: &mut Value) -> Result<&mut Map<String, Value>, HbotError> {
    let data_is_object = raw.get("data").is_some_and(Value::is_object);
    if data_is_object {
        raw.get_mut("data")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| HbotError::internal("角色卡 data 不是对象"))
    } else {
        raw.as_object_mut()
            .ok_or_else(|| HbotError::invalid("角色卡 JSON 顶层必须是对象"))
    }
}

fn set_string(target: &mut Map<String, Value>, key: &str, value: &Value) -> Result<(), HbotError> {
    let text = value
        .as_str()
        .ok_or_else(|| HbotError::invalid(format!("角色卡字段 `{key}` 必须是字符串")))?;
    target.insert(key.to_owned(), Value::String(text.to_owned()));
    Ok(())
}

fn set_string_list(
    target: &mut Map<String, Value>,
    key: &str,
    value: &Value,
) -> Result<(), HbotError> {
    let items = value
        .as_array()
        .ok_or_else(|| HbotError::invalid(format!("角色卡字段 `{key}` 必须是字符串数组")))?;
    let mut cleaned = Vec::new();
    for item in items {
        let text = item
            .as_str()
            .ok_or_else(|| HbotError::invalid(format!("角色卡字段 `{key}` 必须是字符串数组")))?;
        if !text.trim().is_empty() {
            cleaned.push(Value::String(text.to_owned()));
        }
    }
    target.insert(key.to_owned(), Value::Array(cleaned));
    Ok(())
}

fn variables_map(value: Option<&Value>, name: &str) -> Result<BTreeMap<String, Value>, HbotError> {
    let object = value
        .and_then(Value::as_object)
        .ok_or_else(|| HbotError::invalid(format!("变量 `{name}` 必须是 JSON 对象")))?;
    let mut map = BTreeMap::new();
    for (key, value) in object {
        let key = key.trim();
        if key.is_empty() {
            return Err(HbotError::invalid("变量名不能为空"));
        }
        map.insert(key.to_owned(), value.clone());
    }
    Ok(map)
}

fn required_text(value: Option<&Value>, message: &str) -> Result<String, HbotError> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| HbotError::invalid(message))
}

fn importance_of(value: Option<&Value>, fallback: u8) -> Result<u8, HbotError> {
    match value {
        None | Some(Value::Null) => Ok(fallback),
        Some(value) => value
            .as_u64()
            .map(|value| u8::try_from(value).unwrap_or(100).clamp(1, 100))
            .ok_or_else(|| HbotError::invalid("记忆 importance 必须是 1–100 的整数")),
    }
}

fn tags_of(value: Option<&Value>) -> Result<Vec<String>, HbotError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.is_null() {
        return Ok(Vec::new());
    }
    let tags = value
        .as_array()
        .ok_or_else(|| HbotError::invalid("记忆 tags 必须是字符串数组"))?;
    let mut out = Vec::new();
    for tag in tags {
        let tag = tag
            .as_str()
            .ok_or_else(|| HbotError::invalid("记忆 tags 必须是字符串数组"))?
            .trim();
        if !tag.is_empty() && !out.iter().any(|existing| existing == tag) {
            out.push(tag.to_owned());
        }
    }
    Ok(out)
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    text.chars().take(max).collect()
}

fn check_hash(path: &Path, expected: Option<&str>) -> Result<(), HbotError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    match file_hash(path)? {
        Some(actual) if actual.eq_ignore_ascii_case(expected) => Ok(()),
        Some(_) => Err(HbotError::conflict(
            "目标文件在编辑期间被外部修改，已拒绝覆盖；请刷新后再保存",
        )),
        None => Err(HbotError::conflict(
            "目标文件在编辑期间被删除，已拒绝保存；请刷新后再编辑",
        )),
    }
}

fn snapshot_files(
    workspace: &Workspace,
    root: &Path,
    bot_id: BotId,
    section: &str,
    paths: &[PathBuf],
    now: Timestamp,
) -> Result<Option<String>, HbotError> {
    let mut existing = Vec::new();
    for path in paths {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let relative = relative_path(root, path)?;
                existing.push((relative, text));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(HbotError::invalid(format!(
                    "读取待备份文件失败（{}）：{error}",
                    path.display()
                )));
            }
        }
    }
    if existing.is_empty() {
        return Ok(None);
    }
    let id = format!(
        "{}-{}",
        now.unix_millis(),
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let relative_dir = format!("{BACKUP_ROOT}/{bot_id}/{id}");
    let mut files = Vec::new();
    for (relative, text) in &existing {
        let backup_file = format!("{relative_dir}/files/{relative}");
        workspace.write_internal_file(Path::new(&backup_file), text, None)?;
        files.push(BackupFile {
            path: relative.clone(),
            hash: blake3::hash(text.as_bytes()).to_hex().to_string(),
        });
    }
    let manifest = BackupManifest {
        id: id.clone(),
        bot_id,
        created_at_ms: now.unix_millis(),
        section: section.to_owned(),
        files,
    };
    let text = serde_json::to_string_pretty(&manifest)
        .map_err(|error| HbotError::internal(format!("序列化备份清单失败：{error}")))?;
    workspace.write_internal_file(
        Path::new(&format!("{relative_dir}/manifest.json")),
        &format!("{text}\n"),
        None,
    )?;
    prune_backups(root, bot_id);
    Ok(Some(relative_dir))
}

fn prune_backups(root: &Path, bot_id: BotId) {
    let dir = backup_dir(root, bot_id);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    dirs.sort_by(|left, right| right.file_name().cmp(&left.file_name()));
    // 逐轮快照和编辑快照分开限额：聊天多了不能把手工保存前的证据挤掉。
    let mut kept_turn = 0usize;
    let mut kept_other = 0usize;
    for dir in dirs {
        let section = read_manifest(&dir)
            .ok()
            .flatten()
            .map_or_else(String::new, |manifest| manifest.section);
        let keep = if section == "turn" {
            kept_turn += 1;
            kept_turn <= TURN_BACKUP_KEEP
        } else {
            kept_other += 1;
            kept_other <= BACKUP_KEEP
        };
        if keep {
            continue;
        }
        if let Err(error) = std::fs::remove_dir_all(&dir) {
            tracing::warn!(path = %dir.display(), %error, "清理旧角色扮演备份失败");
        }
    }
}

fn read_manifest(dir: &Path) -> Result<Option<BackupManifest>, HbotError> {
    let path = dir.join("manifest.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(HbotError::invalid(format!(
                "备份清单读取失败（{}）：{error}",
                path.display()
            )));
        }
    };
    serde_json::from_str(&text).map(Some).map_err(|error| {
        HbotError::invalid(format!(
            "备份清单 JSON 不合法（{}）：{error}",
            path.display()
        ))
    })
}

fn backup_dir(root: &Path, bot_id: BotId) -> PathBuf {
    root.join(BACKUP_ROOT).join(bot_id.to_string())
}

fn backup_dir_relative(bot_id: BotId) -> String {
    format!("{BACKUP_ROOT}/{bot_id}")
}

fn relative_path(root: &Path, path: &Path) -> Result<String, HbotError> {
    let root = root
        .canonicalize()
        .map_err(|error| HbotError::invalid(format!("项目根不可用，不能生成备份路径：{error}")))?;
    let path = path.canonicalize().map_err(|error| {
        HbotError::invalid(format!("写入目标不可用，不能生成备份路径：{error}"))
    })?;
    let relative = path.strip_prefix(&root).map_err(|_| {
        HbotError::denied(format!(
            "写入目标 `{}` 不在当前项目根内，已拒绝",
            path.display()
        ))
    })?;
    let text = relative.to_string_lossy().replace('\\', "/");
    validate_relative(&text)?;
    Ok(text)
}

fn validate_relative(path: &str) -> Result<(), HbotError> {
    let candidate = Path::new(path);
    if candidate.is_absolute()
        || candidate.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(HbotError::denied(format!(
            "备份路径必须是项目内相对路径，收到 `{path}`"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbot_roleplay::MemoryStore;
    use serde_json::json;
    use uuid::Uuid;

    fn project() -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("hbot-roleplay-edit-{}", Uuid::new_v4()));
        let root = base.join("project");
        std::fs::create_dir_all(root.join(super::super::CONFIG_DIR)).unwrap();
        (base, root)
    }

    fn bot() -> BotId {
        BotId::from_uuid(Uuid::from_u128(11))
    }

    fn write_card(root: &Path) -> PathBuf {
        let path = root.join("cards").join("al.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            serde_json::to_vec(&json!({
                "spec": "chara_card_v2",
                "data": {
                    "name": "阿尔",
                    "description": "旧描述",
                    "first_mes": "灯还亮着。",
                    "extensions": {"keep": true}
                }
            }))
            .unwrap(),
        )
        .unwrap();
        path
    }

    fn write_config(root: &Path) {
        let path = root
            .join(super::super::CONFIG_DIR)
            .join(format!("{}.json", bot()));
        std::fs::write(
            path,
            serde_json::to_vec(&json!({"character": "cards/al.json"})).unwrap(),
        )
        .unwrap();
    }

    fn world_entry(index: Option<u32>, comment: &str, content: &str) -> Value {
        json!({
            "index": index,
            "keys": ["港口"],
            "secondaryKeys": [],
            "comment": comment,
            "content": content,
            "enabled": true,
            "constant": false,
            "selectiveLogic": 0,
            "insertionOrder": 10,
            "position": "before_char",
            "depth": 0,
            "scanDepth": null,
            "sticky": 0,
            "cooldown": 0,
            "delay": 0,
            "role": "system",
            "probability": 100,
            "caseSensitive": false,
            "matchWholeWords": false,
            "useRegex": false,
            "group": "",
            "groupWeight": 100.0
        })
    }

    fn now() -> Timestamp {
        Timestamp::from_unix_millis(1_800_000_000_000)
    }

    #[test]
    fn create_first_card_writes_v2_json_and_config_then_reads_active() {
        let (base, root) = project();
        let workspace = Workspace::open(root.clone()).unwrap();
        let draft = BotRoleplayCardDraft {
            name: "灰湾守灯人".to_owned(),
            description: "在港口尽头守着一盏旧灯。".to_owned(),
            first_mes: "灯还亮着。".to_owned(),
            tags: vec!["港口".to_owned(), "  ".to_owned()],
            ..BotRoleplayCardDraft::default()
        };
        let result = create_card(&workspace, &root, bot(), &draft, None, now()).unwrap();

        let card = result.view.card.expect("创建后应读到角色卡");
        assert_eq!(card.name, "灰湾守灯人");
        assert_eq!(card.first_mes, "灯还亮着。");
        assert_eq!(card.tags, vec!["港口"]);
        assert!(result.view.active);
        assert_eq!(result.view.origin.as_deref(), Some("sidecar"));
        assert!(result.view.settings.unwrap().armor, "新配置默认启用护甲");
        assert!(result.backup_path.is_none(), "没有旧配置文件时不产生备份");

        let config = read_config(&root, bot()).unwrap().expect("应写配置");
        assert_eq!(config["character"], "cards/灰湾守灯人.json");
        let raw: Value =
            serde_json::from_slice(&std::fs::read(root.join("cards/灰湾守灯人.json")).unwrap())
                .unwrap();
        assert_eq!(raw["spec"], "chara_card_v2");
        assert_eq!(raw["data"]["name"], "灰湾守灯人");
        assert_eq!(raw["data"]["first_mes"], "灯还亮着。");
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn create_first_card_refuses_existing_card_and_removes_orphan_on_conflict() {
        let (base, root) = project();
        let workspace = Workspace::open(root.clone()).unwrap();
        let draft = BotRoleplayCardDraft {
            name: "阿尔".to_owned(),
            description: "新描述".to_owned(),
            first_mes: "开场".to_owned(),
            ..BotRoleplayCardDraft::default()
        };
        create_card(&workspace, &root, bot(), &draft, None, now()).unwrap();
        let error = create_card(&workspace, &root, bot(), &draft, None, now()).unwrap_err();
        assert!(error.to_string().contains("已经有可用角色卡"));

        let (second_base, second_root) = project();
        let second_workspace = Workspace::open(second_root.clone()).unwrap();
        let config_path = second_root
            .join(super::super::CONFIG_DIR)
            .join(format!("{}.json", bot()));
        std::fs::write(&config_path, "{\"user_name\":\"旧用户\"}").unwrap();
        let error = create_card(
            &second_workspace,
            &second_root,
            bot(),
            &draft,
            Some("not-the-real-hash"),
            now(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("外部修改"));
        assert!(
            !second_root.join("cards/阿尔.json").exists(),
            "配置冲突时不能留下刚写的孤儿卡"
        );
        std::fs::remove_dir_all(base).ok();
        std::fs::remove_dir_all(second_base).ok();
    }

    #[test]
    fn card_save_preserves_unknown_fields_and_restores_a_backup() {
        let (base, root) = project();
        let card_path = write_card(&root);
        write_config(&root);
        let workspace = Workspace::open(root.clone()).unwrap();
        let before = view(&root, bot(), now()).unwrap();
        let result = save_section(
            &workspace,
            &root,
            bot(),
            BotRoleplaySection::Card,
            &json!({"description": "新描述"}),
            before.card_hash.as_deref(),
            now(),
        )
        .unwrap();

        let saved: Value = serde_json::from_slice(&std::fs::read(&card_path).unwrap()).unwrap();
        assert_eq!(saved["data"]["description"], "新描述");
        assert_eq!(saved["data"]["extensions"]["keep"], true);
        assert_eq!(saved["data"]["name"], "阿尔");
        assert_eq!(
            result.view.card.expect("保存后仍有角色卡").description,
            "新描述"
        );
        assert!(result.backup_path.is_some(), "覆盖已有卡片前必须留快照");

        let backups = list_backups(&root, bot()).unwrap();
        assert_eq!(backups.backups.len(), 1);
        let restored = restore(&workspace, &root, bot(), &backups.backups[0].id, now()).unwrap();
        assert_eq!(
            restored.view.card.expect("恢复后仍有角色卡").description,
            "旧描述"
        );
        assert!(
            restored.backup_path.is_some(),
            "恢复前还要给当前文件留一份快照"
        );
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn world_save_edits_card_book_preserves_unknown_fields() {
        let (base, root) = project();
        let card_path = root.join("cards").join("al.json");
        std::fs::create_dir_all(card_path.parent().unwrap()).unwrap();
        std::fs::write(
            &card_path,
            serde_json::to_vec(&json!({
                "spec": "chara_card_v2",
                "data": {
                    "name": "阿尔",
                    "first_mes": "灯还亮着。",
                    "extensions": {"keep": true},
                    "character_book": {
                        "entries": [{
                            "keys": ["港口"],
                            "content": "旧正文",
                            "comment": "旧条目",
                            "x-keep": "未知字段"
                        }]
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();
        write_config(&root);
        let workspace = Workspace::open(root.clone()).unwrap();
        let before = view(&root, bot(), now()).unwrap();
        let source = before
            .world_book
            .as_ref()
            .and_then(|book| book.sources.iter().find(|source| source.kind == "card"))
            .expect("应有角色卡内嵌世界书来源");
        assert_eq!(source.entries.len(), 1);
        assert!(source.editable);

        let mut first = world_entry(Some(0), "灰湾", "新正文");
        first["enabled"] = json!(false);
        first["insertionOrder"] = json!(7);
        let patch = json!({
            "source": "card",
            "entries": [first, world_entry(None, "钟楼", "钟楼在城北。")]
        });
        let saved = save_section(
            &workspace,
            &root,
            bot(),
            BotRoleplaySection::World,
            &patch,
            Some(&source.hash),
            now(),
        )
        .unwrap();

        let raw: Value = serde_json::from_slice(&std::fs::read(&card_path).unwrap()).unwrap();
        assert_eq!(raw["data"]["extensions"]["keep"], true);
        let entries = raw["data"]["character_book"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["x-keep"], "未知字段");
        assert_eq!(entries[0]["content"], "新正文");
        assert_eq!(entries[0]["enabled"], false);
        assert_eq!(entries[1]["content"], "钟楼在城北。");
        assert!(saved.backup_path.is_some());
        assert_eq!(
            saved.view.world_book.as_ref().unwrap().sources[0]
                .entries
                .len(),
            2
        );
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn world_save_edits_external_book_without_touching_card() {
        let (base, root) = project();
        let card_path = write_card(&root);
        let card_before = std::fs::read(&card_path).unwrap();
        let world_path = root.join("world").join("lore.json");
        std::fs::create_dir_all(world_path.parent().unwrap()).unwrap();
        std::fs::write(
            &world_path,
            serde_json::to_vec(&json!({
                "meta": {"keep": true},
                "entries": [{"keys": ["雾"], "content": "旧雾"}]
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.join(super::super::CONFIG_DIR)
                .join(format!("{}.json", bot())),
            serde_json::to_vec(&json!({
                "character": "cards/al.json",
                "world": "world/lore.json"
            }))
            .unwrap(),
        )
        .unwrap();
        let workspace = Workspace::open(root.clone()).unwrap();
        let before = view(&root, bot(), now()).unwrap();
        let sources = &before.world_book.as_ref().unwrap().sources;
        assert_eq!(sources.len(), 2);
        let external = sources
            .iter()
            .find(|source| source.kind == "external")
            .expect("应有外挂世界书来源");
        let patch = json!({
            "source": "external",
            "entries": [
                world_entry(Some(0), "雾港", "新雾"),
                world_entry(None, "钟楼", "钟楼在城北。")
            ]
        });
        save_section(
            &workspace,
            &root,
            bot(),
            BotRoleplaySection::World,
            &patch,
            Some(&external.hash),
            now(),
        )
        .unwrap();

        let raw: Value = serde_json::from_slice(&std::fs::read(&world_path).unwrap()).unwrap();
        assert_eq!(raw["meta"]["keep"], true);
        assert_eq!(raw["entries"].as_array().unwrap().len(), 2);
        assert_eq!(raw["entries"][0]["content"], "新雾");
        assert_eq!(
            std::fs::read(&card_path).unwrap(),
            card_before,
            "保存外挂世界书不能改角色卡"
        );
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn world_save_rejects_stale_hash_and_unknown_source() {
        let (base, root) = project();
        let card_path = root.join("cards").join("al.json");
        std::fs::create_dir_all(card_path.parent().unwrap()).unwrap();
        std::fs::write(
            &card_path,
            r#"{"data":{"name":"阿尔","first_mes":"灯","character_book":{"entries":[{"keys":["港口"],"content":"旧"}]}}}"#,
        )
        .unwrap();
        write_config(&root);
        let workspace = Workspace::open(root.clone()).unwrap();
        let before = view(&root, bot(), now()).unwrap();
        let source = before
            .world_book
            .as_ref()
            .and_then(|book| book.sources.iter().find(|source| source.kind == "card"))
            .unwrap();
        std::fs::write(
            &card_path,
            r#"{"data":{"name":"外部改过","first_mes":"灯","character_book":{"entries":[]}}}"#,
        )
        .unwrap();
        let error = save_section(
            &workspace,
            &root,
            bot(),
            BotRoleplaySection::World,
            &json!({"source": "card", "entries": []}),
            Some(&source.hash),
            now(),
        )
        .unwrap_err();
        assert_eq!(error.code(), -32003);

        let error = save_section(
            &workspace,
            &root,
            bot(),
            BotRoleplaySection::World,
            &json!({"source": "elsewhere", "entries": []}),
            None,
            now(),
        )
        .unwrap_err();
        assert_eq!(error.code(), -32002);
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn stale_card_hash_is_a_conflict_and_does_not_overwrite() {
        let (base, root) = project();
        let card_path = write_card(&root);
        write_config(&root);
        let workspace = Workspace::open(root.clone()).unwrap();
        let before = view(&root, bot(), now()).unwrap();
        std::fs::write(
            &card_path,
            r#"{"data":{"name":"外部改过","description":"外部","first_mes":"x"}}"#.as_bytes(),
        )
        .unwrap();
        let error = save_section(
            &workspace,
            &root,
            bot(),
            BotRoleplaySection::Card,
            &json!({"description": "新描述"}),
            before.card_hash.as_deref(),
            now(),
        )
        .unwrap_err();
        assert_eq!(error.code(), -32003);
        let saved: Value = serde_json::from_slice(&std::fs::read(&card_path).unwrap()).unwrap();
        assert_eq!(saved["data"]["name"], "外部改过");
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn variables_and_memory_save_round_trip_and_stay_in_one_project() {
        let (base_a, root_a) = project();
        write_card(&root_a);
        write_config(&root_a);
        let workspace_a = Workspace::open(root_a.clone()).unwrap();
        let before = view(&root_a, bot(), now()).unwrap();
        let variables = save_section(
            &workspace_a,
            &root_a,
            bot(),
            BotRoleplaySection::Variables,
            &json!({"chat": {"hp": 13}, "global": {"day": 4}}),
            before.variables_hash.as_deref(),
            now(),
        )
        .unwrap();
        assert_eq!(variables.view.variables.chat["hp"], 13);
        assert_eq!(variables.view.variables.global["day"], 4);
        assert!(
            variables.backup_path.is_none(),
            "第一次写新文件没有旧内容可备份"
        );

        let added = save_section(
            &workspace_a,
            &root_a,
            bot(),
            BotRoleplaySection::Memory,
            &json!({"action": "add", "text": "钟楼的钥匙在第三块砖下面。", "importance": 80, "tags": ["线索"]}),
            variables.view.memory_hash.as_deref(),
            now(),
        )
        .unwrap();
        assert_eq!(added.view.memory_count, 1);
        assert!(added.backup_path.is_none());

        let updated = save_section(
            &workspace_a,
            &root_a,
            bot(),
            BotRoleplaySection::Memory,
            &json!({
                "action": "update",
                "id": added.view.memories[0].id,
                "text": "钟楼的钥匙已经取走。",
                "importance": 90,
                "tags": ["已解决"]
            }),
            added.view.memory_hash.as_deref(),
            now(),
        )
        .unwrap();
        assert_eq!(updated.view.memories[0].text, "钟楼的钥匙已经取走。");
        assert_eq!(updated.view.memories[0].importance, 90);
        assert!(updated.backup_path.is_some(), "覆盖旧记忆前必须留快照");

        let deleted = save_section(
            &workspace_a,
            &root_a,
            bot(),
            BotRoleplaySection::Memory,
            &json!({"action": "delete", "id": updated.view.memories[0].id}),
            updated.view.memory_hash.as_deref(),
            now(),
        )
        .unwrap();
        assert_eq!(deleted.view.memory_count, 0);

        let (base_b, root_b) = project();
        write_card(&root_b);
        write_config(&root_b);
        let view_b = view(&root_b, bot(), now()).unwrap();
        assert_eq!(view_b.variables.chat_count, 0);
        assert_eq!(view_b.memory_count, 0);
        std::fs::remove_dir_all(base_a).ok();
        std::fs::remove_dir_all(base_b).ok();
    }

    #[test]
    fn view_exposes_editable_settings_and_file_hashes() {
        let (base, root) = project();
        write_card(&root);
        write_config(&root);
        let workspace = Workspace::open(root.clone()).unwrap();
        let mut memory = MemoryStore::default();
        memory.add("旧记忆", 30, vec![], 1_000).unwrap();
        super::super::save_memory(&workspace, &root, bot(), &memory).unwrap();
        let view = view(&root, bot(), now()).unwrap();
        let settings = view.settings.expect("活动角色卡应有设置");
        assert!(settings.enabled);
        assert_eq!(settings.user_name, "用户");
        assert_eq!(settings.utc_offset_minutes, 480);
        assert!(view.config_hash.is_some());
        assert!(view.card_hash.is_some());
        assert!(view.memory_hash.is_some());
        assert!(view.variables_hash.is_none());
        std::fs::remove_dir_all(base).ok();
    }
}
