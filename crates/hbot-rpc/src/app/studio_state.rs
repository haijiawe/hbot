//! 工坊工作面持久化（`.hbot/studio.json`）。
//!
//! 只保存“上次停留在哪个工作面”这类 UI 状态，不保存项目真相：清单、Bot 配置、
//! 发布版本仍各有唯一真源。文件不存在不是错误，读取时回落到 `workbench`；文件损坏
//! 时同样回落，但把错误带回读模型，界面可以提示而不是白屏。
//!
//! 写路径与 `bots.json` 同一套纪律：读 JSON → 只改 `surface` → 原子写；未知字段保留，
//! `baseHash` 非空时拒绝覆盖外部改动。

use std::path::{Component, Path};

use hbot_core::HbotError;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::dto::{StudioArtifactItem, StudioCheckItem, StudioLimitItem, StudioPlanItem};

/// 工作室状态文件（项目内相对路径）。
pub const STUDIO_FILE: &str = ".hbot/studio.json";

/// 合法工作面。与前端 `StudioSurface` 一一对应；未知值一律 -32002，不静默降档。
pub const SURFACES: [&str; 13] = [
    "blueprint",
    "roleplay",
    "workbench",
    "capability",
    "channels",
    "conversations",
    "players",
    "settings",
    "orchestration",
    "evaluation",
    "release",
    "observe",
    "engineering",
];

/// 默认工作面。
pub const DEFAULT_SURFACE: &str = "workbench";

/// 读模型：规范化后的工作面 + 文件哈希 + 读取错误。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StudioState {
    /// 规范化后的工作面；缺失/损坏时为 `workbench`。
    pub surface: String,
    /// 文件内容哈希；文件不存在时为 `None`。
    pub hash: Option<String>,
    /// 读取/解析错误；成功或文件不存在时为 `None`。
    pub error: Option<String>,
    /// 项目简述；缺失时为空串。
    pub brief: String,
    /// 验收标准；缺失时为空串。
    pub success: String,
    /// 项目版本说明；缺失时为空串。
    pub version: String,
    /// 渠道说明；缺失时为空数组。
    pub channels: Vec<String>,
    /// 项目预算说明；缺失时为空数组。
    pub limits: Vec<StudioLimitItem>,
    /// 项目策略说明；缺失时为空串。
    pub policy: String,
    /// 计划步骤；缺失时为空数组。
    pub plan: Vec<StudioPlanItem>,
    /// 制品登记；缺失时为空数组。
    pub artifacts: Vec<StudioArtifactItem>,
    /// 检查项；缺失时为空数组。
    pub checks: Vec<StudioCheckItem>,
}

/// `studio_project_set` 的一批“只改给出的字段”的补丁。
///
/// `None` 表示不动；`Some` 表示整份替换（数组不是增量追加）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectPatch {
    pub brief: Option<String>,
    pub success: Option<String>,
    pub version: Option<String>,
    pub channels: Option<Vec<String>>,
    pub limits: Option<Vec<StudioLimitItem>>,
    pub policy: Option<String>,
    pub plan: Option<Vec<StudioPlanItem>>,
    pub artifacts: Option<Vec<StudioArtifactItem>>,
    pub checks: Option<Vec<StudioCheckItem>>,
}

/// 字段上限；UI 先提示，后端仍按这一份拒绝。
const MAX_BRIEF: usize = 2000;
const MAX_SUCCESS: usize = 2000;
const MAX_VERSION: usize = 64;
const MAX_CHANNELS: usize = 12;
const MAX_CHANNEL_LEN: usize = 64;
const MAX_LIMITS: usize = 24;
const MAX_LIMIT_KEY: usize = 64;
const MAX_LIMIT_VALUE: usize = 256;
const MAX_POLICY: usize = 4000;
const MAX_PLAN_ITEMS: usize = 200;
const MAX_PLAN_ID: usize = 64;
const MAX_PLAN_TITLE: usize = 200;
const MAX_PLAN_NOTE: usize = 1000;
const MAX_ARTIFACTS: usize = 200;
const MAX_ARTIFACT_ID: usize = 64;
const MAX_ARTIFACT_PATH: usize = 500;
const MAX_ARTIFACT_KIND: usize = 32;
const MAX_ARTIFACT_NOTE: usize = 1000;
const MAX_CHECKS: usize = 200;
const MAX_CHECK_ID: usize = 64;
const MAX_CHECK_NAME: usize = 200;
const MAX_CHECK_DETAIL: usize = 2000;

