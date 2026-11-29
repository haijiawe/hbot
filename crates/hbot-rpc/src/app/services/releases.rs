//! 本地发布版本库（`release_publish` / `release_list` / `release_rollback`）。
//!
//! 这不是远端发布：没有上传、托管、渠道、灰度、签名。它只回答一个更窄但真实的问题——
//! **把当前项目源码冻结成一个可核对、可回滚的本地版本**。
//!
//! 目录布局（都在 `<data_dir>/releases/` 下，不进项目、不随项目移动）：
//!
//! ```text
//! releases/<project-key>/
//!   v1/
//!     release.json      # 版本元数据：时间、哈希、文件数、字节数、Bot 配置指纹
//!     files/            # 源文件副本（不含 bots.json / .env 等密钥文件）
//!   v2/ ...
//! ```
//!
//! `artifact_hash` 覆盖 `files/` 下每个文件的相对路径与字节；回滚前会先重算它，
//! 不一致就拒绝覆盖项目。`bots.json` 不进制品：它含 token / clientSecret，发布包
//! 不应成为第二份凭据副本；回滚也不会动项目现有的 `bots.json`。`release.json` 里
//! 另外记 `botsHash` / `botsCount`，只用于核对“这一版源码对应哪份 Bot 登记”，
//! 指纹只覆盖 id / name / platform 的登记身份，**不覆盖 token / clientSecret /
//! url / appId / limits**，避免发布包成为凭据的离线校验器。

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use hbot_core::{BotStatus, HbotError, Timestamp, ToolCallStatus};
use serde::{Deserialize, Serialize};

use crate::app::AppState;
use crate::app::handlers::bots::collect_summaries;
use crate::app::runtime::config::DeclaredBot;
use crate::app::services::evaluations;
use crate::app::studio_state;
use crate::dto::{
    ReleaseView, Response, StudioAgentStepView, StudioDerivedArtifactView, StudioDerivedCheckView,
    StudioManifestView, StudioProjectBotView, StudioProjectView, StudioSurfaceView,
};

const MAX_AGENT_STEPS: usize = 30;
const MAX_DERIVED_ARTIFACTS: usize = 80;
const MAX_DERIVED_CHECKS: usize = 40;

/// `bots.json` 指纹只投射登记身份，不投射凭据。
#[derive(Serialize)]
struct BotRegistration<'a> {
    id: String,
    name: Option<&'a str>,
    platform: Option<&'a str>,
}

/// 计算 Bot 登记指纹：id / name / platform 的稳定 JSON，blake3。
///
/// 不读 `bots.json` 的原始字节，也不包含 token / clientSecret / url / appId /
/// limits。这样发布包里的指纹仍能核对“哪份 Bot 登记”，但不会成为密钥的离线
/// 校验器；只轮换 token 时指纹保持不变，只有登记身份变了才变。
fn bots_fingerprint(declared: &[DeclaredBot]) -> Result<String, serde_json::Error> {
    let registration: Vec<BotRegistration<'_>> = declared
        .iter()
        .map(|bot| BotRegistration {
            id: bot.id.to_string(),
            name: bot.name.as_deref(),
            platform: bot.platform.as_deref(),
        })
        .collect();
    let bytes = serde_json::to_vec(&registration)?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

/// 制品里单个文件 / 总大小的硬上限。超过时明确失败，不截断、不跳过。
pub const MAX_RELEASE_FILES: usize = 10_000;
/// 制品总字节上限（64 MiB）。
pub const MAX_RELEASE_BYTES: u64 = 64 * 1024 * 1024;

const RELEASE_DIR: &str = "releases";
const RELEASE_RECORD: &str = "release.json";

/// 读取当前项目的聚合视图（`studio_project`）。
pub async fn project(state: &AppState) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：studio_project 只能读当前项目，先发 project_open",
        ));
    };
    let file_count = match source_count(&root) {
        Ok(count) => count,
        Err(error) => return failed(error),
    };
    let studio = studio_state::read(&root);
    let manifest_path = root.join(hbot_code::manifest::MANIFEST_FILE);
    let manifest = match hbot_code::manifest::load(&root) {
        Ok(manifest) => {
            let hash = match std::fs::read(&manifest_path) {
                Ok(bytes) => blake3::hash(&bytes).to_hex().to_string(),
                Err(error) => {
                    return failed(HbotError::internal(format!(
                        "读取清单失败（只报文件名）：{error}"
                    )));
                }
            };
            Some(StudioManifestView {
                name: manifest.name.clone(),
                entry: manifest.entry.display().to_string(),
                platform: manifest.platform.kind.clone(),
                manifest_hash: hash,
            })
        }
        Err(error) => {
            return Response::with_data(serde_json::json!({
                "projectRoot": root.display().to_string(),
                "projectName": project_name(&root),
                "fileCount": file_count,
                "manifest": null,
                "manifestError": error.to_string(),
                "bots": [],
                "surface": studio.surface,
                "brief": studio.brief,
                "success": studio.success,
                "version": studio.version,
                "channels": studio.channels,
                "limits": studio.limits,
                "policy": studio.policy,
                "plan": studio.plan,
                "artifacts": studio.artifacts,
                "checks": studio.checks,
                "agentSteps": [],
                "derivedArtifacts": [],
                "derivedChecks": [],
                "studioHash": studio.hash,
                "studioError": studio.error,
            }));
        }
    };
    let manifest_error = None;
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return failed(error),
    };
    let now = state.clock().now();
    let bots: Vec<StudioProjectBotView> = summaries
        .iter()
        .map(|summary| StudioProjectBotView {
            summary: summary.clone(),
            runtime: crate::app::handlers::bots::runtime_for_summary(state, summary, now),
        })
        .collect();
    let project_name = manifest
        .as_ref()
        .map_or_else(|| project_name(&root), |manifest| manifest.name.clone());
    let agent_steps = collect_agent_steps(state);
    let derived_artifacts = collect_derived_artifacts(state, &root);
    let derived_checks = collect_derived_checks(&root, &bots, now);
    let view = StudioProjectView {
        project_root: root.display().to_string(),
        project_name,
        file_count,
        manifest,
        manifest_error,
        bots,
        surface: studio.surface,
        brief: studio.brief,
        success: studio.success,
        version: studio.version,
        channels: studio.channels,
        limits: studio.limits,
        policy: studio.policy,
        plan: studio.plan,
        artifacts: studio.artifacts,
        checks: studio.checks,
        agent_steps,
        derived_artifacts,
        derived_checks,
        studio_hash: studio.hash,
        studio_error: studio.error,
    };
    json_ok(view)
}

