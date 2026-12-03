//! bot 查询视图：列表、适配器、档案、运行态、会话/作业/等待。
//!
//! 从 `bots.rs` 拆出，只读；写操作在 `config.rs`，启动在 `start.rs`。

use std::path::Path;
use std::sync::Arc;

use hbot_bot::AdapterHealth;
use hbot_code::manifest::{self, MANIFEST_FILE};
use hbot_core::{BotId, HbotError, Timestamp};

use crate::app::AppState;
use crate::app::handlers::failed;
use crate::app::runtime::bots_doc;
use crate::app::runtime::config::BOTS_FILE;
use crate::app::runtime::onebot::PLATFORM;
use crate::app::store_failed;
use crate::dto::{
    AdapterView, BotProfileView, BotRoleplaySection, BotRoleplayTransferKind, BotSummary, Response,
};

use super::lookup_project;
use super::runtime::{capabilities_of, live_status};

/// 列出当前项目下的 bot 及其状态（UI 启动时用它播种运行态，之后只吃 `bot.status`）。
///
/// 语义三条：
///
/// * **没有打开项目** → `-32002`：没有"当前项目"就没有"当前项目的 bot"，返回空数组
///   会让 UI 以为项目里真的没有 bot。
/// * **项目还没登记 / 没有 bot 行** → 空数组：还没 `bot_start` 过是正常状态。
/// * **`status` 以本进程活跃态优先**：registry 里有 supervisor 就是 `running`、占位中就是
///   `starting`；否则回落到库里最后一次落盘的值。上一进程崩溃留下的 `running` / `error`
///   行按 `stopped` 报——本进程没有它的 supervisor，报"在跑"就是骗 UI。
pub async fn bot_list(state: &AppState) -> Response {
    match collect_summaries(state).await {
        Ok(summaries) => match serde_json::to_value(summaries) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!("bot_list 序列化失败：{error}"))),
        },
        Err(error) => failed(error),
    }
}

/// 平台适配器健康度（`adapter_list`）。
///
/// 每个 bot 一条：运行中的 bot 问 supervisor 拿适配器自报的 `health()`；没运行的
/// bot 没有活的适配器实例，回报“未启动”，不编造连接状态。端点由适配器负责脱敏
/// （丢掉 userinfo / query / token），凭据内容永远不进这个读模型。
pub async fn adapter_list(state: &AppState) -> Response {
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return failed(error),
    };
    let views: Vec<AdapterView> = summaries
        .into_iter()
        .map(|summary| {
            let health = state.bots().supervisor_of(&summary.bot_id).map_or_else(
                || AdapterHealth::disconnected("未启动：本进程没有活的适配器实例"),
                |supervisor| supervisor.adapter_health(),
            );
            AdapterView {
                bot_id: summary.bot_id,
                name: summary.name,
                platform: summary.platform,
                connected: health.connected,
                detail: health.detail,
                endpoint: health.endpoint,
                connections: health.connections,
                last_activity_age_sec: health.last_activity_age_sec,
                connect_latency_ms: health.connect_latency_ms,
                heartbeat_rtt_ms: health.heartbeat_rtt_ms,
            }
        })
        .collect();
    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "adapter_list 序列化失败：{error}"
        ))),
    }
}

