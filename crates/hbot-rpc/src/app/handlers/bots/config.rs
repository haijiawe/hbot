//! bot 配置与身份：`bots.json` / `hbot.json` 的增删改，以及进程模式开关。
//!
//! 从 `bots.rs` 拆出；所有写盘都走 `write_bots` 的"读 → 改 → 原子写"，
//! `baseHash` 用来拒绝覆盖外部改动。

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use hbot_code::manifest::{self, MANIFEST_FILE, Persona};
use hbot_core::{BotId, HbotError};

use crate::app::AppState;
use crate::app::handlers::{done, failed, ok_data};
use crate::app::runtime::bots_doc;
use crate::app::runtime::config::BOTS_FILE;
use crate::app::services::bot_secret;
use crate::app::store_failed;
use crate::dto::{
    BotConnectionInput, BotManifestSaveResult, BotPersona, BotProfileConfig, Response,
};

use super::bot_profile;
use super::runtime::capabilities_of;

/// 对 `bots.json` 做一次“读 → 改 → 原子写”；`baseHash` 非空时拒绝覆盖外部改动。
async fn write_bots<F>(
    state: &AppState,
    base_hash: Option<String>,
    mutate: F,
) -> Result<(), HbotError>
where
    F: FnOnce(&mut serde_json::Value) -> Result<(), HbotError> + Send + 'static,
{
    let Some(root) = state.project_root() else {
        return Err(HbotError::invalid(
            "没有打开的项目：Bot 配置要写进当前项目的 bots.json",
        ));
    };
    let workspace = state.workspace()?;
    state
        .blocking(move || {
            let mut doc = bots_doc::read_doc(&root)?;
            mutate(&mut doc)?;
            let text = bots_doc::serialize_doc(&doc)?;
            workspace.write_file(Path::new(BOTS_FILE), &text, base_hash.as_deref())?;
            Ok(())
        })
        .await
}

/// `bot_process_model`：读项目进程策略与当前承载范围。
pub async fn bot_process_model(state: &AppState) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：进程模式写在当前项目的 bots.json",
        ));
    };
    let doc = match state.blocking(move || bots_doc::read_doc(&root)).await {
        Ok(doc) => doc,
        Err(error) => return failed(error),
    };
    process_view(state, &doc).map_or_else(failed, |view| super::ok_data(&view))
}

/// `bot_process_mode_set`：写 `processMode`，再回读同一份视图。
pub async fn bot_process_mode_set(
    state: &AppState,
    mode: String,
    base_hash: Option<String>,
) -> Response {
    if !state.bots().running().is_empty() {
        return failed(HbotError::conflict(
            "先停止所有 Bot 再切进程模式：模式决定 runtime 进程形状，不做在线迁移",
        ));
    }
    let write_mode = mode.clone();
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::set_process_mode(doc, &write_mode)
    })
    .await;
    match result {
        Ok(()) => bot_process_model(state).await,
        Err(error) => failed(error),
    }
}

fn process_view(
    state: &AppState,
    doc: &serde_json::Value,
) -> Result<crate::dto::BotProcessView, HbotError> {
    let mode = bots_doc::process_mode(doc)?.to_owned();
    let count = bots_doc::bot_count(doc);
    let running = !state.bots().running().is_empty();
    let runtime_scope = if mode == bots_doc::PROCESS_MODE_BOT {
        "bot"
    } else {
        "project"
    };
    let note = if runtime_scope == "bot" {
        "项目只允许一个 Bot：这个 runtime 进程就是该 Bot 的独占进程；多个 Bot 项目请切回 project。"
            .to_owned()
    } else {
        "一个项目根一个 runtime 进程；同一进程内多个 Bot 各用独立 isolate。".to_owned()
    };
    Ok(crate::dto::BotProcessView {
        mode,
        runtime_scope: runtime_scope.to_owned(),
        bot_count: u32::try_from(count).unwrap_or(u32::MAX),
        host_pid: if running {
            Some(std::process::id())
        } else {
            None
        },
        note,
    })
}

/// `bot_create`：在 `bots.json` 新建条目，然后返回同一套资料读模型。
pub async fn bot_create(
    state: &AppState,
    name: String,
    platform: Option<String>,
    profile: Option<BotProfileConfig>,
    connection: Option<BotConnectionInput>,
    base_hash: Option<String>,
) -> Response {
    let bot_id = state.ids().bot_id();
    let profile = profile.map(bots_doc::normalize_profile);
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::create(
            doc,
            bot_id,
            &name,
            platform.as_deref(),
            profile.as_ref(),
            connection.as_ref(),
        )
    })
    .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_update`：改名称 / 平台 / 配置档 / 连接参数；返回新的资料读模型。
pub async fn bot_update(
    state: &AppState,
    bot_id: BotId,
    name: Option<String>,
    platform: Option<String>,
    profile: Option<BotProfileConfig>,
    connection: Option<BotConnectionInput>,
    base_hash: Option<String>,
) -> Response {
    let profile = profile.map(bots_doc::normalize_profile);
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::update(
            doc,
            bot_id,
            name.as_deref(),
            platform.as_deref(),
            profile.as_ref(),
            connection.as_ref(),
        )
    })
    .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_delete`：运行中拒绝；先删 `bots.json` 条目，再删库里的登记。