/// Agent 最近执行步骤：来自已落盘工具历史，最多 30 条，最新在前。
fn collect_agent_steps(state: &AppState) -> Vec<StudioAgentStepView> {
    let mut steps = Vec::new();
    for session in state.agent().sessions().views() {
        for tool in session.tools {
            let detail = tool_step_detail(&tool);
            steps.push(StudioAgentStepView {
                id: tool.id,
                session_id: session.session_id.to_string(),
                title: tool.name.clone(),
                status: tool_status_wire(tool.status).to_owned(),
                detail,
                at: tool.finished_at.unwrap_or(tool.created_at),
            });
        }
    }
    steps.sort_by_key(|step| std::cmp::Reverse(step.at.unix_millis()));
    steps.truncate(MAX_AGENT_STEPS);
    steps
}

fn tool_status_wire(status: ToolCallStatus) -> &'static str {
    match status {
        ToolCallStatus::Pending => "pending",
        ToolCallStatus::AwaitingApproval => "awaiting_approval",
        ToolCallStatus::Running => "running",
        ToolCallStatus::Succeeded => "succeeded",
        ToolCallStatus::Failed => "failed",
        ToolCallStatus::Cancelled => "cancelled",
    }
}

fn tool_step_detail(tool: &hbot_core::ToolCall) -> String {
    if let Some(path) = tool.args.get("path").and_then(serde_json::Value::as_str) {
        return path.to_owned();
    }
    match tool.status {
        ToolCallStatus::Failed => "执行失败".to_owned(),
        ToolCallStatus::Cancelled => "已取消".to_owned(),
        ToolCallStatus::Running => "执行中".to_owned(),
        ToolCallStatus::AwaitingApproval => "等待审批".to_owned(),
        ToolCallStatus::Pending => "等待执行".to_owned(),
        ToolCallStatus::Succeeded => "完成".to_owned(),
    }
}

/// 自动制品：本地发布版本 + Agent 成功写过/改过的项目文件。
fn collect_derived_artifacts(state: &AppState, root: &Path) -> Vec<StudioDerivedArtifactView> {
    let mut items = Vec::new();
    let base = releases_root(state, root);
    match state.releases().list(&base) {
        Ok(releases) => {
            for release in releases {
                items.push(StudioDerivedArtifactView {
                    id: format!("release-{}", release.version),
                    path: String::new(),
                    kind: "release".to_owned(),
                    source: "release_list".to_owned(),
                    note: format!(
                        "{} 个文件 · {} 字节 · {}",
                        release.file_count, release.size_bytes, release.artifact_hash
                    ),
                    at: release.created_at,
                });
            }
        }
        Err(error) => tracing::warn!(%error, "读取发布版本失败，工坊自动制品按空处理"),
    }

    let mut by_path: BTreeMap<String, StudioDerivedArtifactView> = BTreeMap::new();
    for session in state.agent().sessions().views() {
        for tool in session.tools {
            if tool.status != ToolCallStatus::Succeeded
                || (tool.name != "write_file" && tool.name != "edit_file")
            {
                continue;
            }
            let Some(path) = tool.args.get("path").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if path.trim().is_empty() {
                continue;
            }
            let candidate = StudioDerivedArtifactView {
                id: format!("agent-edit-{}", tool.id),
                path: path.to_owned(),
                kind: "agent-edit".to_owned(),
                source: "agent".to_owned(),
                note: format!("Agent · {}", tool.name),
                at: tool.finished_at.unwrap_or(tool.created_at),
            };
            match by_path.get(path) {
                Some(existing) if existing.at >= candidate.at => {}
                _ => {
                    by_path.insert(path.to_owned(), candidate);
                }
            }
        }
    }
    items.extend(by_path.into_values());
    items.sort_by_key(|item| std::cmp::Reverse(item.at.unix_millis()));
    items.truncate(MAX_DERIVED_ARTIFACTS);
    items
}

