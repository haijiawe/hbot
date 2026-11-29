//! 评测结果的轻量摘要（`.hbot/evaluations.json`）。
//!
//! `evaluation_run` 本身不返回可聚合的持久化记录；工作窗口的 checks 需要“最近一次
//! 评测”作为真实证据，所以成功跑完后只落**计数摘要**，不复制用例正文、命中原声或
//! 知识片段。这样既能回答“上次评测通过没有”，又不会把知识库内容写进第二份文件。

use std::path::Path;

use hbot_core::{BotId, HbotError, Timestamp};
use hbot_workspace::Workspace;
use serde::{Deserialize, Serialize};

use crate::dto::EvaluationReport;

/// 评测摘要文件（相对项目根；走 `Workspace::write_internal_file`，普通写文件仍拒绝
/// `.hbot/`）。
pub const EVALUATIONS_FILE: &str = ".hbot/evaluations.json";

const MAX_ENTRIES: usize = 64;

/// 一个 Bot 最近一次评测的计数摘要。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedEvaluation {
    /// Bot ID。
    pub bot_id: BotId,
    /// 跑完时间。
    pub at: Timestamp,
    /// 用例总数。
    pub total: u32,
    /// 通过数。
    pub passed: u32,
    /// 失败数。
    pub failed: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ledger {
    #[serde(default)]
    entries: Vec<SavedEvaluation>,
}

/// 读摘要；文件不存在或损坏都返回空列表（只 warn，不阻塞工坊读模型）。
pub fn load(root: &Path) -> Vec<SavedEvaluation> {
    let path = root.join(EVALUATIONS_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "读评测摘要失败");
            return Vec::new();
        }
    };
    match serde_json::from_slice::<Ledger>(&bytes) {
        Ok(ledger) => ledger.entries,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "评测摘要格式坏，按空处理");
            Vec::new()
        }
    }
}

/// 记录一次真实评测结果：按 Bot 覆盖旧摘要，保留最近 `MAX_ENTRIES` 个 Bot。
pub fn record(
    root: &Path,
    workspace: &Workspace,
    report: &EvaluationReport,
    at: Timestamp,
) -> Result<SavedEvaluation, HbotError> {
    let mut entries = load(root);
    let saved = SavedEvaluation {
        bot_id: report.bot_id,
        at,
        total: report.total,
        passed: report.passed,
        failed: report.failed,
    };
    entries.retain(|entry| entry.bot_id != saved.bot_id);
    entries.insert(0, saved.clone());
    entries.truncate(MAX_ENTRIES);
    let text = serde_json::to_string_pretty(&Ledger { entries })
        .map_err(|error| HbotError::internal(format!("序列化评测摘要失败：{error}")))?;
    workspace.write_internal_file(Path::new(EVALUATIONS_FILE), &text, None)?;
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use hbot_core::{BotId, Timestamp};
    use hbot_workspace::Workspace;

    use super::*;

    fn temp_project(label: &str) -> (std::path::PathBuf, Workspace) {
        let root = std::env::temp_dir().join(format!(
            "hbot-eval-summary-{label}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("建临时项目");
        let workspace = Workspace::open(root.clone()).expect("打开工作区");
        (root, workspace)
    }

    fn bot() -> BotId {
        BotId::from_uuid(uuid::Uuid::nil())
    }

    #[test]
    fn record_keeps_only_counts_and_upserts_by_bot() {
        let (root, workspace) = temp_project("counts");
        let report = EvaluationReport {
            bot_id: bot(),
            total: 3,
            passed: 2,
            failed: 1,
            cases: vec![crate::dto::EvaluationCaseResult {
                name: "敏感用例名".to_owned(),
                query: "不该落盘的原文".to_owned(),
                passed: false,
                reason: Some("命中不足".to_owned()),
                hits: Vec::new(),
            }],
        };
        record(&root, &workspace, &report, Timestamp::from_unix_millis(10)).expect("记录");
        let loaded = load(&root);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].total, 3);
        let text = std::fs::read_to_string(root.join(EVALUATIONS_FILE)).expect("读摘要");
        assert!(!text.contains("不该落盘"), "摘要不能复制用例正文：{text}");

        let second = EvaluationReport {
            bot_id: bot(),
            total: 4,
            passed: 4,
            failed: 0,
            cases: Vec::new(),
        };
        record(&root, &workspace, &second, Timestamp::from_unix_millis(20)).expect("覆盖");
        let loaded = load(&root);
        assert_eq!(loaded.len(), 1, "同一个 Bot 只保留最近一次");
        assert_eq!(loaded[0].passed, 4);
        assert_eq!(loaded[0].at.unix_millis(), 20);

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn corrupt_file_reads_as_empty_without_touching_it() {
        let (root, _workspace) = temp_project("corrupt");
        std::fs::create_dir_all(root.join(".hbot")).expect("建 .hbot");
        std::fs::write(root.join(EVALUATIONS_FILE), b"{").expect("写坏文件");
        assert!(load(&root).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }
}