fn fallback(hash: Option<String>, error: Option<String>) -> StudioState {
    StudioState {
        surface: DEFAULT_SURFACE.to_owned(),
        hash,
        error,
        ..StudioState::default()
    }
}

fn push_error(errors: &mut Vec<String>, field: &str, message: impl std::fmt::Display) {
    errors.push(format!("{field}: {message}"));
}

fn string_field(value: &Value, key: &str, max: usize, errors: &mut Vec<String>) -> String {
    match value.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => {
            let text = text.trim().to_owned();
            if text.chars().count() > max {
                push_error(errors, key, format!("超过 {max} 字符"));
            }
            text
        }
        Some(_) => {
            push_error(errors, key, "必须是字符串");
            String::new()
        }
    }
}

fn array_field<T: DeserializeOwned>(
    value: &Value,
    key: &str,
    max: usize,
    errors: &mut Vec<String>,
) -> Vec<T> {
    let Some(raw) = value.get(key) else {
        return Vec::new();
    };
    let Some(items) = raw.as_array() else {
        push_error(errors, key, "必须是数组");
        return Vec::new();
    };
    if items.len() > max {
        push_error(errors, key, format!("最多 {max} 项"));
    }
    items
        .iter()
        .take(max)
        .filter_map(|item| match serde_json::from_value::<T>(item.clone()) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                push_error(errors, key, error);
                None
            }
        })
        .collect()
}

fn string_array_field(
    value: &Value,
    key: &str,
    max: usize,
    errors: &mut Vec<String>,
) -> Vec<String> {
    let Some(raw) = value.get(key) else {
        return Vec::new();
    };
    let Some(items) = raw.as_array() else {
        push_error(errors, key, "必须是字符串数组");
        return Vec::new();
    };
    if items.len() > max {
        push_error(errors, key, format!("最多 {max} 项"));
    }
    items
        .iter()
        .take(max)
        .filter_map(|item| match item.as_str() {
            Some(text) => Some(text.trim().to_owned()),
            None => {
                push_error(errors, key, "每一项都必须是非空字符串");
                None
            }
        })
        .collect()
}

impl StudioState {
    fn meta_from(value: &Value, errors: &mut Vec<String>) -> Self {
        let mut limits: Vec<StudioLimitItem> = array_field(value, "limits", MAX_LIMITS, errors);
        for item in &mut limits {
            item.key = item.key.trim().to_owned();
            item.value = item.value.trim().to_owned();
        }

        let mut plan: Vec<StudioPlanItem> = array_field(value, "plan", MAX_PLAN_ITEMS, errors);
        for item in &mut plan {
            item.id = item.id.trim().to_owned();
            item.title = item.title.trim().to_owned();
            item.note = item.note.trim().to_owned();
            item.status = item.status.trim().to_owned();
            if !["todo", "doing", "done", "blocked"].contains(&item.status.as_str()) {
                push_error(errors, "plan.status", format!("`{}` 不合法", item.status));
                item.status = "todo".to_owned();
            }
        }

        let mut artifacts: Vec<StudioArtifactItem> =
            array_field(value, "artifacts", MAX_ARTIFACTS, errors);
        for item in &mut artifacts {
            item.id = item.id.trim().to_owned();
            item.path = item.path.trim().replace('\\', "/");
            item.kind = item.kind.trim().to_owned();
            item.note = item.note.trim().to_owned();
        }

        let mut checks: Vec<StudioCheckItem> = array_field(value, "checks", MAX_CHECKS, errors);
        for item in &mut checks {
            item.id = item.id.trim().to_owned();
            item.name = item.name.trim().to_owned();
            item.status = item.status.trim().to_owned();
            item.detail = item.detail.trim().to_owned();
            if !["unknown", "pass", "fail", "skip"].contains(&item.status.as_str()) {
                push_error(errors, "checks.status", format!("`{}` 不合法", item.status));
                item.status = "unknown".to_owned();
            }
        }

        StudioState {
            brief: string_field(value, "brief", MAX_BRIEF, errors),
            success: string_field(value, "success", MAX_SUCCESS, errors),
            version: string_field(value, "version", MAX_VERSION, errors),
            channels: string_array_field(value, "channels", MAX_CHANNELS, errors),
            limits,
            policy: string_field(value, "policy", MAX_POLICY, errors),
            plan,
            artifacts,
            checks,
            ..StudioState::default()
        }
    }
}