/// 自动检查：当前运行健康态 + `.hbot/evaluations.json` 里最近一次真实评测。
fn collect_derived_checks(
    root: &Path,
    bots: &[StudioProjectBotView],
    _now: Timestamp,
) -> Vec<StudioDerivedCheckView> {
    let mut items = Vec::new();
    for bot in bots {
        let runtime = &bot.runtime;
        let status = if runtime.degraded == Some(true) || runtime.status == BotStatus::Degraded {
            "fail"
        } else if runtime.status == BotStatus::Running {
            "pass"
        } else {
            "unknown"
        };
        let mut detail = format!("运行态：{}", bot_status_word(runtime.status));
        if let Some(failures) = runtime.consecutive_failures
            && failures > 0
        {
            detail.push_str(&format!("；连续失败 {failures} 次"));
        }
        items.push(StudioDerivedCheckView {
            id: format!("health-{}", runtime.bot_id),
            name: format!("健康 · {}", runtime.name),
            status: status.to_owned(),
            source: "health".to_owned(),
            detail,
            at: runtime.started_at.unwrap_or(bot.summary.updated_at),
        });
    }

    for saved in evaluations::load(root) {
        let name = bots
            .iter()
            .find(|bot| bot.summary.bot_id == saved.bot_id)
            .map(|bot| bot.summary.name.as_str())
            .unwrap_or("未知 Bot");
        let status = if saved.total == 0 {
            "unknown"
        } else if saved.failed == 0 {
            "pass"
        } else {
            "fail"
        };
        let detail = if saved.total == 0 {
            "没有用例，未验证".to_owned()
        } else {
            format!(
                "通过 {}/{}；失败 {}",
                saved.passed, saved.total, saved.failed
            )
        };
        items.push(StudioDerivedCheckView {
            id: format!("evaluation-{}", saved.bot_id),
            name: format!("评测 · {name}"),
            status: status.to_owned(),
            source: "evaluation".to_owned(),
            detail,
            at: saved.at,
        });
    }

    items.sort_by_key(|item| std::cmp::Reverse(item.at.unix_millis()));
    items.truncate(MAX_DERIVED_CHECKS);
    items
}

fn bot_status_word(status: BotStatus) -> &'static str {
    match status {
        BotStatus::Stopped => "已停止",
        BotStatus::Starting => "启动中",
        BotStatus::Running => "运行中",
        BotStatus::Stopping => "停止中",
        BotStatus::Degraded => "降级",
    }
}

/// 写工坊当前工作面（`studio_surface_set`）。
///
/// 只写 `.hbot/studio.json` 的 `surface`；保留未知字段。`baseHash` 非空时由 workspace
/// 做乐观并发校验，外部改过就 `-32003`，不覆盖。
pub async fn set_surface(state: &AppState, surface: String, base_hash: Option<String>) -> Response {
    let surface = match studio_state::normalize_surface(&surface) {
        Ok(surface) => surface,
        Err(error) => return failed(error),
    };
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：工坊工作面只能写进当前项目",
        ));
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let write_surface = surface.clone();
    let written = state
        .blocking(move || -> Result<String, HbotError> {
            let path = root.join(studio_state::STUDIO_FILE);
            let existing = match std::fs::read(&path) {
                Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    serde_json::Value::Null
                }
                Err(error) => {
                    return Err(HbotError::invalid(format!(
                        "读取 {} 失败：{error}",
                        studio_state::STUDIO_FILE
                    )));
                }
            };
            let text = studio_state::with_surface(&existing, &write_surface)?;
            let written = workspace.write_internal_file(
                Path::new(studio_state::STUDIO_FILE),
                &text,
                base_hash.as_deref(),
            )?;
            Ok(written.hash)
        })
        .await;
    match written {
        Ok(studio_hash) => json_ok(StudioSurfaceView {
            surface,
            studio_hash,
        }),
        Err(error) => failed(error),
    }
}