/// `bot_list` 的 typed 版本，供巡检快照复用：不序列化，只回领域摘要。
pub(crate) async fn collect_summaries(state: &AppState) -> Result<Vec<BotSummary>, HbotError> {
    let Some(root) = state.project_root() else {
        return Err(HbotError::invalid(
            "没有打开的项目：bot_list 只能列出当前项目的 bot，先发 project_open",
        ));
    };
    let path = root.to_string_lossy().into_owned();
    // 项目行可能还不存在（从没 `bot_start` 过）：那就没有库里的行可列，但 `bots.json`
    // 里声明的 bot 仍要出现在列表里（见本函数末尾的合并），所以这里只记成 `None`，
    // 不再提前返回空数组。
    let project_id = lookup_project(state, &path)
        .await?
        .map(|project| project.id);

    let store = Arc::clone(state.store());
    // 一次 spawn_blocking 里把"该项目的 bot + 各自状态"读完：两次 await 之间
    // 状态可能变，读成一个快照更不容易自相矛盾。
    let rows = state
        .blocking(move || {
            let bots = store.list_bots().map_err(store_failed)?;
            let mut rows = Vec::new();
            for bot in bots {
                if Some(bot.project_id) != project_id {
                    continue;
                }
                let status = store.get_bot_status(&bot.id).map_err(store_failed)?;
                rows.push((bot, status));
            }
            Ok(rows)
        })
        .await?;

    let mut summaries: Vec<BotSummary> = rows
        .into_iter()
        .map(|(bot, status)| BotSummary {
            bot_id: bot.id,
            name: bot.name,
            platform: bot.platform,
            status: live_status(
                state,
                bot.id,
                status.as_ref().map(|row| row.status.as_str()),
            ),
            updated_at: Timestamp::from_unix_millis(
                status.as_ref().map(|row| row.updated_at).unwrap_or(0),
            ),
        })
        .collect();

    // 补上 `bots.json` 里声明、但库里还没有行的 bot。
    //
    // 为什么必须有这一段：`project_open` 只登记项目，不在 `bots` 表里建行（真正的补建
    // 发生在 `bot_start` 的 `bootstrap_bot`）。而试跑面板的数据源就是 `bot_list`，
    // 于是全新项目打开后列表是空的——用户装好软件、建好项目，却没有任何可点启动的
    // 对象。把声明补进来，列表与 `bots.json` 就一致了；启动时 `bootstrap_bot` 再把
    // 行落库，两边不会打架（同一个 id）。
    let declared = crate::app::runtime::config::declared_bots(&root);
    let known: std::collections::HashSet<BotId> = summaries.iter().map(|row| row.bot_id).collect();
    for entry in declared {
        if known.contains(&entry.id) {
            continue;
        }
        summaries.push(BotSummary {
            bot_id: entry.id,
            name: entry
                .name
                .unwrap_or_else(|| crate::app::handlers::bots::project_name(&root)),
            platform: entry.platform.unwrap_or_else(|| PLATFORM.to_owned()),
            // 库里没有这行 = 从没启动过，落盘状态就是"停着"。
            status: hbot_core::BotStatus::Stopped,
            updated_at: Timestamp::from_unix_millis(0),
        });
    }

    Ok(summaries)
}