/// 校验并规范化 `studio_project_set` 的补丁；空串保留为“清空”，不静默丢掉。
pub fn normalize_project_patch(patch: ProjectPatch) -> Result<ProjectPatch, HbotError> {
    let brief = patch
        .brief
        .map(|value| limited("brief", value, MAX_BRIEF))
        .transpose()?;
    let success = patch
        .success
        .map(|value| limited("success", value, MAX_SUCCESS))
        .transpose()?;
    let version = patch
        .version
        .map(|value| limited("version", value, MAX_VERSION))
        .transpose()?;
    let policy = patch
        .policy
        .map(|value| limited("policy", value, MAX_POLICY))
        .transpose()?;
    let channels = patch.channels.map(normalize_channels).transpose()?;
    let limits = patch.limits.map(normalize_limits).transpose()?;
    let plan = patch.plan.map(normalize_plan).transpose()?;
    let artifacts = patch.artifacts.map(normalize_artifacts).transpose()?;
    let checks = patch.checks.map(normalize_checks).transpose()?;
    Ok(ProjectPatch {
        brief,
        success,
        version,
        channels,
        limits,
        policy,
        plan,
        artifacts,
        checks,
    })
}

fn limited(field: &str, value: String, max: usize) -> Result<String, HbotError> {
    let value = value.trim().to_owned();
    if value.chars().count() > max {
        return Err(HbotError::invalid(format!("{field} 超过 {max} 字符")));
    }
    Ok(value)
}

fn normalize_channels(channels: Vec<String>) -> Result<Vec<String>, HbotError> {
    if channels.len() > MAX_CHANNELS {
        return Err(HbotError::invalid(format!(
            "channels 最多 {MAX_CHANNELS} 项"
        )));
    }
    let mut normalized = Vec::with_capacity(channels.len());
    let mut seen = std::collections::HashSet::new();
    for channel in channels {
        let channel = channel.trim().to_owned();
        if channel.is_empty() {
            return Err(HbotError::invalid("channels 里不能有空项"));
        }
        if channel.chars().count() > MAX_CHANNEL_LEN {
            return Err(HbotError::invalid(format!(
                "channel `{channel}` 超过 {MAX_CHANNEL_LEN} 字符"
            )));
        }
        if !seen.insert(channel.clone()) {
            return Err(HbotError::invalid(format!("channel `{channel}` 重复")));
        }
        normalized.push(channel);
    }
    Ok(normalized)
}