/// 写工坊项目元数据（`studio_project_set`）。
///
/// patch 语义：只覆盖给出的字段；数组是整份替换，不是追加。未知字段保留。
/// `baseHash` 由 workspace 做乐观并发校验，外部改过就 `-32003`，不覆盖。
pub async fn set_project(
    state: &AppState,
    patch: studio_state::ProjectPatch,
    base_hash: Option<String>,
) -> Response {
    let patch = match studio_state::normalize_project_patch(patch) {
        Ok(patch) => patch,
        Err(error) => return failed(error),
    };
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：工坊元数据只能写进当前项目",
        ));
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let surface = studio_state::read(&root).surface;
    let written = state
        .blocking(move || -> Result<String, HbotError> {
            let path = root.join(studio_state::STUDIO_FILE);
            let existing = match std::fs::read(&path) {
                Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    serde_json::Value::Null
                }
                Err(error) => {
                    return Err(HbotError::invalid(format!(
                        "读取 {} 失败：{error}",
                        studio_state::STUDIO_FILE
                    )));
                }
            };
            let text = studio_state::with_project(&existing, &patch)?;
            let written = workspace.write_internal_file(
                Path::new(studio_state::STUDIO_FILE),
                &text,
                base_hash.as_deref(),
            )?;
            Ok(written.hash)
        })
        .await;
    match written {
        Ok(studio_hash) => json_ok(StudioSurfaceView {
            surface,
            studio_hash,
        }),
        Err(error) => failed(error),
    }
}

/// 发布端口：制品读写与版本校验在实现里，命令层只做前置检查。
pub trait ReleaseService: Send + Sync {
    /// 冻结当前项目源码为下一个版本；`created_at` 由调用方提供，便于测试固定时间。
    fn publish(
        &self,
        project_root: &Path,
        releases_root: &Path,
        created_at: Timestamp,
    ) -> Result<ReleaseView, HbotError>;

    /// 从新到旧列出本地版本。
    fn list(&self, releases_root: &Path) -> Result<Vec<ReleaseView>, HbotError>;

    /// 回滚到某个版本；版本号格式与制品哈希都在实现里校验。
    fn rollback(
        &self,
        project_root: &Path,
        releases_root: &Path,
        version: &str,
    ) -> Result<ReleaseView, HbotError>;
}

/// 本地发布版本库：`<data_dir>/releases/<project-key>/vN/`。
pub struct FileReleaseService;

impl ReleaseService for FileReleaseService {
    fn publish(
        &self,
        root: &Path,
        base: &Path,
        created_at: Timestamp,
    ) -> Result<ReleaseView, HbotError> {
        let manifest = hbot_code::manifest::load(root)
            .map_err(|error| HbotError::invalid(format!("清单不可发布：{error}")))?;
        let entry = root.join(&manifest.entry);
        if !entry.is_file() {
            return Err(HbotError::invalid(format!(
                "入口文件不存在（只报相对路径）：{}",
                manifest.entry.display()
            )));
        }
        let declared = crate::app::runtime::config::declared_bots(root);
        if declared.is_empty() {
            return Err(HbotError::invalid(
                "项目里没有登记 Bot：先在 bots.json 里登记一条再发布",
            ));
        }
        // 只把 Bot 登记指纹和条数写进 `release.json`，不复制文件本身：发布包
        // 不应成为第二份凭据副本，但用户仍能核对这一版是用哪份 Bot 登记发布的。
        // 指纹只覆盖 id / name / platform，不覆盖 token / clientSecret 等凭据。
        let bots_hash = bots_fingerprint(&declared).map_err(|error| {
            HbotError::internal(format!("计算 bots.json 指纹失败（不读凭据）：{error}"))
        })?;
        let bots_count = u32::try_from(declared.len()).unwrap_or(u32::MAX);

        let files = source_files(root, false)?;
        if files.is_empty() {
            return Err(HbotError::invalid("项目里没有可打包的源文件"));
        }
        let (artifact_hash, file_count, size_bytes) = hash_files(root, &files)?;
        let manifest_bytes = std::fs::read(root.join(hbot_code::manifest::MANIFEST_FILE))
            .map_err(|error| HbotError::internal(format!("读取清单失败（只报文件名）：{error}")))?;
        let manifest_hash = blake3::hash(&manifest_bytes).to_hex().to_string();

        std::fs::create_dir_all(base).map_err(|error| {
            HbotError::internal(format!("创建发布目录失败（只报目录名）：{error}"))
        })?;
        let version = next_version(base)?;
        let tmp = base.join(format!(".tmp-{}", uuid::Uuid::new_v4()));
        let final_dir = base.join(&version);
        let record = ReleaseRecord {
            version: version.clone(),
            created_at,
            artifact_hash: artifact_hash.clone(),
            manifest_hash: manifest_hash.clone(),
            file_count,
            size_bytes,
            bots_hash: bots_hash.clone(),
            bots_count,
        };
        let copy_result = std::fs::create_dir_all(&tmp)
            .and_then(|_| copy_tree(root, &files, &tmp.join("files")))
            .and_then(|_| write_record(&tmp.join(RELEASE_RECORD), &record))
            .and_then(|_| std::fs::rename(&tmp, &final_dir));
        if let Err(error) = copy_result {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(HbotError::internal(format!(
                "写入发布制品失败（只报阶段，不报绝对路径）：{error}"
            )));
        }
        Ok(ReleaseView {
            version,
            created_at,
            artifact_hash,
            manifest_hash,
            file_count,
            size_bytes,
            bots_hash,
            bots_count,
        })
    }

