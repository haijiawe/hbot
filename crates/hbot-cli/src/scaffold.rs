//! `hbot new` 与 `hbot presets`：把模板/preset 的脚手架能力接到命令行。
//!
//! 生成逻辑不在这里——`hbot_code::manifest` 是唯一真源；本模块只做参数选择、
//! 输出与退出码。这样 Web、RPC、CLI 三条入口不会各写一份 `main.ts`。

use std::path::Path;

use anyhow::Context as _;
use hbot_code::manifest::{self, PresetManifest, ScaffoldReport};
use serde_json::json;

use crate::cli::{NewArgs, PresetsArgs};
use crate::{Outcome, write_line};

/// `hbot new`：按 `--template` / `--preset` / 默认脚手架创建项目。
pub fn run_new(args: NewArgs) -> anyhow::Result<Outcome> {
    let name = args
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| project_name(&args.dir));

    let report = match (args.template.as_deref(), args.preset.as_deref()) {
        (Some(template), None) => manifest::scaffold_template(&args.dir, &name, template)?,
        (None, Some(preset)) => manifest::scaffold_preset(&args.dir, &name, preset)?,
        (None, None) => manifest::scaffold(&args.dir, &name)?,
        // Clap 的 `conflicts_with` 已经在参数解析阶段拦掉；这里只防将来手写调用。
        (Some(_), Some(_)) => anyhow::bail!("--template 与 --preset 只能二选一"),
    };

    if args.json {
        write_line(&serde_json::to_string(&report_json(&report))?)?;
    } else {
        write_line(&format!(
            "created {} ({} files)",
            display_dir(&report.dir),
            report.files.len()
        ))?;
        for file in &report.files {
            write_line(file)?;
        }
    }
    Ok(Outcome::Success)
}

/// `hbot presets`：列出内置 preset 的 id、名称、摘要与基础模板。
pub fn run_presets(args: PresetsArgs) -> anyhow::Result<Outcome> {
    let presets = preset_catalog()?;
    if args.json {
        let rows: Vec<serde_json::Value> = presets.iter().map(preset_json).collect();
        write_line(&serde_json::to_string(&rows)?)?;
    } else {
        for preset in &presets {
            write_line(&format!(
                "{}\t{}\t{}\t{}",
                preset.id, preset.name, preset.base_template, preset.summary
            ))?;
        }
    }
    Ok(Outcome::Success)
}

/// 按 `PRESET_IDS` 的顺序读取全部 preset 元数据。
pub fn preset_catalog() -> anyhow::Result<Vec<PresetManifest>> {
    manifest::PRESET_IDS
        .iter()
        .map(|id| manifest::load_preset(id).with_context(|| format!("读取 preset `{id}` 失败")))
        .collect()
}

fn report_json(report: &ScaffoldReport) -> serde_json::Value {
    json!({
        "dir": display_dir(&report.dir),
        "files": report.files,
    })
}

fn preset_json(preset: &PresetManifest) -> serde_json::Value {
    json!({
        "id": preset.id,
        "name": preset.name,
        "summary": preset.summary,
        "baseTemplate": preset.base_template,
        "featureBundle": preset.feature_bundle,
        "targetPlatforms": preset.target_platforms,
    })
}

fn display_dir(dir: &Path) -> String {
    let resolved = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
    let text = resolved.display().to_string();
    // Windows 的 canonicalize 会加 `\\?\` 前缀；命令行输出不需要它。
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

fn project_name(dir: &Path) -> String {
    dir.file_name()
        .and_then(|value| value.to_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("hbot-bot")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "hbot-cli-new-{tag}-{}-{sequence}",
            std::process::id()
        ))
    }

    #[test]
    fn preset_catalog_covers_every_declared_preset() {
        let catalog = preset_catalog().expect("全部 preset 都应可读");
        assert_eq!(catalog.len(), manifest::PRESET_IDS.len());
        assert!(catalog.iter().any(|preset| preset.id == "crm-desk"));
        assert!(catalog.iter().all(|preset| !preset.name.trim().is_empty()));
    }

    #[test]
    fn project_name_falls_back_when_the_directory_has_no_name() {
        assert_eq!(project_name(Path::new(".")), "hbot-bot");
        assert_eq!(project_name(Path::new("my-bot")), "my-bot");
    }

    #[test]
    fn new_by_preset_writes_metadata_and_project_files() {
        let dir = temp_dir("preset");
        let outcome = run_new(NewArgs {
            dir: dir.clone(),
            name: Some("CLI 客服".to_owned()),
            template: None,
            preset: Some("support-kb".to_owned()),
            json: true,
        })
        .expect("preset 脚手架应成功");
        assert_eq!(outcome, Outcome::Success);
        assert!(dir.join("hbot.json").is_file());
        assert!(dir.join("preset.json").is_file());
        assert!(dir.join("src/main.ts").is_file());
        let preset = std::fs::read_to_string(dir.join("preset.json")).expect("读 preset.json");
        assert!(preset.contains("\"id\": \"support-kb\""));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn new_by_template_writes_the_template_entry() {
        let dir = temp_dir("template");
        let outcome = run_new(NewArgs {
            dir: dir.clone(),
            name: None,
            template: Some("chat".to_owned()),
            preset: None,
            json: false,
        })
        .expect("模板脚手架应成功");
        assert_eq!(outcome, Outcome::Success);
        assert!(dir.join("hbot.json").is_file());
        assert!(dir.join("src/kb.ts").is_file());
        std::fs::remove_dir_all(&dir).ok();
    }
}