fn normalize_limits(limits: Vec<StudioLimitItem>) -> Result<Vec<StudioLimitItem>, HbotError> {
    if limits.len() > MAX_LIMITS {
        return Err(HbotError::invalid(format!("limits 最多 {MAX_LIMITS} 行")));
    }
    let mut normalized = Vec::with_capacity(limits.len());
    let mut seen = std::collections::HashSet::new();
    for limit in limits {
        let key = limit.key.trim().to_owned();
        let value = limit.value.trim().to_owned();
        if key.is_empty() {
            return Err(HbotError::invalid("limits 的 key 不能为空"));
        }
        if key.chars().count() > MAX_LIMIT_KEY {
            return Err(HbotError::invalid(format!(
                "limits key `{key}` 超过 {MAX_LIMIT_KEY} 字符"
            )));
        }
        if value.chars().count() > MAX_LIMIT_VALUE {
            return Err(HbotError::invalid(format!(
                "limits `{key}` 的值超过 {MAX_LIMIT_VALUE} 字符"
            )));
        }
        if !seen.insert(key.clone()) {
            return Err(HbotError::invalid(format!("limits key `{key}` 重复")));
        }
        normalized.push(StudioLimitItem { key, value });
    }
    Ok(normalized)
}

fn unique_id(
    seen: &mut std::collections::HashSet<String>,
    id: &str,
    field: &str,
    max: usize,
) -> Result<(), HbotError> {
    if id.is_empty() {
        return Err(HbotError::invalid(format!("{field}.id 不能为空")));
    }
    if id.chars().count() > max {
        return Err(HbotError::invalid(format!("{field}.id 超过 {max} 字符")));
    }
    if !seen.insert(id.to_owned()) {
        return Err(HbotError::invalid(format!("{field}.id `{id}` 重复")));
    }
    Ok(())
}

fn normalize_plan(plan: Vec<StudioPlanItem>) -> Result<Vec<StudioPlanItem>, HbotError> {
    if plan.len() > MAX_PLAN_ITEMS {
        return Err(HbotError::invalid(format!("plan 最多 {MAX_PLAN_ITEMS} 项")));
    }
    let mut normalized = Vec::with_capacity(plan.len());
    let mut seen = std::collections::HashSet::new();
    for item in plan {
        let id = item.id.trim().to_owned();
        let title = item.title.trim().to_owned();
        let note = item.note.trim().to_owned();
        let status = item.status.trim().to_owned();
        unique_id(&mut seen, &id, "plan", MAX_PLAN_ID)?;
        if title.is_empty() {
            return Err(HbotError::invalid("plan.title 不能为空"));
        }
        if title.chars().count() > MAX_PLAN_TITLE {
            return Err(HbotError::invalid(format!(
                "plan.title `{title}` 超过 {MAX_PLAN_TITLE} 字符"
            )));
        }
        if note.chars().count() > MAX_PLAN_NOTE {
            return Err(HbotError::invalid(format!(
                "plan.note 超过 {MAX_PLAN_NOTE} 字符"
            )));
        }
        if !["todo", "doing", "done", "blocked"].contains(&status.as_str()) {
            return Err(HbotError::invalid(format!(
                "plan.status `{status}` 不合法；允许 todo / doing / done / blocked"
            )));
        }
        normalized.push(StudioPlanItem {
            id,
            title,
            status,
            note,
        });
    }
    Ok(normalized)
}