    fn list(&self, base: &Path) -> Result<Vec<ReleaseView>, HbotError> {
        list_records(base).map(|records| records.into_iter().map(ReleaseRecord::view).collect())
    }

    fn rollback(&self, root: &Path, base: &Path, version: &str) -> Result<ReleaseView, HbotError> {
        let version = normalize_version(version)
            .ok_or_else(|| HbotError::invalid("版本号必须是 v1、v2 这样的正整数"))?;
        let record = read_record(&base.join(&version).join(RELEASE_RECORD))?;
        let files_dir = base.join(&version).join("files");
        let current = source_files(&files_dir, false)?;
        let (hash, _, _) = hash_files(&files_dir, &current)?;
        if hash != record.artifact_hash {
            return Err(HbotError::conflict(format!(
                "版本 {version} 的制品哈希不一致：拒绝覆盖项目（文件可能被改动或损坏）"
            )));
        }
        copy_tree(&files_dir, &current, root).map_err(|error| {
            HbotError::internal(format!("回滚写入失败（只报阶段，不报绝对路径）：{error}"))
        })?;
        Ok(record.view())
    }
}

/// 发布当前项目（`release_publish`）：前置检查在命令层，制品写入在端口。
pub async fn publish(state: &AppState) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid("没有打开的项目：先 project_open 再发布"));
    };
    if !state.bots().running().is_empty() {
        return failed(HbotError::conflict(
            "发布前先停止所有 Bot：运行中的文件可能在复制途中变化，版本会不完整",
        ));
    }
    let base = releases_root(state, &root);
    let service = state.releases();
    let created_at = state.clock().now();
    match state
        .blocking(move || service.publish(&root, &base, created_at))
        .await
    {
        Ok(view) => json_ok(view),
        Err(error) => failed(error),
    }
}

/// 列出本地发布版本（`release_list`），从新到旧。
pub fn list(state: &AppState) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：release_list 只能读当前项目的版本",
        ));
    };
    match state.releases().list(&releases_root(state, &root)) {
        Ok(views) => json_ok(views),
        Err(error) => failed(error),
    }
}

/// 回滚到某个本地版本（`release_rollback`）：前置检查在命令层，覆盖写入在端口。
pub async fn rollback(state: &AppState, version: &str) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid("没有打开的项目：无法回滚"));
    };
    if !state.bots().running().is_empty() {
        return failed(HbotError::conflict(
            "回滚前先停止所有 Bot：运行中的代码可能正在使用旧 isolate",
        ));
    }
    let base = releases_root(state, &root);
    let service = state.releases();
    let version = version.to_owned();
    match state
        .blocking(move || service.rollback(&root, &base, &version))
        .await
    {
        Ok(view) => json_ok(view),
        Err(error) => failed(error),
    }
}

/// 项目源文件数（不含 `bots.json` / `.env` 等配置），`studio_project` 也用它。
pub(crate) fn source_count(root: &Path) -> Result<u64, HbotError> {
    Ok(u64::try_from(source_files(root, true)?.len()).unwrap_or(u64::MAX))
}

/// 发布目录的根（按规范化项目根做稳定 key，不让项目路径直接变成目录名）。
pub(crate) fn releases_root(state: &AppState, root: &Path) -> PathBuf {
    state.data_dir().join(RELEASE_DIR).join(project_key(root))
}

fn project_key(root: &Path) -> String {
    let hash = blake3::hash(root.to_string_lossy().as_bytes())
        .to_hex()
        .to_string();
    hash[..16].to_owned()
}

fn project_name(root: &Path) -> String {
    root.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("未命名项目")
        .to_owned()
}

/// 收集项目内的常规文件，跳过依赖、缓存、VCS 与密钥文件。
///
/// `include_bots` 为 `false` 时连 `bots.json` 也跳过；发布制品不应复制 token。
pub(crate) fn source_files(root: &Path, include_bots: bool) -> Result<Vec<PathBuf>, HbotError> {
    let mut out = Vec::new();
    collect_dir(root, root, include_bots, &mut out, 0)?;
    Ok(out)
}