/// `bot_roleplay`：当前 Bot 的角色扮演只读视图。
///
/// 先确认 Bot 仍在当前项目里，避免对已删除 / 跨项目的 id 读文件；
/// 角色卡、变量、记忆都从当前项目根解析，不碰宿主级 data_dir。
pub async fn bot_roleplay(state: &AppState, bot_id: BotId) -> Response {
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return failed(error),
    };
    if !summaries.iter().any(|item| item.bot_id == bot_id) {
        return failed(HbotError::not_found("bot", bot_id.to_string()));
    }
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：bot_roleplay 需要当前项目的 .hbot/roleplay",
        ));
    };
    let root = root.clone();
    let now = state.clock().now();
    let view = state
        .blocking(move || crate::app::roleplay::view(&root, bot_id, now))
        .await;
    match view {
        Ok(view) => match serde_json::to_value(view) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "序列化 BotRoleplayView 失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// `bot_roleplay_save`：保存一个角色扮演编辑区。
///
/// 写前先核对目标文件哈希；同项目检查在角色扮演层再做一次，拒绝跨项目写入。
pub async fn bot_roleplay_save(
    state: &AppState,
    bot_id: BotId,
    section: BotRoleplaySection,
    patch: serde_json::Value,
    base_hash: Option<String>,
) -> Response {
    let root = match roleplay_root(state, bot_id).await {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let now = state.clock().now();
    let result = state
        .blocking(move || {
            crate::app::roleplay::edit::save_section(
                &workspace,
                &root,
                bot_id,
                section,
                &patch,
                base_hash.as_deref(),
                now,
            )
        })
        .await;
    roleplay_result(result, "BotRoleplaySaveResult")
}

/// `bot_roleplay_backups`：列出当前 Bot 的最近备份。
pub async fn bot_roleplay_backups(state: &AppState, bot_id: BotId) -> Response {
    let root = match roleplay_root(state, bot_id).await {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let result = state
        .blocking(move || crate::app::roleplay::edit::list_backups(&root, bot_id))
        .await;
    roleplay_result(result, "BotRoleplayBackupList")
}

/// `bot_roleplay_restore`：Bot 停止时从一份备份恢复。
///
/// 先查运行态再进阻塞线程：运行中恢复会覆盖正在被读的文件，宁可拒绝。
pub async fn bot_roleplay_restore(state: &AppState, bot_id: BotId, backup_id: String) -> Response {
    if state.bots().is_running(&bot_id) || state.bots().is_reserved(&bot_id) {
        return failed(HbotError::conflict(
            "Bot 正在运行或启动中；先停止 Bot，再恢复角色扮演备份",
        ));
    }
    let root = match roleplay_root(state, bot_id).await {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let now = state.clock().now();
    let result = state
        .blocking(move || {
            crate::app::roleplay::edit::restore(&workspace, &root, bot_id, &backup_id, now)
        })
        .await;
    roleplay_result(result, "BotRoleplaySaveResult")
}

/// `bot_roleplay_card_create`：为还没有角色卡的 Bot 创建第一张卡。
pub async fn bot_roleplay_card_create(
    state: &AppState,
    bot_id: BotId,
    draft: crate::dto::BotRoleplayCardDraft,
    base_hash: Option<String>,
) -> Response {
    let root = match roleplay_root(state, bot_id).await {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let now = state.clock().now();
    let result = state
        .blocking(move || {
            crate::app::roleplay::edit::create_card(
                &workspace,
                &root,
                bot_id,
                &draft,
                base_hash.as_deref(),
                now,
            )
        })
        .await;
    roleplay_result(result, "BotRoleplaySaveResult")
}

/// `bot_roleplay_import`：从项目内文件导入角色卡/世界书。
pub async fn bot_roleplay_import(
    state: &AppState,
    bot_id: BotId,
    kind: BotRoleplayTransferKind,
    path: String,
    base_hash: Option<String>,
) -> Response {
    let root = match roleplay_root(state, bot_id).await {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let now = state.clock().now();
    let result = state
        .blocking(move || {
            crate::app::roleplay::edit::import_transfer(
                &workspace,
                &root,
                bot_id,
                kind,
                &path,
                base_hash.as_deref(),
                now,
            )
        })
        .await;
    roleplay_result(result, "BotRoleplayTransferResult")
}

/// `bot_roleplay_export`：把当前角色卡/世界书导出到项目内文件。
pub async fn bot_roleplay_export(
    state: &AppState,
    bot_id: BotId,
    kind: BotRoleplayTransferKind,
    path: String,
    overwrite: bool,
) -> Response {
    let root = match roleplay_root(state, bot_id).await {
        Ok(root) => root,
        Err(error) => return failed(error),
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let now = state.clock().now();
    let result = state
        .blocking(move || {
            crate::app::roleplay::edit::export_transfer(
                &workspace, &root, bot_id, kind, &path, overwrite, now,
            )
        })
        .await;
    roleplay_result(result, "BotRoleplayTransferResult")
}

async fn roleplay_root(state: &AppState, bot_id: BotId) -> Result<std::path::PathBuf, HbotError> {
    let summaries = collect_summaries(state).await?;
    if !summaries.iter().any(|item| item.bot_id == bot_id) {
        return Err(HbotError::not_found("bot", bot_id.to_string()));
    }
    state
        .project_root()
        .ok_or_else(|| HbotError::invalid("没有打开的项目：角色扮演编辑需要当前项目根"))
}

fn roleplay_result<T: serde::Serialize>(result: Result<T, HbotError>, label: &str) -> Response {
    match result {
        Ok(value) => match serde_json::to_value(value) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!("序列化 {label} 失败：{error}"))),
        },
        Err(error) => failed(error),
    }
}

/// `bot_profile`：身份来自摘要，人设/能力来自当前项目 `hbot.json`。
///
/// 清单存在但读不了时返回 `manifestError`，`persona` / `capabilities` 为空；
/// 不伪造空人设，也不把宿主级模型配置混成单 Bot 配置。
pub async fn bot_profile(state: &AppState, bot_id: BotId) -> Response {
    let summaries = match collect_summaries(state).await {
        Ok(summaries) => summaries,
        Err(error) => return failed(error),
    };
    let Some(summary) = summaries.into_iter().find(|item| item.bot_id == bot_id) else {
        return failed(HbotError::not_found("bot", bot_id.to_string()));
    };
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：bot_profile 需要当前项目的 hbot.json",
        ));
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };

    let root_for_load = root.clone();
    let loaded = state
        .blocking(move || {
            let manifest = manifest::load(&root_for_load);
            let manifest_hash = workspace
                .read_file(Path::new(MANIFEST_FILE), 1_048_576)
                .ok()
                .map(|file| file.hash);
            let bots_hash = workspace
                .read_file(Path::new(BOTS_FILE), 1_048_576)
                .ok()
                .map(|file| file.hash);
            let bots = bots_doc::read_doc(&root_for_load);
            Ok((manifest, manifest_hash, bots_hash, bots))
        })
        .await;

    let (manifest, manifest_hash, bots_hash, bots) = match loaded {
        Ok(value) => value,
        Err(error) => return failed(error),
    };
    let (profile, profile_error, connection, autostart) = match bots {
        Ok(doc) => {
            let profile = match bots_doc::profile_of(&doc, bot_id) {
                Ok(profile) => (profile, None),
                Err(error) => (None, Some(error.to_string())),
            };
            let connection = bots_doc::connection_of(&doc, bot_id).unwrap_or(None);
            let autostart = bots_doc::autostart(&doc, bot_id);
            (profile.0, profile.1, connection, autostart)
        }
        Err(error) => (None, Some(error.to_string()), None, false),
    };
    let (project_name, entry, project_persona, capabilities, manifest_error) = match manifest {
        Ok(manifest) => (
            Some(manifest.name.clone()),
            Some(manifest.entry_name()),
            manifest
                .persona
                .as_ref()
                .map(bots_doc::persona_from_manifest),
            capabilities_of(&manifest),
            None,
        ),
        Err(error) => (None, None, None, Vec::new(), Some(error.to_string())),
    };
    let bot_persona = profile.as_ref().and_then(|profile| profile.persona.clone());
    let secret_status = {
        let data_dir = state.data_dir().to_path_buf();
        let root_for_key = root.clone();
        state
            .blocking(move || {
                Ok::<_, hbot_core::HbotError>(crate::app::services::bot_secret::status(
                    &data_dir,
                    &root_for_key,
                    bot_id,
                ))
            })
            .await
            .unwrap_or_else(|_| crate::dto::BotSecretStatusView {
                present: false,
                storage: "corrupt".to_owned(),
            })
    };
    // 生效人设：每 Bot profile 优先；没有才回落到项目级 persona。
    let (persona, persona_source) = match (bot_persona, project_persona) {
        (Some(persona), _) => (Some(persona), Some("bots".to_owned())),
        (None, Some(persona)) => (Some(persona), Some("project".to_owned())),
        (None, None) => (None, None),
    };

    let view = BotProfileView {
        bot_id: summary.bot_id,
        name: summary.name,
        platform: summary.platform,
        status: summary.status,
        project_root: Some(root.display().to_string()),
        project_name,
        entry,
        persona,
        persona_source,
        profile,
        profile_error,
        capabilities,
        manifest_error,
        manifest_hash,
        bots_hash,
        api_key_present: secret_status.present,
        api_key_storage: secret_status.storage,
        connection,
        autostart,
    };
    match serde_json::to_value(view) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "序列化 BotProfileView 失败：{error}"
        ))),
    }
}