fn normalize_artifacts(
    artifacts: Vec<StudioArtifactItem>,
) -> Result<Vec<StudioArtifactItem>, HbotError> {
    if artifacts.len() > MAX_ARTIFACTS {
        return Err(HbotError::invalid(format!(
            "artifacts 最多 {MAX_ARTIFACTS} 项"
        )));
    }
    let mut normalized = Vec::with_capacity(artifacts.len());
    let mut seen = std::collections::HashSet::new();
    for item in artifacts {
        let id = item.id.trim().to_owned();
        let path = item.path.trim().replace('\\', "/");
        let kind = item.kind.trim().to_owned();
        let note = item.note.trim().to_owned();
        unique_id(&mut seen, &id, "artifacts", MAX_ARTIFACT_ID)?;
        if path.is_empty() || path.chars().count() > MAX_ARTIFACT_PATH {
            return Err(HbotError::invalid(format!(
                "artifacts.path 必须是 1..{MAX_ARTIFACT_PATH} 字符的项目内相对路径"
            )));
        }
        if !is_project_relative(&path) {
            return Err(HbotError::invalid(format!(
                "artifacts.path `{path}` 必须是项目内相对路径（不能是绝对路径或包含 ..）"
            )));
        }
        if kind.chars().count() > MAX_ARTIFACT_KIND {
            return Err(HbotError::invalid(format!(
                "artifacts.kind 超过 {MAX_ARTIFACT_KIND} 字符"
            )));
        }
        if note.chars().count() > MAX_ARTIFACT_NOTE {
            return Err(HbotError::invalid(format!(
                "artifacts.note 超过 {MAX_ARTIFACT_NOTE} 字符"
            )));
        }
        normalized.push(StudioArtifactItem {
            id,
            path,
            kind,
            note,
        });
    }
    Ok(normalized)
}

fn normalize_checks(checks: Vec<StudioCheckItem>) -> Result<Vec<StudioCheckItem>, HbotError> {
    if checks.len() > MAX_CHECKS {
        return Err(HbotError::invalid(format!("checks 最多 {MAX_CHECKS} 项")));
    }
    let mut normalized = Vec::with_capacity(checks.len());
    let mut seen = std::collections::HashSet::new();
    for item in checks {
        let id = item.id.trim().to_owned();
        let name = item.name.trim().to_owned();
        let status = item.status.trim().to_owned();
        let detail = item.detail.trim().to_owned();
        unique_id(&mut seen, &id, "checks", MAX_CHECK_ID)?;
        if name.is_empty() {
            return Err(HbotError::invalid("checks.name 不能为空"));
        }
        if name.chars().count() > MAX_CHECK_NAME {
            return Err(HbotError::invalid(format!(
                "checks.name `{name}` 超过 {MAX_CHECK_NAME} 字符"
            )));
        }
        if !["unknown", "pass", "fail", "skip"].contains(&status.as_str()) {
            return Err(HbotError::invalid(format!(
                "checks.status `{status}` 不合法；允许 unknown / pass / fail / skip"
            )));
        }
        if detail.chars().count() > MAX_CHECK_DETAIL {
            return Err(HbotError::invalid(format!(
                "checks.detail 超过 {MAX_CHECK_DETAIL} 字符"
            )));
        }
        normalized.push(StudioCheckItem {
            id,
            name,
            status,
            detail,
        });
    }
    Ok(normalized)
}