fn collect_dir(
    root: &Path,
    dir: &Path,
    include_bots: bool,
    out: &mut Vec<PathBuf>,
    depth: u32,
) -> Result<(), HbotError> {
    if depth > 24 {
        return Err(HbotError::invalid("项目目录层级超过 24 层，拒绝打包"));
    }
    let entries = std::fs::read_dir(dir)
        .map_err(|error| HbotError::internal(format!("读取项目目录失败（只报目录名）：{error}")))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| HbotError::internal(format!("读取项目目录项失败：{error}")))?;
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy().into_owned();
        let file_type = entry
            .file_type()
            .map_err(|error| HbotError::internal(format!("读取文件类型失败：{error}")))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if skip_dir(&name) {
                continue;
            }
            collect_dir(root, &path, include_bots, out, depth + 1)?;
            continue;
        }
        if !file_type.is_file() || skip_file(&name, include_bots) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| HbotError::internal("项目文件不在项目根内，拒绝打包"))?;
        if rel
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            continue;
        }
        out.push(rel.to_path_buf());
        if out.len() > MAX_RELEASE_FILES {
            return Err(HbotError::invalid(format!(
                "项目文件超过 {MAX_RELEASE_FILES} 个，拒绝打包"
            )));
        }
    }
    out.sort();
    Ok(())
}

fn skip_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | ".hbot"
            | ".svn"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | "coverage"
            | ".next"
            | ".turbo"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".idea"
            | ".vscode"
    )
}

fn skip_file(name: &str, include_bots: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    if !include_bots && lower == "bots.json" {
        return true;
    }
    if lower == ".env" || lower.starts_with(".env.") {
        return true;
    }
    if matches!(
        lower.as_str(),
        ".npmrc" | ".netrc" | "id_rsa" | "id_ed25519"
    ) {
        return true;
    }
    matches!(
        Path::new(&lower).extension().and_then(|ext| ext.to_str()),
        Some("db" | "sqlite" | "sqlite3" | "log" | "tmp" | "pem" | "key")
    )
}

pub(crate) fn hash_files(root: &Path, files: &[PathBuf]) -> Result<(String, u32, u64), HbotError> {
    let mut hasher = blake3::Hasher::new();
    let mut size = 0_u64;
    for rel in files {
        let path = root.join(rel);
        let bytes = std::fs::read(&path).map_err(|error| {
            HbotError::internal(format!("读取发布源文件失败（只报文件名）：{error}"))
        })?;
        size = size.saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        if size > MAX_RELEASE_BYTES {
            return Err(HbotError::invalid(format!(
                "项目源码超过 {} MiB，拒绝打包",
                MAX_RELEASE_BYTES / (1024 * 1024)
            )));
        }
        hasher.update(rel.to_string_lossy().as_bytes());
        hasher.update(&[0]);
        hasher.update(&bytes);
    }
    Ok((
        hasher.finalize().to_hex().to_string(),
        u32::try_from(files.len()).unwrap_or(u32::MAX),
        size,
    ))
}

fn copy_tree(root: &Path, files: &[PathBuf], target: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for rel in files {
        let from = root.join(rel);
        let to = target.join(rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(from, to)?;
    }
    Ok(())
}

fn next_version(base: &Path) -> Result<String, HbotError> {
    let mut max = 0_u32;
    if base.exists() {
        for entry in std::fs::read_dir(base)
            .map_err(|error| HbotError::internal(format!("读取发布目录失败：{error}")))?
        {
            let entry = entry
                .map_err(|error| HbotError::internal(format!("读取发布目录项失败：{error}")))?;
            if let Some(number) = parse_version(&entry.file_name().to_string_lossy()) {
                max = max.max(number);
            }
        }
    }
    let next = max
        .checked_add(1)
        .ok_or_else(|| HbotError::internal("发布版本号已用尽"))?;
    Ok(format!("v{next}"))
}

fn parse_version(raw: &str) -> Option<u32> {
    let digits = raw.strip_prefix('v')?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

pub(crate) fn normalize_version(raw: &str) -> Option<String> {
    parse_version(raw.trim()).map(|number| format!("v{number}"))
}

fn write_record(path: &Path, record: &ReleaseRecord) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(record)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    std::fs::write(path, bytes)
}

pub(crate) fn read_record(path: &Path) -> Result<ReleaseRecord, HbotError> {
    let bytes = std::fs::read(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            HbotError::not_found("release", path.display().to_string())
        } else {
            HbotError::internal(format!("读取发布记录失败：{error}"))
        }
    })?;
    serde_json::from_slice(&bytes)
        .map_err(|error| HbotError::internal(format!("发布记录损坏：{error}")))
}

fn list_records(base: &Path) -> Result<Vec<ReleaseRecord>, HbotError> {
    if !base.exists() {
        return Ok(Vec::new());
    }
    let mut records = Vec::new();
    for entry in std::fs::read_dir(base)
        .map_err(|error| HbotError::internal(format!("读取发布目录失败：{error}")))?
    {
        let entry =
            entry.map_err(|error| HbotError::internal(format!("读取发布目录项失败：{error}")))?;
        if parse_version(&entry.file_name().to_string_lossy()).is_none() {
            continue;
        }
        match read_record(&entry.path().join(RELEASE_RECORD)) {
            Ok(record) => records.push(record),
            Err(error) => tracing::warn!(
                version = %entry.file_name().to_string_lossy(),
                %error,
                "跳过损坏的发布记录"
            ),
        }
    }
    records.sort_by(|left, right| {
        parse_version(&right.version)
            .unwrap_or(0)
            .cmp(&parse_version(&left.version).unwrap_or(0))
    });
    Ok(records)
}