pub async fn bot_delete(state: &AppState, bot_id: BotId, base_hash: Option<String>) -> Response {
    if state.bots().is_running(&bot_id) || state.bots().is_reserved(&bot_id) {
        return failed(HbotError::conflict(format!(
            "bot {bot_id} 正在运行或正在启动：先 bot_stop 再删（-32003）"
        )));
    }
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::delete(doc, bot_id).map(|_| ())
    })
    .await;
    if let Err(error) = result {
        return failed(error);
    }
    let store = Arc::clone(state.store());
    match state
        .blocking(move || store.delete_bot(&bot_id).map_err(store_failed))
        .await
    {
        Ok(_) => {
            // 删登记后清掉这个 Bot 的 key 文件；清不掉只记日志，不让已删的 Bot“复活”。
            if let Some(root) = state.project_root() {
                let data_dir = state.data_dir().to_path_buf();
                if let Err(error) = state
                    .blocking(move || bot_secret::remove(&data_dir, &root, bot_id))
                    .await
                {
                    tracing::warn!(%error, %bot_id, "删除 Bot 后清理 API key 失败");
                }
            }
            done()
        }
        Err(error) => failed(error),
    }
}

/// `bot_profile_set`：写整份 per-Bot 配置档（不进项目级 `hbot.json`）。
pub async fn bot_profile_set(
    state: &AppState,
    bot_id: BotId,
    profile: BotProfileConfig,
    base_hash: Option<String>,
) -> Response {
    let profile = bots_doc::normalize_profile(profile);
    if let Err(error) = bots_doc::validate_profile(&profile) {
        return failed(error);
    }
    let result = write_bots(state, base_hash, move |doc| {
        if !bots_doc::contains(doc, bot_id) {
            return Err(HbotError::not_found("bot", bot_id.to_string()));
        }
        bots_doc::update(doc, bot_id, None, None, Some(&profile), None)
    })
    .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_autostart_set`：写 `bots.json` 顶层 `autostart` 清单，返回最新 profile。
pub async fn bot_autostart_set(
    state: &AppState,
    bot_id: BotId,
    autostart: bool,
    base_hash: Option<String>,
) -> Response {
    let result = write_bots(state, base_hash, move |doc| {
        bots_doc::set_autostart(doc, bot_id, autostart)
    })
    .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_persona_set`：校验人设后写回 `hbot.json`，再返回新的资料视图。
pub async fn bot_persona_set(
    state: &AppState,
    bot_id: BotId,
    persona: BotPersona,
    base_hash: Option<String>,
) -> Response {
    let persona = Persona {
        name: persona.name.trim().to_owned(),
        title: persona.title.trim().to_owned(),
        summary: persona.summary.trim().to_owned(),
        boundaries: persona
            .boundaries
            .into_iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        channels: persona
            .channels
            .into_iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        tags: persona
            .tags
            .into_iter()
            .map(|value| value.trim().to_owned())
            .collect(),
        source: persona.source.map(|value| value.trim().to_owned()),
    };
    if let Err(message) = hbot_code::validate_persona(&persona) {
        return failed(HbotError::invalid(message));
    }

    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：人设要写回当前项目的 hbot.json",
        ));
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let root_for_write = root.clone();
    let result = state
        .blocking(move || -> Result<(), HbotError> {
            let mut manifest = manifest::load(&root_for_write)
                .map_err(|error| HbotError::invalid(error.to_string()))?;
            manifest.persona = Some(persona);
            let text = serde_json::to_string_pretty(&manifest)
                .map_err(|error| HbotError::internal(format!("序列化 hbot.json 失败：{error}")))?;
            workspace.write_file(
                Path::new(MANIFEST_FILE),
                &(text + "\n"),
                base_hash.as_deref(),
            )?;
            Ok(())
        })
        .await;
    match result {
        Ok(()) => bot_profile(state, bot_id).await,
        Err(error) => failed(error),
    }
}

/// `bot_manifest_set`：只替换 `capabilities` 与 `permissions`，完整校验后才写盘。
///
/// 不直接相信 UI 传来的 JSON：先套回核心的强类型，再跑 `Manifest::validate`。
/// 这样未知字段、非法设备子能力、坏定时器/Webhook 都不会把项目写坏；写盘用
/// `baseHash` 拒绝覆盖外部修改。Bot 正在运行时仍允许保存，但返回
/// `restartRequired`，避免把"文件改了"说成"运行时已经换了"。
pub async fn bot_manifest_set(
    state: &AppState,
    bot_id: BotId,
    capabilities: Value,
    permissions: Value,
    base_hash: Option<String>,
) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：能力声明要写回当前项目的 hbot.json",
        ));
    };
    let workspace = match state.workspace() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let running = state.bots().is_running(&bot_id) || state.bots().is_reserved(&bot_id);
    let result = state
        .blocking(move || -> Result<BotManifestSaveResult, HbotError> {
            let mut manifest =
                manifest::load(&root).map_err(|error| HbotError::invalid(error.to_string()))?;
            manifest.capabilities = serde_json::from_value(capabilities).map_err(|error| {
                HbotError::invalid(format!("capabilities 不符合清单契约：{error}"))
            })?;
            manifest.permissions = serde_json::from_value(permissions).map_err(|error| {
                HbotError::invalid(format!("permissions 不符合清单契约：{error}"))
            })?;
            manifest
                .validate(&root)
                .map_err(|error| HbotError::invalid(error.to_string()))?;
            let text = serde_json::to_string_pretty(&manifest)
                .map_err(|error| HbotError::internal(format!("序列化 hbot.json 失败：{error}")))?;
            let written = workspace.write_file(
                Path::new(MANIFEST_FILE),
                &(text + "\n"),
                base_hash.as_deref(),
            )?;
            Ok(BotManifestSaveResult {
                capabilities: capabilities_of(&manifest),
                manifest_hash: written.hash,
                restart_required: running,
            })
        })
        .await;
    match result {
        Ok(result) => ok_data(&result),
        Err(error) => failed(error),
    }
}