fn is_project_relative(path: &str) -> bool {
    // 这里不能只依赖宿主机的 `Path::is_relative()`：Linux 会把 `C:/secret.txt`
    // 当成普通相对路径。路径在 normalize 时已把 `\` 换成 `/`，所以先按协议
    // 拒绝 Unix 根路径和 Windows 盘符前缀，再交给 `Path` 做组件检查。
    if path.starts_with('/') {
        return false;
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    let path = Path::new(path);
    path.is_relative()
        && !path.as_os_str().is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// 生成写回后的文本：保留未知字段，只覆盖补丁里给出的已知字段。
pub fn with_project(existing: &Value, patch: &ProjectPatch) -> Result<String, HbotError> {
    let mut doc = match existing {
        Value::Object(map) => Value::Object(map.clone()),
        _ => Value::Object(serde_json::Map::new()),
    };
    if let Some(brief) = &patch.brief {
        doc["brief"] = Value::String(brief.clone());
    }
    if let Some(success) = &patch.success {
        doc["success"] = Value::String(success.clone());
    }
    if let Some(version) = &patch.version {
        doc["version"] = Value::String(version.clone());
    }
    if let Some(channels) = &patch.channels {
        doc["channels"] = serde_json::to_value(channels)
            .map_err(|error| HbotError::internal(format!("序列化 channels 失败：{error}")))?;
    }
    if let Some(limits) = &patch.limits {
        doc["limits"] = serde_json::to_value(limits)
            .map_err(|error| HbotError::internal(format!("序列化 limits 失败：{error}")))?;
    }
    if let Some(policy) = &patch.policy {
        doc["policy"] = Value::String(policy.clone());
    }
    if let Some(plan) = &patch.plan {
        doc["plan"] = serde_json::to_value(plan)
            .map_err(|error| HbotError::internal(format!("序列化 plan 失败：{error}")))?;
    }
    if let Some(artifacts) = &patch.artifacts {
        doc["artifacts"] = serde_json::to_value(artifacts)
            .map_err(|error| HbotError::internal(format!("序列化 artifacts 失败：{error}")))?;
    }
    if let Some(checks) = &patch.checks {
        doc["checks"] = serde_json::to_value(checks)
            .map_err(|error| HbotError::internal(format!("序列化 checks 失败：{error}")))?;
    }
    serde_json::to_string_pretty(&doc)
        .map_err(|error| HbotError::internal(format!("序列化 {STUDIO_FILE} 失败：{error}")))
}

/// 读 `.hbot/studio.json`；缺失或损坏都回到默认值，不把项目页变成错误页。
#[must_use]
pub fn read(root: &Path) -> StudioState {
    let path = root.join(STUDIO_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return fallback(None, None);
        }
        Err(error) => {
            return fallback(None, Some(format!("读取 {} 失败：{error}", STUDIO_FILE)));
        }
    };
    let hash = blake3::hash(&bytes).to_hex().to_string();
    let value: Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => {
            return fallback(
                Some(hash),
                Some(format!("{} 不是合法 JSON：{error}", STUDIO_FILE)),
            );
        }
    };
    let mut errors = Vec::new();
    let mut state = StudioState::meta_from(&value, &mut errors);
    state.hash = Some(hash);
    match value.get("surface").and_then(Value::as_str) {
        Some(surface) if SURFACES.contains(&surface) => {
            state.surface = surface.to_owned();
        }
        Some(surface) => {
            state.surface = DEFAULT_SURFACE.to_owned();
            errors.push(format!(
                "surface = `{surface}` 不认识；允许值是 {}",
                SURFACES.join(" / ")
            ));
        }
        None => {
            state.surface = DEFAULT_SURFACE.to_owned();
        }
    }
    if !errors.is_empty() {
        state.error = Some(format!("{}：{}", STUDIO_FILE, errors.join("；")));
    }
    state
}

/// 校验并规范化工作面 id（去首尾空白；大小写必须精确）。
pub fn normalize_surface(surface: &str) -> Result<String, HbotError> {
    let surface = surface.trim();
    if SURFACES.contains(&surface) {
        return Ok(surface.to_owned());
    }
    Err(HbotError::invalid(format!(
        "未知工作面 `{surface}`；允许值是 {}",
        SURFACES.join(" / ")
    )))
}