/// 发布记录（落盘的 JSON；不进 wire DTO）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ReleaseRecord {
    pub(crate) version: String,
    pub(crate) created_at: Timestamp,
    pub(crate) artifact_hash: String,
    pub(crate) manifest_hash: String,
    pub(crate) file_count: u32,
    pub(crate) size_bytes: u64,
    /// Bot 登记身份（id / name / platform）的指纹，只用于核对，不复制文件，
    /// 也不覆盖 token / clientSecret 等凭据。
    #[serde(default)]
    pub(crate) bots_hash: String,
    /// 发布时声明的 Bot 数。
    #[serde(default)]
    pub(crate) bots_count: u32,
}

impl ReleaseRecord {
    fn view(self) -> ReleaseView {
        ReleaseView {
            version: self.version,
            created_at: self.created_at,
            artifact_hash: self.artifact_hash,
            manifest_hash: self.manifest_hash,
            file_count: self.file_count,
            size_bytes: self.size_bytes,
            bots_hash: self.bots_hash,
            bots_count: self.bots_count,
        }
    }
}

fn json_ok<T: Serialize>(value: T) -> Response {
    match serde_json::to_value(value) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!("序列化发布响应失败：{error}"))),
    }
}

fn failed(error: HbotError) -> Response {
    Response::Error {
        error: crate::dto::ApiError::from(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::runtime::config::declared_bots;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("hbot-release-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn version_parser_only_accepts_positive_numbers() {
        assert_eq!(parse_version("v1"), Some(1));
        assert_eq!(parse_version("v12"), Some(12));
        assert_eq!(parse_version("v0"), Some(0));
        assert_eq!(parse_version("1"), None);
        assert_eq!(parse_version("v"), None);
        assert_eq!(parse_version("v1x"), None);
        assert_eq!(normalize_version(" v3 "), Some("v3".to_owned()));
    }

    #[test]
    fn source_files_skip_secrets_and_dependency_dirs() {
        let dir = TempDir::new();
        std::fs::create_dir_all(dir.path().join("src")).expect("src");
        std::fs::create_dir_all(dir.path().join("node_modules")).expect("node_modules");
        std::fs::write(dir.path().join("src/main.ts"), "export {}").expect("main");
        std::fs::write(dir.path().join("bots.json"), "{}").expect("bots");
        std::fs::write(dir.path().join(".env"), "TOKEN=x").expect("env");
        std::fs::write(dir.path().join("node_modules/pkg.js"), "x").expect("dep");
        std::fs::write(dir.path().join("notes.log"), "x").expect("log");

        let files = source_files(dir.path(), false).expect("files");
        assert_eq!(files, vec![PathBuf::from("src/main.ts")]);

        let with_bots = source_files(dir.path(), true).expect("files");
        assert!(with_bots.contains(&PathBuf::from("bots.json")));
    }

    #[test]
    fn bot_fingerprint_ignores_credentials_and_changes_only_on_registration() {
        let dir = TempDir::new();
        let path = dir.path().join("bots.json");
        std::fs::write(
            &path,
            r#"{"bots":[{"id":"11111111-1111-4111-8111-111111111111","name":"客服","platform":"local","token":"secret-a","clientSecret":"qq-a"}]}"#,
        )
        .expect("bots a");
        let first = bots_fingerprint(&declared_bots(dir.path())).expect("hash a");

        std::fs::write(
            &path,
            r#"{"bots":[{"id":"11111111-1111-4111-8111-111111111111","name":"客服","platform":"local","token":"secret-b","clientSecret":"qq-b"}]}"#,
        )
        .expect("bots b");
        let second = bots_fingerprint(&declared_bots(dir.path())).expect("hash b");
        assert_eq!(first, second, "只换 token / clientSecret 不能改变登记指纹");

        std::fs::write(
            &path,
            r#"{"bots":[{"id":"11111111-1111-4111-8111-111111111111","name":"客服二","platform":"local","token":"secret-b","clientSecret":"qq-b"}]}"#,
        )
        .expect("bots c");
        let renamed = bots_fingerprint(&declared_bots(dir.path())).expect("hash c");
        assert_ne!(second, renamed, "登记名变了，指纹必须变");
    }

    #[test]
    fn hash_is_order_sensitive_and_covers_each_file() {
        let dir = TempDir::new();
        std::fs::write(dir.path().join("a.ts"), "a").expect("a");
        std::fs::write(dir.path().join("b.ts"), "b").expect("b");
        let files = vec![PathBuf::from("a.ts"), PathBuf::from("b.ts")];
        let (first, count, size) = hash_files(dir.path(), &files).expect("hash");
        assert_eq!(count, 2);
        assert_eq!(size, 2);
        let reordered = vec![PathBuf::from("b.ts"), PathBuf::from("a.ts")];
        let (second, _, _) = hash_files(dir.path(), &reordered).expect("hash");
        assert_ne!(first, second);
    }

    struct FakeRelease {
        calls: std::sync::atomic::AtomicUsize,
    }

    impl ReleaseService for FakeRelease {
        fn publish(
            &self,
            _project_root: &Path,
            _releases_root: &Path,
            created_at: Timestamp,
        ) -> Result<ReleaseView, HbotError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(ReleaseView {
                version: "v1".to_owned(),
                created_at,
                artifact_hash: String::new(),
                manifest_hash: String::new(),
                file_count: 0,
                size_bytes: 0,
                bots_hash: String::new(),
                bots_count: 0,
            })
        }

        fn list(&self, _releases_root: &Path) -> Result<Vec<ReleaseView>, HbotError> {
            Ok(Vec::new())
        }

        fn rollback(
            &self,
            _project_root: &Path,
            _releases_root: &Path,
            _version: &str,
        ) -> Result<ReleaseView, HbotError> {
            Err(HbotError::internal("测试不需要回滚"))
        }
    }

    /// 命令层检查完前置条件后，制品写入全部交给注入的端口。
    #[tokio::test]
    async fn publish_uses_the_injected_service() {
        let (_dir, state, _project) =
            crate::app::test_support::async_temp_state_with_project().await;
        let service = std::sync::Arc::new(FakeRelease {
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let state = state.with_releases(service.clone());

        let response = super::publish(&state).await;
        assert!(matches!(response, Response::Ok { .. }));
        assert_eq!(service.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn project_aggregates_agent_steps_artifacts_and_evaluations_without_touching_manual_plan()
    {
        let (_dir, state, project) =
            crate::app::test_support::async_temp_state_with_project().await;
        std::fs::write(
            project.join(hbot_code::manifest::MANIFEST_FILE),
            r#"{"name":"demo","platform":{"kind":"onebot11","ws":"ws://127.0.0.1:3001"}}"#,
        )
        .expect("写清单");
        std::fs::create_dir_all(project.join("src")).expect("建 src");
        std::fs::write(project.join("src/main.ts"), "export {}").expect("写入入口");
        std::fs::create_dir_all(project.join(".hbot")).expect("建 .hbot");
        std::fs::write(
            project.join(".hbot/studio.json"),
            r#"{"surface":"workbench","plan":[{"id":"manual-1","title":"人工计划","status":"doing","note":""}]}"#,
        )
        .expect("写工坊状态");

        let session_id = hbot_core::SessionId::from_uuid(
            uuid::Uuid::parse_str("33333333-3333-4333-8333-333333333333").expect("session uuid"),
        );
        let session = state.agent().sessions().get_or_create(session_id);
        session.record_tool(hbot_core::ToolCall {
            id: "tool-1".to_owned(),
            session_id,
            name: "write_file".to_owned(),
            args: serde_json::json!({"path":"src/main.ts"}),
            result: Some(serde_json::json!({"ok":true})),
            status: hbot_core::ToolCallStatus::Succeeded,
            approval: None,
            created_at: Timestamp::from_unix_millis(10),
            finished_at: Some(Timestamp::from_unix_millis(20)),
        });

        let report = crate::dto::EvaluationReport {
            bot_id: hbot_core::BotId::from_uuid(
                uuid::Uuid::parse_str("44444444-4444-4444-8444-444444444444").expect("bot uuid"),
            ),
            total: 2,
            passed: 2,
            failed: 0,
            cases: Vec::new(),
        };
        evaluations::record(
            &project,
            &state.workspace().expect("工作区"),
            &report,
            Timestamp::from_unix_millis(30),
        )
        .expect("记录评测摘要");

        let response = super::project(&state).await;
        let Response::Ok { data: Some(data) } = response else {
            panic!("studio_project 必须成功，实际 {response:?}");
        };
        let view: StudioProjectView = serde_json::from_value(data).expect("解析工坊视图");
        assert_eq!(view.plan.len(), 1, "自动汇总不能写回人工计划");
        assert_eq!(view.plan[0].title, "人工计划");
        assert_eq!(view.agent_steps.len(), 1);
        assert_eq!(view.agent_steps[0].title, "write_file");
        assert_eq!(view.agent_steps[0].detail, "src/main.ts");
        assert!(view.derived_artifacts.iter().any(|item| {
            item.path == "src/main.ts" && item.kind == "agent-edit" && item.source == "agent"
        }));
        assert!(view.derived_checks.iter().any(|item| {
            item.source == "evaluation" && item.status == "pass" && item.detail.contains("2/2")
        }));
    }
}
