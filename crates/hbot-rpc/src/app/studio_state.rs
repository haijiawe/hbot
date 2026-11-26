//! 工坊工作面持久化（`.hbot/studio.json`）。
//!
//! 只保存“上次停留在哪个工作面”这类 UI 状态，不保存项目真相：清单、Bot 配置、
//! 发布版本仍各有唯一真源。文件不存在不是错误，读取时回落到 `workbench`；文件损坏
//! 时同样回落，但把错误带回读模型，界面可以提示而不是白屏。
//!
//! 写路径与 `bots.json` 同一套纪律：读 JSON → 只改 `surface` → 原子写；未知字段保留，
//! `baseHash` 非空时拒绝覆盖外部改动。

use std::path::Path;

use hbot_core::HbotError;
use serde_json::Value;

/// 工作室状态文件（项目内相对路径）。
pub const STUDIO_FILE: &str = ".hbot/studio.json";

/// 合法工作面。与前端 `StudioSurface` 一一对应；未知值一律 -32002，不静默降档。
pub const SURFACES: [&str; 8] = [
    "blueprint",
    "workbench",
    "capability",
    "orchestration",
    "evaluation",
    "release",
    "observe",
    "engineering",
];

/// 默认工作面。
pub const DEFAULT_SURFACE: &str = "workbench";

/// 读模型：规范化后的工作面 + 文件哈希 + 读取错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioState {
    /// 规范化后的工作面；缺失/损坏时为 `workbench`。
    pub surface: String,
    /// 文件内容哈希；文件不存在时为 `None`。
    pub hash: Option<String>,
    /// 读取/解析错误；成功或文件不存在时为 `None`。
    pub error: Option<String>,
}

/// 读 `.hbot/studio.json`；缺失或损坏都回到默认值，不把项目页变成错误页。
#[must_use]
pub fn read(root: &Path) -> StudioState {
    let path = root.join(STUDIO_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return StudioState {
                surface: DEFAULT_SURFACE.to_owned(),
                hash: None,
                error: None,
            };
        }
        Err(error) => {
            return StudioState {
                surface: DEFAULT_SURFACE.to_owned(),
                hash: None,
                error: Some(format!("读取 {} 失败：{error}", STUDIO_FILE)),
            };
        }
    };
    let hash = blake3::hash(&bytes).to_hex().to_string();
    let value: Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => {
            return StudioState {
                surface: DEFAULT_SURFACE.to_owned(),
                hash: Some(hash),
                error: Some(format!("{} 不是合法 JSON：{error}", STUDIO_FILE)),
            };
        }
    };
    match value.get("surface").and_then(Value::as_str) {
        Some(surface) if SURFACES.contains(&surface) => StudioState {
            surface: surface.to_owned(),
            hash: Some(hash),
            error: None,
        },
        Some(surface) => StudioState {
            surface: DEFAULT_SURFACE.to_owned(),
            hash: Some(hash),
            error: Some(format!(
                "{} 里的 surface = `{surface}` 不认识；允许值是 {}",
                STUDIO_FILE,
                SURFACES.join(" / ")
            )),
        },
        None => StudioState {
            surface: DEFAULT_SURFACE.to_owned(),
            hash: Some(hash),
            error: None,
        },
    }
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
        let error = normalize_surface("canvas").expect_err("must fail");
        assert_eq!(error.code(), -32002);
    }
}