/// 生成写回后的文本：保留未知字段，只覆盖 `surface`。
pub fn with_surface(existing: &Value, surface: &str) -> Result<String, HbotError> {
    let mut doc = match existing {
        Value::Object(map) => Value::Object(map.clone()),
        _ => Value::Object(serde_json::Map::new()),
    };
    doc["surface"] = Value::String(surface.to_owned());
    serde_json::to_string_pretty(&doc)
        .map_err(|error| HbotError::internal(format!("序列化 {STUDIO_FILE} 失败：{error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("hbot-studio-{}", uuid::Uuid::new_v4()));
        let root = dir.clone();
        std::fs::create_dir_all(&root).expect("temp dir");
        (dir, root)
    }

    #[test]
    fn missing_file_defaults_to_workbench_without_error() {
        let (_dir, root) = temp();
        let state = read(&root);
        assert_eq!(state.surface, DEFAULT_SURFACE);
        assert!(state.hash.is_none());
        assert!(state.error.is_none());
    }

    #[test]
    fn bad_surface_falls_back_and_reports_the_allow_list() {
        let (_dir, root) = temp();
        std::fs::create_dir_all(root.join(".hbot")).expect("mkdir");
        std::fs::write(root.join(STUDIO_FILE), r#"{"surface":"canvas"}"#).expect("write");
        let state = read(&root);
        assert_eq!(state.surface, DEFAULT_SURFACE);
        assert!(state.hash.is_some());
        let error = state.error.expect("必须报错误");
        assert!(error.contains("canvas"));
        assert!(error.contains("workbench"));
    }

    #[test]
    fn unknown_fields_survive_a_surface_write() {
        let existing = serde_json::json!({"surface":"workbench","brief":"保留我"});
        let text = with_surface(&existing, "release").expect("serialize");
        let parsed: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(parsed["surface"], "release");
        assert_eq!(parsed["brief"], "保留我");
    }

    #[test]
    fn normalize_rejects_unknown_values_and_trims_known_ones() {
        assert_eq!(normalize_surface(" release ").expect("ok"), "release");
        assert_eq!(normalize_surface("channels").expect("ok"), "channels");
        assert_eq!(normalize_surface("settings").expect("ok"), "settings");
        assert_eq!(normalize_surface("players").expect("ok"), "players");
        let error = normalize_surface("canvas").expect_err("must fail");
        assert_eq!(error.code(), -32002);
    }

    #[test]
    fn read_carries_metadata_and_reports_bad_field_types() {
        let (_dir, root) = temp();
        std::fs::create_dir_all(root.join(".hbot")).expect("mkdir");
        std::fs::write(
            root.join(STUDIO_FILE),
            serde_json::json!({
                "surface": "blueprint",
                "brief": " 简述 ",
                "version": 42,
                "channels": [" 客服群 ", "官网"],
                "limits": [{"key": " 日 token ", "value": "200k"}],
                "plan": [{"id": "p1", "title": " 第一步 ", "status": "doing", "note": "备注"}],
                "artifacts": [{"id": "a1", "path": "src\\main.ts", "kind": "source", "note": ""}],
                "checks": [{"id": "c1", "name": "启动", "status": "pass", "detail": "ok"}],
            })
            .to_string(),
        )
        .expect("write");

        let state = read(&root);
        assert_eq!(state.surface, "blueprint");
        assert_eq!(state.brief, "简述");
        assert!(state.version.is_empty(), "类型错的字段回落为空串");
        assert_eq!(state.channels, vec!["客服群", "官网"]);
        assert_eq!(state.limits[0].key, "日 token");
        assert_eq!(state.plan[0].title, "第一步");
        assert_eq!(state.artifacts[0].path, "src/main.ts");
        assert_eq!(state.checks[0].status, "pass");
        let error = state.error.expect("类型错误必须出现在读模型");
        assert!(error.contains("version"), "{error}");
        assert!(error.contains("必须是字符串"), "{error}");
    }

    #[test]
    fn project_patch_merges_only_given_fields_and_keeps_unknown_fields() {
        let existing = serde_json::json!({
            "surface": "workbench",
            "brief": "旧简述",
            "custom": {"keep": true},
        });
        let patch = ProjectPatch {
            brief: Some("新简述".to_owned()),
            channels: Some(vec!["客服群".to_owned(), "官网".to_owned()]),
            plan: Some(vec![StudioPlanItem {
                id: "p1".to_owned(),
                title: "第一步".to_owned(),
                status: "doing".to_owned(),
                note: String::new(),
            }]),
            ..ProjectPatch::default()
        };

        let text = with_project(&existing, &patch).expect("serialize");
        let parsed: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(parsed["surface"], "workbench");
        assert_eq!(parsed["brief"], "新简述");
        assert_eq!(parsed["channels"], serde_json::json!(["客服群", "官网"]));
        assert_eq!(parsed["plan"][0]["status"], "doing");
        assert_eq!(parsed["custom"]["keep"], true);
        assert!(
            parsed.get("success").is_none(),
            "未给出的字段不能被写成空值"
        );
    }

    #[test]
    fn normalize_project_patch_rejects_duplicates_bad_paths_and_bad_status() {
        let duplicate_channels = normalize_project_patch(ProjectPatch {
            channels: Some(vec!["客服群".to_owned(), "客服群".to_owned()]),
            ..ProjectPatch::default()
        });
        assert!(duplicate_channels.is_err());

        let duplicate_limits = normalize_project_patch(ProjectPatch {
            limits: Some(vec![
                StudioLimitItem {
                    key: "日 token".to_owned(),
                    value: "1".to_owned(),
                },
                StudioLimitItem {
                    key: "日 token".to_owned(),
                    value: "2".to_owned(),
                },
            ]),
            ..ProjectPatch::default()
        });
        assert!(duplicate_limits.is_err());

        let absolute_artifact = normalize_project_patch(ProjectPatch {
            artifacts: Some(vec![StudioArtifactItem {
                id: "a1".to_owned(),
                path: "C:/secret.txt".to_owned(),
                kind: "source".to_owned(),
                note: String::new(),
            }]),
            ..ProjectPatch::default()
        });
        assert!(absolute_artifact.is_err());

        let unix_absolute_artifact = normalize_project_patch(ProjectPatch {
            artifacts: Some(vec![StudioArtifactItem {
                id: "a1".to_owned(),
                path: "/secret.txt".to_owned(),
                kind: "source".to_owned(),
                note: String::new(),
            }]),
            ..ProjectPatch::default()
        });
        assert!(unix_absolute_artifact.is_err());

        let parent_artifact = normalize_project_patch(ProjectPatch {
            artifacts: Some(vec![StudioArtifactItem {
                id: "a1".to_owned(),
                path: "src/../secret.txt".to_owned(),
                kind: "source".to_owned(),
                note: String::new(),
            }]),
            ..ProjectPatch::default()
        });
        assert!(parent_artifact.is_err());

        let bad_plan_status = normalize_project_patch(ProjectPatch {
            plan: Some(vec![StudioPlanItem {
                id: "p1".to_owned(),
                title: "第一步".to_owned(),
                status: "wip".to_owned(),
                note: String::new(),
            }]),
            ..ProjectPatch::default()
        });
        assert!(bad_plan_status.is_err());

        let bad_check_status = normalize_project_patch(ProjectPatch {
            checks: Some(vec![StudioCheckItem {
                id: "c1".to_owned(),
                name: "启动".to_owned(),
                status: "green".to_owned(),
                detail: String::new(),
            }]),
            ..ProjectPatch::default()
        });
        assert!(bad_check_status.is_err());
    }

    #[test]
    fn normalize_project_patch_trims_and_accepts_empty_arrays_to_clear() {
        let patch = normalize_project_patch(ProjectPatch {
            brief: Some("  新简述  ".to_owned()),
            channels: Some(vec![]),
            plan: Some(vec![StudioPlanItem {
                id: " p1 ".to_owned(),
                title: " 第一步 ".to_owned(),
                status: " done ".to_owned(),
                note: " 备注 ".to_owned(),
            }]),
            ..ProjectPatch::default()
        })
        .expect("valid patch");

        assert_eq!(patch.brief.as_deref(), Some("新简述"));
        assert_eq!(patch.channels, Some(vec![]));
        let plan = patch.plan.expect("plan");
        assert_eq!(plan[0].id, "p1");
        assert_eq!(plan[0].title, "第一步");
        assert_eq!(plan[0].status, "done");
        assert_eq!(plan[0].note, "备注");
    }
}
